//! 根视图：持有导航状态，按布局模式渲染紧凑壳（底部 Tab + 单列导航栈）或常规壳（侧栏 + 标签页 + 主区域）。
//!
//! 布局每帧按窗口尺寸重算，但导航状态与布局无关，因此旋转、分屏或 Slide Over
//! 造成 Compact / Regular 互切时，当前 Tab 与各栈内容都原样保留。

use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, BackGestureEvent, BackGesturePhase, ClickEvent, Context, Entity, FocusHandle,
    IntoElement, Render, SharedString, Window, WindowAppearance, div, prelude::*, px, rgb, svg,
};
use oxideterm_connections::ConnectionStore;
use oxideterm_gpui_connections::{
    PortableCatalogData, PortableCatalogEvent, PortableCatalogView,
    session_manager::{SessionManagerOpenTarget, saved_session_manager_items},
    views::ConnectionsEnvironment,
};
use oxideterm_gpui_terminal::TerminalPaneEvent;
use oxideterm_gpui_settings_view::surface::{
    PortableSettingsChanged, PortableSettingsSurface,
};
use oxideterm_gpui_shell::{
    ContextSidebarPanel, RailElements, RailSide, RailState, ShellContent, ShellEnvironment,
    ShellFrameSlots, ShellHost, ShellRequest, SidebarSection, WorkspaceRails, WorkspaceShell,
    activity_rail, overlays::OverlayStack, shortcuts::workspace_definitions,
    tabs::{
        TabLayout,
        geometry::{TabStripItemKind, TabStripState},
        strip::{MeasuredTabStrip, ShellTabRequest, TabStripFrame, TabVisual},
    },
};
use oxideterm_gpui_ui::icons::LucideIcon;
use oxideterm_i18n::I18n;
use oxideterm_settings::SettingsStore;
use oxideterm_ssh::{ConnectionPoolConfig, SshConnectionRegistry};
use oxideterm_theme::ThemeTokens;
use oxideterm_workspace::{Tab, TabKind, TabTitleSource};

use crate::{
    layout::LayoutMode,
    navigation::{
        MIN_TOUCH_TARGET, MobileRoute, MobileShellState, MobileTab, compact_bottom_bar,
        compact_top_bar,
    },
    session::{MobileSession, touch_toolbar},
};

/// 常规布局的左栏宽度：移动端没有持久化的侧栏宽度，取足以放下连接树与设置列表的中间值。
const REGULAR_SIDEBAR_WIDTH: f32 = 300.0;

/// 连接列表与 SSH 会话共用同一份默认数据目录；路径规则沿用桌面端。
fn connections_path() -> PathBuf {
    oxideterm_settings::default_settings_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("connections.json")
}

/// 返回手势：只有平台判定为 `Committed` 才出栈；`Started` / `Progressed` 由
/// `on_back_gesture` 自身认领（prevent_default + stop_propagation），这里不改状态。
fn handle_back_gesture(
    root: &mut RootView,
    event: &BackGestureEvent,
    _window: &mut Window,
    cx: &mut Context<RootView>,
) {
    if event.phase == BackGesturePhase::Committed && root.shell.navigation_mut().go_back() {
        cx.notify();
    }
}

fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

fn section_for_tab(tab: MobileTab) -> SidebarSection {
    match tab {
        MobileTab::Connections => SidebarSection::Connections,
        MobileTab::Sessions => SidebarSection::Sessions,
        MobileTab::Me => SidebarSection::Settings,
    }
}

fn tab_for_section(section: SidebarSection) -> MobileTab {
    match section {
        SidebarSection::Connections => MobileTab::Connections,
        SidebarSection::Settings => MobileTab::Me,
        _ => MobileTab::Sessions,
    }
}

/// 常规布局标签页对应的主页面种类，与紧凑布局的三个 Tab 一一对应。
fn kind_for_tab(tab: MobileTab) -> TabKind {
    match tab {
        MobileTab::Connections => TabKind::SessionManager,
        MobileTab::Sessions => TabKind::Workspace,
        MobileTab::Me => TabKind::Settings,
    }
}

fn tab_for_kind(kind: &TabKind) -> MobileTab {
    match kind {
        TabKind::SessionManager => MobileTab::Connections,
        TabKind::Settings => MobileTab::Me,
        _ => MobileTab::Sessions,
    }
}

fn regular_tab_kinds() -> [(TabKind, &'static str); 3] {
    [
        (TabKind::SessionManager, "sidebar.tab_scope.connections"),
        (TabKind::Workspace, "sidebar.panels.sessions"),
        (TabKind::Settings, "sidebar.panels.settings"),
    ]
}

pub struct RootView {
    shell: MobileShellState,
    tokens: ThemeTokens,
    i18n: I18n,
    /// 当前配色对应的系统外观；外观切换不会经过设置页事件，渲染时据此比对。
    dark: bool,
    focus: FocusHandle,
    /// 连接列表页面：从默认位置的连接存储读取真实数据，不另建存取路径。
    catalog: Entity<PortableCatalogView>,
    /// SSH 会话持有的已保存连接；连接页面与会话构造共用这一份。
    connection_store: ConnectionStore,
    /// 连接的物理生命周期由注册表持有，页面只登记终端消费者。
    ssh_registry: SshConnectionRegistry,
    /// SSH 后台任务的所有者；随应用存活，不在会话关闭时销毁。
    runtime: Arc<tokio::runtime::Runtime>,
    /// 当前打开的单窗格会话；阶段 8 之前 iPad 也只保留一个。
    active_session: Option<MobileSession>,
    /// 设置页面：同时提供主题令牌与语言，是本视图的配色来源。
    settings: Entity<PortableSettingsSurface>,
    /// 常规布局的标签页集合，每个移动端 Tab 对应一个页面。
    tabs: TabLayout,
    rails: WorkspaceRails,
    strip: Entity<MeasuredTabStrip>,
    /// 常规布局的框架实体；`WorkspaceShell` 只负责排布，内容由本视图每帧填入。
    frame: Entity<WorkspaceShell>,
    /// 框架内容槽：`WorkspaceShell` 的渲染闭包无法拿到 `Context<RootView>`，
    /// 因此在 `RootView::render` 里构建好 `ShellContent` 后放入，由框架取出消费。
    frame_content: Rc<RefCell<Option<ShellContent>>>,
}

impl RootView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // 存储损坏时退回默认配置，避免首启动坏文件阻断整个界面。
        let persisted = SettingsStore::load_default()
            .map(|store| store.settings().clone())
            .unwrap_or_default();
        let connection_store =
            ConnectionStore::load_read_only(connections_path()).unwrap_or_else(|_| {
                ConnectionStore::load_read_only(connections_path().with_extension("missing"))
                    .expect("empty connection store")
            });
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("failed to build the mobile SSH runtime"),
        );
        let ssh_registry = SshConnectionRegistry::new(ConnectionPoolConfig::default());
        ssh_registry.set_task_runtime(runtime.handle().clone());
        let settings = cx.new(|cx| {
            PortableSettingsSurface::new(persisted, workspace_definitions(), cx)
        });
        let dark = is_dark(cx.window_appearance());
        let (tokens, i18n) = settings.read(cx).environment(dark, cx);
        let catalog_data = PortableCatalogData {
            items: saved_session_manager_items(&connection_store, Vec::new())
                .into_iter()
                .map(Into::into)
                .collect(),
            groups: Vec::new(),
            tunnel_status: Default::default(),
        };
        let catalog = cx.new(|cx| {
            PortableCatalogView::new(
                catalog_data,
                ConnectionsEnvironment {
                    tokens,
                    i18n: i18n.clone(),
                },
                cx,
            )
        });
        // 设置被修改时同步主题与语言，并刷新连接页的环境，避免两页显示不同主题。
        cx.subscribe(&settings, |root, _, _: &PortableSettingsChanged, cx| {
            let dark = is_dark(cx.window_appearance());
            root.sync_environment(dark, cx);
            cx.notify();
        })
        .detach();
        // 连接行的 Connect 事件直接打开真实 SSH 会话，不另建连接存取路径。
        cx.subscribe_in(&catalog, window, |root, _, event, window, cx| {
            if let PortableCatalogEvent::Connect { target, open_sftp } = event {
                if *open_sftp {
                    return;
                }
                let SessionManagerOpenTarget::Connection(id) = target else {
                    return;
                };
                let settings = root.settings.read(cx).settings(cx).clone();
                let session = MobileSession::try_open(
                    id,
                    &root.connection_store,
                    &settings,
                    &root.ssh_registry,
                    root.runtime.clone(),
                    root.tokens,
                    window,
                    cx,
                );
                if let Some(session) = session {
                    let title = session.title.clone();
                    let pane = session.pane.clone();
                    cx.subscribe_in(&pane, window, |root, _, event, _, cx| {
                        if matches!(event, TerminalPaneEvent::Exited { .. }) {
                            if root.shell.navigation_mut().go_back() {
                                root.active_session = None;
                                cx.notify();
                            }
                        }
                    })
                    .detach();
                    root.active_session = Some(session);
                    root.shell.navigation_mut().push(MobileRoute::Session {
                        connection_id: id.clone(),
                        title,
                    });
                    cx.notify();
                }
            }
        })
        .detach();

        let mut tabs: TabLayout = TabLayout::default();
        for (kind, title_key) in regular_tab_kinds() {
            let id = tabs.alloc_tab_id();
            tabs.insert_tab(Tab {
                id,
                kind,
                title: i18n.t(title_key),
                title_source: TabTitleSource::I18nKey(title_key),
                root_pane: None,
                active_pane_id: None,
            });
        }
        let first = tabs.tabs().first().map(|tab| tab.id);
        let _ = tabs.select_main_tab(first);

        let strip_owner = cx.weak_entity();
        let dispatch_owner = strip_owner.clone();
        let strip = cx.new(|_| {
            MeasuredTabStrip::new(
                move |state, window, cx| {
                    strip_owner
                        .read_with(cx, |root, _| root.strip_frame(state, window))
                        .ok()
                        .flatten()
                },
                move |request, _, cx| {
                    let _ = dispatch_owner.update(cx, |root, cx| root.tab_request(request, cx));
                },
            )
        });

        let rails = WorkspaceRails::new(
            RailState::new(RailSide::Left, REGULAR_SIDEBAR_WIDTH, false, true, &tokens),
            RailState::new(RailSide::Right, 0.0, true, false, &tokens),
            SidebarSection::Connections,
            ContextSidebarPanel::HostTools,
        );
        let focus = cx.focus_handle();
        let frame_content = Rc::new(RefCell::new(None));
        let frame_slot = frame_content.clone();
        // 框架实体至少被渲染一次，但内容槽只在本视图渲染时填入：兜底元素保留背景色，
        // 避免框架单独失效时整屏闪白。
        let frame_background = rgb(tokens.ui.bg);
        let frame = cx.new(|_| {
            WorkspaceShell::new(focus.clone(), move |_, _| {
                frame_slot.borrow_mut().take().unwrap_or_else(|| {
                    ShellContent::Exclusive(
                        div()
                            .size_full()
                            .bg(frame_background)
                            .into_any_element(),
                    )
                })
            })
        });

        Self {
            shell: MobileShellState::new(),
            tokens,
            i18n,
            dark,
            focus,
            catalog,
            connection_store,
            ssh_registry,
            runtime,
            active_session: None,
            settings,
            tabs,
            rails,
            strip,
            frame,
            frame_content,
        }
    }

    /// 从设置页重新读取主题与语言，并同步给连接页：两页必须使用同一份令牌。
    fn sync_environment(&mut self, dark: bool, cx: &mut Context<Self>) {
        let (tokens, i18n) = self.settings.read(cx).environment(dark, cx);
        self.dark = dark;
        self.tokens = tokens;
        self.i18n = i18n.clone();
        self.catalog.update(cx, |catalog, cx| {
            catalog.set_environment(ConnectionsEnvironment { tokens, i18n }, cx);
        });
    }

    /// 切换主导航；紧凑与常规布局共用同一份选择，旋转时不会回到默认 Tab。
    fn activate_tab(&mut self, tab: MobileTab, cx: &mut Context<Self>) {
        self.shell.navigation_mut().select(tab);
        self.rails.section = section_for_tab(tab);
        self.select_regular_tab(kind_for_tab(tab));
        cx.notify();
    }

    fn select_regular_tab(&mut self, kind: TabKind) {
        if let Some(id) = self
            .tabs
            .tabs()
            .iter()
            .find(|tab| tab.kind == kind)
            .map(|tab| tab.id)
        {
            let _ = self.tabs.select_main_tab(Some(id));
        }
    }

    /// 会话 Tab 的根页面：阶段 5 接入终端会话后才会有真实内容。
    fn sessions_empty(&self) -> AnyElement {
        oxideterm_gpui_ui::empty_state(
            &self.tokens,
            svg()
                .path(LucideIcon::Terminal.path())
                .size(px(24.0))
                .text_color(rgb(self.tokens.ui.accent)),
            self.i18n.t("sidebar.panels.sessions"),
            Some(self.i18n.t("sidebar.panels.no_active_sessions")),
            None,
        )
        .size_full()
        .into_any_element()
    }

    /// 会话页：终端占据安全区上方剩余高度，软键盘与工具栏从底部扣减。
    fn session_page(&self, session: &MobileSession) -> AnyElement {
        use gpui::{ElementId, IntoElement, div, prelude::*, px};
        div()
            .id(ElementId::Name(format!("mobile-terminal-{}", session.connection_id).into()))
            .w_full()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(session.pane.clone())
            .into_any_element()
    }

    pub(crate) fn active_session(&self) -> Option<&MobileSession> {
        self.active_session.as_ref()
    }

    /// 一个路由对应的真实页面；阶段 6 / 7 再补详情与应用锁。
    fn page(&self, route: &MobileRoute) -> AnyElement {
        match route {
            MobileRoute::ConnectionsCatalog => self.catalog.clone().into_any_element(),
            MobileRoute::SessionsList => self.sessions_empty(),
            MobileRoute::SettingsSurface => self.settings.clone().into_any_element(),
            MobileRoute::Session { connection_id, .. } => self
                .active_session
                .as_ref()
                .filter(|session| session.connection_id == *connection_id)
                .map(|session| self.session_page(session))
                .unwrap_or_else(|| self.sessions_empty()),
            // 以下二级路由的视图在后续小任务接入；当前回落到各自来源页面，
            // 不绘制临时占位内容，也不把桌面模态带进单列导航栈。
            MobileRoute::ConnectionDetail(_) => self.catalog.clone().into_any_element(),
            MobileRoute::SftpFiles(_) | MobileRoute::Forwards(_) => self
                .active_session
                .as_ref()
                .map(|session| self.session_page(session))
                .unwrap_or_else(|| self.sessions_empty()),
            MobileRoute::QuickCommands => self
                .active_session
                .as_ref()
                .map(|session| self.session_page(session))
                .unwrap_or_else(|| self.sessions_empty()),
            MobileRoute::Audit => self.settings.clone().into_any_element(),
        }
    }

    fn page_for_kind(&self, kind: &TabKind) -> AnyElement {
        match kind {
            TabKind::SessionManager => self.catalog.clone().into_any_element(),
            TabKind::Settings => self.settings.clone().into_any_element(),
            TabKind::Workspace => self.page(self.shell.navigation().top()),
            _ => self.sessions_empty(),
        }
    }

    /// 顶部标题栏文案：详情页优先显示连接名，其余用路由的兜底键。
    fn route_title(&self) -> SharedString {
        let route = self.shell.navigation().top();
        match route {
            MobileRoute::ConnectionDetail(id) => SharedString::from(id.clone()),
            MobileRoute::Session { title, .. } => SharedString::from(title.clone()),
            _ => SharedString::from(self.i18n.t(route.title_key())),
        }
    }

    fn environment(&self) -> ShellEnvironment {
        ShellEnvironment {
            tokens: self.tokens,
            i18n: self.i18n.clone(),
            zen_mode: false,
            chrome_locked: false,
            chrome_background: rgb(self.tokens.ui.shell_bg()),
            divider: rgb(self.tokens.ui.divider),
            left_divider: rgb(self.tokens.ui.divider),
        }
    }

    fn compact(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let insets = window.insets();
        let safe_top = f32::from(insets.safe_area.top);
        let safe_bottom = f32::from(insets.safe_area.bottom);
        // 键盘高度由底部 Tab 栏让出，底部栏本身连同工具栏高于键盘。
        let ime_bottom = f32::from(insets.ime.bottom);
        let depth = self.shell.navigation().depth();
        let back_label = (depth > 1).then(|| {
            let key = self
                .shell
                .navigation()
                .previous()
                .map_or("sidebar.tab_scope.connections", MobileRoute::title_key);
            SharedString::from(self.i18n.t(key))
        });
        let title = self.route_title();
        let top = compact_top_bar(
            &self.tokens,
            &self.i18n,
            title,
            back_label,
            safe_top,
            cx.listener(|root, _: &ClickEvent, _, cx| {
                if root.shell.navigation_mut().go_back() {
                    cx.notify();
                }
            }),
        );
        // 根页面不挂手势监听，系统返回手势保持可用；栈深大于 1 时才在最外层认领。
        // 页面区域必须撑满剩余空间：子页面自带 size_full，不撑满会塌成内容高度。
        let page = div()
            .id("mobile-compact-body")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .flex()
            .flex_col()
            .when(depth > 1, |body| {
                body.on_back_gesture(cx.listener(handle_back_gesture))
            })
            .child(self.page(self.shell.navigation().top()));
        let in_session = matches!(
            self.shell.navigation().top(),
            MobileRoute::Session { .. }
        );
        let page = if in_session {
            page.child(touch_toolbar(&self.i18n, self.tokens, cx))
        } else {
            page
        };
        let active = self.shell.navigation().active_tab();
        let owner = cx.weak_entity();
        let bottom = compact_bottom_bar(
            &self.tokens,
            &self.i18n,
            active,
            safe_bottom + ime_bottom,
            move |tab, _event, _, cx| {
                let _ = owner.update(cx, |root, cx| root.activate_tab(tab, cx));
            },
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(self.tokens.ui.bg))
            .text_color(rgb(self.tokens.ui.text))
            .child(top)
            .child(page)
            .child(bottom)
            .into_any_element()
    }

    fn regular(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // 常规布局直接复用 shell 的框架：底部 Tab 不出现，导航来自侧栏与标签页。
        // 窗口是边到边绘制的，常规布局同样要避开安全区；平板左右安全区恒为 0，只补上下。
        let insets = window.insets();
        let environment = self.environment();
        let top = self.tokens.metrics.titlebar_height;
        let collapsed = self.rails.left.collapsed();
        let panel = Some(self.section_list(cx));
        let left_panel = self
            .rails
            .left
            .present(panel, !collapsed, &environment, top, cx);
        let left_rail = activity_rail(
            RailSide::Left,
            !collapsed,
            self.rail_sections(cx),
            &environment,
            cx,
        );
        let content = ShellFrameSlots {
            environment,
            // 触摸目标不依赖键盘导航，但仍跟踪焦点句柄，便于后续阶段接入输入。
            root: div()
                .id("mobile-regular-root")
                .track_focus(&self.focus)
                .font_family(self.tokens.metrics.font_family)
                .text_color(rgb(self.tokens.ui.text))
                .bg(rgb(self.tokens.ui.bg))
                .pt(insets.safe_area.top)
                .pb(px(f32::from(insets.safe_area.bottom).max(f32::from(insets.ime.bottom)))),
            background: None,
            title_row: None,
            left_rail: Some(left_rail),
            left_panel,
            tab_bar: Some(self.strip.clone().into_any_element()),
            center: div()
                .size_full()
                .flex()
                .flex_col()
                .child(self.page_for_kind(&self.active_kind()))
                .when(
                    matches!(
                        self.shell.navigation().top(),
                        MobileRoute::Session { .. }
                    ),
                    |center| center.child(touch_toolbar(&self.i18n, self.tokens, cx)),
                )
                .into_any_element(),
            right_panel: RailElements::default(),
            right_rail: None,
            overlays: OverlayStack::default(),
        };
        *self.frame_content.borrow_mut() = Some(ShellContent::Frame(content));
        self.frame.clone().into_any_element()
    }

    fn active_kind(&self) -> TabKind {
        self.tabs
            .active_tab()
            .map(|tab| tab.kind.clone())
            .unwrap_or(TabKind::Workspace)
    }

    /// 常规布局侧栏中的导航列表：三行 44pt 触屏目标，对应紧凑布局的三个 Tab。
    fn section_list(&self, cx: &Context<Self>) -> AnyElement {
        let mut list = div()
            .id("mobile-regular-sections")
            .w_full()
            .flex()
            .flex_col()
            .py(px(8.0));
        for tab in MobileTab::ALL {
            let selected = self.shell.navigation().active_tab() == tab;
            let color = if selected {
                self.tokens.ui.accent
            } else {
                self.tokens.ui.text_muted
            };
            list = list.child(
                div()
                    .id(gpui::ElementId::Name(
                        format!("mobile-section-{:?}", tab).into(),
                    ))
                    .w_full()
                    .min_h(px(MIN_TOUCH_TARGET))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .when(selected, |row| row.bg(rgb(self.tokens.ui.nav_selected)))
                    .text_color(rgb(color))
                    .on_click(cx.listener(move |root, _: &ClickEvent, _, cx| {
                        root.activate_tab(tab, cx)
                    }))
                    .child(
                        svg()
                            .path(tab.icon().path())
                            .size(px(20.0))
                            .text_color(rgb(color)),
                    )
                    .child(
                        div()
                            .text_size(px(15.0))
                            .child(self.i18n.t(tab.label_key())),
                    ),
            );
        }
        list.into_any_element()
    }

    /// 活动栏里的主导航按钮：只有按下即触发，不设置悬停或指针样式。
    fn rail_sections(&self, cx: &Context<Self>) -> gpui::Div {
        let mut body = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(8.0));
        for tab in MobileTab::ALL {
            let selected = self.shell.navigation().active_tab() == tab;
            let color = if selected {
                self.tokens.ui.accent
            } else {
                self.tokens.ui.text_muted
            };
            body = body.child(
                div()
                    .id(gpui::ElementId::Name(
                        format!("mobile-rail-{:?}", tab).into(),
                    ))
                    .w_full()
                    .h(px(MIN_TOUCH_TARGET))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selected, |row| row.bg(rgb(self.tokens.ui.bg_active)))
                    .on_click(cx.listener(move |root, _: &ClickEvent, _, cx| {
                        root.activate_tab(tab, cx)
                    }))
                    .child(
                        svg()
                            .path(tab.icon().path())
                            .size(px(22.0))
                            .text_color(rgb(color)),
                    ),
            );
        }
        body
    }

    fn strip_frame(&self, state: &TabStripState, window: &Window) -> Option<TabStripFrame> {
        let tokens = self.tokens;
        let ui_font = SharedString::from(tokens.metrics.font_family);
        let layout = state.layout(
            self.tabs.main_tabs().map(|(_, tab)| {
                (
                    tab.id,
                    state.natural_width(
                        &tab.title,
                        tokens.metrics.tab_close_button_size,
                        ui_font.clone(),
                        &tokens,
                        window,
                    ),
                )
            }),
            None,
            &tokens,
            web_time::Instant::now(),
        );
        let active = self.tabs.active_tab_id();
        let visual = |title: String, kind: &TabKind, is_active: bool| TabVisual {
            title,
            icon: svg()
                .path(oxideterm_gpui_shell::chrome::tab_icon(kind).path())
                .text_color(TabVisual::color(&tokens, is_active, false, false))
                .size(px(tokens.metrics.tab_icon_size))
                .into_any_element(),
            status: None,
            bell: false,
            unread: false,
            closeable: false,
            draggable: false,
            detachable: false,
        };
        let visuals = layout
            .items
            .iter()
            .map(|item| match item.kind {
                TabStripItemKind::Exiting(index) => {
                    let exiting = &state.exiting_tabs[index];
                    visual(exiting.title.clone(), &exiting.kind, exiting.was_active)
                }
                _ => {
                    let tab = self.tabs.tab_by_id(item.tab_id).expect("measured tab");
                    visual(tab.title.clone(), &tab.kind, active == Some(tab.id))
                }
            })
            .collect();
        Some(TabStripFrame {
            tokens,
            layout,
            visuals,
            active,
            supports_detach: false,
            background: rgb(tokens.ui.shell_bg()),
            divider: rgb(tokens.ui.divider),
            active_background: rgb(tokens.ui.shell_active_tab_bg()),
            idle_background: rgb(tokens.ui.shell_bg()),
            translucent: false,
            leading_margin: 0.,
            filler: None,
            quick_actions: None,
            quick_actions_width: 0.,
            new_tab_label: None,
        })
    }

    fn tab_request(&mut self, request: ShellTabRequest, cx: &mut Context<Self>) {
        // 本阶段标签页就是三个移动端主页，不提供新建、关闭与拖拽。
        if let ShellTabRequest::Select(id) = request {
            let _ = self.tabs.select_main_tab(Some(id));
            let tab = tab_for_kind(&self.active_kind());
            self.shell.navigation_mut().select(tab);
            self.rails.section = section_for_tab(tab);
            cx.notify();
        }
    }
}

impl ShellHost for RootView {
    fn request(&mut self, request: ShellRequest, window: &mut Window, cx: &mut Context<Self>) {
        match request {
            ShellRequest::Toggle(side) => {
                let collapsed = !self.rails.rail_mut(side).collapsed();
                self.rails
                    .rail_mut(side)
                    .set_collapsed(collapsed, &self.tokens);
            }
            ShellRequest::Select(section) => {
                // 侧栏选中的页面决定主导航；移动端只有三个主页面，其余分区归入会话。
                self.activate_tab(tab_for_section(section), cx);
                return;
            }
            ShellRequest::BeginResize(side, _) => {
                let rail = self.rails.rail_mut(side);
                rail.begin_resize(rail.width(), &self.tokens);
            }
            ShellRequest::DragResize(x) => {
                if let Some(side) = self.rails.resizing_side() {
                    let width = side.width_at(
                        x.into(),
                        window.viewport_size().width.into(),
                        self.tokens.metrics.activity_bar_width,
                    );
                    self.rails
                        .rail_mut(side)
                        .set_width(width, true, &self.tokens);
                }
            }
            ShellRequest::EndResize => {
                if let Some(side) = self.rails.resizing_side() {
                    self.rails.rail_mut(side).end_resize();
                }
            }
            _ => {}
        }
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 每帧按当前可用尺寸重算：旋转、分屏与 Slide Over 都会改变它。
        self.shell.apply_viewport(window.viewport_size());
        // 系统外观可能在两次设置事件之间变化，渲染时补一次同步。
        let dark = is_dark(window.appearance());
        if dark != self.dark {
            self.sync_environment(dark, cx);
        }
        match self.shell.layout() {
            LayoutMode::Compact => self.compact(window, cx),
            LayoutMode::Regular => self.regular(window, cx),
        }
    }
}
