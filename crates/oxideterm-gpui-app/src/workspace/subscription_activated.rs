// Copyright (C) 2026 Taim contributors.
// SPDX-License-Identifier: GPL-3.0-only

//! 「Pro 已开通」提示弹窗。
//!
//! 订阅成功后用户对「我付了钱换到了什么」的感知很弱：端到端加密卡片在
//! 帐号页排最后，不主动提示就没人翻到。这个弹窗在订阅状态刷新到「生效」
//! 之后告知用户买到了什么，以及要用它得先做什么。
//!
//! 弹窗**只告知，不索取输入**：用户此刻还不理解 E2EE，弹出带「请设置
//! 密码」字眼的请求会引发疑虑并被跳过。口令这一步登录时的门禁已经问过
//! 了，订阅后真正缺的信息是「这项权益长什么样、怎么用」。
//!
//! 因此主按钮只负责跳转到帐号页并定位到端到端加密卡片，**不代替用户点
//! 开关**：口令对话框的输入框依赖设置页可见才能接收键盘与输入法输入，
//! 从非设置页上下文打开会出现框显示出来但打不了字。

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px, rgb};
use oxideterm_gpui_ui::confirm::{
    ConfirmDialogAction, ConfirmDialogVariant, ConfirmDialogView, confirm_dialog_with_focus_motion,
};
use oxideterm_gpui_ui::motion::ExitPhase;

use super::WorkspaceApp;
use crate::workspace::LucideIcon;

/// 「Pro 已开通」弹窗的状态。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum SubscriptionActivatedState {
    /// 未展示。
    Closed,
    /// 等待用户选择「去开启」或「稍后再说」。
    AwaitingChoice,
}

/// 当前状态是否允许弹出这个弹窗。
///
/// 已在展示时不叠加：同一个弹窗弹出两次，用户会以为点了没反应。
/// 付费墙开着时也不弹：付费墙是购买途中的界面，购买完成后它会先关闭，
/// 叠一层权益说明只会让用户多点一次才能到。
///
/// 加密口令门禁挡住界面时也不弹：门禁遮罩盖在所有弹窗之上，弹窗被压在
/// 遮罩后面看不见；而门禁此刻要的正是设口令，与弹窗正文说的「要先设口令」
/// 是同一个动作，问两遍只会让人以为程序卡住了。
pub(in crate::workspace) fn subscription_activated_suppressed(
    state: SubscriptionActivatedState,
    paywall_open: bool,
    vault_gate_active: bool,
) -> bool {
    state != SubscriptionActivatedState::Closed || paywall_open || vault_gate_active
}

/// 弹窗正文要列出的权益条目。
///
/// 与付费墙、帐号页订阅卡用的是同一组文案：两处必须给用户同一份承诺。
const SUBSCRIPTION_FEATURE_KEYS: [&str; 3] = [
    "settings_view.account.subscription_feature_1",
    "settings_view.account.subscription_feature_2",
    "settings_view.account.subscription_feature_3",
];

impl WorkspaceApp {
    /// 打开「Pro 已开通」提示弹窗。
    pub(in crate::workspace) fn prompt_subscription_activated(&mut self, cx: &mut Context<Self>) {
        if subscription_activated_suppressed(
            self.subscription_activated,
            self.payment.subscription_dialog_open,
            self.vault_gate_blocks_entry(),
        ) {
            return;
        }
        self.subscription_activated = SubscriptionActivatedState::AwaitingChoice;
        cx.notify();
    }

    /// 关闭「Pro 已开通」提示弹窗，不做跳转。
    ///
    /// 「稍后再说」走这里：待办标记保留在帐号页的卡片上，用户下次自己
    /// 去翻仍然找得到入口。
    pub(in crate::workspace) fn close_subscription_activated(&mut self, cx: &mut Context<Self>) {
        if self.subscription_activated == SubscriptionActivatedState::Closed {
            return;
        }
        self.subscription_activated = SubscriptionActivatedState::Closed;
        cx.notify();
    }

    /// 渲染「Pro 已开通」提示弹窗；未展示时返回空元素。
    pub(in crate::workspace) fn render_subscription_activated_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.subscription_activated == SubscriptionActivatedState::Closed {
            return div().into_any_element();
        }
        confirm_dialog_with_focus_motion(
            &self.tokens,
            "subscription-activated",
            ExitPhase::Visible,
            ConfirmDialogView {
                variant: ConfirmDialogVariant::Default,
                title: div()
                    .child(self.i18n.t("settings_view.account.subscription_activated_title"))
                    .into_any_element(),
                description: Some(self.subscription_activated_description()),
                cancel_label: div()
                    .child(self.i18n.t("settings_view.account.subscription_activated_later"))
                    .into_any_element(),
                confirm_label: div()
                    .child(self.i18n.t("settings_view.account.subscription_activated_cta"))
                    .into_any_element(),
            },
            Some(ConfirmDialogAction::Confirm),
            cx.listener(|this, _event, _window, cx| {
                this.close_subscription_activated(cx);
                cx.stop_propagation();
            }),
            cx.listener(|this, _event, window, cx| {
                this.confirm_subscription_activated(window, cx);
                cx.stop_propagation();
            }),
        )
    }

    /// 弹窗正文：权益清单 + 一句因果说明。
    ///
    /// 因果那句把「服务端只存密文」与「要先设口令」连起来：只列权益会让
    /// 用户看到「端到端加密同步」却不知道第一步做什么，权益就成了空头承诺。
    ///
    /// 不重复「口令无法找回」这类后果告知：那是设口令对话框里已有的内容，
    /// 在购买后的弹窗里说会提前吓退用户，真正输入前那一刻才是该说的时候。
    ///
    /// 正文左对齐而不是跟着弹窗的居中：三条权益是**并列清单**，居中排版
    /// 下每行的断点各不相同，右边界参差，第二行还常只剩两三个字孤悬在
    /// 中间。左对齐让右边界成一直线，扫读更快。
    ///
    /// 项目符号沿用帐号页订阅卡的那套（同一枚图标、同一组尺寸）：两处
    /// 讲的是同一份承诺，呈现必须一致，不能一个打勾一个不带标记。
    fn subscription_activated_description(&self) -> AnyElement {
        let mut body = div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .text_left();
        for feature_key in SUBSCRIPTION_FEATURE_KEYS {
            body = body.child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_shrink_0()
                            .mt(px(3.0))
                            .child(Self::render_lucide_icon(
                                LucideIcon::Check,
                                14.0,
                                rgb(self.tokens.ui.saturated_green),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(self.tokens.ui.text))
                            .child(self.i18n.t(feature_key).to_string()),
                    ),
            );
        }
        body.child(
            div()
                .w_full()
                .min_w(px(0.0))
                .mt(px(4.0))
                .text_size(px(self.tokens.metrics.ui_text_sm))
                .text_color(rgb(self.tokens.ui.text_muted))
                .child(
                    self.i18n
                        .t("settings_view.account.subscription_activated_password_hint")
                        .to_string(),
                ),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_idle_state_allows_the_prompt() {
        // 正向路径必须成立：没在展示、付费墙没开、门禁没挡时，权益提示要
        // 能弹出。
        assert!(!subscription_activated_suppressed(
            SubscriptionActivatedState::Closed,
            false,
            false
        ));
    }

    #[test]
    fn a_pending_prompt_blocks_a_second_one() {
        // 同一个弹窗弹出两次，用户会以为点了没反应。
        assert!(subscription_activated_suppressed(
            SubscriptionActivatedState::AwaitingChoice,
            false,
            false
        ));
    }

    #[test]
    fn an_open_paywall_blocks_the_prompt() {
        // 付费墙是购买途中的界面：再叠一层权益说明，用户要多点一次才能到。
        assert!(subscription_activated_suppressed(
            SubscriptionActivatedState::Closed,
            true,
            false
        ));
    }

    #[test]
    fn the_vault_gate_blocks_the_prompt() {
        // 门禁遮罩盖在所有弹窗之上：弹窗被压在遮罩后面看不见，而门禁
        // 此刻要的正是设口令，与弹窗正文说的是同一个动作。两条路径会
        // 在重新登录后撞在一起（订阅状态刷新与门禁判定各自独立触发）。
        assert!(subscription_activated_suppressed(
            SubscriptionActivatedState::Closed,
            false,
            true
        ));
    }

    #[test]
    fn only_the_gate_alone_is_enough_to_suppress_the_prompt() {
        // 付费墙与门禁是两条互相独立的抑制路径：只开其中一个也必须能
        // 挡住弹窗，否则「付费墙关掉了但门禁还在」时弹窗会漏出来。
        assert!(subscription_activated_suppressed(
            SubscriptionActivatedState::Closed,
            true,
            true
        ));
        assert!(subscription_activated_suppressed(
            SubscriptionActivatedState::Closed,
            false,
            true
        ));
    }
}
