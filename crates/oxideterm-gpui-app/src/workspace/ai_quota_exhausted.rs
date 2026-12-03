// Copyright (C) 2026 Taim contributors.
// SPDX-License-Identifier: GPL-3.0-only

//! AI 额度耗尽确认弹窗。
//!
//! 额度用完时后端拒绝请求并回 `BALANCE_INSUFFICIENT`。这个弹窗在这之前
//! 先问一句：额度用完只影响云端 AI，订阅带来的其它能力（端到端加密、云同步）
//! 照常可用。用户看到「AI 用不了了」就以为整个账号失效，实际不是。
//!
//! 确认后才开付费墙：直接开付费墙会把「额度不足」和「账号过期」混为一谈，
//! 用户在里面看到订阅档位时会以为续订才能用 AI，而额度包同样能解决。
//!
//! 触发点只有一处（`AiFailureAction::TopUp`），因此这里不重复判定余额状态。

use gpui::{AnyElement, Context, IntoElement, ParentElement, div};
use oxideterm_gpui_ui::confirm::{
    ConfirmDialogAction, ConfirmDialogVariant, ConfirmDialogView, confirm_dialog_with_focus_motion,
};
use oxideterm_gpui_ui::motion::ExitPhase;

use super::WorkspaceApp;
use crate::workspace::payment::PaywallProductLine;

/// 额度耗尽确认弹窗的当前状态。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum AiQuotaExhaustedState {
    /// 未展示。
    Closed,
    /// 等待用户确认购买。
    AwaitingConfirmation,
}

/// 当前状态是否允许弹出确认弹窗。
///
/// 已在展示时不叠加：同一个弹窗弹出两次，用户会以为点了没反应。
/// 付费墙开着时也不弹：付费墙本身就是购买入口，再叠一层确认框
/// 会让用户多点一次才能到达。
pub(in crate::workspace) fn ai_quota_exhausted_suppressed(
    state: AiQuotaExhaustedState,
    paywall_open: bool,
) -> bool {
    state != AiQuotaExhaustedState::Closed || paywall_open
}

impl WorkspaceApp {
    /// 打开额度耗尽确认弹窗。
    ///
    /// 只在 App Store 分发形态下生效：其它形态没有 StoreKit，
    /// 付费墙里的购买按钮必然失败，弹确认框只会让用户点到一个无效的购买入口。
    pub(in crate::workspace) fn prompt_ai_quota_exhausted(&mut self, cx: &mut Context<Self>) {
        if !self.can_purchase_on_this_build() {
            return;
        }
        if ai_quota_exhausted_suppressed(
            self.ai_quota_exhausted,
            self.payment.subscription_dialog_open,
        ) {
            return;
        }
        self.ai_quota_exhausted = AiQuotaExhaustedState::AwaitingConfirmation;
        cx.notify();
    }

    /// 关闭额度耗尽确认弹窗，不打开付费墙。
    pub(in crate::workspace) fn close_ai_quota_exhausted(&mut self, cx: &mut Context<Self>) {
        if self.ai_quota_exhausted == AiQuotaExhaustedState::Closed {
            return;
        }
        self.ai_quota_exhausted = AiQuotaExhaustedState::Closed;
        cx.notify();
    }

    /// 用户确认购买：关闭确认弹窗并打开付费墙。
    ///
    /// 打开的是额度包那条产品线：确认框问的是「额度用完了怎么办」，
    /// 答案就是买额度包。这里开订阅弹窗会让用户以为必须续订才能用 AI。
    pub(in crate::workspace) fn confirm_ai_quota_exhausted(&mut self, cx: &mut Context<Self>) {
        if self.ai_quota_exhausted == AiQuotaExhaustedState::Closed {
            return;
        }
        self.ai_quota_exhausted = AiQuotaExhaustedState::Closed;
        self.open_payment_panel(PaywallProductLine::AiPack, cx);
    }

    /// 渲染额度耗尽确认弹窗；未展示时返回空元素。
    pub(in crate::workspace) fn render_ai_quota_exhausted_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.ai_quota_exhausted == AiQuotaExhaustedState::Closed {
            return div().into_any_element();
        }
        confirm_dialog_with_focus_motion(
            &self.tokens,
            "ai-quota-exhausted",
            ExitPhase::Visible,
            ConfirmDialogView {
                variant: ConfirmDialogVariant::Default,
                title: div()
                    .child(self.i18n.t("settings_view.account.ai_quota_exhausted_title"))
                    .into_any_element(),
                description: Some(
                    div()
                        .child(
                            self.i18n
                                .t("settings_view.account.ai_quota_exhausted_description"),
                        )
                        .into_any_element(),
                ),
                cancel_label: div().child(self.i18n.t("common.cancel")).into_any_element(),
                confirm_label: div()
                    .child(self.i18n.t("settings_view.account.ai_quota_exhausted_cta"))
                    .into_any_element(),
            },
            Some(ConfirmDialogAction::Confirm),
            cx.listener(|this, _event, _window, cx| {
                this.close_ai_quota_exhausted(cx);
                cx.stop_propagation();
            }),
            cx.listener(|this, _event, _window, cx| {
                this.confirm_ai_quota_exhausted(cx);
                cx.stop_propagation();
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_idle_state_allows_the_prompt() {
        // 正向路径必须成立：没在展示、付费墙没开时，确认弹窗要能弹出。
        assert!(!ai_quota_exhausted_suppressed(
            AiQuotaExhaustedState::Closed,
            false
        ));
    }

    #[test]
    fn a_pending_prompt_blocks_a_second_one() {
        // 同一个弹窗弹出两次，用户会以为点了没反应。
        assert!(ai_quota_exhausted_suppressed(
            AiQuotaExhaustedState::AwaitingConfirmation,
            false
        ));
    }

    #[test]
    fn an_open_paywall_blocks_the_prompt() {
        // 付费墙本身就是购买入口：再叠一层确认框，用户要多点一次才能到。
        assert!(ai_quota_exhausted_suppressed(
            AiQuotaExhaustedState::Closed,
            true
        ));
    }
}
