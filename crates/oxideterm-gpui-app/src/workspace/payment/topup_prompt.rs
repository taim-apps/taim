// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 余额不足的充值引导。
//!
//! 后端在余额可用额度为 0 时拒绝请求并回 `BALANCE_INSUFFICIENT`。客户端在这个
//! 错误上直接打开订阅弹窗：拒绝的是当次请求，会话没有被终结，用户充值后可以在
//! 同一会话继续。
//!
//! 未登录时不能直接开付费墙：商品目录接口要会员身份，没有会话时弹窗只能显示
//! 「暂无可购买的商品」。因此先弹登录提示，确认后走既有的登录流程，登录成功
//! 再开付费墙。登录提示本身由 `sign_in_prompt` 提供，这里只决定「该不该引导」
//! 与「引导之后开哪个界面」。
//!
//! 登录路径由 `taim-member` 按分发形态决定（App Store 构建走原生 Apple 授权，
//! 其余走 OAuth2 Web 桥接），这里不重复判断形态。

use gpui::Context;

use crate::workspace::sign_in_prompt::SignInPromptReason;

use super::WorkspaceApp;

/// 余额不足时的引导动作。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum TopUpAction {
    /// 不引导：当前构建形态没有内购能力。
    None,
    /// 直接开付费墙：已有会话。
    OpenPaywall,
    /// 先请用户登录。
    AskSignIn,
}

/// 余额不足时该做什么。
///
/// 三个判据缺一不可：构建形态决定有没有内购能力，会话状态决定商品目录能不能取到，
/// 而没有会员身份就没有 `appAccountToken`，购买会产出无归属的交易。
///
/// 提成纯函数是为了能真正测到「哪种组合走哪条路」，
/// 而不是只能验证构造器赋值回读。
pub(in crate::workspace) fn decide_top_up_action(
    can_purchase: bool,
    signed_in: bool,
) -> TopUpAction {
    if !can_purchase {
        return TopUpAction::None;
    }
    if signed_in {
        TopUpAction::OpenPaywall
    } else {
        TopUpAction::AskSignIn
    }
}

/// 登录结束后，「登录后开付费墙」的待办该留还是该清。
///
/// 待办属于**某一次**充值引导，不属于账号：留在账号上会让用户下次
/// 正常登录（不是充值引导触发的）时莫名弹出付费墙。
///
/// 返回 `true` 表示登录成功且待办兑现，调用方随后开付费墙。
pub(in crate::workspace) fn resolve_paywall_after_sign_in(
    pending: bool,
    signed_in: bool,
) -> bool {
    pending && signed_in
}

/// 当前构建形态是否支持内购。
///
/// StoreKit 2 只在 App Store 分发形态下可用，判定复用
/// `app_store_distribution` 的构建判定：那是仓库内既有的同一口径，
/// 再写一份会与它漂移。
pub(in crate::workspace) fn can_purchase_on_this_build() -> bool {
    app_store_distribution::dirs_compat::is_app_store_build()
}

impl WorkspaceApp {
    /// 余额不足时的引导入口。
    ///
    /// 只在 App Store 分发形态下生效：其它形态没有 StoreKit，付费墙里的购买按钮
    /// 会直接返回「StoreKit 不可用」，弹出来只会让用户点到一个必然失败的按钮。
    /// 这类构建下余额不足仍然提示固定文案，但不弹窗。
    ///
    /// 已登录时先弹额度耗尽确认框（见 `ai_quota_exhausted`）：额度用完只影响
    /// 云端 AI，直接开付费墙会让用户以为要续订才能用 AI，而额度包同样能解决。
    /// 未登录时仍先登录：没有会员身份就没有 `appAccountToken`，
    /// 购买会产出无归属的交易。
    pub(in crate::workspace) fn prompt_top_up_for_insufficient_balance(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in());
        match decide_top_up_action(self.can_purchase_on_this_build(), signed_in) {
            TopUpAction::None => {}
            TopUpAction::OpenPaywall => {
                // 已有会话：先确认再买。确认框里说明额度用完只影响云端 AI，
                // 订阅带来的其它能力照常可用。
                self.prompt_ai_quota_exhausted(cx);
            }
            TopUpAction::AskSignIn => {
                // 未登录：先问一次。没有会员身份就没有 `appAccountToken`，
                // 购买会产出无归属的交易，因此这一步不能跳过。
                self.prompt_sign_in(SignInPromptReason::TopUp, cx);
            }
        }
    }

    /// 当前构建形态是否支持内购。
    ///
    /// StoreKit 2 只在 App Store 分发形态下可用，判定复用
    /// `app_store_distribution` 的构建判定：那是仓库内既有的同一口径，
    /// 再写一份会与它漂移。
    pub(in crate::workspace) fn can_purchase_on_this_build(&self) -> bool {
        can_purchase_on_this_build()
    }

    /// 登录结束后处理「登录后开付费墙」的待办。
    ///
    /// 由登录完成路径调用：登录成功且有待办时开付费墙；登录失败或取消时
    /// 清掉待办——它是**这一次**充值引导的意图，不属于账号。
    ///
    /// 开的仍是待办记着的那条产品线：登录前定下的意图不因登录而改变。
    pub(in crate::workspace) fn settle_paywall_after_sign_in(&mut self, cx: &mut Context<Self>) {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in());
        if resolve_paywall_after_sign_in(self.payment.open_paywall_after_sign_in, signed_in) {
            self.payment.open_paywall_after_sign_in = false;
            let line = self.payment.paywall_product_line;
            self.open_payment_panel(line, cx);
            return;
        }
        self.payment.open_paywall_after_sign_in = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_in_member_goes_straight_to_the_paywall() {
        assert_eq!(
            decide_top_up_action(true, true),
            TopUpAction::OpenPaywall
        );
    }

    #[test]
    fn a_signed_out_member_is_asked_to_sign_in_first() {
        // 没有会员身份就没有 `appAccountToken`：直接开付费墙只能显示
        // 「暂无可购买的商品」，用户点不到真正的购买动作。
        assert_eq!(
            decide_top_up_action(true, false),
            TopUpAction::AskSignIn
        );
    }

    #[test]
    fn a_build_without_in_app_purchase_never_prompts() {
        // 非商店形态没有 StoreKit：付费墙里的购买按钮必然失败，
        // 弹出来只是让用户点一个注定失败的按钮。
        assert_eq!(decide_top_up_action(false, true), TopUpAction::None);
        assert_eq!(decide_top_up_action(false, false), TopUpAction::None);
    }

    #[test]
    fn the_app_store_build_can_purchase() {
        // 钉住构建判定：App Store 形态必须能内购，否则充值引导形同虚设。
        // 判定复用 `app_store_distribution` 的既有口径，这里断言两者一致。
        assert_eq!(
            can_purchase_on_this_build(),
            app_store_distribution::dirs_compat::is_app_store_build()
        );
        #[cfg(all(target_os = "macos", feature = "app-store-distribution"))]
        assert!(can_purchase_on_this_build());

        #[cfg(not(all(target_os = "macos", feature = "app-store-distribution")))]
        assert!(!can_purchase_on_this_build());
    }

    #[test]
    fn a_successful_sign_in_fulfills_the_pending_paywall() {
        assert!(resolve_paywall_after_sign_in(true, true));
    }

    #[test]
    fn a_failed_sign_in_does_not_leave_a_pending_paywall() {
        // 登录取消或失败：不能开付费墙（没有会员身份，目录也取不到）。
        assert!(!resolve_paywall_after_sign_in(true, false));
    }

    #[test]
    fn a_sign_in_without_a_pending_paywall_opens_nothing() {
        // 用户从设置页正常登录时没有待办：不能因此弹出付费墙。
        assert!(!resolve_paywall_after_sign_in(false, true));
        assert!(!resolve_paywall_after_sign_in(false, false));
    }
}
