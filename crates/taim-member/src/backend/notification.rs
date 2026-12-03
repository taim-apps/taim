//! 云端变更通知通道。
//!
//! 通道只承载「云端 vault 版本变了」这一个信号：帧里只有版本号，没有记录
//! 内容、没有记录标识、没有凭据（见
//! `taim-doc/鉴权和用户数据加密/端到端加密/detail/云端变更通知.md`）。
//!
//! 三条处置口径：
//!
//! - **握手鉴权**用 `Authorization: Bearer <access_token>` 头。令牌不拼进
//!   URL——那会让它出现在代理与日志里。
//! - **心跳**是应用层的文本帧 `ping`（框架回 `pong`）。健康判定看「发出心跳
//!   后有没有收到**任何**入向帧」：通知帧同样算健康，它和 `pong` 一样能证明
//!   链路是通的。
//! - **重连**按握手结果分级：401/403 先续期令牌再用新令牌连，其它失败按
//!   退避重连。退避参数由调用方从 `ReconnectSettings` 传入，本模块不自造
//!   一套参数体系。

use std::time::Duration;

use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::client::{ClientRequestBuilder, IntoClientRequest};
use tokio_tungstenite::tungstenite::protocol::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::backend::renewal::{RENEWAL_LEAD, SessionRenewal, ensure_session_valid};

/// 心跳间隔：30 秒。
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// 连续多少个心跳窗口没有任何入向帧即判定连接已死（3 × 30 = 90 秒）。
///
/// 判定宽于「超时即死」是有意的：单次心跳的延迟或丢失不该导致一次重连。
pub const MISSED_HEARTBEAT_LIMIT: u32 = 3;

/// 通知帧的 `type` 取值。
const VAULT_CHANGED_TYPE: &str = "member-vault-changed";

/// 通知连接的类型别名。
type NotificationStream = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

/// 终止标志。
///
/// 登出、关云同步开关、登录失效都要置位它。不置位的话重连会握手失败、
/// 续期成功、然后把连接重新建起来——那与用户已经登出的意图相反。
#[derive(Clone, Debug)]
pub struct NotificationCancellation {
    sender: tokio::sync::watch::Sender<bool>,
}

impl NotificationCancellation {
    pub fn new() -> Self {
        let (sender, _receiver) = tokio::sync::watch::channel(false);
        Self { sender }
    }

    /// 置位终止标志。
    ///
    /// 用 `send_replace` 而不是 `send`：`send` 在没有活跃接收端时会返回错误
    /// 并**丢弃新值**，标志就再也置不上位了。
    pub fn cancel(&self) {
        self.sender.send_replace(true);
    }

    /// 终止标志是否已置位。
    pub fn is_cancelled(&self) -> bool {
        *self.sender.borrow()
    }

    /// 订阅终止信号。
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<bool> {
        self.sender.subscribe()
    }
}

impl Default for NotificationCancellation {
    fn default() -> Self {
        Self::new()
    }
}

/// 云端 vault 版本变了。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VaultChanged {
    /// 云端当前的 `vault_version`。
    pub vault_version: u64,
}

/// 通知通道的连接状态。
///
/// 状态只描述通道本身，不描述云端有无变更：变更由版本号比对判断，与连接状态
/// 是两件事。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationStatus {
    /// 正在建立连接。
    Connecting,
    /// 已连接。
    Connected,
    /// 连接不可用，附带原因。
    Failed(NotificationFailure),
}

/// 连接不可用的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationFailure {
    /// 令牌无效或过期：正在续期令牌后重连。
    TokenRejected,
    /// 服务端不可达，或连接已中断。
    Unreachable,
    /// 连续重连失败达到上限，本轮重连已停止。
    AttemptsExhausted,
}

/// 通知通道向同步层交付的事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationEvent {
    /// 云端 vault 版本变了。
    VaultChanged(VaultChanged),
    /// 断线后重连成功：需要立即探测一次，把断开期间漏掉的变更补齐。
    Reconnected,
    /// 登录已不可恢复：调用方应清会话走登录引导。
    SessionExpired,
    /// 通道的连接状态变化。
    Status(NotificationStatus),
}

/// 握手结果的判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandshakeOutcome {
    /// 101，连接建立。
    Connected,
    /// 401/403，令牌无效或过期。
    TokenRejected,
    /// 其它失败：服务端不可达或代理中断。
    Unreachable,
}

/// 按握手状态码判定结果。
///
/// 令牌失效的可靠信号是 401 与 403。**不能**用「响应体是否为空」判定——
/// 握手失败时响应体几乎总是有内容（服务端返业务信封、代理返错误页），
/// 空响应体是罕见边缘情况，拿它当依据会漏掉真正的令牌失效。
pub fn classify_handshake(status: Option<u16>) -> HandshakeOutcome {
    match status {
        Some(101) => HandshakeOutcome::Connected,
        Some(401) | Some(403) => HandshakeOutcome::TokenRejected,
        _ => HandshakeOutcome::Unreachable,
    }
}

/// 第 `attempt` 次重连前的等待时长。
///
/// 基线延迟按 2 的幂翻倍，封顶到上限。`attempt` 从 1 起算。
pub fn backoff_delay(attempt: u32, base_delay: Duration, max_delay: Duration) -> Duration {
    let factor = 1u32.checked_shl(attempt.saturating_sub(1)).unwrap_or(u32::MAX);
    base_delay.saturating_mul(factor).min(max_delay)
}

/// 心跳健康判定。
///
/// 收到**任何**入向帧都算健康：通知帧是实际业务流量，比只认 `pong` 更宽松
/// 而同样可靠。
#[derive(Debug, Default)]
pub struct HeartbeatMonitor {
    missed_windows: u32,
}

impl HeartbeatMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// 收到一个入向帧：链路是通的。
    pub fn note_inbound_frame(&mut self) {
        self.missed_windows = 0;
    }

    /// 一个心跳窗口过去，仍没有入向帧。
    pub fn note_missed_window(&mut self) {
        self.missed_windows = self.missed_windows.saturating_add(1);
    }

    /// 连续丢失的窗口数。
    pub fn missed_windows(&self) -> u32 {
        self.missed_windows
    }

    /// 是否已判定连接已死。
    pub fn is_dead(&self) -> bool {
        self.missed_windows >= MISSED_HEARTBEAT_LIMIT
    }
}

/// 通知帧的外层信封。
///
/// 服务端用框架既有的消息帧格式：外层是 `type` + `content`，`content` 是
/// JSON 字符串。
#[derive(Debug, Deserialize)]
struct NotificationFrame {
    #[serde(rename = "type")]
    kind: String,
    content: String,
}

/// `content` 里的版本号。
#[derive(Debug, Deserialize)]
struct VaultVersionContent {
    vault_version: u64,
}

/// 从一帧文本里读出 vault 版本号。
///
/// 不是 vault 变更通知（别的 `type`）、或内容不是版本号，都返回 `None`——
/// 通知帧是幂等的，客户端只拿它跟基线比。
pub fn parse_vault_version(text: &str) -> Option<u64> {
    let frame: NotificationFrame = serde_json::from_str(text).ok()?;
    if frame.kind != VAULT_CHANGED_TYPE {
        return None;
    }
    let content: VaultVersionContent = serde_json::from_str(&frame.content).ok()?;
    Some(content.vault_version)
}

/// 握手失败时的分类结果。
enum Handshake {
    Connected(NotificationStream),
    Rejected,
    Unreachable,
}

/// 云端变更通知通道。
///
/// 通道的存续由调用方掌握：本模块只负责连接、心跳、重连与事件交付，关闭
/// 与取消由 [`NotificationCancellation`] 驱动。
pub struct NotificationChannel {
    url: String,
    cancel: NotificationCancellation,
    base_delay: Duration,
    max_delay: Duration,
    max_attempts: u32,
    /// 续期器：握手前用它确认令牌有效，握手被拒时用它换新令牌。
    ///
    /// `None` 表示这个通道不参与续期：令牌被拒时只能靠重连退避。
    renewal: Option<std::sync::Arc<SessionRenewal>>,
}

impl NotificationChannel {
    /// 构造通道。
    ///
    /// 地址由部署档位派生（见
    /// [`crate::config::TaimMemberConfig::notification_websocket_url`]），令牌不在这里
    /// 传：每次握手都从 `token-store` 取最新值，续期后自然用上新令牌。
    pub fn new(url: String, cancel: NotificationCancellation) -> Self {
        Self {
            url,
            cancel,
            base_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(15),
            max_attempts: 5,
            renewal: None,
        }
    }

    /// 挂上续期器。
    ///
    /// 有了它，通道在握手前会确认令牌有效，握手被拒时也能换新令牌重连。
    pub fn with_renewal(mut self, renewal: std::sync::Arc<SessionRenewal>) -> Self {
        self.renewal = Some(renewal);
        self
    }

    /// 设定退避参数。
    ///
    /// 三个值来自 `oxideterm-settings` 的 `ReconnectSettings`（基线 1 秒、
    /// 上限 15 秒、最多 5 次尝试）。本模块不另设一套参数：通知连接与终端
    /// 重连共用同一份设置。
    pub fn with_reconnect_policy(
        mut self,
        base_delay: Duration,
        max_delay: Duration,
        max_attempts: u32,
    ) -> Self {
        self.base_delay = base_delay;
        self.max_delay = max_delay;
        self.max_attempts = max_attempts.max(1);
        self
    }

    /// 跑通知循环。
    ///
    /// 直到终止标志置位、登录已不可恢复、或本轮连续失败用尽尝试次数为止。
    pub async fn run(self, sink: mpsc::UnboundedSender<NotificationEvent>) {
        let mut stop = self.cancel.subscribe();
        // 连续失败的次数。它在一次**站得住**的连接之后归零：连上又被立刻
        // 踢掉不算「连接成功」，那种情况要继续计数，否则会变成无延迟的
        // 反复握手。
        let mut attempt: u32 = 0;
        let mut ever_connected = false;
        loop {
            if *stop.borrow() {
                return;
            }
            // 握手前确认令牌有效：临近过期时先续期，否则这一次握手很可能
            // 直接被服务端拒绝，白白浪费一次往返。
            if let Some(renewal) = self.renewal.as_ref() {
                match ensure_session_valid(renewal, RENEWAL_LEAD).await {
                    Ok(_) => {}
                    Err(_) => {
                        // 续期不可重试：登录已不可恢复，走登录引导。
                        let _ = sink.send(NotificationEvent::SessionExpired);
                        return;
                    }
                }
            }
            // 令牌在续期之后取：续期换掉了令牌，先取后用会让这次握手带着
            // 刚被换下的旧令牌去，正好撞上服务端拒绝。
            let Some(token) = token_store::current_token() else {
                // 没有会话就没有可通知的会员：不必再连。
                return;
            };
            let _ = sink.send(NotificationEvent::Status(NotificationStatus::Connecting));
            let delay = match self.handshake(&token).await {
                Handshake::Connected(stream) => {
                    eprintln!("[taim-member] 通知通道已连接");
                    let _ = sink.send(NotificationEvent::Status(NotificationStatus::Connected));
                    if ever_connected {
                        // 重连成功：立即探测一次，把断开期间漏掉的变更补齐。
                        // 基线不随之重置——它记的是「上次同步完成后的版本」。
                        if sink.send(NotificationEvent::Reconnected).is_err() {
                            return;
                        }
                    }
                    ever_connected = true;
                    let lived = self.serve(stream, &sink, &mut stop).await;
                    // 连接已经不可用了：界面必须立刻反映出来，不能等到下次
                    // 握手（最长退避 15 秒）才把状态改掉——这段时间里界面显示
                    // 「已连接」是错的。
                    //
                    // 终止标志置位时不报失败：那是用户主动关掉通道，不是连接
                    // 出问题，报了会让界面残留一条不成立的失败结论。
                    if !*stop.borrow() {
                        eprintln!("[taim-member] 通知连接已断开");
                        let _ = sink.send(NotificationEvent::Status(NotificationStatus::Failed(
                            NotificationFailure::Unreachable,
                        )));
                    }
                    if lived {
                        // 连接站住了：连续失败计数归零，下一次断开从头开始退避。
                        attempt = 0;
                        continue;
                    }
                    // 连接刚建立就被断开：算一次失败，继续退避。
                    attempt = attempt.saturating_add(1);
                    self.backoff(attempt)
                }
                Handshake::Rejected => {
                    // 令牌无效：先续期，再用新令牌重连。
                    attempt = attempt.saturating_add(1);
                    eprintln!("[taim-member] 通知通道令牌被拒，正在续期令牌");
                    let _ = sink.send(NotificationEvent::Status(NotificationStatus::Failed(
                        NotificationFailure::TokenRejected,
                    )));
                    match self.force_renew().await {
                        Ok(_) => {}
                        Err(handle_api_client::RenewError::Retryable) => {
                            // 可重试的续期失败：令牌可能只是暂时换不出来。
                            // 引导登录是误打扰——用户被要求重新登录，重新登录后
                            // 紧接着的那次握手同样会失败，而真正的原因（网络抖动）
                            // 没有被处理。退避后重连即可。
                        }
                        Err(handle_api_client::RenewError::Fatal) => {
                            // 不可重试：登录已不可恢复，走登录引导。
                            let _ = sink.send(NotificationEvent::SessionExpired);
                            return;
                        }
                    }
                    self.backoff(attempt)
                }
                Handshake::Unreachable => {
                    attempt = attempt.saturating_add(1);
                    eprintln!("[taim-member] 通知通道不可达，第 {attempt} 次尝试");
                    let _ = sink.send(NotificationEvent::Status(NotificationStatus::Failed(
                        NotificationFailure::Unreachable,
                    )));
                    self.backoff(attempt)
                }
            };
            if attempt >= self.max_attempts {
                // 本轮重连用尽尝试次数：停止本轮。周期探测会继续兜底——
                // 它是独立的 HTTP 请求，不依赖长连接。
                eprintln!("[taim-member] 通知通道重连次数用尽，停止本轮重连");
                let _ = sink.send(NotificationEvent::Status(NotificationStatus::Failed(
                    NotificationFailure::AttemptsExhausted,
                )));
                return;
            }
            tokio::select! {
                _ = stop.changed() => return,
                _ = tokio::time::sleep(delay) => {}
            }
        }
    }

    /// 第 `attempt` 次重连前的等待时长。
    fn backoff(&self, attempt: u32) -> Duration {
        backoff_delay(attempt, self.base_delay, self.max_delay)
    }

    /// 握手被拒后的无条件续期。
    ///
    /// 不用「按需续期」：服务端已经明说令牌无效，这时再判断「是否临近过期」
    /// 会跳过续期，等于放弃这次重连。
    ///
    /// 返回值带**分级**：可重试的失败（网络抖动、超时、服务端 5xx）与不可重试的
    /// 失败（刷新令牌失效）后果相反——后者要引导登录，前者退避重连即可。
    /// 把可重试的失败当成成功会让通道拿着仍然失效的令牌反复重连。
    ///
    /// 没有续期器时按「不可重试」处理：通道自己换不了令牌，让上层走登录
    /// 引导比在这里反复退避重连更直接。
    async fn force_renew(&self) -> Result<(), handle_api_client::RenewError> {
        let Some(renewal) = self.renewal.as_ref() else {
            return Err(handle_api_client::RenewError::Fatal);
        };
        match renewal.force_renew_now().await {
            Ok(true) => Ok(()),
            // 可重试的失败：不能当成成功。
            Ok(false) => Err(handle_api_client::RenewError::Retryable),
            Err(_) => Err(handle_api_client::RenewError::Fatal),
        }
    }

    /// 建立连接。
    async fn handshake(&self, token: &str) -> Handshake {
        let uri = match self.url.parse::<tokio_tungstenite::tungstenite::http::Uri>() {
            Ok(uri) => uri,
            Err(_) => return Handshake::Unreachable,
        };
        // 令牌只进握手头，不进 URL：拼进 URL 会让它出现在代理与日志里。
        let request = match ClientRequestBuilder::new(uri)
            .with_header("Authorization", format!("Bearer {token}"))
            .into_client_request()
        {
            Ok(request) => request,
            Err(_) => return Handshake::Unreachable,
        };
        match tokio_tungstenite::connect_async(request).await {
            Ok((stream, _response)) => Handshake::Connected(stream),
            Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
                let status = response.status().as_u16();
                // 只记状态码：错误文本里可能带出鉴权信息。
                eprintln!("[taim-member] 通知通道握手失败，状态码 {status}");
                match classify_handshake(Some(status)) {
                    HandshakeOutcome::TokenRejected => Handshake::Rejected,
                    _ => Handshake::Unreachable,
                }
            }
            Err(_) => Handshake::Unreachable,
        }
    }

    /// 在已建立的连接上跑心跳与收帧，直到连接结束或被取消。
    ///
    /// 返回 `true` 表示这条连接**站住了**——它至少活过了一个心跳窗口。
    /// 返回 `false` 表示连接刚建立就被断开：那种连接不算数，调用方要继续
    /// 按失败计数退避，否则会变成无延迟的反复握手。
    async fn serve(
        &self,
        mut stream: NotificationStream,
        sink: &mpsc::UnboundedSender<NotificationEvent>,
        stop: &mut tokio::sync::watch::Receiver<bool>,
    ) -> bool {
        if *stop.borrow() {
            return false;
        }
        let mut monitor = HeartbeatMonitor::new();
        let started_at = Instant::now();
        let mut ticker =
            tokio::time::interval_at(Instant::now() + HEARTBEAT_INTERVAL, HEARTBEAT_INTERVAL);
        loop {
            tokio::select! {
                _ = stop.changed() => {
                    // 终止：主动关闭连接，不留下服务端侧的悬空会话。
                    eprintln!("[taim-member] 通知通道已停止");
                    let _ = stream.close(None).await;
                    return false;
                }
                message = stream.next() => {
                    match message {
                        Some(Ok(Message::Text(text))) => {
                            monitor.note_inbound_frame();
                            if text == "pong" {
                                eprintln!("[taim-member] 通知通道收到 pong");
                            }
                            if let Some(vault_version) = parse_vault_version(&text) {
                                eprintln!("[taim-member] 通知通道收到 vault 变更通知，版本 {vault_version}");
                                if sink.send(NotificationEvent::VaultChanged(VaultChanged {
                                    vault_version,
                                })).is_err()
                                {
                                    return false;
                                }
                            }
                        }
                        // 其它入向帧（二进制、pong、ping）同样证明链路是通的。
                        Some(Ok(_)) => monitor.note_inbound_frame(),
                        Some(Err(error)) => {
                            eprintln!("[taim-member] 通知通道读帧失败: {error}");
                            return started_at.elapsed() >= HEARTBEAT_INTERVAL;
                        }
                        None => {
                            eprintln!("[taim-member] 通知通道已被服务端关闭");
                            return started_at.elapsed() >= HEARTBEAT_INTERVAL;
                        }
                    }
                }
                _ = ticker.tick() => {
                    monitor.note_missed_window();
                    if monitor.is_dead() {
                        // 连续三个窗口没有任何入向帧：主动断开，进重连流程。
                        // 留着它只会让心跳任务空转。
                        eprintln!("[taim-member] 通知通道心跳连续三个窗口无响应，主动断开");
                        let _ = stream.close(None).await;
                        return true;
                    }
                    if stream.send(Message::text("ping")).await.is_err() {
                        eprintln!("[taim-member] 通知通道发送 ping 失败");
                        return started_at.elapsed() >= HEARTBEAT_INTERVAL;
                    }
                    eprintln!("[taim-member] 通知通道发送 ping");
                }
            }
        }
    }
}

/// 判定终止标志的当前取值（供测试与诊断使用）。
pub fn is_cancelled(cancel: &NotificationCancellation) -> bool {
    cancel.is_cancelled()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_frame_carries_the_vault_version() {
        // 服务端发的是框架既有的消息帧格式：外层 type + content（JSON 字符串）。
        let frame = r#"{"type":"member-vault-changed","content":"{\"vault_version\":42}"}"#;
        assert_eq!(parse_vault_version(frame), Some(42));
    }

    #[test]
    fn a_frame_of_another_type_is_not_a_vault_notification() {
        // 别的消息类型不是 vault 变更通知：当成变更会触发一次无意义的同步。
        let frame = r#"{"type":"some-other-event","content":"{\"vault_version\":42}"}"#;
        assert_eq!(parse_vault_version(frame), None);
    }

    #[test]
    fn a_frame_without_a_version_is_not_a_vault_notification() {
        // 内容不是版本号时同样要认出来：静默当成 0 会把基线推回 0，
        // 下一次同步会把全部记录重拉一遍。
        let frame = r#"{"type":"member-vault-changed","content":"{}"}"#;
        assert_eq!(parse_vault_version(frame), None);
    }

    #[test]
    fn a_non_json_frame_is_ignored() {
        assert_eq!(parse_vault_version("pong"), None);
    }

    #[test]
    fn a_rejected_token_is_told_apart_from_an_unreachable_server() {
        // 401/403 走「续期令牌再连」，其它走退避重连。两者混在一起会让
        // 令牌失效时反复退避重试一个永远通不过的握手。
        assert_eq!(
            classify_handshake(Some(401)),
            HandshakeOutcome::TokenRejected
        );
        assert_eq!(
            classify_handshake(Some(403)),
            HandshakeOutcome::TokenRejected
        );
        assert_eq!(classify_handshake(Some(502)), HandshakeOutcome::Unreachable);
        assert_eq!(classify_handshake(Some(101)), HandshakeOutcome::Connected);
    }

    #[test]
    fn a_handshake_without_a_status_code_is_unreachable() {
        // 连上都没连上时没有状态码：按不可达处理，退避重连。
        assert_eq!(classify_handshake(None), HandshakeOutcome::Unreachable);
    }

    #[test]
    fn the_backoff_grows_and_is_capped() {
        let base = Duration::from_millis(1000);
        let max = Duration::from_millis(15_000);
        assert_eq!(backoff_delay(1, base, max), Duration::from_millis(1000));
        assert_eq!(backoff_delay(2, base, max), Duration::from_millis(2000));
        assert_eq!(backoff_delay(3, base, max), Duration::from_millis(4000));
        assert_eq!(backoff_delay(4, base, max), Duration::from_millis(8000));
        // 封顶：再翻倍也不会超过上限。
        assert_eq!(backoff_delay(5, base, max), Duration::from_millis(15_000));
        assert_eq!(backoff_delay(20, base, max), Duration::from_millis(15_000));
    }

    #[test]
    fn an_inbound_notification_frame_also_counts_as_health() {
        // 健康判定看「有没有收到任何入向帧」，不只看 `pong`：通知帧是实际
        // 业务流量，同样证明链路是通的。
        let mut monitor = HeartbeatMonitor::new();
        monitor.note_missed_window();
        monitor.note_missed_window();
        assert!(!monitor.is_dead());
        monitor.note_inbound_frame();
        assert_eq!(monitor.missed_windows(), 0);
        assert!(!monitor.is_dead());
    }

    #[test]
    fn three_missed_windows_mark_the_connection_dead() {
        // 90 秒无入向数据即判定连接已死：宽于「超时即死」是有意的，
        // 单次心跳的延迟不该导致一次重连。
        let mut monitor = HeartbeatMonitor::new();
        for _ in 0..2 {
            monitor.note_missed_window();
            assert!(!monitor.is_dead(), "两个窗口不够");
        }
        monitor.note_missed_window();
        assert!(monitor.is_dead());
    }

    #[test]
    fn a_cancelled_channel_reports_the_flag() {
        let cancel = NotificationCancellation::new();
        assert!(!is_cancelled(&cancel));
        cancel.cancel();
        assert!(is_cancelled(&cancel));
    }
}
