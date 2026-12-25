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
    ForwardsRequest, ForwardsViews,
    data::{ForwardRule, ForwardStatus, ForwardType, NodeId},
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
    /// 原生删除确认已呈现标记：渲染多帧触发时只弹一次，关闭后随待删除规则一并清除。
    delete_sheet_presented: bool,
    /// 类型系统选择器已呈现标记：表单打开期间粘滞，关闭表单才复位，避免取消后下一帧重复弹。
    forward_type_presented: bool,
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
            delete_sheet_presented: false,
            forward_type_presented: false,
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

    /// 原生确认回写：只有预定义删除 id 才执行删除，取消与系统关闭一律清掉待删除规则。
    pub fn handle_system_delete(&mut self, value: &str, cx: &mut Context<Self>) {
        self.delete_sheet_presented = false;
        if value == "delete" {
            let forward_id = self
                .views
                .state
                .update(cx, |state, cx| {
                    let id = state.take_delete();
                    cx.notify();
                    id
                });
            if let Some(forward_id) = forward_id {
                self.dispatch(
                    ForwardsRequest::Operation {
                        operation: ForwardingRuntimeOperation::Delete { forward_id },
                        message_key: "forwards.messages.deleted",
                        sync_saved: true,
                    },
                    cx,
                );
            }
        } else {
            self.cancel_system_delete(cx);
        }
    }

    /// 系统关闭（手势滑动、点遮罩）与取消共用同一取消路径，只清待删除状态。
    pub fn cancel_system_delete(&mut self, cx: &mut Context<Self>) {
        self.delete_sheet_presented = false;
        if self.views.state.read(cx).delete_confirm_open() {
            self.views.state.update(cx, |state, cx| {
                state.clear_pending_delete();
                cx.notify();
            });
        }
    }

    /// 待删除规则出现时用系统确认弹层接管确认交互，GPUI 对话框在原生呈现期间不再叠加渲染。
    fn present_delete_sheet_if_needed(&mut self, cx: &mut Context<Self>) {
        let pending = self.views.state.read(cx).delete_confirm_open();
        if !pending {
            self.delete_sheet_presented = false;
            return;
        }
        if self.delete_sheet_presented {
            return;
        }
        #[cfg(target_os = "ios")]
        {
            // 只有桥接层接受了本次呈现才标记已呈现；未接受（无 presenter / 已有弹层）时
            // 下一帧渲染会重试，不把待删除状态永久卡在已呈现标记上。
            self.delete_sheet_presented = gpui_ios::present_action_sheet(
                Some(self.i18n.t("forwards.actions.confirm_delete_title")),
                Some(self.i18n.t("forwards.actions.confirm_delete_desc")),
                vec![gpui_ios::SystemAction {
                    id: "delete".to_string(),
                    label: self.i18n.t("forwards.actions.delete"),
                    destructive: true,
                }],
                Some(self.i18n.t("common.actions.cancel")),
                None,
            );
        }
    }

    /// 类型系统选择器回写：只接受本页呈现的预定义类型 id，与表单单选走同一写回路径；
    /// 已呈现标记保持到表单关闭，选完不自动重弹（表单内单选仍可用）。
    pub fn apply_system_forward_type(&mut self, value: &str, cx: &mut Context<Self>) {
        let forward_type = match value {
            "forward-type:local" => ForwardType::Local,
            "forward-type:remote" => ForwardType::Remote,
            "forward-type:dynamic" => ForwardType::Dynamic,
            _ => return,
        };
        self.views.state.update(cx, |state, cx| {
            state.select_forward_type_system(forward_type);
            cx.notify();
        });
        cx.notify();
    }

    /// 类型选择器取消/系统关闭：不复位已呈现标记（表单仍打开时避免下一帧重弹），
    /// 用户可继续使用表单内单选切换类型。
    pub fn cancel_system_forward_type(&mut self, _cx: &mut Context<Self>) {}

    /// 新建表单打开时用系统选择器接管类型选择；桥接层未接受时下一帧重试。
    fn present_forward_type_if_needed(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "ios")]
        {
            let state = self.views.state.read(cx);
            if !state.create_form_open() || state.edit_form_open() || state.delete_confirm_open() {
                self.forward_type_presented = false;
                return;
            }
            if self.forward_type_presented {
                return;
            }
            let options = [
                (ForwardType::Local, "forward-type:local", "forwards.form.type_local"),
                (ForwardType::Remote, "forward-type:remote", "forwards.form.type_remote"),
                (
                    ForwardType::Dynamic,
                    "forward-type:dynamic",
                    "forwards.form.type_dynamic",
                ),
            ]
            .iter()
            .map(|(_, id, key)| gpui_ios::SystemOption {
                id: (*id).to_string(),
                label: self.i18n.t(key),
            })
            .collect::<Vec<_>>();
            let selected = match state.forward_type() {
                ForwardType::Local => 0,
                ForwardType::Remote => 1,
                ForwardType::Dynamic => 2,
            };
            self.forward_type_presented = gpui_ios::present_option_picker(
                self.i18n.t("forwards.form.type"),
                options,
                Some(selected),
                self.i18n.t("common.actions.cancel"),
                self.i18n.t("common.actions.confirm"),
                None,
            );
        }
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.present_delete_sheet_if_needed(cx);
        self.present_forward_type_if_needed(cx);
        let delete_open = self.views.state.read(cx).delete_confirm_open();
        let root = div()
            .id("mobile-forwards-page")
            .relative()
            .size_full()
            .bg(rgb(self.tokens.ui.bg))
            .child(self.views.body());
        // 原生确认呈现期间不再渲染 GPUI 删除对话框，避免两套确认叠加；编辑弹层在无待删除时照常渲染。
        let root = if delete_open {
            root
        } else {
            root.child(self.views.dialogs())
        };
        root.into_any_element()
    }
}
