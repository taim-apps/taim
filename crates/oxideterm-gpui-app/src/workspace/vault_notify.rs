// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 云端变更通知的接入层：把通知通道的事件转成同步触发。
//!
//! 两级结构：
//!
//! - `taim_member::backend::notification` 负责连接、心跳、重连与终止标志；
//! - 本模块负责**何时触发同步**、**基线比对**与**去抖**。
//!
//! 判据只有一条：云端读回的 `vault_version` 与本地基线不同才同步。通知与
//! 周期探测用的是同一判据，因此两者互不冲突——通知先到就先同步，探测后到
//! 时基线已更新，无事可做（见
//! `taim-doc/鉴权和用户数据加密/端到端加密/detail/同步触发与重试.md` §1.3）。

use std::time::Duration;

use oxideterm_workspace::delivery::ActiveDeliveryWake;
use taim_member::backend::notification::{
    NotificationCancellation, NotificationEvent, NotificationFailure, NotificationStatus,
    VaultChanged,
};

/// 通知通道的工作区级状态。
///
/// 拥有三样东西：
///
/// - **终止标志**：登出、关开关、登录失效都要置位它，否则重连会把已经关掉
///   的连接重新拉起来。
/// - **通道任务**：跑在进程期 Tokio 上（WebSocket 的读写要用 Tokio 定时器，
///   在 GPUI 的 executor 上 await 会因没有 Tokio 上下文而 panic）。
/// - **去抖任务**：把窗口内的多次通知合并成一次同步。
pub(in crate::workspace) struct VaultNotifyState {
    /// 重连循环的终止标志。
    ///
    /// `None` 表示通道没在跑。
    pub(in crate::workspace) cancellation: Option<NotificationCancellation>,
    /// 通道任务。
    pub(in crate::workspace) task: Option<gpui::Task<()>>,
    /// 通道在 Tokio 上的任务句柄。
    ///
    /// WebSocket 的读写要用 Tokio 定时器，通道任务必须跑在 Tokio 上；工作区
    /// 释放时靠终止标志把它停下来。
    pub(in crate::workspace) channel_task: Option<tokio::task::JoinHandle<()>>,
    /// 同步触发的去抖任务。
    ///
    /// 保留句柄是为了能取消上一次未到期的去抖：连续通知只触发一次同步。
    pub(in crate::workspace) debounce_task: Option<gpui::Task<()>>,
    /// 本地变更触发的去抖任务。
    ///
    /// 与 `debounce_task` 分开：两个触发源的去抖窗口独立计时，一个到期
    /// 不该取消另一个。
    pub(in crate::workspace) local_change_debounce_task: Option<gpui::Task<()>>,
    /// 本地变更信号的唤醒器。
    ///
    /// 保存完成时由存储层的回调标记它，常驻任务据此回到 GPUI 线程更新
    /// 工作区。重新解锁会重装回调，因此重装时要停掉上一个唤醒器。
    pub(in crate::workspace) local_change_wake: Option<ActiveDeliveryWake>,
    /// 周期探测的定时任务。
    pub(in crate::workspace) probe_task: Option<gpui::Task<()>>,
    /// 在途的探测请求。
    ///
    /// 与 `probe_task` 分开：定时任务是常驻的循环，在途请求是一次性的。
    /// 两者共用一个槽位会互相顶掉——顶掉定时器就永远不再有下一次探测，
    /// 顶掉请求则失败被静默吞掉。
    pub(in crate::workspace) probe_request_task: Option<gpui::Task<()>>,
    /// 通知通道当前的连接状态。
    ///
    /// `None` 表示通道没在跑（云同步开关关闭、vault 后端未挂载或尚未建立
    /// 连接）。界面据此显示「未连接」，而不是显示上一次失败的原因——
    /// 通道不存在与通道失败是两件事。
    pub(in crate::workspace) status: Option<NotificationStatus>,
}

impl Default for VaultNotifyState {
    fn default() -> Self {
        Self {
            cancellation: None,
            task: None,
            channel_task: None,
            debounce_task: None,
            local_change_debounce_task: None,
            local_change_wake: None,
            probe_task: None,
            probe_request_task: None,
            status: None,
        }
    }
}

impl VaultNotifyState {
    /// 停掉通道并置位终止标志。
    ///
    /// 置位与取消要一起做：只取消任务不置位的话，重连循环会在下一次握手
    /// 前检查不到标志，把连接重新建起来。
    ///
    /// 这里只管与云端的交互（通知通道、周期探测、两个去抖窗口）。**本地变更
    /// 的监听不在其中**：它把存储层的保存回调转成一次同步请求，是本地写入
    /// 与工作区之间的通道，与云同步开关无关。跟着开关一起停掉的话，用户
    /// 关一次开关就再也收不到本地变更，重新打开也恢复不了——本地新增的
    /// 主机就此永远传不上云。
    pub(in crate::workspace) fn stop(&mut self) {
        if let Some(cancellation) = self.cancellation.take() {
            cancellation.cancel();
        }
        self.task = None;
        self.channel_task = None;
        self.debounce_task = None;
        self.local_change_debounce_task = None;
        self.probe_task = None;
        self.probe_request_task = None;
        // 连接状态一并清掉：通道不存在与通道失败是两件事。
        self.status = None;
    }

    /// 停掉本地变更的监听。
    ///
    /// 账号变了或用户登出时必须停：存储层还挂着旧账号的保存回调，让它继续
    /// 触发就等于把旧账号的变更往当前账号的云端推。
    pub(in crate::workspace) fn stop_local_change_wake(&mut self) {
        // 停掉唤醒器：常驻任务靠它醒来，不停就会一直挂着空转。
        if let Some(wake) = self.local_change_wake.take() {
            wake.stop();
        }
    }
}

/// 通知转同步触发的去抖窗口。
///
/// 通知帧可能连着来（服务端一次事务推进一个版本号，但多台设备会各推一次）。
/// 逐条触发同步会让同一批变更反复拉取；去抖把窗口内的多次触发合并成一次。
///
/// 窗口从第一次触发起算，不因后续触发重置：这样窗口长度是触发频率的上界，
/// 不会因为云端持续变更而永远不触发。
pub(in crate::workspace) const VAULT_NOTIFY_DEBOUNCE: Duration = Duration::from_millis(1500);

/// 本地变更触发的去抖窗口。
///
/// 窗口内的一次保存可能写多条记录（主机、密码、TOTP、提权凭据各自一条），
/// 用户连续编辑也会产生多次保存。窗口把它们合并成一次同步，避免一轮保存
/// 引发多次全量拉取与上传。
///
/// 与通知去抖同量级但独立计时：两个触发源互不取消。
///
/// 窗口从第一次变更起算，不因后续变更重置——这样窗口长度是触发频率的
/// 上界，不会因为用户持续编辑而永远不触发。
pub(in crate::workspace) const VAULT_LOCAL_CHANGE_DEBOUNCE: Duration = Duration::from_millis(1500);

/// 周期探测的间隔。
///
/// 探测是通知的兜底：通知在连接断开、客户端进程被杀等情形下一律丢失，
/// 探测是独立于连接状态的补漏路径。
///
/// 必须显著大于心跳间隔：探测不需要与通知同频。
pub(in crate::workspace) const VAULT_PROBE_INTERVAL: Duration = Duration::from_secs(60);

/// 版本基线的比对结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::workspace) enum VersionComparison {
    /// 与基线相同：云端没有本机未同步的变更，什么都不做。
    Same,
    /// 与基线不同：云端有写入，跑一次完整同步。
    Different,
}

impl VersionComparison {
    /// 比对云端版本号与本地基线。
    ///
    /// 没有基线按「不同」处理：那份账号从未同步成功过，或基线属于另一个
    /// 账号——两种情况都意味着云端状态未知，先同步一次再谈基线。
    pub(in crate::workspace) fn compare(remote: u64, baseline: Option<u64>) -> Self {
        match baseline {
            Some(baseline) if baseline == remote => Self::Same,
            _ => Self::Different,
        }
    }
}

/// 通知事件在本层的处理结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::workspace) enum NotificationAction {
    /// 版本变了：应当触发一次同步。
    TriggerSync,
    /// 通知到达但版本没变：无事可做。
    Ignore,
    /// 重连成功：应当立即探测一次。
    Probe,
    /// 登录不可恢复：应当清会话走登录引导。
    SessionExpired,
    /// 通道连接状态变化：应当更新界面上的连接状态。
    UpdateStatus(NotificationStatus),
}

/// 把通知事件翻译成本层的动作。
///
/// 通知只带版本号，所以「版本变了」与「版本没变」的判定只能在这里做——
/// 通道层不知道基线。
pub(in crate::workspace) fn action_for_event(
    event: NotificationEvent,
    baseline: Option<u64>,
) -> NotificationAction {
    match event {
        NotificationEvent::VaultChanged(VaultChanged { vault_version }) => {
            match VersionComparison::compare(vault_version, baseline) {
                VersionComparison::Same => NotificationAction::Ignore,
                VersionComparison::Different => NotificationAction::TriggerSync,
            }
        }
        // 重连后必须立即探测一次：连接断开期间服务端发生的变更，客户端
        // 一律没收到通知。
        NotificationEvent::Reconnected => NotificationAction::Probe,
        NotificationEvent::SessionExpired => NotificationAction::SessionExpired,
        NotificationEvent::Status(status) => NotificationAction::UpdateStatus(status),
    }
}

/// 连接状态对应的界面文案键。
///
/// 状态与文案一一对应：新增状态时这里必须同步补一条，否则界面会落回
/// 「未知」而看不出真实状态。
pub(in crate::workspace) fn status_label_key(status: NotificationStatus) -> &'static str {
    match status {
        NotificationStatus::Connecting => "settings_view.account.vault_notify_connecting",
        NotificationStatus::Connected => "settings_view.account.vault_notify_connected",
        NotificationStatus::Failed(NotificationFailure::TokenRejected) => {
            "settings_view.account.vault_notify_token_rejected"
        }
        NotificationStatus::Failed(NotificationFailure::Unreachable) => {
            "settings_view.account.vault_notify_unreachable"
        }
        NotificationStatus::Failed(NotificationFailure::AttemptsExhausted) => {
            "settings_view.account.vault_notify_attempts_exhausted"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_equal_to_the_baseline_means_nothing_to_do() {
        // 版本号与基线相同 → 云端没有本机未同步的变更。
        assert_eq!(
            VersionComparison::compare(42, Some(42)),
            VersionComparison::Same
        );
    }

    #[test]
    fn a_version_above_the_baseline_means_a_sync_is_needed() {
        // 云端有写入 → 跑一次完整同步。
        assert_eq!(
            VersionComparison::compare(43, Some(42)),
            VersionComparison::Different
        );
    }

    #[test]
    fn an_account_without_a_baseline_always_needs_a_sync() {
        // 没有基线意味着云端状态未知：先同步一次再谈基线。
        assert_eq!(
            VersionComparison::compare(0, None),
            VersionComparison::Different
        );
    }

    #[test]
    fn a_notification_with_a_new_version_triggers_a_sync() {
        let event = NotificationEvent::VaultChanged(VaultChanged { vault_version: 43 });
        assert_eq!(
            action_for_event(event, Some(42)),
            NotificationAction::TriggerSync
        );
    }

    #[test]
    fn a_notification_with_the_baseline_version_is_ignored() {
        // 重复通知是幂等的：版本号只增不减，见到不大于基线的直接丢弃。
        let event = NotificationEvent::VaultChanged(VaultChanged { vault_version: 42 });
        assert_eq!(
            action_for_event(event, Some(42)),
            NotificationAction::Ignore
        );
    }

    #[test]
    fn a_reconnect_asks_for_a_probe() {
        // 重连后立即探测一次，把断开期间漏掉的变更补齐。
        assert_eq!(
            action_for_event(NotificationEvent::Reconnected, Some(42)),
            NotificationAction::Probe
        );
    }

    #[test]
    fn an_expired_session_asks_for_the_sign_in_flow() {
        assert_eq!(
            action_for_event(NotificationEvent::SessionExpired, Some(42)),
            NotificationAction::SessionExpired
        );
    }

    /// 关掉云同步开关不得停掉本地变更的监听。
    ///
    /// 拦截的错误：把本地变更的监听归到「与云端的交互」里一起停掉。用户
    /// 关一次开关后再打开，本地新增的主机就再也传不上云了——观察器还在
    /// 标记信号，却已经没有接收者，日志里只能看到「回调被触发」。
    #[test]
    fn stopping_the_cloud_interaction_keeps_the_local_change_listener_alive() {
        let mut state = VaultNotifyState::default();
        state.local_change_wake = Some(ActiveDeliveryWake::default());

        state.stop();

        let wake = state
            .local_change_wake
            .as_ref()
            .expect("停掉与云端的交互不得带走本地变更的监听");
        assert!(
            !wake.is_stopped(),
            "本地变更的监听必须仍然活着，否则开关再打开也恢复不了"
        );
    }

    /// 账号变了必须停掉本地变更的监听。
    ///
    /// 拦截的错误：登出后仍留着旧账号的保存回调，本地变更继续往当前账号的
    /// 云端推，把两个账号的数据混在一起。
    #[test]
    fn switching_accounts_stops_the_local_change_listener() {
        let mut state = VaultNotifyState::default();
        state.local_change_wake = Some(ActiveDeliveryWake::default());

        state.stop_local_change_wake();

        assert!(
            state.local_change_wake.is_none(),
            "账号变了必须停掉本地变更的监听"
        );
    }

    #[test]
    fn a_status_event_asks_for_the_status_to_be_shown() {
        // 状态事件不触发同步：它只描述通道本身，与云端有无变更无关。
        assert_eq!(
            action_for_event(
                NotificationEvent::Status(NotificationStatus::Connected),
                Some(42)
            ),
            NotificationAction::UpdateStatus(NotificationStatus::Connected)
        );
    }

    #[test]
    fn every_status_has_its_own_label_key() {
        // 每种状态都要有独立的文案键：两种状态共用一个键时，用户分不清
        // 是「正在连」还是「连不上」。
        let keys = [
            status_label_key(NotificationStatus::Connecting),
            status_label_key(NotificationStatus::Connected),
            status_label_key(NotificationStatus::Failed(
                NotificationFailure::TokenRejected,
            )),
            status_label_key(NotificationStatus::Failed(NotificationFailure::Unreachable)),
            status_label_key(NotificationStatus::Failed(
                NotificationFailure::AttemptsExhausted,
            )),
        ];
        for (index, key) in keys.iter().enumerate() {
            assert!(
                !keys[index + 1..].contains(key),
                "状态文案键重复：{key}"
            );
        }
    }
}
