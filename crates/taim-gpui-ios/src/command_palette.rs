//! 移动端命令面板：复用 `oxideterm-gpui-shell` 的面板模型与视图，只提供移动端的命令表。
//!
//! 命令表不复制桌面的完整清单：桌面专属命令（插件、远程桌面、发现、更新）
//! 在移动端没有对应能力，列进来只会得到空操作。

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, Focusable, KeyDownEvent, Render,
    SharedString, Subscription, Window, div, prelude::*, px, rgb, svg,
};
use oxideterm_gpui_editor::line_edit::{FieldEvent, LineField};
use oxideterm_gpui_shell::palette::model::{
    PaletteItem, PaletteSection, RankedItem, rank_palette_section,
};
use oxideterm_gpui_shell::palette::{
    CommandPaletteView, PaletteContent, PaletteFrame, PaletteModel, PaletteProvider, ShellPalette,
    ShellPaletteRequest, key_request,
};
use oxideterm_gpui_ui::icons::LucideIcon;
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;

use crate::navigation::{MIN_TOUCH_TARGET, MobileTab};

/// 面板能触发的动作。每一项都对应壳里真实存在的页面或开关。
#[derive(Clone)]
pub enum MobilePaletteAction {
    /// 回到当前 Tab 的上一页。
    GoBack,
    /// 切到指定 Tab 的根页面。
    OpenTab(MobileTab),
    /// 打开应用锁设置。
    OpenAppLock,
    /// 打开只读审计。
    OpenAudit,
    /// 打开或关闭 AI 抽屉。
    ToggleAi,
    /// 当前会话的 SFTP / 端口转发 / 快捷命令入口。
    OpenSftp,
    OpenForwards,
    OpenQuickCommands,
    /// 会话内窗格操作：左右/上下分屏与关闭当前窗格。
    SplitHorizontal,
    SplitVertical,
    ClosePane,
}

/// 面板没有异步数据源，所有命令都是同步的，因此没有待取消的任务。
pub struct MobilePaletteProvider;

impl PaletteProvider for MobilePaletteProvider {
    fn cancel_pending(&mut self) {}
}

type MobilePaletteModel = PaletteModel<MobilePaletteProvider>;

/// 面板自持的状态：模型、视图与查询输入。
///
/// 查询输入用 `LineField`（无边框、非掩码），由它处理焦点、选区与输入法组字；
/// 面板只把字段内容同步给模型做过滤。
pub struct MobilePalette {
    model: Entity<MobilePaletteModel>,
    view: Entity<ShellPalette<MobilePaletteAction>>,
    query: Entity<LineField>,
    tokens: ThemeTokens,
    i18n: I18n,
    /// 当前是否停留在会话页：决定文件、转发与快捷命令是否列出。
    in_session: bool,
    _query_events: Subscription,
}

impl MobilePalette {
    pub fn new(
        tokens: ThemeTokens,
        i18n: I18n,
        dispatch: Rc<dyn Fn(MobilePaletteAction, &mut Window, &mut App)>,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = cx.new(|_| PaletteModel::new(MobilePaletteProvider));
        let query = cx.new(|cx| LineField::new(tokens, String::new(), true, cx));

        let view_owner = cx.weak_entity();
        let request_owner = view_owner.clone();
        let model_for_view = model.clone();
        let view = cx.new(|cx| {
            ShellPalette::new(
                &model_for_view,
                move |window, cx| {
                    view_owner
                        .read_with(cx, |palette, cx| palette.frame(window, cx))
                        .ok()
                        .flatten()
                },
                Rc::new(move |request, window, cx| {
                    let dispatch = dispatch.clone();
                    let _ = request_owner.update(cx, |palette, cx| {
                        palette.request(request, dispatch, window, cx)
                    });
                }),
                cx,
            )
        });

        let query_events = cx.subscribe(&query, |palette, _, event: &FieldEvent, cx| match event {
            FieldEvent::Changed => palette.sync_query(cx),
            FieldEvent::Submit => palette.execute_selected(cx),
            FieldEvent::Cancel => palette.close(cx),
        });

        Self {
            model,
            view,
            query,
            tokens,
            i18n,
            in_session: false,
            _query_events: query_events,
        }
    }

    /// 会话页进出时由根视图同步；命令表据此增减会话内入口。
    pub fn set_in_session(&mut self, in_session: bool, cx: &mut Context<Self>) {
        if self.in_session != in_session {
            self.in_session = in_session;
            cx.notify();
        }
    }

    pub fn set_environment(&mut self, tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    pub fn is_open(&self, cx: &App) -> bool {
        self.model.read(cx).is_open()
    }

    /// 打开面板并重置查询：上一次的过滤词不应留到下一次。
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |field, cx| field.reset("", false, cx));
        self.model
            .update(cx, |model, cx| model.open_content(PaletteContent::Commands, cx));
        window.focus(&self.query.read(cx).focus_handle(cx), cx);
        cx.notify();
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open(cx) {
            self.close(cx);
        } else {
            self.open(window, cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.close(cx));
        cx.notify();
    }

    fn sync_query(&mut self, cx: &mut Context<Self>) {
        let text = self.query.read(cx).text().to_owned();
        self.model.update(cx, |model, cx| {
            let len = model.query().encode_utf16().count();
            model.replace_query_utf16(Some(0..len), &text, cx);
        });
    }

    fn execute_selected(&mut self, cx: &mut Context<Self>) {
        let items = self.ranked_items(cx);
        let selected = self.model.read(cx).selected_index();
        if let Some(index) = selected.and_then(|selected| items.get(selected)) {
            let id = index.item.id.clone();
            self.model.update(cx, |_, cx| {
                cx.emit(ShellPaletteRequest::Execute(id));
            });
        }
    }

    fn request(
        &mut self,
        request: ShellPaletteRequest,
        dispatch: Rc<dyn Fn(MobilePaletteAction, &mut Window, &mut App)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match request {
            ShellPaletteRequest::Execute(id) => {
                if let Some(action) = self
                    .commands(cx)
                    .into_iter()
                    .find(|item| item.id == id)
                    .map(|item| item.action)
                {
                    self.close(cx);
                    dispatch(action, window, cx);
                }
            }
            ShellPaletteRequest::Close => self.close(cx),
            ShellPaletteRequest::Select(index) => {
                self.model
                    .update(cx, |model, cx| model.set_selected_index(Some(index), cx));
                let items = self.ranked_items(cx);
                self.model.read(cx).reveal_selection(&items);
            }
            ShellPaletteRequest::QueryChanged(text) => {
                // 键盘直接输入走这里；同时回写字段，保持显示与模型一致。
                self.query
                    .update(cx, |field, cx| field.reset(&text, false, cx));
                self.model.update(cx, |model, cx| {
                    let len = model.query().encode_utf16().count();
                    model.replace_query_utf16(Some(0..len), &text, cx);
                });
                cx.notify();
            }
        }
    }

    /// 硬件键盘导航：输入字段会吞掉方向键，因此在 capture 阶段先取走。
    ///
    /// 返回 `true` 表示按键已由面板消费。
    pub fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let items = self.ranked_items(cx);
        let model = self.model.read(cx);
        let Some(request) = key_request(
            &event.keystroke,
            model.query(),
            model.selected_index(),
            || items.clone(),
        ) else {
            return false;
        };
        drop(model);
        // 查询文本的编辑仍归输入字段：只把导航与确认键转成模型操作。
        match request {
            ShellPaletteRequest::QueryChanged(_) => return false,
            other => self.request(other, Rc::new(|_, _, _| {}), window, cx),
        }
        true
    }

    /// 命令表：只列移动端真实存在的入口。
    fn commands(&self, _cx: &App) -> Vec<PaletteItem<MobilePaletteAction>> {
        let mut items = vec![
            command(
                "mobile:go-back",
                &self.i18n,
                "command_palette.cmd_go_back",
                LucideIcon::ChevronLeft,
                MobilePaletteAction::GoBack,
            ),
            command(
                "mobile:connections",
                &self.i18n,
                "sidebar.tab_scope.connections",
                LucideIcon::FolderOpen,
                MobilePaletteAction::OpenTab(MobileTab::Connections),
            ),
            command(
                "mobile:sessions",
                &self.i18n,
                "sidebar.panels.sessions",
                LucideIcon::Terminal,
                MobilePaletteAction::OpenTab(MobileTab::Sessions),
            ),
            command(
                "mobile:settings",
                &self.i18n,
                "sidebar.panels.settings",
                LucideIcon::Settings,
                MobilePaletteAction::OpenTab(MobileTab::Me),
            ),
            command(
                "mobile:app-lock",
                &self.i18n,
                "settings_view.general.app_lock_title",
                LucideIcon::Lock,
                MobilePaletteAction::OpenAppLock,
            ),
            command(
                "mobile:audit",
                &self.i18n,
                "event_log.audit.title",
                LucideIcon::History,
                MobilePaletteAction::OpenAudit,
            ),
            command(
                "mobile:ai",
                &self.i18n,
                "sidebar.panels.ai",
                LucideIcon::Sparkles,
                MobilePaletteAction::ToggleAi,
            ),
        ];
        if self.in_session {
            items.extend([
                command(
                    "mobile:sftp",
                    &self.i18n,
                    "sidebar.panels.sftp",
                    LucideIcon::Folder,
                    MobilePaletteAction::OpenSftp,
                ),
                command(
                    "mobile:forwards",
                    &self.i18n,
                    "sidebar.panels.forwards",
                    LucideIcon::Network,
                    MobilePaletteAction::OpenForwards,
                ),
                command(
                    "mobile:quick-commands",
                    &self.i18n,
                    "terminal.quick_commands.title",
                    LucideIcon::Zap,
                    MobilePaletteAction::OpenQuickCommands,
                ),
                command(
                    "mobile:split-horizontal",
                    &self.i18n,
                    "menu.terminal.split_horizontal",
                    LucideIcon::SplitSquareHorizontal,
                    MobilePaletteAction::SplitHorizontal,
                ),
                command(
                    "mobile:split-vertical",
                    &self.i18n,
                    "menu.terminal.split_vertical",
                    LucideIcon::SplitSquareVertical,
                    MobilePaletteAction::SplitVertical,
                ),
                command(
                    "mobile:close-pane",
                    &self.i18n,
                    "menu.terminal.close_pane",
                    LucideIcon::X,
                    MobilePaletteAction::ClosePane,
                ),
            ]);
        }
        items
    }

    fn ranked_items(&self, cx: &App) -> Vec<RankedItem<MobilePaletteAction>> {
        let query = self.model.read(cx).query().to_owned();
        rank_palette_section(self.commands(cx), &query)
    }

    /// 帧只读状态：渲染闭包拿到的是 `&App`，不能在这里触发通知。
    fn frame(
        &self,
        _window: &Window,
        cx: &App,
    ) -> Option<PaletteFrame<MobilePaletteAction>> {
        let model = self.model.read(cx);
        if !model.is_open() {
            return None;
        }
        let palette: CommandPaletteView = model.view();
        let selected = model.selected_index();
        Some(PaletteFrame {
            tokens: self.tokens,
            i18n: self.i18n.clone(),
            mono_font: SharedString::from(self.tokens.metrics.markdown_code_font_family),
            palette,
            ranked_items: self.ranked_items(cx),
            selected,
            preview_selected: false,
            // 移动端没有标题栏；顶部安全区由面板自己的外边距让出。
            titlebar_height: 0.0,
            scope_counts: None,
            input: self.query.clone().into_any_element(),
        })
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.read(cx).focus_handle(cx)
    }
}

fn command(
    id: &str,
    i18n: &I18n,
    label_key: &str,
    icon: LucideIcon,
    action: MobilePaletteAction,
) -> PaletteItem<MobilePaletteAction> {
    let label = i18n.t(label_key);
    PaletteItem {
        id: id.to_owned(),
        value: label.clone(),
        label,
        section: PaletteSection::Commands,
        icon,
        detail: None,
        shortcut: None,
        count: None,
        active: false,
        disabled: false,
        action,
    }
}

impl Render for MobilePalette {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.view.clone().into_any_element()
    }
}

/// 面板入口按钮：紧凑宽度没有硬件键盘，从导航栏进入。
pub fn palette_entry(
    tokens: &ThemeTokens,
    i18n: &I18n,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = i18n.t("command_palette.title");
    div()
        .id("mobile-palette-entry")
        .flex_none()
        .min_w(px(MIN_TOUCH_TARGET))
        .h(px(MIN_TOUCH_TARGET))
        .flex()
        .items_center()
        .justify_center()
        .role(gpui::Role::Button)
        .aria_label(label)
        .on_click(on_click)
        .child(
            svg()
                .path(LucideIcon::Search.path())
                .size(px(22.0))
                .text_color(rgb(tokens.ui.accent)),
        )
        .into_any_element()
}
