//! 移动端连接进度浮层：呈现共享 `ConnectionProgressReporter` 上报的 `ConnectionTraceStage`，
//! 文案沿用现有 `connections.trace.stage.*` 国际化键；不引入桌面 `WorkspaceOverlay`。

use std::{sync::mpsc::Receiver, time::Instant};

use gpui::{AnyElement, Context, Styled, div, prelude::*, px, rgb, rgba};
use oxideterm_i18n::I18n;
use oxideterm_ssh::ConnectionTraceStage;
use oxideterm_theme::ThemeTokens;
use oxideterm_workspace::delivery::{ActiveDeliverySender, ActiveDeliveryWake, drain_channel};

use crate::root::RootView;

/// 浮层在阶段完成后短暂停留再淡出；只保留阶段与结束时间，不保留凭据或连接配置。
const VISIBLE_AFTER_READY: std::time::Duration = std::time::Duration::from_millis(900);

pub(super) struct MobileConnectionProgress {
    stage: Option<ConnectionTraceStage>,
    message: Option<String>,
    finished_at: Option<Instant>,
    tokens: ThemeTokens,
    i18n: I18n,
    sender: ActiveDeliverySender<ConnectionTraceStage>,
    receiver: Receiver<ConnectionTraceStage>,
}

impl MobileConnectionProgress {
    pub(super) fn new(tokens: ThemeTokens, i18n: I18n) -> Self {
        let (sender, receiver) = ActiveDeliverySender::channel();
        Self {
            stage: None,
            message: None,
            finished_at: None,
            tokens,
            i18n,
            sender,
            receiver,
        }
    }

    /// 共享 `ConnectionProgressReporter` 的注入点：SSH 后台线程只入队阶段，
    /// 由 `RootView` 的主线程投递泵统一消费；不跨线程持有 GPUI 上下文。
    pub(super) fn reporter(&self) -> oxideterm_ssh::ConnectionProgressReporter {
        let sender = self.sender.clone();
        oxideterm_ssh::ConnectionProgressReporter::new(move |stage| {
            let _ = sender.send(stage);
        })
    }

    pub(super) fn wake(&self) -> ActiveDeliveryWake {
        self.sender.wake()
    }

    pub(super) fn drain(&mut self, cx: &mut Context<RootView>) {
        let drain = drain_channel(
            &self.receiver,
            oxideterm_workspace::delivery::USER_ACTION_DELIVERY_BUDGET,
        );
        for stage in drain.items {
            self.update_stage(stage, cx);
        }
    }

    pub(super) fn update_stage(
        &mut self,
        stage: ConnectionTraceStage,
        cx: &mut Context<RootView>,
    ) {
        self.message = None;
        self.stage = Some(stage);
        self.finished_at = (stage == ConnectionTraceStage::Ready).then(Instant::now);
        cx.notify();
    }

    /// 共享流程的失败与提示文案借同一浮层呈现，短暂停留后淡出。
    pub(super) fn show_message(&mut self, message: String, cx: &mut Context<RootView>) {
        self.stage = None;
        self.message = Some(message);
        self.finished_at = Some(Instant::now());
        cx.notify();
    }

    pub(super) fn clear(&mut self, cx: &mut Context<RootView>) {
        if self.stage.take().is_some() || self.message.take().is_some() {
            self.finished_at = None;
            cx.notify();
        }
    }

    pub(super) fn set_tokens(&mut self, tokens: ThemeTokens, i18n: I18n) {
        self.tokens = tokens;
        self.i18n = i18n;
    }

    pub(super) fn element(&self) -> Option<AnyElement> {
        let label = if let Some(stage) = self.stage {
            self.i18n
                .t(oxideterm_ssh::connection_trace_stage_key(stage))
                .to_string()
        } else {
            self.message.clone()?
        };
        if self
            .finished_at
            .is_some_and(|at| at.elapsed() >= VISIBLE_AFTER_READY)
        {
            return None;
        }
        let ui = self.tokens.ui;
        Some(
            div()
                .absolute()
                .top(px(12.0))
                .left(px(16.0))
                .px(px(14.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .bg(rgba((ui.bg_elevated << 8) | 0xe0))
                .border_1()
                .border_color(rgb(ui.border))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(ui.text))
                        .child(label),
                )
                .into_any_element(),
        )
    }
}
