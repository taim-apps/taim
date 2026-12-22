//! 移动端端口转发页：复用通用转发视图与按连接隔离的规则草稿。
//!
//! 桌面转发监听器属于 `oxideterm-gpui-app` 的运行时服务，移动端不依赖该二进制 crate；
//! 首版只保存规则草稿，不打开本机端口，因此进入后台没有需要系统续期的监听器。

use std::{collections::HashMap, hash::{Hash, Hasher}, time::Duration};

use gpui::{
    App, AppLifecyclePhase, Context, Entity, Render, SharedString, Subscription, Window, div, prelude::*, rgb,
};
use oxideterm_gpui_forwards::{
    ForwardingRuntimeOperation, ForwardingRuntimeSnapshot, ForwardsFrame, ForwardsPageState,
    ForwardsRequest, ForwardsViews, data::{ForwardRule, ForwardStatus, NodeId},
};
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;
use oxideterm_workspace::TabId;

/// 页面不进入桌面节点注册表：用连接 id 派生的稳定标签页 id 只服务于转发视图的状态。
fn tab_id_for(connection_id: &str) -> TabId {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    connection_id.hash(&mut hasher);
    TabId(hasher.finish())
}

type RulesByConnection = HashMap<String, Vec<ForwardRule>>;

pub struct MobileForwardsPage {
    connection_id: String,
    rules: Entity<RulesByConnection>,
    views: ForwardsViews,
    tokens: ThemeTokens,
    i18n: I18n,
    /// 生命周期订阅随页面释放；本页不持有监听器或连接消费者，退后台只需清空交互态。
    _lifecycle: Subscription,
}

impl MobileForwardsPage {
    pub fn new(
        connection_id: String,
        rules: Entity<RulesByConnection>,
        tokens: ThemeTokens,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) -> Self {
        let owner = cx.weak_entity();
        let frame_owner = owner.clone();
        let dispatch_owner = owner.clone();
        let state = cx.new(|_| ForwardsPageState::new());
        let views = ForwardsViews::configuration_preview(
            state,
            move |cx| {
                frame_owner
                    .read_with(cx, |page, app| page.frame(app))
                    .ok()
                    .flatten()
            },
            move |request, _, cx| {
                let _ = dispatch_owner.update(cx, |page, cx| page.dispatch(request, cx));
            },
            cx,
        );
        let lifecycle = cx.on_app_lifecycle(move |phase, cx| {
            if matches!(
                phase,
                AppLifecyclePhase::Background | AppLifecyclePhase::Disconnected
            ) {
                let _ = owner.update(cx, |page, cx| page.clear_interaction_state(cx));
            }
        });
        Self {
            connection_id,
            rules,
            views,
            tokens,
            i18n,
            _lifecycle: lifecycle,
        }
    }

    pub fn connection_id(&self) -> &str {
        &self.connection_id
    }

    pub fn set_environment(&mut self, tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    /// 退后台清掉表单焦点与错误提示；规则按连接存在宿主实体中，回前台由用户重新进入页面查看。
    pub fn clear_interaction_state(&mut self, cx: &mut Context<Self>) {
        self.views.state.update(cx, |state, cx| {
            state.reset_completed_operation_form();
            cx.notify();
        });
    }

    fn frame(&self, cx: &App) -> Option<ForwardsFrame> {
        let rules = self.rules.read(cx);
        let runtime = ForwardingRuntimeSnapshot {
            rules: rules.get(&self.connection_id).cloned().unwrap_or_default(),
            ..Default::default()
        };
        let ui_font = SharedString::from(self.tokens.metrics.font_family);
        Some(ForwardsFrame {
            tab_id: tab_id_for(&self.connection_id),
            node_id: NodeId::new(self.connection_id.clone()),
            node_ready: true,
            can_save: true,
            runtime,
            ports: Default::default(),
            tokens: self.tokens,
            i18n: self.i18n.clone(),
            has_background: false,
            ui_font: ui_font.clone(),
            cjk_font: ui_font,
            mono_font: SharedString::from(self.tokens.metrics.markdown_code_font_family),
        })
    }

    fn dispatch(&mut self, request: ForwardsRequest, cx: &mut Context<Self>) {
        let result = match request {
            ForwardsRequest::SelectPage
            | ForwardsRequest::FocusInput(..)
            | ForwardsRequest::DragInput(..) => return,
            ForwardsRequest::Refresh
            | ForwardsRequest::ScanPorts
            | ForwardsRequest::DismissPort(_) => Ok(()),
            ForwardsRequest::Create { start: true, .. }
            | ForwardsRequest::Operation {
                operation:
                    ForwardingRuntimeOperation::Create { .. }
                    | ForwardingRuntimeOperation::Restart { .. }
                    | ForwardingRuntimeOperation::Quick { .. },
                ..
            } => Err(self.i18n.t("forwards.preview_hint")),
            ForwardsRequest::Create {
                mut rule,
                start: false,
                ..
            }
            | ForwardsRequest::Operation {
                operation: ForwardingRuntimeOperation::Save { mut rule },
                ..
            } => {
                rule.status = ForwardStatus::Stopped;
                self.rules.update(cx, |rules, _| {
                    rules
                        .entry(self.connection_id.clone())
                        .or_default()
                        .push(rule);
                });
                Ok(())
            }
            ForwardsRequest::Operation {
                operation: ForwardingRuntimeOperation::Update { forward_id, update },
                ..
            } => self.rules.update(cx, |rules, _| {
                let Some(rule) = rules
                    .get_mut(&self.connection_id)
                    .and_then(|rules| rules.iter_mut().find(|rule| rule.id == forward_id))
                else {
                    return Err(self.i18n.t("forwards.toast.update_failed"));
                };
                if let Some(value) = update.forward_type {
                    rule.forward_type = value;
                }
                if let Some(value) = update.bind_address {
                    rule.bind_address = value;
                }
                if let Some(value) = update.bind_port {
                    rule.bind_port = value;
                }
                if let Some(value) = update.target_host {
                    rule.target_host = value;
                }
                if let Some(value) = update.target_port {
                    rule.target_port = value;
                }
                if let Some(value) = update.description {
                    rule.description = value;
                }
                Ok(())
            }),
            ForwardsRequest::Operation {
                operation: ForwardingRuntimeOperation::Delete { forward_id },
                ..
            } => self.rules.update(cx, |rules, _| {
                let Some(rules) = rules.get_mut(&self.connection_id) else {
                    return Err(self.i18n.t("forwards.toast.update_failed"));
                };
                let Some(index) = rules.iter().position(|rule| rule.id == forward_id) else {
                    return Err(self.i18n.t("forwards.toast.update_failed"));
                };
                rules.remove(index);
                Ok(())
            }),
            _ => Err(self.i18n.t("forwards.preview_hint")),
        };
        self.views.state.update(cx, |state, cx| {
            state.complete_operation(result, true, Duration::ZERO, cx);
        });
        cx.notify();
    }
}

impl Render for MobileForwardsPage {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("mobile-forwards-page")
            .relative()
            .size_full()
            .bg(rgb(self.tokens.ui.bg))
            .child(self.views.body())
            .child(self.views.dialogs())
            .into_any_element()
    }
}
