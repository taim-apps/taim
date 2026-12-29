//! 移动端 SSH 认证提示弹层：挑战状态、响应缓冲与超时由 `ConnectionFlowEntity` 持有，
//! 本模块只呈现移动布局并把输入提交或取消映射回共享挑战状态机。

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Window, div, prelude::*, px, rgb, rgba,
};
use oxideterm_gpui_connections::{
    entity::ConnectionFlowEntity,
    views::KeyboardInteractiveDecision,
};
use oxideterm_gpui_editor::line_edit::{FieldEvent, LineField};
use oxideterm_i18n::I18n;
use oxideterm_ssh::KeyboardInteractivePromptRequest;
use oxideterm_theme::ThemeTokens;

use crate::root::RootView;

pub(super) struct MobileAuthGate {
    flow: Entity<ConnectionFlowEntity>,
    dialog: Option<Entity<MobileAuthPrompt>>,
    field_subscriptions: Vec<gpui::Subscription>,
    tokens: ThemeTokens,
}

impl MobileAuthGate {
    pub(super) fn new(
        flow: Entity<ConnectionFlowEntity>,
        tokens: ThemeTokens,
        _window: &mut Window,
        _cx: &mut Context<RootView>,
    ) -> Self {
        Self {
            flow,
            dialog: None,
            field_subscriptions: Vec::new(),
            tokens,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// 只读取共享 `KeyboardInteractiveChallenge` 的挑战描述，不复制响应状态。
    pub(super) fn open(
        &mut self,
        title: String,
        instructions: String,
        prompts: Vec<(String, bool)>,
        remember_eligible: bool,
        remember: bool,
        tokens: ThemeTokens,
        i18n: I18n,
        window: &mut Window,
        cx: &mut Context<RootView>,
    ) {
        let labels: Vec<String> = prompts.iter().map(|(label, _)| label.clone()).collect();
        let fields: Vec<Entity<LineField>> = prompts
            .iter()
            .map(|(label, echo)| {
                cx.new(|cx| {
                    let mut field = LineField::new(tokens, label.clone(), false, cx);
                    if !echo {
                        field = field.masked();
                    }
                    field
                })
            })
            .collect();
        if let Some(first) = fields.first() {
            window.focus(&first.read(cx).focus_handle(cx), cx);
        }
        for (index, field) in fields.iter().enumerate() {
            let weak = cx.weak_entity();
            let submit = cx.subscribe_in(
                field,
                window,
                move |_, _, event: &FieldEvent, _, cx| {
                    if matches!(event, FieldEvent::Submit) {
                        let _ = weak.update_in(cx, |root: &mut RootView, window, cx| {
                            root.handle_auth_field_submit(index, window, cx)
                        });
                    }
                },
            );
            self.field_subscriptions.push(submit);
        }
        let weak = cx.weak_entity();
        let view = cx.new(|cx| {
            MobileAuthPrompt::new(
                title,
                instructions,
                labels,
                fields,
                remember_eligible,
                remember,
                tokens,
                i18n,
                move |decision, cx| {
                    let _ = weak.update_in(cx, |root: &mut RootView, window, cx| {
                        root.handle_auth_decision(decision, window, cx)
                    });
                },
                window,
                cx,
            )
        });
        self.dialog = Some(view);
        cx.notify();
    }

    /// 从当前移动输入框收集答案，通过共享响应缓冲写回并提交状态机。
    pub(super) fn submit_fields(&mut self, save_password: bool, cx: &mut Context<RootView>) -> bool {
        let Some(dialog) = &self.dialog else {
            return false;
        };
        let answers = dialog.read(cx).answers(cx);
        if answers.iter().any(|answer| answer.is_empty()) {
            return false;
        }
        for (index, answer) in answers.iter().enumerate() {
            self.flow.update(cx, |flow, cx| {
                flow.replace_keyboard_interactive_response(
                    index,
                    None,
                    answer,
                    cx,
                );
            });
        }
        if save_password {
            self.flow.update(cx, |flow, cx| flow.toggle_prompt_password_remember(cx));
        }
        let submitted = self.flow.update(cx, |flow, cx| {
            matches!(
                flow.submit_keyboard_interactive_challenge(cx),
                oxideterm_gpui_connections::entity::KeyboardInteractiveSubmitResult::Submitted
            )
        });
        if submitted {
            self.finish(cx);
        }
        submitted
    }

    pub(super) fn element(&self) -> Option<AnyElement> {
        Some(self.dialog.as_ref()?.clone().into_any_element())
    }

    pub(super) fn set_tokens(&mut self, tokens: ThemeTokens) {
        self.tokens = tokens;
    }

    pub(super) fn finish(&mut self, cx: &mut Context<RootView>) {
        self.field_subscriptions.clear();
        if self.dialog.take().is_some() {
            cx.notify();
        }
    }

    /// 取消时直接调用共享取消路径；对应 oneshot 等待者由状态机统一关闭。
    pub(super) fn respond_cancel(&mut self, cx: &mut Context<RootView>) {
        self.flow.update(cx, |flow, cx| {
            flow.cancel_keyboard_interactive_challenge(Default::default(), cx);
        });
        self.finish(cx);
    }
}

/// 挑战展示文案沿用现有 11 个语言包，不新增文案键。
pub(super) fn challenge_presentation(
    request: &KeyboardInteractivePromptRequest,
    i18n: &I18n,
) -> (String, String, Vec<(String, bool)>) {
    let title = if request.name.trim().is_empty() {
        i18n.t("ssh.kbi.title").to_string()
    } else {
        request.name.clone()
    };
    let prompts = request
        .prompts
        .iter()
        .map(|prompt| {
            let label = if prompt.prompt == "ssh.form.password" {
                i18n.t("ssh.form.password").to_string()
            } else {
                prompt.prompt.clone()
            };
            (label, prompt.echo)
        })
        .collect();
    (title, request.instructions.clone(), prompts)
}

struct MobileAuthPrompt {
    title: String,
    instructions: String,
    labels: Vec<String>,
    fields: Vec<Entity<LineField>>,
    remember_eligible: bool,
    remember: bool,
    tokens: ThemeTokens,
    i18n: I18n,
    respond: Option<Box<dyn FnOnce(KeyboardInteractiveDecision, &mut App)>>,
    _focus: FocusHandle,
}

impl MobileAuthPrompt {
    fn new(
        title: String,
        instructions: String,
        labels: Vec<String>,
        fields: Vec<Entity<LineField>>,
        remember_eligible: bool,
        remember: bool,
        tokens: ThemeTokens,
        i18n: I18n,
        respond: impl FnOnce(KeyboardInteractiveDecision, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            title,
            instructions,
            labels,
            fields,
            remember_eligible,
            remember,
            tokens,
            i18n,
            respond: Some(Box::new(respond)),
            _focus: focus,
        }
    }

    fn answers(&self, cx: &App) -> Vec<String> {
        self.fields
            .iter()
            .map(|field| field.read(cx).text().to_string())
            .collect()
    }

    fn finish(&mut self, decision: KeyboardInteractiveDecision, cx: &mut Context<Self>) {
        if let Some(respond) = self.respond.take() {
            cx.defer(move |cx| respond(decision, cx));
        }
    }
}

impl gpui::EventEmitter<()> for MobileAuthPrompt {}

impl Render for MobileAuthPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = self.tokens.ui;
        let cancel = self.i18n.t("common.actions.cancel").to_string();
        let submit = self.i18n.t("ssh.kbi.continue").to_string();
        let prompt = self.labels.first().cloned().unwrap_or_default();
        let verbose = &self.instructions;
        div()
            .absolute()
            .inset_0()
            .track_focus(&self._focus)
            .flex()
            .items_center()
            .justify_center()
            .px(px(20.0))
            .bg(rgba((ui.bg_elevated << 8) | 0xc0))
            .child(
                div()
                    .w_full()
                    .max_w(px(340.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .p(px(20.0))
                    .rounded(px(12.0))
                    .bg(rgb(ui.bg_elevated))
                    .border_1()
                    .border_color(rgb(ui.border))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(ui.text_heading))
                            .child(self.title.clone()),
                    )
                    .when(!verbose.is_empty(), |body| {
                        body.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(ui.text_muted))
                                .child(verbose.clone()),
                        )
                    })
                    .when(!prompt.is_empty(), |body| {
                        body.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(ui.text))
                                .child(prompt),
                        )
                    })
                    .children(self.fields.clone())
                    .when(self.remember_eligible, |body| {
                        body.child(oxideterm_gpui_ui::checkbox_with(
                            &self.tokens,
                            "ssh-prompt-save-password",
                            self.i18n.t("ssh.kbi.save_password_after_login").to_string(),
                            self.remember,
                            oxideterm_gpui_ui::CheckboxOptions::default(),
                        )
                        .on_mouse_down(gpui::MouseButton::Left, cx.listener(|view, _: &gpui::MouseDownEvent, _, cx| {
                            view.remember = !view.remember;
                            cx.notify();
                        }))
                        .id("ssh-prompt-save-password"))
                })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .h(px(40.0))
                                    .px(px(16.0))
                                    .flex()
                                    .items_center()
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(rgb(ui.border))
                                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|view, _: &gpui::MouseDownEvent, _, cx| {
                                        view.finish(KeyboardInteractiveDecision::Cancel, cx);
                                    }))
                                    .child(cancel),
                            )
                            .child(
                                div()
                                    .h(px(40.0))
                                    .px(px(16.0))
                                    .flex()
                                    .items_center()
                                    .rounded(px(8.0))
                                    .bg(rgb(ui.accent))
                                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|view, _: &gpui::MouseDownEvent, _, cx| {
                                        let answers = view
                                            .fields
                                            .iter()
                                            .map(|field| zeroize::Zeroizing::new(field.read(cx).text().to_string()))
                                            .collect();
                                        view.finish(
                                            KeyboardInteractiveDecision::Submit(
                                                answers,
                                                view.remember_eligible && view.remember,
                                            ),
                                            cx,
                                        );
                                    }))
                                    .child(submit),
                            ),
                    ),
            )
    }
}
