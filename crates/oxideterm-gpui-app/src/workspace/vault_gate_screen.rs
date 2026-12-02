// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 加密口令门禁的遮罩层。
//!
//! 门禁盖在主窗口上，挡住交互但让工作区照常渲染：不可跳过意味着用户
//! 没有绕过路径，可关闭的弹窗总有一个「关掉」的出口，那就是出口。
//!
//! 交互形态复用 `workspace/app_lock.rs` 的锁定屏：同一套卡片、同一套
//! 口令输入、同一套焦点管理。两者不同的是数据来源——应用锁的密码存在
//! 工作区设置里，vault 的加密口令从不落盘。

use super::*;

use oxideterm_gpui_settings_view::SettingsInput;
use oxideterm_gpui_ui::button::{ButtonRadius, ButtonVariant, IconButtonOptions};

use super::new_connection::{
    SECRET_VISIBILITY_BUTTON_OFFSET, SECRET_VISIBILITY_BUTTON_SIZE, SECRET_VISIBILITY_ICON_SIZE,
};
use super::vault_gate::{VaultGateStage, VAULT_PASSWORD_MINIMUM_LENGTH};

/// 门禁卡片宽度。
const VAULT_GATE_CARD_WIDTH: f32 = 420.0;

/// 门禁描述文案宽度。
const VAULT_GATE_DESCRIPTION_WIDTH: f32 = 360.0;

impl super::WorkspaceApp {
    /// 渲染加密口令门禁的遮罩层。
    ///
    /// 门禁盖在主窗口上而不是替换掉主窗口：用户能看见自己的工作区仍然
    /// 在那里，但遮罩挡住了交互——不可跳过意味着没有绕过路径，可关闭的
    /// 弹窗总有一个「关掉」的出口，那就是出口。
    ///
    /// 只有结论要求用户动作时才渲染：`RequireSetup` 与 `RequireUnlock`。
    /// `Checking` 与 `Undetermined` 是后台查询的中间态，`Failed` 是查询
    /// 失败——三者都不挡界面，遮罩不该盖住一个还能正常用的应用。
    pub(in crate::workspace) fn render_vault_gate_screen(
        &mut self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stage = self.vault_gate.stage;
        let card = oxideterm_gpui_ui::theme_card_surface_shadow(
            div()
                .w(px(VAULT_GATE_CARD_WIDTH))
                .max_w(relative(0.9))
                .rounded(px(self.tokens.radii.lg))
                .border_1()
                .border_color(rgb(self.tokens.ui.border))
                .bg(rgb(self.tokens.ui.bg_panel))
                .p(px(28.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(16.0))
                .child(
                    div()
                        .size(px(54.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgba((self.tokens.ui.accent << 8) | 0x1f))
                        .child(Self::render_lucide_icon(
                            LucideIcon::Lock,
                            25.0,
                            rgb(self.tokens.ui.accent),
                        )),
                )
                .child(
                    div()
                        .text_size(px(22.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(self.tokens.ui.text))
                        .child(self.i18n.t(self.vault_gate_title_key(stage))),
                )
                .child(
                    div()
                        .max_w(px(VAULT_GATE_DESCRIPTION_WIDTH))
                        .text_center()
                        .text_size(px(self.tokens.metrics.ui_text_sm))
                        .text_color(rgb(self.tokens.ui.text_muted))
                        .child(self.i18n.t(self.vault_gate_description_key(stage))),
                )
                .when(
                    matches!(stage, VaultGateStage::RequireSetup),
                    |card| card.child(self.render_vault_setup_fields(cx)),
                )
                .when(
                    matches!(stage, VaultGateStage::RequireUnlock),
                    |card| card.child(self.render_vault_unlock_field(cx)),
                )
                .when_some(self.vault_gate.error.clone(), |card, error| {
                    card.child(self.vault_gate_error_message(error))
                })
                .child(self.render_vault_gate_actions(stage, cx)),
            &self.tokens,
        );

        oxideterm_gpui_ui::modal::modal_backdrop(rgba((self.tokens.ui.bg << 8) | 0xcc))
            .id("vault-gate-root")
            .text_color(rgb(self.tokens.ui.text))
            .font_family(settings_ui_font_family(
                &self.settings_store.settings().appearance.ui_font_family,
            ))
            .key_context("Workspace")
            .p(px(24.0))
            .child(card)
            .into_any_element()
    }

    /// 设口令阶段的两个输入框。
    fn render_vault_setup_fields(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(self.vault_gate_password_field(
                "settings_view.account.vault_password_label",
                SettingsInput::VaultNewPassword,
                cx,
            ))
            .child(self.vault_gate_password_field(
                "settings_view.account.vault_password_confirm_label",
                SettingsInput::VaultConfirmPassword,
                cx,
            ))
            .child(
                div()
                    .w_full()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(self.i18n.t(
                        "settings_view.account.vault_set_password_loss_warning",
                    )),
            )
            .into_any_element()
    }

    /// 解锁阶段的单个输入框。
    fn render_vault_unlock_field(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.vault_gate_password_field(
                "settings_view.account.vault_password_label",
                SettingsInput::VaultUnlockPassword,
                cx,
            ))
            .into_any_element()
    }

    /// 一个带标签的口令输入框。
    ///
    /// 复用工作区既有的 `portable_password_input`：它已经把焦点、选区、
    /// 输入法合成处理好了，另建一套会漏掉 IME 的细节。
    ///
    /// 右侧的眼睛按钮用来核对刚输入的内容：加密口令没有任何地方留存，
    /// 输错就再也找不回来。
    fn vault_gate_password_field(
        &mut self,
        label_key: &str,
        input: SettingsInput,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let value = self.vault_gate_input_value(input);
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
    fn vault_gate_input_value(
        &self,
        input: SettingsInput,
    ) -> String {
        use SettingsInput;
        if self.focused_settings_input == Some(input) {
            return self.settings_input_draft.clone();
        }
        match input {
            SettingsInput::VaultNewPassword => self.vault_gate.new_password.clone(),
            SettingsInput::VaultConfirmPassword => self.vault_gate.confirm_password.clone(),
            SettingsInput::VaultUnlockPassword => self.vault_gate.unlock_password.clone(),
            _ => String::new(),
        }
    }

    /// 底部的操作区。
    ///
    /// 设口令阶段给出两个出口：设置口令、跳过。
    ///
    /// 「跳过」与「下次不再弹」是**两个独立的东西**：跳过只管这一次，关掉
    /// 当前提示就走；勾选框是持久设置，勾上并跳过之后才记住不再主动弹。
    /// 用户没勾就跳过，说明他下次还愿意被问。
    ///
    /// 解锁阶段也给「跳过」：两个阶段都在等登录用户的口令，没有出口的
    /// 遮罩会把用户卡死在里面。
    fn render_vault_gate_actions(
        &mut self,
        stage: VaultGateStage,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pending = self.vault_gate.pending;
        let action = match stage {
            VaultGateStage::RequireSetup => div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(self.standard_footer_action_button(
                    if pending {
                        self.i18n.t("settings_view.account.vault_setting_password")
                    } else {
                        self.i18n.t("settings_view.account.vault_set_password")
                    },
                    ButtonVariant::Default,
                    ConfirmDialogAction::Confirm,
                    pending,
                    |this, _event, _window, cx| this.submit_vault_setup(cx),
                    cx,
                ))
                .child(self.standard_footer_action_button(
                    self.i18n.t("settings_view.account.vault_setup_skip"),
                    ButtonVariant::Outline,
                    ConfirmDialogAction::Cancel,
                    pending,
                    |this, _event, _window, cx| this.dismiss_vault_setup_prompt(cx),
                    cx,
                )),
            VaultGateStage::RequireUnlock => div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(self.standard_footer_action_button(
                    if pending {
                        self.i18n.t("settings_view.account.vault_unlocking")
                    } else {
                        self.i18n.t("settings_view.account.vault_unlock")
                    },
                    ButtonVariant::Default,
                    ConfirmDialogAction::Confirm,
                    pending,
                    |this, _event, _window, cx| this.submit_vault_unlock(cx),
                    cx,
                ))
                .child(self.standard_footer_action_button(
                    self.i18n.t("settings_view.account.vault_unlock_skip"),
                    ButtonVariant::Outline,
                    ConfirmDialogAction::Cancel,
                    pending,
                    |this, _event, _window, cx| this.dismiss_vault_unlock_prompt(cx),
                    cx,
                )),
            // `Failed` 不再出现在这里：查询失败不挡界面，重试入口在设置页。
            _ => div(),
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(action)
            // 勾选框在最底部：它修饰的是「跳过」这个出口，得挨着它放。
            .when(
                matches!(stage, VaultGateStage::RequireSetup),
                |actions| actions.child(self.render_vault_setup_prompt_dismissal(cx)),
            )
            // 「忘记加密口令」只在解锁阶段给：那是用户忘了口令时的唯一出路。
            // 设口令阶段没有这回事——用户还没设过口令。
            .when(
                matches!(stage, VaultGateStage::RequireUnlock),
                |actions| actions.child(self.render_vault_forgot_passphrase(cx)),
            )
            .into_any_element()
    }

    /// 「忘记加密口令」出口。
    ///
    /// 口令忘了就没有找回这条路：真端到端加密下服务端没有可解密的材料。
    /// 这个出口给的是**清空重建**——销毁现有保险箱，回到未启用状态。
    ///
    /// 它是文字链接而不是按钮：这是一条要走过三道确认的破坏性路径，
    /// 摆在「解锁」旁边时不应该看起来和解锁一样重。
    fn render_vault_forgot_passphrase(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .text_size(px(self.tokens.metrics.ui_text_xs))
            .text_color(rgb(self.tokens.ui.text_muted))
            .cursor_pointer()
            .child(
                self.i18n
                    .t("settings_view.account.vault_forgot_passphrase"),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    this.begin_vault_reset(cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    /// 「下次不再弹」勾选框。
    ///
    /// 它是**独立的持久设置**，与「取消」按钮分开：取消只管这一次，勾选
    /// 才决定下次还弹不弹。勾选状态此刻只存在门禁状态里，直到用户点取消
    /// 时才写进设置——只是看了一眼勾选框不该被记成「不再打扰」。
    fn render_vault_setup_prompt_dismissal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let checked = self.vault_gate.dismiss_setup_prompt_checked;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(
                oxideterm_gpui_ui::checkbox(
                    &self.tokens,
                    "vault-gate-dismiss-setup-prompt",
                    String::new(),
                    checked,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event, _window, cx| {
                        this.toggle_vault_setup_prompt_dismissal(cx);
                        cx.stop_propagation();
                    }),
                ),
            )
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .cursor_pointer()
                    .child(self.i18n.t("settings_view.account.vault_setup_dismiss_hint"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event, _window, cx| {
                            this.toggle_vault_setup_prompt_dismissal(cx);
                            cx.stop_propagation();
                        }),
                    ),
            )
            .into_any_element()
    }

    /// 标题文案键。
    fn vault_gate_title_key(&self, stage: VaultGateStage) -> &'static str {
        match stage {
            VaultGateStage::RequireSetup => "settings_view.account.vault_set_password_title",
            VaultGateStage::RequireUnlock => "settings_view.account.vault_unlock_title",
            _ => "settings_view.account.vault_section_title",
        }
    }

    /// 描述文案键。
    fn vault_gate_description_key(&self, stage: VaultGateStage) -> &'static str {
        match stage {
            VaultGateStage::RequireSetup => {
                "settings_view.account.vault_set_password_description"
            }
            VaultGateStage::RequireUnlock => "settings_view.account.vault_unlock_description",
            // 其余阶段不会渲染遮罩，这里的取值只是让匹配穷尽。
            _ => "settings_view.account.vault_checking",
        }
    }

    /// 错误提示。
    ///
    /// 可见性放到工作区内：设置页的对话框与门禁遮罩共用这一处渲染，
    /// 两边各写一份会出现「同一句提示两种样式」。
    pub(in crate::workspace) fn vault_gate_error_message(&self, error: String) -> AnyElement {
        let message = if error.starts_with("settings_view.") {
            // 口令强度提示里的下限与校验用的常量同源，避免改了一处漏另一处。
            self.i18n.t_with(
                &error,
                &[(
                    "min",
                    &VAULT_PASSWORD_MINIMUM_LENGTH.to_string(),
                )],
            )
        } else {
            error
        };
        div()
            .w_full()
            .rounded(px(self.tokens.radii.md))
            .border_1()
            .border_color(rgba((self.tokens.ui.error << 8) | 0x4d))
            .bg(rgba((self.tokens.ui.error << 8) | 0x1a))
            .px(px(10.0))
            .py(px(8.0))
            .text_size(px(self.tokens.metrics.ui_text_sm))
            .text_color(rgb(self.tokens.ui.error))
            .child(message)
            .into_any_element()
    }
}
