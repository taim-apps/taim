//! 移动端快捷命令：复用通用快捷命令状态与视图，命令直接写进当前会话的终端。
//!
//! 桌面的命令栏、广播与工作区通知属于 `oxideterm-gpui-app`；移动端没有这些宿主，
//! 因此这里只提供终端目标上下文，并把执行请求交给已有的终端输入路径。

use std::{collections::BTreeMap, rc::Rc};

use gpui::{
    App, Context, Entity, FocusHandle, Render, SharedString, Window, div, prelude::*, rgb,
};
use oxideterm_connections::ConnectionStore;
use oxideterm_gpui_quick_commands::{
    QuickCommandsAccess, QuickCommandsFrame, QuickCommandsNoticeKind, QuickCommandsRequest,
    QuickCommandsSelectableText, QuickCommandsViews, TerminalQuickCommandsState,
};
use oxideterm_gpui_terminal::TerminalPane;
use oxideterm_i18n::I18n;
use oxideterm_quick_commands::{
    FALLBACK_QUICK_COMMAND_CATEGORY_ID, QuickCommand, QuickCommandContextValues,
    QuickCommandTargetContext, QuickCommandTargetProtocol, default_quick_command_categories,
    prepare_quick_command,
};
use oxideterm_settings::PersistedSettings;
use oxideterm_theme::ThemeTokens;
use zeroize::Zeroizing;

/// 面板自己的焦点；终端输入焦点仍归 `TerminalPane`。
pub struct MobileQuickCommandsPage {
    access: Entity<TerminalQuickCommandsState>,
    views: QuickCommandsViews,
    tokens: ThemeTokens,
    i18n: I18n,
    focus: FocusHandle,
    target: QuickCommandTargetContext,
    /// 命令执行的唯一目标是当前会话的终端面板；页面不持有 SSH 连接。
    pane: Entity<TerminalPane>,
    confirm_before_run: bool,
    /// 快捷命令总开关；关闭时工具栏入口不出现，与桌面命令栏一致。
    enabled: bool,
    /// 原生分类删除确认已呈现标记：渲染多帧只弹一次，关闭后随待删分类一并清除。
    category_delete_presented: bool,
}

impl MobileQuickCommandsPage {
    pub fn new(
        settings: &PersistedSettings,
        target: QuickCommandTargetContext,
        pane: Entity<TerminalPane>,
        tokens: ThemeTokens,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = TerminalQuickCommandsState::load(&oxideterm_settings::default_settings_path());
        let confirm_before_run = settings.terminal.command_bar.quick_commands_confirm_before_run;
        let enabled = settings.terminal.command_bar.quick_commands_enabled;
        let focus = cx.focus_handle();
        let owner = cx.weak_entity();
        let frame_owner = owner.clone();
        let dispatch_owner = owner.clone();
        let access = cx.new(|_| state);
        let views = QuickCommandsViews::with_local_inputs(
            QuickCommandsAccess::new(access.downgrade(), |state| state, |state| state),
            Rc::new(move |cx| {
                frame_owner
                    .read_with(cx, |page, _| page.frame())
                    .ok()
                    .flatten()
            }),
            Rc::new(move |request, window, cx| {
                let _ = dispatch_owner.update(cx, |page, cx| {
                    page.dispatch(request, window, cx);
                });
            }),
            Rc::new(|text: QuickCommandsSelectableText, _cx| {
                div()
                    .text_color(rgb(text.color))
                    .child(text.text)
                    .into_any_element()
            }),
            quick_commands_frame(tokens, &i18n, focus.clone(), enabled),
            cx,
        );
        Self {
            access,
            views,
            tokens,
            i18n,
            focus,
            target,
            pane,
            confirm_before_run,
            enabled,
            category_delete_presented: false,
        }
    }

    pub fn set_environment(&mut self, tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    /// 打开快捷命令面板；打开时把焦点交给面板，执行或关闭后还给终端。
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 设置页或桌面端可能改过命令集，每次打开都从磁盘重读，避免显示过期列表。
        self.access
            .update(cx, |state, _| state.store.reload_from_store());
        self.access.update(cx, |state, _| state.toggle_open());
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn is_open(&self, cx: &gpui::App) -> bool {
        let state = self.access.read(cx);
        state.is_open() || state.has_open_or_pending() || state.manager_open()
    }

    /// 原生确认回写：确认删除走既有分类删除路径，取消与系统关闭只清待删状态。
    pub fn handle_system_category_delete(&mut self, value: &str, cx: &mut Context<Self>) {
        self.category_delete_presented = false;
        if value == "quick-category-delete" {
            self.access
                .update(cx, |state, _| {
                    state.confirm_category_delete();
                });
        } else {
            self.cancel_system_category_delete(cx);
            return;
        }
        cx.notify();
    }

    /// 系统关闭与取消共用同一路径，只清待删状态，不动命令集。
    /// 是否有待删分类待决：统一关闭分发据此跳过无待决页面。
    pub fn has_pending_category_delete(&self, cx: &App) -> bool {
        self.category_delete_presented
            || self.access.read(cx).category_delete_prompt().is_some()
    }

    pub fn cancel_system_category_delete(&mut self, cx: &mut Context<Self>) {
        self.category_delete_presented = false;
        self.access.update(cx, |state, _| {
            state.cancel_category_delete();
        });
        cx.notify();
    }

    /// 待删分类出现时用系统确认弹层接管；文案与桌面删除分组对话框同一套键，
    /// 分类名与去向名只用于展示，不参与删除判断（删除按既有暂存 id 执行）。
    fn present_category_delete_if_needed(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "ios")]
        {
            let state = self.access.read(cx);
            let Some((_, name)) = state.category_delete_prompt() else {
                self.category_delete_presented = false;
                return;
            };
            if self.category_delete_presented {
                return;
            }
            let defaults = default_quick_command_categories();
            let destination = state
                .store
                .categories
                .iter()
                .chain(defaults.iter())
                .find(|category| category.id == FALLBACK_QUICK_COMMAND_CATEGORY_ID)
                .map(|category| category.name.clone())
                .unwrap_or_default();
            let description = self
                .i18n
                .t("terminal.quick_commands.delete_group_description")
                .replace("{{name}}", &name)
                .replace("{{destination}}", &destination);
            self.category_delete_presented = gpui_ios::present_action_sheet(
                Some(self.i18n.t("terminal.quick_commands.delete_group")),
                Some(description),
                vec![gpui_ios::SystemAction {
                    id: "quick-category-delete".to_string(),
                    label: self.i18n.t("terminal.quick_commands.delete_group"),
                    destructive: true,
                }],
                Some(self.i18n.t("common.actions.cancel")),
                None,
            );
        }
    }

    fn frame(&self) -> Option<QuickCommandsFrame> {
        Some(quick_commands_frame(
            self.tokens,
            &self.i18n,
            self.focus.clone(),
            self.enabled,
        ))
    }

    fn dispatch(
        &mut self,
        request: QuickCommandsRequest,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        match request {
            QuickCommandsRequest::WindowLayoutChanged => cx.notify(),
            // 本地输入字段自己处理 IME，没有窗口级输入路由需要清理。
            QuickCommandsRequest::ClearIme => {}
            QuickCommandsRequest::FocusInput(..) | QuickCommandsRequest::DragInput(..) => {
                if let Some(window) = window {
                    window.focus(&self.focus, cx);
                }
            }
            QuickCommandsRequest::OpenManager => {
                self.access.update(cx, |state, _| state.open_manager());
                cx.notify();
            }
            QuickCommandsRequest::FocusPane => self.focus_pane(window, cx),
            QuickCommandsRequest::Run(command) => {
                if let Some(window) = window {
                    self.run(command, window, cx);
                }
            }
            QuickCommandsRequest::ConfirmExecution => {
                if let Some(window) = window {
                    self.confirm_execution(window, cx);
                }
            }
            // 移动端没有命令栏：把命令文本放进终端输入行供用户确认，
            // 由用户自己回车执行，不代替用户提交。
            QuickCommandsRequest::Insert(command) => {
                if let Some(window) = window {
                    self.insert_text(Zeroizing::new(command), window, cx);
                }
            }
            QuickCommandsRequest::CheckQuickBarCategory => {}
            QuickCommandsRequest::Tooltip { .. } | QuickCommandsRequest::ClearTooltip(_) => {}
            QuickCommandsRequest::Notice(notice) => {
                // 移动端没有工作区通知中心；失败必须可见，成功由执行后的面板关闭体现。
                if matches!(notice.variant, QuickCommandsNoticeKind::Error) {
                    eprintln!("{}", notice.title);
                }
            }
        }
    }

    fn focus_pane(&self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if let Some(window) = window {
            self.pane.update(cx, |pane, cx| pane.focus(window, cx));
        }
    }

    fn run(&mut self, command: QuickCommand, window: &mut Window, cx: &mut Context<Self>) {
        let contexts = [self.target.clone()];
        let parameter_values = command
            .parameters
            .iter()
            .filter_map(|parameter| {
                parameter
                    .default_value
                    .clone()
                    .map(|value| (parameter.name.clone(), Zeroizing::new(value)))
            })
            .collect::<BTreeMap<_, _>>();
        let prepared = prepare_quick_command(&command, &contexts, &parameter_values);
        let needs_dialog = !command.parameters.is_empty()
            || command.command.contains("{{")
            || self.confirm_before_run
            || prepared
                .as_ref()
                .is_ok_and(|prepared| prepared.confirmation_required || prepared.targets.is_empty());
        if needs_dialog || prepared.is_err() {
            self.access
                .update(cx, |state, _| state.request_execution(command));
            cx.notify();
            return;
        }
        if let Ok(prepared) = prepared
            && let Some(target) = prepared.targets.first()
        {
            self.execute_text(target.command.clone(), window, cx);
        }
    }

    fn confirm_execution(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(execution) = self
            .access
            .read(cx)
            .pending_execution
            .clone()
        else {
            return;
        };
        let contexts = [self.target.clone()];
        let parameter_values = execution
            .command
            .parameters
            .iter()
            .zip(execution.parameter_values.iter())
            .map(|(parameter, value)| (parameter.name.clone(), value.clone()))
            .collect::<BTreeMap<_, _>>();
        if let Ok(prepared) =
            prepare_quick_command(&execution.command, &contexts, &parameter_values)
            && let Some(target) = prepared.targets.first()
        {
            self.execute_text(target.command.clone(), window, cx);
        }
    }

    /// 与桌面命令栏一致：只把文本写进输入行，不追加回车。
    fn insert_text(
        &mut self,
        command: Zeroizing<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pane.update(cx, |pane, cx| {
            pane.send_command_sender_text_chunk(command.as_str(), cx);
        });
        self.access.update(cx, |state, _| {
            state.finish_execution();
            state.close();
        });
        self.pane.update(cx, |pane, cx| pane.focus(window, cx));
        cx.notify();
    }

    /// 执行已确认的命令：走终端已有的命令行发送路径，
    /// 命令标记、审计与特权提示都由它处理，不直接向 PTY 写字节。
    fn execute_text(
        &mut self,
        command: Zeroizing<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pane.update(cx, |pane, cx| {
            pane.send_command_line(command.as_str(), cx);
        });
        self.access.update(cx, |state, _| {
            state.finish_execution();
            state.close();
        });
        self.pane.update(cx, |pane, cx| pane.focus(window, cx));
        cx.notify();
    }
}

/// 目标上下文的连接信息全部来自已保存连接，不读取凭据。
pub fn target_context(
    store: &ConnectionStore,
    connection_id: &str,
) -> Option<QuickCommandTargetContext> {
    let connection = store.get(connection_id)?;
    Some(QuickCommandTargetContext {
        target_id: connection.id.clone(),
        label: connection.name.clone(),
        protocol: Some(QuickCommandTargetProtocol::Ssh),
        values: QuickCommandContextValues {
            host: Some(Zeroizing::new(connection.host.clone())),
            username: Some(Zeroizing::new(connection.username.clone())),
            port: Some(connection.port),
            connection: Some(Zeroizing::new(connection.id.clone())),
            ..Default::default()
        },
    })
}

fn quick_commands_frame(
    tokens: ThemeTokens,
    i18n: &I18n,
    focus: FocusHandle,
    enabled: bool,
) -> QuickCommandsFrame {
    QuickCommandsFrame {
        tokens,
        i18n: i18n.clone(),
        ui_font: SharedString::from(tokens.metrics.font_family),
        mono_font: SharedString::from(tokens.metrics.markdown_code_font_family),
        focus,
        enabled,
        has_background: false,
        caret_visible: true,
        target: None,
        execution_targets: Vec::new(),
    }
}

impl Render for MobileQuickCommandsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.present_category_delete_if_needed(cx);
        let category_delete_presented = self.category_delete_presented;
        // 面板高度按窗口可用高度收敛；移动端没有工具栏与命令栏占位，只扣掉触摸工具栏。
        let available = f32::from(window.viewport_size().height)
            - crate::navigation::MIN_TOUCH_TARGET
            - f32::from(window.insets().safe_area.top);
        self.access
            .read(cx)
            .panel
            .available_height
            .set(available.max(0.0));
        div()
            .id("mobile-quick-commands-page")
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .bg(rgb(self.tokens.ui.bg))
            .child(self.views.dock.clone())
            // 原生分类删除确认呈现期间不再渲染 GPUI 管理弹层，避免两套确认叠加。
            .when(!category_delete_presented, |this| {
                this.child(self.views.manager.clone())
            })
            .into_any_element()
    }
}
