//! 移动端主机密钥预检弹层：挑战状态与信任决策由 `ConnectionFlowEntity` 持有，
//! 本模块只按共享快照决定弹层显示时机，并在用户选择后调用共享 `accept_host_key`。

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Entity, Window, div, prelude::*, px, rgb};
use oxideterm_gpui_connections::{
    entity::{ConnectionFlowEntity, HostKeyDialogSnapshot},
    views::{
        ConnectionsEnvironment, ConnectionsSelectableText, HostKeyDecision, HostKeyFrame,
        PortableHostKeyDialog,
    },
};
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;

use crate::root::RootView;

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenChallenge {
    host: String,
    port: u16,
    fingerprint: String,
}

impl OpenChallenge {
    fn from_snapshot(snapshot: &HostKeyDialogSnapshot) -> Option<Self> {
        let fingerprint = match &snapshot.status {
            oxideterm_ssh::HostKeyStatus::Unknown { fingerprint, .. }
            | oxideterm_ssh::HostKeyStatus::Changed {
                actual_fingerprint: fingerprint,
                ..
            } => fingerprint.clone(),
            _ => return None,
        };
        Some(Self {
            host: snapshot.host.clone(),
            port: snapshot.port,
            fingerprint,
        })
    }
}

pub(super) struct MobileHostKeyGate {
    dialog: Option<Entity<PortableHostKeyDialog>>,
    open: Option<OpenChallenge>,
}

impl MobileHostKeyGate {
    pub(super) fn new() -> Self {
        Self {
            dialog: None,
            open: None,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// 只在同一挑战尚未显示时创建弹层，避免重复弹窗或覆盖已有触屏输入。
    pub(super) fn is_snapshot_open(&self, snapshot: &HostKeyDialogSnapshot) -> bool {
        let Some(challenge) = OpenChallenge::from_snapshot(snapshot) else {
            return false;
        };
        self.open.as_ref() != Some(&challenge)
    }

    /// 按 `ConnectionFlowEntity::host_key_dialog_snapshot` 显示共享主机密钥挑战。
    pub(super) fn show(
        &mut self,
        snapshot: HostKeyDialogSnapshot,
        tokens: ThemeTokens,
        i18n: I18n,
        window: &mut Window,
        cx: &mut Context<RootView>,
    ) {
        let Some(challenge) = OpenChallenge::from_snapshot(&snapshot) else {
            return;
        };
        if self.open.as_ref() == Some(&challenge) {
            return;
        }
        self.open = Some(challenge);
        let frame = HostKeyFrame::from(snapshot);
        let selectable_text: ConnectionsSelectableText = Rc::new(|label, value, is_label, color, _| {
            let text = if is_label {
                label.to_string()
            } else {
                value.to_string()
            };
            div()
                .text_size(px(12.0))
                .text_color(rgb(color))
                .child(text)
                .into_any_element()
        });
        let weak = cx.weak_entity();
        let view = cx.new(|cx| {
            PortableHostKeyDialog::new(
                ConnectionsEnvironment { tokens, i18n: i18n.clone() },
                frame,
                selectable_text,
                move |decision, cx| {
                    let _ = weak.update_in(cx, |root: &mut RootView, window, cx| {
                        root.handle_host_key_decision(decision, window, cx);
                    });
                },
                window,
                cx,
            )
        });
        self.dialog = Some(view);
        cx.notify();
    }

    pub(super) fn element(&self) -> Option<AnyElement> {
        self.dialog
            .as_ref()
            .map(|dialog| dialog.clone().into_any_element())
    }

    pub(super) fn close(&mut self, cx: &mut Context<RootView>) {
        self.open = None;
        if self.dialog.take().is_some() {
            cx.notify();
        }
    }
}

/// 只负责把共享主机的用户决策映射为 `persist` 与取消，不写信任存储。
pub(super) fn decision_persist(decision: HostKeyDecision) -> Option<bool> {
    match decision {
        HostKeyDecision::Cancel => None,
        HostKeyDecision::AcceptOnce => Some(false),
        HostKeyDecision::AcceptAndPersist => Some(true),
    }
}

/// 与桌面一致的共享挑战状态读取入口，供根视图在事件到达时取快照。
pub(super) fn snapshot(
    flow: &Entity<ConnectionFlowEntity>,
    cx: &App,
) -> Option<HostKeyDialogSnapshot> {
    flow.read(cx).host_key_dialog_snapshot()
}
