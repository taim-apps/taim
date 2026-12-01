// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 登录引导弹窗。
//!
//! 三处需要用户先登录：余额不足要充值、云端模型请求被拒（未登录或登录失效）、
//! 以及账号身份查询等其它认证路径被拒。它们的共同点是「登录之后才能继续」，
//! 因此共用一个弹窗与同一条登录流程，只有文案按原因区分。
//!
//! 引导的去重与冷却：弹窗进行中不叠加（全局去重，不按原因区分）；
//! 用户关掉弹窗后进入冷却期，冷却期内不再弹出，避免后台轮询把弹窗反复顶上来。
//! 冷却不吞掉会话失效事实——清理照做，只是推迟呈现。
//!
//! 登录路径由 `taim-member` 按分发形态决定（App Store 构建走原生 Apple 授权，
//! 其余走 OAuth2 Web 桥接），这里不重复判断形态。

use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, IntoElement, ParentElement, div};
use oxideterm_gpui_ui::confirm::{
    ConfirmDialogAction, ConfirmDialogVariant, ConfirmDialogView, confirm_dialog_with_focus_motion,
};
use oxideterm_gpui_ui::motion::ExitPhase;

use super::WorkspaceApp;

/// 引导被关闭后的冷却时长。
///
/// 冷却期内不再弹出引导：典型场景是余额刷新等后台轮询在会话失效后持续重试，
/// 没有冷却用户会看到同一个弹窗不断复现。冷却不吞掉失效事实，清理照做。
const SIGN_IN_PROMPT_COOLDOWN: Duration = Duration::from_secs(30);

/// 触发登录引导的原因。
///
/// 来源只影响文案，不影响行为：所有来源都走同一套清理与登录流程。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum SignInPromptReason {
    /// 余额不足：登录后接着开付费墙。
    TopUp,
    /// 云端模型请求被拒：登录后才能继续对话。
    CloudModel,
    /// 其它认证路径被拒：账号身份查询、余额查询等。
    ///
    /// 这一档必须存在：只按具体功能分类意味着每新增一个认证接口就要新增一个来源，
    /// 漏分类就会退化成「没有引导」。
    Generic,
}

/// 登录引导弹窗的当前状态。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum SignInPromptState {
    /// 未展示。
    Closed,
    /// 等待用户确认登录；携带本次引导的原因。
    AwaitingSignIn(SignInPromptReason),
}

/// 打开引导后的新状态。
///
/// 已有待办时不覆盖：上一次引导的原因还没兑现，换成新原因会让待办对不上——
/// 余额不足的待办是开付费墙，云端模型的待办是继续对话，两者不能互相顶替。
pub(in crate::workspace) fn next_sign_in_prompt_state(
    current: SignInPromptState,
    reason: SignInPromptReason,
) -> SignInPromptState {
    match current {
        SignInPromptState::Closed => SignInPromptState::AwaitingSignIn(reason),
        SignInPromptState::AwaitingSignIn(_) => current,
    }
}

/// 该原因下的弹窗文案键。
///
/// 文案必须按原因分开：余额不足的「余额不足，请先登录」放到未登录场景下会
/// 把用户引到充值入口，而那笔交易根本没有归属的账号。
pub(in crate::workspace) fn sign_in_prompt_labels(
    reason: SignInPromptReason,
) -> (&'static str, &'static str) {
    match reason {
        SignInPromptReason::TopUp => (
            "settings_view.account.top_up_sign_in_title",
            "settings_view.account.top_up_sign_in_description",
        ),
        SignInPromptReason::CloudModel => (
            "settings_view.account.cloud_model_sign_in_title",
            "settings_view.account.cloud_model_sign_in_description",
        ),
        SignInPromptReason::Generic => (
            "settings_view.account.generic_sign_in_title",
            "settings_view.account.generic_sign_in_description",
        ),
    }
}

/// 登录成功后是否要开付费墙。
///
/// 只有余额不足的引导有这个待办：云端模型的引导登录后回到被拒的操作，
/// 与付费墙无关。
pub(in crate::workspace) fn open_paywall_after_sign_in(reason: SignInPromptReason) -> bool {
    reason == SignInPromptReason::TopUp
}

/// 冷却是否已结束。
///
/// 冷却起点缺失视为不在冷却内：没有起点就没有「刚关掉过」这回事。
pub(in crate::workspace) fn sign_in_prompt_cooldown_active(
    closed_at: Option<Instant>,
    now: Instant,
) -> bool {
    closed_at.is_some_and(|closed| now.duration_since(closed) < SIGN_IN_PROMPT_COOLDOWN)
}

/// 一份 401 响应是否属于已经作废的会话。
///
/// `request_generation` 是发起该请求时会话的代次；`current_generation` 是
/// 响应回来时当前会话的代次。两者不等说明期间换过会话（登录成功或登出），
/// 这份 401 是旧会话的残留，不能拿它去清理当前会话。
///
/// 调用方没有记录代次（`None`）时按「不是残留」处理：无法判定归属时，
/// 沿用既有的清理与引导路径。
pub(in crate::workspace) fn session_expired_is_stale(
    request_generation: Option<u64>,
    current_generation: u64,
) -> bool {
    match request_generation {
        Some(requested) => requested != current_generation,
        None => false,
    }
}

/// 当前状态是否允许弹出登录引导。
///
/// 三个条件任一成立都不弹：
/// - 已有引导在途：叠加只会让用户看到多个一模一样的弹窗；
/// - 登录正在发起：登录成功后旧会话的在途请求仍会陆续返回 401，
///   此刻再弹引导，用户看到的就是「刚点完登录又让我登录」；
/// - 冷却期内：用户刚关掉过同一个弹窗。
pub(in crate::workspace) fn sign_in_prompt_suppressed(
    prompt_state: SignInPromptState,
    sign_in_in_flight: bool,
    cooldown_active: bool,
) -> bool {
    prompt_state != SignInPromptState::Closed || sign_in_in_flight || cooldown_active
}

impl WorkspaceApp {
    /// 账号级状态的统一清理入口。
    ///
    /// 会话失效与用户主动登出共用这一条路径：两处各写一遍必然漂移，
    /// 某一处漏掉某个状态，残留问题重现。
    /// 只清账号归属的状态：模型目录是租户级的，不清；终端、本地文件、
    /// 自管 provider 与本地密钥不动。幂等，重复清理不出错。
    /// 引导状态不归这里管：清理无条件先于引导判定，是否弹引导由调用方在清理之后决定。
    ///
    /// **本地加密状态不在这里清**：数据密钥与本地记录只在登出时清，
    /// 会话失效时账号身份仍在——清了用户恢复登录后还得重输加密口令。
    /// 那部分在 [`Self::clear_local_encryption_state`]。
    pub(in crate::workspace) fn clear_cross_account_state(&mut self) {
        if let Some(account) = self.account.as_mut() {
            account.clear();
        }
        // 在途身份拉取属于旧账号：响应回来不能再写回。
        self.member_fetch_task = None;
        // 复制提示属于旧账号：留着会让登出后的空态挂着上一次的"已复制"。
        self.account_id_copied_at = None;
        // 在途购买与目录拉取属于旧账号：旧目录不能继续展示。
        self.payment_task = None;
        self.stop_payment_listener();
        // 在途门禁请求属于旧账号:响应回来不能再改门禁状态。
        self.vault_gate_task = None;
        // 在途 vault 同步属于旧账号:它回来后会往本机 vault 写旧账号的记录,
        // 登出后这些记录本该已被清除。取消它,不能让它落地。
        self.vault_sync_task = None;
        // 云端变更通知通道与周期探测属于旧账号：置位终止标志并停掉它们。
        // 不置位的话重连循环会把连接重新建起来,拿旧账号的令牌继续连。
        self.stop_vault_notify();
        // 本地变更的监听同样属于旧账号：存储层还挂着旧账号的保存回调，
        // 让它继续触发就等于把旧账号的变更往当前账号的云端推。
        self.vault_notify.stop_local_change_wake();
        // 在途登录不取消：会话失效时它可能是正在进行的恢复，取消等于掐掉恢复；
        // 登出路径另行取消。
    }

    /// 本地加密状态的清理入口：只在登出时做。
    ///
    /// 删钥匙串的三项缓存与本机的 vault 记录文件，外加摘掉存储层挂着的
    /// vault 后端——后端持有数据密钥的副本，摘掉它本机才真正不再持有
    /// 这把钥匙。
    ///
    /// **登出与会话失效在这里分道**：会话失效时账号身份仍在，用户恢复
    /// 登录后要能直接取用钥匙串里的数据密钥，不必重输加密口令。依据见
    /// `taim-doc/鉴权和用户数据加密/端到端加密/adr/0012-登出清除本机数据订阅过期不清.md`。
    ///
    /// 幂等：重复清理不出错，删不掉的内容不阻断登出。
    pub(in crate::workspace) fn clear_local_encryption_state(&mut self) {
        // 先摘后端再删数据：后端持有写锁与密钥快照，摘掉之后删文件不会
        // 有并发写入插进来。
        if let Some(backend) = self.connection_store.vault_backend() {
            if let Err(error) = backend.purge_all() {
                // 删不掉就如实记下：数据残留是真实风险，不能默默放过。
                eprintln!("failed to purge the local vault records on sign-out: {error:#}");
            }
        }
        if let Err(error) = self.connection_store.set_vault_backend(None) {
            eprintln!("failed to detach the vault backend on sign-out: {error:#}");
        }
        // 内存里的主机列表也要清：记录文件删了，内存那份还在，界面上仍会
        // 显示上一个账号的主机。重新装载时已没有 vault 后端，装出来的是
        // 整文件里的内容——四类业务数据在迁移时已从整文件剥掉，结果为空集。
        match self.connection_store.reload_preserving_vault() {
            Ok(store) => self.connection_store = store,
            Err(error) => {
                eprintln!("failed to reload the connections after the sign-out purge: {error:#}");
            }
        }
        // 钥匙串的三项：数据密钥、根密钥密文、密文 nonce。按 `user_id`
        // 精确删，同机其它账号不受影响。
        self.clear_vault_keychain();
    }

    /// 收到会话失效时的统一入口：清理无条件先于引导判定。
    ///
    /// 冷却期与在途去重只推迟呈现，不跳过清理；即使不弹引导，状态也已是干净的。
    /// 无论是否弹出引导都 `notify`：被清理掉的余额与目录需要重渲染，
    /// 而被抑制的引导本身不会触发 `notify`。
    ///
    /// `request_generation` 是发起这次请求时会话的代次：代次已经变了说明
    /// 期间换过会话（登录成功或登出），这份 401 属于旧会话，
    /// 此时既不能清理当前会话，也不该再弹登录引导——用户已经登录过了。
    pub(in crate::workspace) fn handle_session_expired(
        &mut self,
        reason: SignInPromptReason,
        request_generation: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let current_generation = self
            .account
            .as_ref()
            .map(|account| account.session_generation())
            .unwrap_or_default();
        if session_expired_is_stale(request_generation, current_generation) {
            // 响应属于旧会话：当前会话不受影响，弹引导只会误导用户。
            return;
        }
        self.clear_cross_account_state();
        self.prompt_sign_in(reason, cx);
        cx.notify();
    }

    /// 登出时重置引导状态：进行中的引导属于上一个会话，直接关闭且不进入冷却。
    pub(in crate::workspace) fn reset_sign_in_prompt(&mut self) {
        self.sign_in_prompt = SignInPromptState::Closed;
        self.sign_in_prompt_closed_at = None;
    }

    /// 打开登录引导弹窗。
    ///
    /// 弹窗进行中不叠加；冷却期内不弹出。冷却只推迟呈现，不影响清理。
    ///
    /// 登录已在途时也不弹：登录成功后旧会话的在途请求仍会陆续返回 401，
    /// 此刻再弹一个引导，用户看到的就是「刚点完登录又让我登录」。
    pub(in crate::workspace) fn prompt_sign_in(
        &mut self,
        reason: SignInPromptReason,
        cx: &mut Context<Self>,
    ) {
        if sign_in_prompt_suppressed(
            self.sign_in_prompt,
            self.signin_task.is_some(),
            sign_in_prompt_cooldown_active(self.sign_in_prompt_closed_at, Instant::now()),
        ) {
            return;
        }
        // 去重口径收一处：在途不叠加，已有待办不被新原因顶替。
        self.sign_in_prompt = next_sign_in_prompt_state(self.sign_in_prompt, reason);
        cx.notify();
    }

    /// 关闭登录引导弹窗。
    ///
    /// 用户关掉弹窗即进入冷却期：关掉是「暂不登录」的表态，
    /// 紧接着又弹出同一个提示只会让人烦躁。
    pub(in crate::workspace) fn close_sign_in_prompt(&mut self, cx: &mut Context<Self>) {
        if self.sign_in_prompt == SignInPromptState::Closed {
            return;
        }
        self.sign_in_prompt = SignInPromptState::Closed;
        self.sign_in_prompt_closed_at = Some(Instant::now());
        cx.notify();
    }

    /// 用户确认登录：开始登录，并记下登录完成后要做的动作。
    pub(in crate::workspace) fn confirm_sign_in_prompt(&mut self, cx: &mut Context<Self>) {
        let reason = match self.sign_in_prompt {
            SignInPromptState::AwaitingSignIn(reason) => reason,
            SignInPromptState::Closed => return,
        };
        self.sign_in_prompt = SignInPromptState::Closed;
        // 引导内完成登录：成因已消除，不进入冷却期，下一次真实失效能立刻呈现。
        self.sign_in_prompt_closed_at = None;
        // 只有真的发起了登录才记待办：登录未真正开始（配置缺失、
        // 已有登录在途）时记下意图，会让用户下次正常登录时莫名弹出付费墙。
        if !self.begin_taim_member_sign_in(cx) {
            return;
        }
        if open_paywall_after_sign_in(reason) {
            self.payment.open_paywall_after_sign_in = true;
        }
        cx.notify();
    }

    /// 渲染登录引导弹窗；未展示时返回空元素。
    pub(in crate::workspace) fn render_sign_in_prompt_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let reason = match self.sign_in_prompt {
            SignInPromptState::AwaitingSignIn(reason) => reason,
            SignInPromptState::Closed => return div().into_any_element(),
        };
        let (title_key, description_key) = sign_in_prompt_labels(reason);
        confirm_dialog_with_focus_motion(
            &self.tokens,
            "sign-in-prompt",
            ExitPhase::Visible,
            ConfirmDialogView {
                variant: ConfirmDialogVariant::Default,
                title: div().child(self.i18n.t(title_key)).into_any_element(),
                description: Some(
                    div()
                        .child(self.i18n.t(description_key))
                        .into_any_element(),
                ),
                cancel_label: div().child(self.i18n.t("common.cancel")).into_any_element(),
                confirm_label: div()
                    .child(self.i18n.t("settings_view.account.sign_in_with_apple"))
                    .into_any_element(),
            },
            Some(ConfirmDialogAction::Confirm),
            cx.listener(|this, _event, _window, cx| {
                this.close_sign_in_prompt(cx);
                cx.stop_propagation();
            }),
            cx.listener(|this, _event, _window, cx| {
                this.confirm_sign_in_prompt(cx);
                cx.stop_propagation();
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_prompt_keeps_its_original_reason() {
        // 引导没兑现之前换原因会让待办对不上：余额不足的待办是开付费墙，
        // 云端模型的待办是继续对话，两者不能互相顶替。
        let opened = next_sign_in_prompt_state(
            SignInPromptState::Closed,
            SignInPromptReason::TopUp,
        );
        assert_eq!(
            opened,
            SignInPromptState::AwaitingSignIn(SignInPromptReason::TopUp)
        );
        let reopened =
            next_sign_in_prompt_state(opened, SignInPromptReason::CloudModel);
        assert_eq!(
            reopened,
            SignInPromptState::AwaitingSignIn(SignInPromptReason::TopUp),
            "待办期间的新原因不能顶替原原因"
        );
    }

    #[test]
    fn each_reason_gets_its_own_copy() {
        // 文案按原因分开：余额不足的「余额不足，请先登录」放到未登录场景下
        // 会把用户引到充值入口，而那笔交易根本没有归属的账号。
        let (top_up_title, top_up_description) =
            sign_in_prompt_labels(SignInPromptReason::TopUp);
        let (cloud_title, cloud_description) =
            sign_in_prompt_labels(SignInPromptReason::CloudModel);
        let (generic_title, generic_description) =
            sign_in_prompt_labels(SignInPromptReason::Generic);
        assert_ne!(top_up_title, cloud_title);
        assert_ne!(top_up_description, cloud_description);
        assert_ne!(generic_title, cloud_title);
        assert_ne!(generic_title, top_up_title);
        assert_ne!(generic_description, cloud_description);
        assert_ne!(generic_description, top_up_description);
    }

    #[test]
    fn only_the_top_up_prompt_leaves_a_paywall_todo() {
        // 云端模型的引导登录后回到被拒的操作，与付费墙无关：
        // 留着付费墙待办会让用户莫名看到订阅弹窗。
        assert!(open_paywall_after_sign_in(SignInPromptReason::TopUp));
        assert!(!open_paywall_after_sign_in(SignInPromptReason::CloudModel));
        assert!(!open_paywall_after_sign_in(SignInPromptReason::Generic));
    }

    #[test]
    fn a_just_closed_prompt_is_in_cooldown() {
        // 用户刚关掉弹窗就又失败一次：同一时刻不该再弹。
        let now = Instant::now();
        assert!(sign_in_prompt_cooldown_active(Some(now), now));
        assert!(sign_in_prompt_cooldown_active(
            Some(now),
            now + SIGN_IN_PROMPT_COOLDOWN - Duration::from_millis(1)
        ));
    }

    #[test]
    fn the_cooldown_ends() {
        // 冷却只推迟呈现：到期后的下一次失效必须能重新弹出。
        let now = Instant::now();
        assert!(!sign_in_prompt_cooldown_active(
            Some(now),
            now + SIGN_IN_PROMPT_COOLDOWN
        ));
    }

    #[test]
    fn a_prompt_that_never_opened_is_not_in_cooldown() {
        // 没有「关掉过」这个事实，就不该有冷却。
        let now = Instant::now();
        assert!(!sign_in_prompt_cooldown_active(None, now));
    }

    #[test]
    fn a_401_from_a_replaced_session_is_stale() {
        // 登录成功后旧会话的在途请求才回来：它带着旧令牌，必定 401。
        // 这份 401 属于旧会话，不能拿它去清掉刚建立的新会话——
        // 用户会看到「明明登录了，却又被登出」。
        assert!(session_expired_is_stale(Some(1), 2));
    }

    #[test]
    fn a_401_from_the_current_session_is_not_stale() {
        // 代次没变：这份 401 就是当前会话失效，必须照常清理并引导登录。
        assert!(!session_expired_is_stale(Some(2), 2));
    }

    #[test]
    fn a_401_without_a_recorded_generation_is_not_stale() {
        // 调用方没有记录代次：无法判定归属，沿用既有的清理与引导路径。
        assert!(!session_expired_is_stale(None, 2));
    }

    #[test]
    fn a_prompt_in_flight_blocks_a_second_one() {
        // 弹窗进行中再弹一个，用户看到的是两个一模一样的弹窗。
        assert!(sign_in_prompt_suppressed(
            SignInPromptState::AwaitingSignIn(SignInPromptReason::Generic),
            false,
            false,
        ));
    }

    #[test]
    fn a_sign_in_in_flight_blocks_a_new_prompt() {
        // 登录正在发起时，旧会话的在途请求仍会陆续返回 401。
        // 此刻再弹引导，用户看到的就是「刚点完登录又让我登录」。
        assert!(sign_in_prompt_suppressed(
            SignInPromptState::Closed,
            true,
            false,
        ));
    }

    #[test]
    fn a_cooldown_blocks_a_new_prompt() {
        // 用户刚关掉弹窗就又失败一次：同一时刻不该再弹。
        assert!(sign_in_prompt_suppressed(
            SignInPromptState::Closed,
            false,
            true,
        ));
    }

    #[test]
    fn an_idle_state_allows_a_new_prompt() {
        // 正向路径必须成立：没有在途引导、没有登录在途、不在冷却期时，
        // 引导要能真正弹出。
        assert!(!sign_in_prompt_suppressed(
            SignInPromptState::Closed,
            false,
            false,
        ));
    }
}
