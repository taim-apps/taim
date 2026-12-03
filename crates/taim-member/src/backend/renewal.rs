//! 会话续期的触发与执行。
//!
//! 三个触发点（见 `taim-doc/鉴权和用户数据加密/端到端加密/detail/会话续期.md`
//! §4）：
//!
//! | 触发点 | 本模块的对应物 |
//! |---|---|
//! | 定时：令牌临近过期时刷新 | [`spawn_session_renewal_task`] |
//! | 请求收到未授权：立即刷新并重试该请求 | [`SessionRenewer`] 实现，由
//!   `handle-api-client` 在收到未授权时调用 |
//! | 长连接建立前：确认令牌有效 | [`ensure_session_valid`] |
//!
//! 三者共用同一个执行入口 [`SessionRenewal::renew_now`]：换令牌与写回会话
//! 只有一处实现，三条触发路径不会各自走样。
//!
//! **并发去重是必需的**：定时任务与「请求收到未授权」很可能同时触发，两个
//! 续期请求并发发出会浪费一次刷新；更糟的是后到的那个会用更旧的刷新令牌
//! 覆盖新令牌。`renew_now` 在拿到锁后重新判定令牌是否仍然需要续期，已经
//! 换过就直接返回。

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use handle_api_client::{ApiClient, RenewError, SessionRenewer};
use tokio::sync::Mutex;

use crate::backend::refresh;
use crate::config::TaimMemberConfig;
use crate::error::TaimMemberError;

/// 令牌「临近过期」的阈值。
///
/// 后端给桌面端签发的访问令牌有效期是 8 小时
/// （`system_oauth2_client.access_token_validity_seconds = 28800`）。提前
/// 一小时续期，覆盖设备合盖休眠、夜间不关机这类会让定时任务错过窗口的
/// 情形：醒来时令牌还没过期，续期在窗口内完成。
pub const RENEWAL_LEAD: Duration = Duration::from_secs(3600);

/// 定时任务的轮询间隔。
///
/// 轮询而不是「按到期时刻精确定时」：到期时刻会因续期而变，精确定时需要
/// 每次续期后重排，反而更容易错过。轮询的代价可以忽略——一次判定只是
/// 比较两个时间戳。
pub const RENEWAL_POLL_INTERVAL: Duration = Duration::from_secs(60);

/// 令牌是否临近过期、该续期了。
///
/// 判据是令牌自己的过期时间：会话里已经存了 `expires_at`，不需要额外的
/// 时钟同步机制。
pub fn session_needs_renewal(
    expires_at: DateTime<Utc>,
    now: DateTime<Utc>,
    lead: Duration,
) -> bool {
    let remaining = expires_at - now;
    remaining <= ChronoDuration::seconds(lead.as_secs() as i64)
}

/// 当前会话是否需要续期。
///
/// 没有会话时返回 `false`：没有会话就没有可续期的东西，那是「需要登录」
/// 而不是「需要续期」。
pub fn current_session_needs_renewal(now: DateTime<Utc>, lead: Duration) -> bool {
    let Some(session) = token_store::current_session() else {
        return false;
    };
    session_needs_renewal(session.expires_at, now, lead)
}

/// 续期执行器。
///
/// 持有部署配置与 HTTP 客户端：续期要访问刷新端点，URL 由配置派生，客户端
/// 由进程期单例克隆而来。
///
/// 客户端是克隆而不是引用：续期器要把它挂进自己的续期钩子（见
/// [`crate::backend::renewal::install_session_renewal`]），挂上去的动作发生在
/// 客户端建好之后，因此不构成构造顺序上的环。
pub struct SessionRenewal {
    client: ApiClient,
    config: TaimMemberConfig,
    /// 串行化续期动作，并让并发调用在拿到锁后重新判定。
    gate: Mutex<()>,
}

impl SessionRenewal {
    pub fn new(client: ApiClient, config: TaimMemberConfig) -> Self {
        Self {
            client,
            config,
            gate: Mutex::new(()),
        }
    }

    /// 续期当前会话。
    ///
    /// 返回 `Ok(true)` 表示会话已经换成新令牌；`Ok(false)` 表示失败但
    /// **可重试**；`Err` 表示不可重试（刷新令牌失效）或持久化失败——调用方
    /// 应清会话走登录引导。
    ///
    /// 拿到串行锁之后重新判定「是否还需要续期」：并发的第二个调用者发现
    /// 令牌已经被换过，直接返回，不发第二次刷新请求。
    pub async fn renew_now(&self) -> Result<bool, TaimMemberError> {
        self.renew_inner(true).await
    }

    /// 无条件续期当前会话。
    ///
    /// 用于「令牌已经被拒绝」的场合：长连接握手被拒说明令牌确实失效了，
    /// 这时不能再按「临近过期」判定跳过续期。
    pub async fn force_renew_now(&self) -> Result<bool, TaimMemberError> {
        self.renew_inner(false).await
    }

    /// `skip_if_fresh` 为真时跳过已经新鲜的令牌。
    async fn renew_inner(&self, skip_if_fresh: bool) -> Result<bool, TaimMemberError> {
        let _guard = self.gate.lock().await;
        let Some(session) = token_store::current_session() else {
            // 没有会话就没什么可续期的。它要处理的是「没有会话」，不是
            // 「续期失败」。
            return Ok(true);
        };
        let Some(refresh_token) = session.refresh_token.clone() else {
            // 这份会话没有续期凭据（服务端没下发，或旧会话）。只能重新登录。
            return Err(TaimMemberError::Other(anyhow::anyhow!(
                "session has no refresh token; a fresh sign-in is required"
            )));
        };
        if skip_if_fresh && !session_needs_renewal(session.expires_at, Utc::now(), RENEWAL_LEAD) {
            // 另一个调用者已经续过了：令牌是新的，不必再换。
            return Ok(true);
        }
        let refreshed =
            match refresh::refresh_access_token(&self.client, &self.config, &refresh_token).await {
                Ok(refreshed) => refreshed,
                Err(error) => {
                    return match refresh::RefreshFailure::classify(&error) {
                        refresh::RefreshFailure::Retryable(_) => Ok(false),
                        refresh::RefreshFailure::Fatal => Err(error),
                    };
                }
            };
        // 刷新令牌沿用原值，不写回——服务端刷新后返回的也是同一个值。
        let blob = token_store::SessionBlob {
            token: refreshed.token,
            refresh_token: session.refresh_token.clone(),
            expires_at: refreshed.expires_at,
            issued_at: Utc::now(),
            tenant_id: session.tenant_id,
        };
        token_store::install_session(&blob).map_err(|error| {
            TaimMemberError::Other(anyhow::anyhow!("failed to persist the refreshed session: {error}"))
        })?;
        Ok(true)
    }
}

#[async_trait]
impl SessionRenewer for SessionRenewal {
    async fn renew(&self) -> Result<(), RenewError> {
        match self.renew_now().await {
            // 续期成功，或者本来就不需要续期：都算「令牌现在是好的」。
            Ok(true) => Ok(()),
            // 可重试的失败（网络抖动、超时、服务端 5xx）：不能当成成功。
            // 当成成功会让调用方带着一个仍然失效的令牌去重放，重放再被拒一次，
            // 于是每一次网络抖动都被放大成「必须重新登录」。
            Ok(false) => Err(RenewError::Retryable),
            // 刷新令牌失效或没有刷新令牌：重试一万次也是同一结果。
            Err(_) => Err(RenewError::Fatal),
        }
    }
}

/// 确保当前会话有效；临近过期时先续期。
///
/// 长连接建立前用：握手那一刻的令牌必须是有效的，否则服务端会当场拒绝，
/// 而拒绝之后再来一次续期是多余的往返。
///
/// 返回 `Ok(true)` 表示令牌可用；`Err` 表示登录不可恢复，调用方应清会话
/// 走登录引导。
pub async fn ensure_session_valid(
    renewal: &SessionRenewal,
    lead: Duration,
) -> Result<bool, TaimMemberError> {
    if !current_session_needs_renewal(Utc::now(), lead) {
        return Ok(true);
    }
    renewal.renew_now().await
}

/// 进程期安装的续期器。
///
/// 工作区要拿到具体类型（通知通道要调用「无条件续期」），而不是 trait
/// 对象，所以这里存的是具体类型。
static INSTALLED: std::sync::OnceLock<Arc<SessionRenewal>> = std::sync::OnceLock::new();

/// 安装进程期的续期器，并起定时刷新任务。
///
/// 装配层在应用启动时调用一次。返回定时任务的句柄：它的所有者是调用方，
/// 取消路径是句柄的 `abort`（或任务自然结束）。
///
/// 续期器挂到 HTTP 客户端上：请求收到未授权时由客户端统一触发续期并重放。
/// 挂的动作发生在客户端建好之后——续期器自己要用这个客户端发刷新请求。
pub fn install_session_renewal(config: TaimMemberConfig) -> tokio::task::JoinHandle<()> {
    let renewal = Arc::new(SessionRenewal::new(
        process_runtime::api_client().clone(),
        config,
    ));
    let _ = INSTALLED.set(renewal.clone());
    renewal.client.set_session_renewer(renewal.clone());
    // 进程期登记：托管路径用的裸中间件客户端拿不到 `ApiClient` 上的续期钩子，
    // 由这里把续期器登记到进程期槽位，让请求侧自行取用。
    process_runtime::install_session_renewer(renewal.clone());
    spawn_session_renewal_task(renewal)
}

/// 已安装的续期器。
///
/// 没有安装时是 `None`：调用方据此知道自己不参与续期，而不是拿到一个
/// 半初始化的实例。
pub fn installed_renewal() -> Option<Arc<SessionRenewal>> {
    INSTALLED.get().cloned()
}

/// 定时刷新任务。
///
/// 所有者是调用方：它返回任务句柄，取消路径是句柄的 `abort`（或任务自然
/// 结束）。任务每轮重新读会话，因此换账号、登出都不需要额外通知——没有
/// 会话时它什么也不做。
pub fn spawn_session_renewal_task(
    renewal: Arc<SessionRenewal>,
) -> tokio::task::JoinHandle<()> {
    process_runtime::spawn(async move {
        let mut ticker =
            tokio::time::interval(RENEWAL_POLL_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            if !current_session_needs_renewal(Utc::now(), RENEWAL_LEAD) {
                continue;
            }
            match renewal.renew_now().await {
                Ok(true) => {}
                Ok(false) => {
                    // 可重试的失败：下一轮再试。定时任务本身不推进退避，
                    // 轮询间隔就是这里的退避。
                }
                Err(error) => {
                    // 不可重试：刷新令牌已失效，继续重试没有意义。任务停止，
                    // 由调用方在收到信号后清会话走登录引导。
                    eprintln!("[taim-member] 会话续期失败且不可重试: {error}");
                    return;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// 会话存储的串行锁。
    ///
    /// `token-store` 的当前会话是**进程级**的全局量：两个用例各自装上会话再
    /// 清理，并行跑时一个用例的清理会把另一个用例刚装上的会话抹掉。
    fn session_lock() -> &'static tokio::sync::Mutex<()> {
        static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
    }

    /// 起一个统计收到几次请求的最小 HTTP 服务。
    ///
    /// 只用来数请求：续期路径要证明的是「并发调用只发一次刷新请求」，
    /// 响应内容固定成一次成功续期。
    ///
    /// 接受连接带超时：去重生效时只有一次请求到达，server 必须自己结束，
    /// 否则它会一直等下一个连接，测试在 `server.await` 上死等。
    async fn serve_counting_requests(
        response: String,
    ) -> (String, tokio::task::JoinHandle<usize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let addr = listener.local_addr().expect("read the bound address");
        let handle = tokio::spawn(async move {
            let mut count = 0usize;
            loop {
                // 下一个请求可能永远不会来：去重生效时就没有第二次连接。
                let accepted =
                    match tokio::time::timeout(Duration::from_millis(500), listener.accept()).await {
                        Ok(Ok((stream, _))) => stream,
                        Ok(Err(_)) => break,
                        Err(_) => break,
                    };
                let mut stream = accepted;
                count += 1;
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).await.expect("read the request head");
                    if n == 0 {
                        break;
                    }
                    if String::from_utf8_lossy(&buf[..n]).contains("\r\n\r\n") {
                        break;
                    }
                }
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.flush().await;
            }
            count
        });
        (format!("http://{addr}"), handle)
    }

    /// 指向本地 mock 服务的客户端与配置。
    fn mock_client_and_config(base: &str) -> (ApiClient, TaimMemberConfig) {
        let mut profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        profile.backend_base_url = base.to_string();
        let client = ApiClient::new(&handle_api_client::ClientConfig::from_profile(&profile))
            .expect("client builds");
        let mut config = TaimMemberConfig::for_env(base_config::TaimEnv::Prod).expect("config resolves");
        config.api.backend_base_url = base.to_string();
        (client, config)
    }

    /// 起一个只应答一次指定响应体的最小 HTTP 服务。
    ///
    /// 续期分级用例要区分的是「刷新端点回了什么」：回 400/401 的刷新令牌无效
    /// 不可重试，回 5xx 的服务端故障可重试。两者都必须从服务端侧产生，
    /// 不能由测试替身直接构造 `RenewError`——那样测的是替身而不是分级逻辑。
    async fn serve_one_response(
        response: String,
    ) -> (String, tokio::task::JoinHandle<usize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let addr = listener.local_addr().expect("read the bound address");
        let handle = tokio::spawn(async move {
            let mut count = 0usize;
            loop {
                let accepted =
                    match tokio::time::timeout(Duration::from_millis(500), listener.accept()).await {
                        Ok(Ok((stream, _))) => stream,
                        Ok(Err(_)) => break,
                        Err(_) => break,
                    };
                let mut stream = accepted;
                count += 1;
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).await.expect("read the request head");
                    if n == 0 {
                        break;
                    }
                    if String::from_utf8_lossy(&buf[..n]).contains("\r\n\r\n") {
                        break;
                    }
                }
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.flush().await;
                // 只应答一次：分级用例只关心这一次续期的结果。
                break;
            }
            count
        });
        (format!("http://{addr}"), handle)
    }

    /// 装一份「临近过期、带刷新令牌」的会话。
    ///
    /// 临近过期是必需的：会话新鲜时续期会被跳过，测不到刷新端点的响应。
    fn install_expiring_session() {
        let blob = token_store::SessionBlob {
            token: zeroize::Zeroizing::new("stale-access-token".into()),
            refresh_token: Some(zeroize::Zeroizing::new("refresh-token".into())),
            expires_at: Utc::now() + ChronoDuration::minutes(10),
            issued_at: Utc::now(),
            tenant_id: 162,
        };
        let _ = token_store::install_session(&blob);
    }

    /// 服务端故障（5xx）必须报成可重试，不能报成「未登录」。
    ///
    /// 拦截的具体错误：续期失败被当成不可重试，调用方一律引导登录。服务端
    /// 抖动时重新登录依然失败，而真正的原因（服务端故障）没有被处理——
    /// 用户被拉去重新登录却解决不了问题。
    ///
    /// 断言落在**错误级别**上：与下面那条用例的输入不同、结论必须相反。
    #[tokio::test]
    async fn a_server_side_failure_is_reported_as_retryable() {
        let _guard = session_lock().lock().await;
        install_expiring_session();

        let body = serde_json::json!({"code": 500, "msg": "internal error", "data": null})
            .to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len(),
        );
        let (base, server) = serve_one_response(response).await;
        let (client, config) = mock_client_and_config(&base);
        let renewal = SessionRenewal::new(client, config);

        let outcome = renewal.renew().await;

        assert_eq!(
            outcome,
            Err(RenewError::Retryable),
            "服务端故障必须报成可重试：被当成不可重试时用户会被引去重新登录，\
             而重新登录后同样的请求依然失败"
        );
        let _ = server.await.expect("server task must finish");
        let _ = token_store::clear();
    }

    /// 刷新令牌无效（业务码 400）必须报成不可重试。
    ///
    /// 拦截的具体错误：刷新令牌已失效被当成可重试，调用方不再引导登录，
    /// 用户被留在一个永远好不了的会话里反复失败。
    ///
    /// 判据是服务端业务码，不是 HTTP 状态：后端对「无效的刷新令牌」回的就是
    /// 400，而响应体的 HTTP 状态仍是 200。
    #[tokio::test]
    async fn an_invalid_refresh_token_is_reported_as_fatal() {
        let _guard = session_lock().lock().await;
        install_expiring_session();

        let body =
            serde_json::json!({"code": 400, "msg": "无效的刷新令牌", "data": null}).to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len(),
        );
        let (base, server) = serve_one_response(response).await;
        let (client, config) = mock_client_and_config(&base);
        let renewal = SessionRenewal::new(client, config);

        let outcome = renewal.renew().await;

        assert_eq!(
            outcome,
            Err(RenewError::Fatal),
            "刷新令牌无效必须报成不可重试：当成可重试时用户永远等不到登录引导"
        );
        let _ = server.await.expect("server task must finish");
        let _ = token_store::clear();
    }

    #[tokio::test]
    async fn concurrent_renewals_issue_a_single_refresh_request() {
        // 定时任务与「请求收到未授权」很可能同时触发。两个并发续期各发一次
        // 刷新请求会浪费一次刷新；更糟的是后到的那个会用更旧的刷新令牌覆盖
        // 新令牌。第二个调用者拿到锁后必须重新判定，发现令牌已换过就跳过。
        let _guard = session_lock().lock().await;
        let expires_at = Utc::now() + ChronoDuration::minutes(10);
        let blob = token_store::SessionBlob {
            token: zeroize::Zeroizing::new("stale-access-token".into()),
            refresh_token: Some(zeroize::Zeroizing::new("refresh-token".into())),
            expires_at,
            issued_at: Utc::now(),
            tenant_id: 162,
        };
        let _ = token_store::install_session(&blob);

        // 响应的过期时间在 8 小时后：续期成功后令牌不再临近过期。
        let future_expiry = Utc::now() + ChronoDuration::hours(8);
        let body = serde_json::json!({
            "code": 0,
            "msg": "",
            "data": {
                "accessToken": "renewed-access-token",
                "refreshToken": "refresh-token",
                "expiresTime": future_expiry.timestamp_millis(),
            }
        })
        .to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len(),
        );
        let (base, server) = serve_counting_requests(response).await;
        let (client, config) = mock_client_and_config(&base);
        let renewal = Arc::new(SessionRenewal::new(client, config));

        let first = tokio::spawn({
            let renewal = renewal.clone();
            async move { renewal.renew_now().await }
        });
        let second = tokio::spawn({
            let renewal = renewal.clone();
            async move { renewal.renew_now().await }
        });
        let (first, second) = tokio::join!(first, second);
        let outcomes = [first.expect("the first renewal task must finish"), second.expect("the second renewal task must finish")];

        assert!(
            outcomes.iter().all(|outcome| matches!(outcome, Ok(true))),
            "两次续期都应成功,实际: {outcomes:?}"
        );

        let count = server.await.expect("server task must finish");
        assert_eq!(
            count, 1,
            "并发的两次续期只能发一次刷新请求,实际发了 {count} 次"
        );

        let _ = token_store::clear();
    }

    #[test]
    fn a_token_far_from_expiry_does_not_need_renewal() {
        let now = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let expires_at = now + ChronoDuration::hours(7);
        assert!(!session_needs_renewal(
            expires_at,
            now,
            Duration::from_secs(3600)
        ));
    }

    #[test]
    fn a_token_inside_the_lead_window_needs_renewal() {
        // 令牌还剩 30 分钟，但阈值是 1 小时：必须续期，否则这 30 分钟里
        // 一旦设备休眠，醒来时令牌已经过期。
        let now = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let expires_at = now + ChronoDuration::minutes(30);
        assert!(session_needs_renewal(
            expires_at,
            now,
            Duration::from_secs(3600)
        ));
    }

    #[test]
    fn an_expired_token_needs_renewal() {
        let now = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let expires_at = now - ChronoDuration::minutes(1);
        assert!(session_needs_renewal(
            expires_at,
            now,
            Duration::from_secs(3600)
        ));
    }

    #[test]
    fn the_lead_window_boundary_counts_as_needing_renewal() {
        // 恰好等于阈值时必须续期：差一秒也会过期。
        let now = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let expires_at = now + ChronoDuration::seconds(3600);
        assert!(session_needs_renewal(
            expires_at,
            now,
            Duration::from_secs(3600)
        ));
    }

    #[test]
    fn a_renewed_token_drops_out_of_the_lead_window() {
        // 续期成功后剩下的时间回到 8 小时量级，不再需要续期——这是
        // 「并发调用者重新判定」那条路径的依据。
        let now = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let expires_at = now + ChronoDuration::hours(8);
        assert!(!session_needs_renewal(
            expires_at,
            now,
            Duration::from_secs(3600)
        ));
    }
}
