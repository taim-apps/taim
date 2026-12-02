// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 设置页里的加密口令对话框。
//!
//! 与遮罩门禁共用同一批口令输入框，但两者的触发方式不同：门禁由启动时的
//! 阶段判定驱动，对话框由用户在账号页点了按钮驱动。两者共用状态是为了
//! 避免「遮罩说已启用、设置页说未启用」这类两套事实。
//!
//! 交互形态复用 `workspace/app_lock.rs` 的对话框：同一套卡片、同一套
//! 口令输入、同一套焦点管理。

use super::*;

use oxideterm_gpui_settings_view::SettingsInput;
use oxideterm_gpui_ui::{
    button::{ButtonRadius, ButtonVariant, IconButtonOptions},
    modal::{
        dialog_content, dialog_description, dialog_footer, dialog_header, dialog_title,
        dismissible_dialog_backdrop,
    },
};

use super::new_connection::{
    SECRET_VISIBILITY_BUTTON_OFFSET, SECRET_VISIBILITY_BUTTON_SIZE, SECRET_VISIBILITY_ICON_SIZE,
};
use super::vault_gate::{VaultDialog, VaultResetStage};

/// 对话框宽度。
const VAULT_DIALOG_WIDTH: f32 = 460.0;

impl super::WorkspaceApp {
    /// 渲染设置页的加密口令对话框。
    ///
    /// 没有打开对话框时返回 `None`：调用方按"有对话框才盖一层"处理。
    ///
    /// 重置保险箱走**另一个**弹层：它是一串三道确认，不是一个表单。
    /// 与口令对话框混在一起会让「设置口令」和「删掉全部数据」出现在
    /// 同一个模态里，用户分不清自己在填什么。
    pub(in crate::workspace) fn render_vault_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.vault_gate.dialog?;
        let (title_key, description_key, submit_key) = match dialog {
            VaultDialog::Setup => (
                "settings_view.account.vault_set_password_title",
                "settings_view.account.vault_set_password_description",
                "settings_view.account.vault_set_password",
            ),
            VaultDialog::ChangePassword => (
                "settings_view.account.vault_change_password_title",
                "settings_view.account.vault_change_password_description",
                "settings_view.account.vault_change_password",
            ),
            VaultDialog::Unlock => (
                "settings_view.account.vault_unlock_title",
                "settings_view.account.vault_unlock_description",
                "settings_view.account.vault_unlock",
            ),
        };
        let pending = self.vault_gate.pending;

        let mut fields = div()
            .px(px(24.0))
            .py(px(18.0))
            .flex()
            .flex_col()
            .gap(px(12.0));
        if matches!(dialog, VaultDialog::ChangePassword) {
            fields = fields.child(self.vault_dialog_password_field(
                "settings_view.account.vault_current_password_label",
                SettingsInput::VaultCurrentPassword,
                cx,
            ));
        }
        if matches!(dialog, VaultDialog::Setup | VaultDialog::ChangePassword) {
            fields = fields
                .child(self.vault_dialog_password_field(
                    "settings_view.account.vault_password_label",
                    SettingsInput::VaultNewPassword,
                    cx,
                ))
                .child(self.vault_dialog_password_field(
                    "settings_view.account.vault_password_confirm_label",
                    SettingsInput::VaultConfirmPassword,
                    cx,
                ));
        }
        if matches!(dialog, VaultDialog::Setup) {
            // 失口令的后果是永久的：数据再也解不开。这句话必须在用户输入
            // 之前就摆出来，不能等提交失败再说。
            fields = fields.child(
                div()
                    .w_full()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(self.i18n.t(
                        "settings_view.account.vault_set_password_loss_warning",
                    )),
            );
        }
        if matches!(dialog, VaultDialog::Unlock) {
            fields = fields.child(self.vault_dialog_password_field(
                "settings_view.account.vault_password_label",
                SettingsInput::VaultUnlockPassword,
                cx,
            ));
        }
        fields = fields.when_some(self.vault_gate.error.clone(), |fields, error| {
            fields.child(self.vault_gate_error_message(error))
        });

        let form = dialog_content(&self.tokens)
            .w(px(VAULT_DIALOG_WIDTH))
            .max_w(relative(0.92))
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            })
            .child(
                dialog_header(&self.tokens)
                    .child(dialog_title(&self.tokens, self.i18n.t(title_key)))
                    .child(dialog_description(
                        &self.tokens,
                        self.i18n.t(description_key),
                    )),
            )
            .child(fields)
            .child(
                dialog_footer(&self.tokens)
                    .child(self.standard_footer_action_button(
                        self.i18n.t("common.actions.cancel"),
                        ButtonVariant::Outline,
                        ConfirmDialogAction::Cancel,
                        pending,
                        |this, _event, _window, cx| this.close_vault_dialog(cx),
                        cx,
                    ))
                    .child(self.standard_footer_action_button(
                        if pending {
                            self.i18n.t("settings_view.account.vault_pending")
                        } else {
                            self.i18n.t(submit_key)
                        },
                        ButtonVariant::Default,
                        ConfirmDialogAction::Confirm,
                        pending,
                        |this, _event, _window, cx| this.submit_vault_dialog(cx),
                        cx,
                    )),
            );
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .child(
                    dismissible_dialog_backdrop().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event, _window, cx| {
                            this.close_vault_dialog(cx);
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(form),
                )
                .into_any_element(),
        )
    }

    /// 提交对话框当前的表单。
    ///
    /// 三种形态走三条协议：启用走初始化，解锁走解锁，改密走改密。
    /// 分派在这里做，避免每个入口各自记住该调哪个函数。
    pub(in crate::workspace) fn submit_vault_dialog(&mut self, cx: &mut Context<Self>) {
        match self.vault_gate.dialog {
            Some(VaultDialog::Setup) => self.submit_vault_setup(cx),
            Some(VaultDialog::Unlock) => self.submit_vault_unlock(cx),
            Some(VaultDialog::ChangePassword) => self.submit_vault_change_password(cx),
            None => {}
        }
    }

    /// 一个带标签的口令输入框。
    ///
    /// 复用工作区既有的 `portable_password_input`：它已经把焦点、选区、
    /// 输入法合成处理好了，另建一套会漏掉 IME 的细节。
    ///
    /// 右侧的眼睛按钮用来核对刚输入的内容：加密口令没有任何地方留存，
    /// 输错就再也找不回来。
    fn vault_dialog_password_field(
        &self,
        label_key: &str,
        input: SettingsInput,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let value = self.vault_dialog_input_value(input);
        let visible = self.vault_gate.input_visible(input);
        let control = self.portable_password_input(input, &value, visible, cx);
        let icon = if visible {
            LucideIcon::EyeOff
        } else {
            LucideIcon::Eye
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(self.tokens.ui.text))
                    .child(self.i18n.t(label_key)),
            )
            .child(
                div()
                    .relative()
                    .child(control)
                    .child(
                        self.workspace_icon_action_button(
                            icon,
                            SECRET_VISIBILITY_ICON_SIZE,
                            rgb(self.tokens.ui.text_muted),
                            IconButtonOptions {
                                hover_background: Some(rgba(
                                    (self.tokens.ui.bg_hover << 8) | 0x99,
                                )),
                                ..IconButtonOptions::opaque_toolbar(
                                    SECRET_VISIBILITY_BUTTON_SIZE,
                                    ButtonRadius::Sm,
                                )
                            },
                            move |this, _event, _window, cx| {
                                this.vault_gate.toggle_input_visibility(input);
                                cx.notify();
                                cx.stop_propagation();
                            },
                            cx,
                        )
                        .absolute()
                        .right(px(SECRET_VISIBILITY_BUTTON_OFFSET))
                        .top(px(SECRET_VISIBILITY_BUTTON_OFFSET)),
                    ),
            )
            .into_any_element()
    }

    /// 取输入框当前的值。
    ///
    /// 聚焦中的输入读工作区的草稿（草稿由 IME 适配器持有），未聚焦的读
    /// 门禁状态里的副本。
    fn vault_dialog_input_value(&self, input: SettingsInput) -> String {
        if self.focused_settings_input == Some(input) {
            return self.settings_input_draft.clone();
        }
        match input {
            SettingsInput::VaultNewPassword => self.vault_gate.new_password.clone(),
            SettingsInput::VaultConfirmPassword => self.vault_gate.confirm_password.clone(),
            SettingsInput::VaultUnlockPassword => self.vault_gate.unlock_password.clone(),
            SettingsInput::VaultCurrentPassword => self.vault_gate.current_password.clone(),
            SettingsInput::VaultResetConfirmation => self.vault_gate.reset_confirmation.clone(),
            _ => String::new(),
        }
    }

    /// 渲染重置保险箱的弹层。
    ///
    /// 三道确认分三屏，不合并成一屏：三道确认的作用就是让破坏性操作
    /// 不能被一次点击完成，合并会让「随手点了确认」变成「随手点了三下」。
    ///
    /// 形态复用设置页的加密口令对话框：同一套卡片、同一套底部按钮。
    pub(in crate::workspace) fn render_vault_reset_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let stage = self.vault_gate.reset_stage;
        if stage == VaultResetStage::Idle {
            return None;
        }
        let pending = self.vault_gate.pending;

        let (title_key, body_key) = match stage {
            VaultResetStage::Warning => (
                "settings_view.account.vault_reset_warning_title",
                "settings_view.account.vault_reset_warning_body",
            ),
            VaultResetStage::Reauth => (
                "settings_view.account.vault_reset_reauth_title",
                "settings_view.account.vault_reset_reauth_body",
            ),
            VaultResetStage::Confirmation => (
                "settings_view.account.vault_reset_confirmation_title",
                "settings_view.account.vault_reset_confirmation_body",
            ),
            VaultResetStage::Idle => return None,
        };

        let mut fields = div()
            .px(px(24.0))
            .py(px(18.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .w_full()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(self.tokens.ui.text))
                    .child(self.i18n.t(body_key)),
            );

        if stage == VaultResetStage::Confirmation {
            fields = fields.child(self.vault_reset_confirmation_field(cx));
        }
        fields = fields.when_some(self.vault_gate.error.clone(), |fields, error| {
            fields.child(self.vault_gate_error_message(error))
        });

        // 确认短语那一步之外，按钮是「继续」；短语那一步是「清空重建」。
        let (submit_key, is_destructive) = match stage {
            VaultResetStage::Confirmation => (
                "settings_view.account.vault_reset_confirm",
                true,
            ),
            _ => ("settings_view.account.vault_reset_continue", false),
        };

        let form = dialog_content(&self.tokens)
            .w(px(VAULT_DIALOG_WIDTH))
            .max_w(relative(0.92))
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            })
            .child(
                dialog_header(&self.tokens)
                    .child(dialog_title(&self.tokens, self.i18n.t(title_key))),
            )
            .child(fields)
            .child(
                dialog_footer(&self.tokens)
                    .child(self.standard_footer_action_button(
                        self.i18n.t("common.actions.cancel"),
                        ButtonVariant::Outline,
                        ConfirmDialogAction::Cancel,
                        pending,
                        |this, _event, _window, cx| this.cancel_vault_reset(cx),
                        cx,
                    ))
                    .child(self.standard_footer_action_button(
                        if pending {
                            self.i18n.t("settings_view.account.vault_pending")
                        } else {
                            self.i18n.t(submit_key)
                        },
                        if is_destructive {
                            ButtonVariant::Destructive
                        } else {
                            ButtonVariant::Default
                        },
                        ConfirmDialogAction::Confirm,
                        pending,
                        move |this, _event, _window, cx| {
                            if is_destructive {
                                this.submit_vault_reset(cx);
                            } else {
                                this.advance_vault_reset(cx);
                            }
                        },
                        cx,
                    )),
            );
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .child(
                    dismissible_dialog_backdrop().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event, _window, cx| {
                            this.cancel_vault_reset(cx);
                            cx.stop_propagation();
                        }),
                    ),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(form),
                )
                .into_any_element(),
        )
    }

    /// 重置流程里的确认短语输入框。
    ///
    /// 短语是**协议字面量**，明文显示且不进语言包：用户要能逐字核对
    /// 自己打出来的东西，藏起来或翻译都会让这道确认失去意义。
    fn vault_reset_confirmation_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let input = SettingsInput::VaultResetConfirmation;
        let value = self.vault_dialog_input_value(input);
        let focused = self.focused_settings_input == Some(input);
        let display_value = if focused {
            self.settings_input_draft.as_str()
        } else {
            value.as_str()
        };
        let target = WorkspaceImeTarget::Settings(input);
        let control = self.text_input_with_workspace_ime(
            target,
            self.workspace_text_input(
                target,
                TextInputView {
                    value: display_value,
                    placeholder: super::vault_gate::VAULT_RESET_CONFIRMATION.to_string(),
                    focused,
                    caret_visible: self.input_caret.visible(),
                    secret: false,
                    selected_all: false,
                    selected_range: self.ime_selected_range_for_target(target, cx),
                    marked_text: self.marked_text_for_target(target, cx),
                },
            )
            .w_full(),
            move |this, cx| {
                this.focus_settings_input(input, String::new(), cx);
            },
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(self.tokens.ui.text))
                    .child(
                        self.i18n
                            .t("settings_view.account.vault_reset_confirmation_label"),
                    ),
            )
            .child(control)
            .into_any_element()
    }
}
