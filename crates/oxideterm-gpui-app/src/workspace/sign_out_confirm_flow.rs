// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 登出确认。
//!
//! 登出会删掉本机的加密数据，两类用户的代价不同：
//!
//! - 订阅用户：云端有副本，重新登录后可从云端重下；
//! - 免费用户：数据只在本地，云端没有副本，删除即永久丢失。
//!
//! 因此两类用户都要确认，但文案不同。共用一句会两头出错：对订阅用户
//! 误报丢失，对免费用户轻描淡写。
//!
//! 资格判定读 AI 余额的发放批次——vault 资格与 AI 余额共用同一批次
//! （见 E2EE 执行文档 §阶段 C），不另建独立的资格来源。

use gpui::{AnyElement, Context, IntoElement, ParentElement, div};
use oxideterm_gpui_ui::confirm::{
    ConfirmDialogVariant, ConfirmDialogView, confirm_dialog_with_focus_motion,
};
use oxideterm_gpui_ui::motion::ExitPhase;

use super::WorkspaceApp;
use super::sign_out_confirm::{has_active_subscription_grant, SignOutConfirmState};

impl WorkspaceApp {
    /// 打开登出确认弹窗。
    ///
    /// 资格判定放在打开这一刻取，不能在确认时才取：确认弹窗期间账号状态
    /// 可能变化，确认时再取会让文案与实际删除的代价对不上。
    pub(in crate::workspace) fn request_sign_out(&mut self, cx: &mut Context<Self>) {
        let has_cloud_copy = has_active_subscription_grant(&self.payment.grants);
        self.sign_out_confirm = SignOutConfirmState::open(has_cloud_copy);
        cx.notify();
    }

    /// 关闭登出确认弹窗，不执行登出。
    pub(in crate::workspace) fn cancel_sign_out(&mut self, cx: &mut Context<Self>) {
        self.sign_out_confirm.close();
        cx.notify();
    }

    /// 确认登出：执行清理。
    ///
    /// 账号级状态与会话失效共用 `clear_cross_account_state`，避免两条路径
    /// 内容漂移漏掉某个状态。本地加密状态只有登出才清——会话失效时账号
    /// 身份仍在，保留它用户恢复登录后不必重输加密口令。
    pub(in crate::workspace) fn confirm_sign_out(&mut self, cx: &mut Context<Self>) {
        self.sign_out_confirm.close();
        // 登出与会话失效走同一条账号级清理路径：内容漂移会漏掉某个状态。
        self.clear_cross_account_state();
        // 登出额外清本地加密状态：账号身份结束，本机不该继续持有该账号的
        // 密钥与数据。顺序在账号级清理之后：那一步已经停掉了在途同步与
        // 本地变更监听，不会再有旧账号的数据往回写。
        self.clear_local_encryption_state();
        self.reset_sign_in_prompt();
        // 在途登录也清掉：它已经完成流程的话，后续不会触发回归；
        // 未完成的话，等 `begin_taim_member_sign_in` 的 `cx.spawn` 走完后，
        // 仍会回到 `push_signin_outcome`，用户在通知中心看到失败即可。
        self.signin_task = None;
        cx.notify();
    }

    /// 渲染登出确认弹窗。
    ///
    /// 两类用户的描述文案不同：订阅用户说明可从云端重下，免费用户说明
    /// 云端没有副本、数据无法恢复。两个键互斥出现，不同时显示。
    pub(in crate::workspace) fn render_sign_out_confirm_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.sign_out_confirm == SignOutConfirmState::Closed {
            return div().into_any_element();
        }
        let has_cloud_copy = self.sign_out_confirm.has_cloud_copy();
        let description_key = if has_cloud_copy {
            "settings_view.account.vault_signout_confirm_cloud_available"
        } else {
            "settings_view.account.vault_signout_confirm_local_only"
        };
        confirm_dialog_with_focus_motion(
            &self.tokens,
            "sign-out-confirm",
            ExitPhase::Visible,
            ConfirmDialogView {
                variant: ConfirmDialogVariant::Danger,
                title: div()
                    .child(self.i18n.t("settings_view.account.vault_signout_confirm_title"))
                    .into_any_element(),
                description: Some(
                    div()
                        .child(self.i18n.t("settings_view.account.vault_signout_confirm_erase_local"))
                        .child(div().child(self.i18n.t(description_key)))
                        .into_any_element(),
                ),
                cancel_label: div()
                    .child(self.i18n.t("common.actions.cancel"))
                    .into_any_element(),
                confirm_label: div()
                    .child(self.i18n.t("settings_view.account.logout"))
                    .into_any_element(),
            },
            // 打开时不画按钮焦点环：常显的环会让取消按钮看起来被描了一圈边；
            // 其它确认弹窗也只在键盘导航写入 focused action 后才显示焦点环。
            None,
            cx.listener(|this, _event, _window, cx| {
                this.cancel_sign_out(cx);
                cx.stop_propagation();
            }),
            cx.listener(|this, _event, _window, cx| {
                this.confirm_sign_out(cx);
                cx.stop_propagation();
            }),
        )
    }
}
