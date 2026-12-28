//! 移动端 SSH 认证提示：与桌面端共用原生提示处理器和交互弹层。

use std::sync::Arc;

use gpui::{
    App, AppContext, AnyElement, Context, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, ParentElement, Render, Styled, Subscription,
    Window, div, px, rgb, rgba, prelude::*,
};
use oxideterm_gpui_editor::line_edit::{FieldEvent, LineField};
use oxideterm_gpui_connections::{
    SshConnectionWorkerResult,
    entity::{ConnectionFlowEntity, ConnectionFlowEvent},
    launch::NativeSshPromptHandler,
    views::KeyboardInteractiveDecision,
};
use oxideterm_i18n::I18n;
use oxideterm_ssh::{
    KeyboardInteractivePromptRequest, KeyboardInteractiveResponses, SshPasswordResponse,
    SshPromptError, SshPromptHandler,
};
use oxideterm_theme::ThemeTokens;
use tokio::sync::oneshot;

use crate::root::RootView;

struct PromptRequest {
    request: KeyboardInteractivePromptRequest,
    response_tx: PromptResponseTx,
}

enum PromptResponseTx {
    Interactive(oneshot::Sender<Result<KeyboardInteractiveResponses, SshPromptError>>),
    Password(oneshot::Sender<Result<SshPasswordResponse, SshPromptError>>),
}

impl PromptResponseTx {
    fn cancel(self) {
        match self {
            Self::Interactive(tx) => {
                let _ = tx.send(Err(SshPromptError::Cancelled));
            }
            Self::Password(tx) => {
                let _ = tx.send(Err(SshPromptError::Cancelled));
            }
        }
    }

    fn respond(self, answers: Vec<zeroize::Zeroizing<String>>) {
        match self {
            Self::Interactive(tx) => {
                let answers: Vec<String> = answers
                    .into_iter()
                    .map(|answer| answer.to_string())
                    .collect();
                let _ = tx.send(Ok(KeyboardInteractiveResponses::new(answers)));
            }
            Self::Password(tx) => {
                let password = answers.into_iter().next().unwrap_or_default();
                let _ = tx.send(Ok(SshPasswordResponse {
                    password,
                    on_authenticated: None,
                }));
            }
        }
    }
}

pub(super) struct MobileAuthGate {
    flow: Entity<ConnectionFlowEntity>,
    sender: oxideterm_workspace::delivery::ActiveDeliverySender<SshConnectionWorkerResult>,
    _events: Subscription,
    dialog: Option<Entity<MobileAuthPrompt>>,
    field_subscriptions: Vec<Subscription>,
    pending: Option<PromptRequest>,
    tokens: ThemeTokens,
}

impl MobileAuthGate {
    pub(super) fn new(
        tokens: ThemeTokens,
        i18n: I18n,
        window: &mut Window,
        cx: &mut Context<RootView>,
    ) -> Self {
        let flow = cx.new(ConnectionFlowEntity::new);
        let sender = flow.read(cx).ssh_worker_sender();
        let events = cx.subscribe_in(
            &flow,
            window,
            move |root: &mut RootView, _, event: &ConnectionFlowEvent, window, cx| {
                if *event != ConnectionFlowEvent::WorkerResultsReady {
                    return;
                }
                    let tokens = root.tokens();
                let mut requests = Vec::new();
                while let Some(request) = root.auth_gate_mut().take_request(cx) {
                    requests.push(request);
                }
                for request in requests {
                    root.auth_gate_mut()
                        .open(request, tokens, i18n.clone(), window, cx);
                }
                cx.notify();
            },
        );
        Self {
            flow,
            sender,
            _events: events,
            dialog: None,
            field_subscriptions: Vec::new(),
            pending: None,
            tokens,
        }
    }

    /// 只给后台 SSH 任务提供发送端；提示请求由 `WorkerResultsReady` 事件统一消费。
    pub(super) fn handler(&self) -> Arc<dyn SshPromptHandler> {
        Arc::new(NativeSshPromptHandler::new(self.sender.clone()))
    }

    pub(super) fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// 从 `ConnectionFlowEntity` 的 worker 结果队列中取出下一条认证提示。
    fn take_request(&mut self, cx: &mut App) -> Option<PromptRequest> {
        let results = self.flow.update(cx, |flow: &mut ConnectionFlowEntity, _| {
            flow.take_worker_results()
        });
        results.into_iter().find_map(|item| match item {
            SshConnectionWorkerResult::KeyboardInteractivePrompt {
                request,
                response_tx,
            } => Some(PromptRequest {
                request,
                response_tx: PromptResponseTx::Interactive(response_tx),
            }),
            SshConnectionWorkerResult::PasswordPrompt {
                prompt,
                response_tx,
                ..
            } => Some(PromptRequest {
                request: prompt.challenge(),
                response_tx: PromptResponseTx::Password(response_tx),
            }),
            _ => None,
        })
    }

    /// 打开移动端密码弹层；每一步都带日志，先确认哪一步在 iOS 上失败。
    fn open(
        &mut self,
        request: PromptRequest,
        tokens: ThemeTokens,
        i18n: I18n,
        window: &mut Window,
        cx: &mut Context<RootView>,
    ) {
        if let Some(previous) = self.pending.take() {
            previous.response_tx.cancel();
        }
        let title = if request.request.name.trim().is_empty() {
            i18n.t("ssh.kbi.title").to_string()
        } else {
            request.request.name.clone()
        };
        let instructions = request.request.instructions.clone();
        let labels: Vec<String> = request
            .request
            .prompts
            .iter()
            .map(|prompt| {
                if prompt.prompt == "ssh.form.password" {
                    i18n.t("ssh.form.password").to_string()
                } else {
                    prompt.prompt.clone()
                }
            })
            .collect();
        let fields: Vec<Entity<LineField>> = labels
            .iter()
            .map(|label| {
                cx.new(|cx| {
                    let mut field = LineField::new(tokens, label.clone(), false, cx);
                    if request.request.prompts.iter().any(|prompt| {
                        prompt.prompt == *label && !prompt.echo
                    }) {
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
        self.pending = Some(request);
        self.dialog = Some(view);
        cx.notify();
    }

    pub(super) fn element(&self) -> Option<AnyElement> {
        Some(self.dialog.as_ref()?.clone().into_any_element())
    }

    /// 从当前输入框收集答案并交给后台 SSH 等待者。
    pub(super) fn submit_fields(&mut self, cx: &mut App) -> bool {
        let Some(dialog) = &self.dialog else {
            return false;
        };
        let answers = dialog.read(cx).answers(cx);
        if answers.iter().any(|answer| answer.is_empty()) {
            return false;
        }
        self.respond(KeyboardInteractiveDecision::Submit(
            answers.into_iter().map(zeroize::Zeroizing::new).collect(),
            false,
        ));
        true
    }

    pub(super) fn set_tokens(&mut self, tokens: ThemeTokens) {
        self.tokens = tokens;
    }

    pub(super) fn finish(&mut self, cx: &mut Context<RootView>) {
        self.pending = None;
        self.field_subscriptions.clear();
        if self.dialog.take().is_some() {
            cx.notify();
        }
    }

    /// 把用户答案送回对应的 SSH 等待者。
    pub(super) fn respond(&mut self, decision: KeyboardInteractiveDecision) {
        let Some(request) = self.pending.take() else {
            return;
        };
        match decision {
            KeyboardInteractiveDecision::Submit(answers, _) => {
                request.response_tx.respond(answers);
            }
            KeyboardInteractiveDecision::Cancel => {
                request.response_tx.cancel();
            }
        }
    }
}

struct MobileAuthPrompt {
    title: String,
    instructions: String,
    labels: Vec<String>,
    fields: Vec<Entity<LineField>>,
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

impl EventEmitter<()> for MobileAuthPrompt {}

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
                                            KeyboardInteractiveDecision::Submit(answers, false),
                                            cx,
                                        );
                                    }))
                                    .child(submit),
                            ),
                    ),
            )
    }
}

