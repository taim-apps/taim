//! 根视图：持有导航状态，按布局模式渲染紧凑壳（底部 Tab + 单列导航栈）或常规壳（侧栏 + 标签页 + 主区域）。
//!
//! 布局每帧按窗口尺寸重算，但导航状态与布局无关，因此旋转、分屏或 Slide Over
//! 造成 Compact / Regular 互切时，当前 Tab 与各栈内容都原样保留。

use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Entity,
    FocusHandle, IntoElement, KeyDownEvent, ParentElement, PathPromptOptions, Render,
    SharedString, Styled, Subscription, Window, WindowAppearance, div, prelude::*, px, rgb,
    svg,
};
use oxideterm_connections::ConnectionStore;
use oxideterm_gpui_ai::conversation::context::build_single_terminal_context;
use oxideterm_gpui_connections::{
    NewConnectionField, NewConnectionForm, PortableCatalogData, PortableCatalogEvent,
    PortableCatalogView,
    SshConnectionIntent, configuration,
    entity::ConnectionFlowEntity,
    form_state::{NewConnectionSubmitAction, NewConnectionTransport},
    session_manager::{
        SessionManagerOpenTarget, SessionManagerSelectionTarget, saved_session_manager_items,
    },
    submission::ConnectionSubmissionEffect,
    views::{
        ConnectionFormEnvironment, ConnectionsEnvironment, PortableConnectionFormEnvironment,
        PortableConnectionFormEvent, PortableConnectionFormView,
    },
};
use oxideterm_gpui_terminal::TerminalPaneEvent;
use oxideterm_gpui_settings_view::surface::{
    PortableSettingsChanged, PortableSettingsSurface,
};
use oxideterm_gpui_settings_view::{SettingsRouteTarget, SettingsTab};
use oxideterm_notification_center::{ActivityView, NotificationState};
use oxideterm_gpui_shell::{
    ContextSidebarPanel, RailElements, RailSide, RailState, ShellContent, ShellEnvironment,
    ShellFrameSlots, ShellHost, ShellRequest, SidebarSection, WorkspaceRails, WorkspaceShell,
    activity_rail, overlays::OverlayStack,
    tabs::{
        TabLayout,
        geometry::{TabStripItemKind, TabStripState},
        strip::{MeasuredTabStrip, ShellTabRequest, TabStripFrame, TabVisual},
    },
};
use oxideterm_gpui_ui::icons::LucideIcon;
use oxideterm_i18n::I18n;
use oxideterm_ssh::{ConnectionPoolConfig, SshConnectionRegistry};
use oxideterm_theme::ThemeTokens;
use oxideterm_workspace::{PaneId, SplitDirection, Tab, TabKind, TabTitleSource};

use crate::{
    fonts,
    layout::LayoutMode,
    navigation::{
        MIN_TOUCH_TARGET, MobileRoute, MobileShellState, MobileTab, NativeBridgeEvent,
        NativeContentAdapter, NativeNavigationBridge, NativeRoute,
    },
    session::{MobileSession, touch_toolbar_items, touch_toolbar_sequence},
};

/// 常规布局的左栏宽度：移动端没有持久化的侧栏宽度，取足以放下连接树与设置列表的中间值。
/// 详情页表单与事件订阅必须同生共死；释放表单时一并取消订阅。
struct DetailForm {
    view: Entity<PortableConnectionFormView>,
    /// 路由 id 与表单一一对应；空 id 表示新建，避免切 Tab 后误渲染旧草稿。
    route_id: String,
    _events: Subscription,
}

const REGULAR_SIDEBAR_WIDTH: f32 = 300.0;

/// 连接列表与 SSH 会话共用同一份默认数据目录；路径规则沿用桌面端。
fn connections_path() -> PathBuf {
    oxideterm_settings::default_settings_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("connections.json")
}

pub(crate) fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

fn section_for_tab(tab: MobileTab) -> SidebarSection {
    match tab {
        MobileTab::Sessions => SidebarSection::Sessions,
        MobileTab::Connections => SidebarSection::Connections,
        MobileTab::Runtime => SidebarSection::Runtime,
        MobileTab::Profile => SidebarSection::Settings,
    }
}

fn tab_for_section(section: SidebarSection) -> MobileTab {
    match section {
        SidebarSection::Sessions => MobileTab::Sessions,
        SidebarSection::Connections => MobileTab::Connections,
        SidebarSection::Runtime => MobileTab::Runtime,
        SidebarSection::Settings => MobileTab::Profile,
        _ => MobileTab::Sessions,
    }
}

/// 常规布局标签页对应的主页面种类，与紧凑布局的四个 Tab 一一对应。
fn kind_for_tab(tab: MobileTab) -> TabKind {
    match tab {
        MobileTab::Sessions => TabKind::Workspace,
        MobileTab::Connections => TabKind::SessionManager,
        MobileTab::Runtime => TabKind::Runtime,
        MobileTab::Profile => TabKind::Settings,
    }
}

fn tab_for_kind(kind: &TabKind) -> MobileTab {
    match kind {
        TabKind::SessionManager => MobileTab::Connections,
        TabKind::Runtime => MobileTab::Runtime,
        TabKind::Settings => MobileTab::Profile,
        _ => MobileTab::Sessions,
    }
}

fn regular_tab_kinds() -> [(TabKind, &'static str); 4] {
    [
        (TabKind::Workspace, "sidebar.panels.sessions_header"),
        (TabKind::SessionManager, "sidebar.tab_scope.connections"),
        (TabKind::Runtime, "sidebar.panels.runtime"),
        (TabKind::Settings, "sidebar.panels.profile"),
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
    /// 当前详情表单：由路由 id 构造，保存或退出时由宿主释放，不跨页面复用敏感草稿。
    detail_form: Option<DetailForm>,
    /// SSH 表单提交共用提交实体，只承载一次提交的状态机，不持有长期草稿。
    submit_flow: Entity<ConnectionFlowEntity>,
    /// SSH 会话持有的已保存连接；连接页面与会话构造共用这一份。
    connection_store: ConnectionStore,
    /// 连接的物理生命周期由注册表持有，页面只登记终端消费者。
    ssh_registry: SshConnectionRegistry,
    /// SSH 后台任务的所有者；随应用存活，不在会话关闭时销毁。
    runtime: Arc<tokio::runtime::Runtime>,
    /// 当前打开的终端窗格树；iPad 可在一个会话页内分出多个窗格。
    pane_layout: crate::pane_layout::MobilePaneLayout,
    /// 当前打开的 SFTP 文件页；离开该路由时释放其中的 SFTP 消费者租约。
    sftp_page: Option<Entity<crate::sftp::MobileSftpPage>>,
    /// 端口转发规则按连接隔离；页面退出只释放页面状态，规则保留在按连接索引的实体中。
    forward_rules: Entity<std::collections::HashMap<String, Vec<oxideterm_gpui_forwards::data::ForwardRule>>>,
    /// 当前打开的转发页；离开该路由时释放页面与其生命周期订阅。
    forwards_page: Option<Entity<crate::forwards::MobileForwardsPage>>,
    /// 当前打开的快捷命令页；随会话存在，离开会话路由时释放。
    quick_commands_page: Option<Entity<crate::quick_commands::MobileQuickCommandsPage>>,
    /// 通知与审计页：复用桌面通知中心与只读审计标签页，页面本身不提供写操作。
    notification_center: Option<Entity<oxideterm_gpui_shell::notifications::NotificationCenter>>,
    /// 通知列表状态与当前标签，跨页面返回后保持已读与筛选结果。
    notifications: NotificationState,
    notification_view: ActivityView,
    /// 通知中心的只读审计页在首次进入通知与审计页时构造并复用。
    notification_audit_view: Option<Entity<oxideterm_gpui_audit::AuditView>>,
    /// 只读审计页：作为通知与审计页的审计标签页，页面本身不提供写操作。
    audit_page: Option<Entity<oxideterm_gpui_audit::AuditView>>,
    /// 应用锁设置页：与审计入口并列在「我的」Tab 下，锁状态由壳共享的实体持有。
    app_lock: Entity<crate::app_lock::AppLockEntity>,
    app_lock_page: Option<Entity<crate::app_lock::AppLockSettingsPage>>,
    /// 会员与支付页：与审计、应用锁入口并列在「我的」Tab 下，权益只展示服务端结果。
    membership_page: Option<Entity<crate::membership::MembershipPage>>,
    /// 命令面板：iPad 由快捷键与覆盖层承载，iPhone 从顶部工具栏进入。
    palette: Entity<crate::command_palette::MobilePalette>,
    /// AI 抽屉：首次打开时才构造，其后保留会话与草稿；关闭只隐藏，不销毁。
    ai_drawer: Option<Entity<crate::ai_drawer::MobileAiDrawer>>,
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
    /// 通知中心的分段控件回调来自 GPUI 的 `&mut App`，需经异步上下文回到本视图。
    notification_async_cx: RefCell<gpui::AsyncApp>,
    /// 紧凑布局的原生 `UINavigationController` 桥：只同步路径与标题，不持有业务状态。
    native_navigation: NativeNavigationBridge,
    /// 隐藏原生导航栏后，二级页自绘返回条的标题；根页为 `None`。
    compact_back_title: Option<String>,
}

impl RootView {
    /// 用调用方已构造的设置页面与应用锁实体装配壳。
    ///
    /// 应用锁拦截页在壳之前就要取主题、语言与锁状态，由拦截层持有这些实体并交给这里，
    /// 保证锁定页、设置页与壳使用同一份状态，而不是各自解析一次。
    pub fn new_with_settings(
        settings: Entity<PortableSettingsSurface>,
        app_lock: Entity<crate::app_lock::AppLockEntity>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let connection_store =
            ConnectionStore::load(connections_path()).unwrap_or_else(|_| {
                ConnectionStore::load(connections_path().with_extension("missing"))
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
        let dark = is_dark(cx.window_appearance());
        let (tokens, i18n) = settings.read(cx).environment(dark, cx);
        let tokens = fonts::ios_theme_tokens(tokens);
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
        let submit_flow = cx.new(|cx| ConnectionFlowEntity::new(cx));
        let forward_rules = cx.new(|_| std::collections::HashMap::new());
        // 设置被修改时同步主题与语言，并刷新连接页的环境，避免两页显示不同主题。
        cx.subscribe(&settings, |root, _, _: &PortableSettingsChanged, cx| {
            let dark = is_dark(cx.window_appearance());
            root.sync_environment(dark, cx);
            cx.notify();
        })
        .detach();
        // 设置页选项与 Compact 栈导航经平台无关钩子接管：钩子只携带预定义选项 id、
        // 已本地化文案与设置内部目标，回写统一经路由侧单向同步，不形成压栈环路。
        #[cfg(target_os = "ios")]
        {
            let sink_i18n = i18n.clone();
            settings.update(cx, |surface, cx| {
                surface.set_select_host_sink(
                    Some(Rc::new(move |presentation| {
                    gpui_ios::present_option_picker(
                        presentation.title,
                        presentation
                            .options
                            .into_iter()
                            .map(|(id, label)| gpui_ios::SystemOption { id, label })
                            .collect(),
                        presentation.selected,
                        sink_i18n.t("common.actions.cancel"),
                        sink_i18n.t("common.actions.confirm"),
                        None,
                        )
                    })),
                    cx,
                );
            });
        }
        // Compact 列表、搜索与下钻卡片的用户导航统一从设置页回调压入「我的」Tab 栈。
        {
            let nav_owner = cx.weak_entity();
            settings.update(cx, |surface, cx| {
                surface.set_navigation_sink(
                    move |target: SettingsRouteTarget, cx: &mut App| {
                        let _ = nav_owner.update(cx, |root, cx| {
                            root.push_settings_detail(target, cx);
                        });
                    },
                    cx,
                );
            });
        }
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
                    root.open_session_pane(id.clone(), title, session, window, cx);
                }
            }
        })
        .detach();
        // 编辑与新建都压入同一详情路由；SFTP 入口属于后续任务，不在本任务接线。
        cx.subscribe_in(&catalog, window, |root, _, event, window, cx| {
            match event {
                PortableCatalogEvent::Edit(SessionManagerOpenTarget::Connection(id)) => {
                    root.open_detail(id.clone(), window, cx);
                }
                PortableCatalogEvent::CreateConnection { group } => {
                    root.open_new_detail(group.clone(), window, cx);
                }
                PortableCatalogEvent::Delete(targets) => {
                    root.apply_catalog_delete_targets(targets.clone(), cx);
                }
                PortableCatalogEvent::DeleteGroup(name) => {
                    root.apply_catalog_delete_group(name.clone(), cx);
                }
                _ => {}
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

        // 面板命令只转成壳内的既有入口，不另建页面。
        let palette_owner = cx.weak_entity();
        let palette = cx.new(|cx| {
            crate::command_palette::MobilePalette::new(
                tokens,
                i18n.clone(),
                Rc::new(move |action, window, cx| {
                    let _ = palette_owner.update(cx, |root, cx| {
                        root.run_palette_action(action, window, cx);
                    });
                }),
                cx,
            )
        });

        // 原生返回手势完成后只回传栈顶路径，由本视图统一同步状态与释放页面消费者。
        // 回调由 UIKit 在主线程同步触发，须经异步上下文回到 GPUI；
        // `RefCell` 是因为桥接口只接受 `Fn` 回调，而 `update_in` 需要 `&mut` 上下文。
        let bridge_owner = cx.weak_entity();
        let async_cx = RefCell::new(cx.to_async());
        let native_navigation = NativeNavigationBridge::new(Rc::new(move |event| {
            let mut async_cx = async_cx.borrow_mut();
            let _ = bridge_owner.update_in(&mut *async_cx, |root, window, cx| {
                root.handle_native_event(event, window, cx);
            });
        }));
        native_navigation.install();

        // 终端工具栏由系统 input accessory 承载：按钮回传预定义动作 id，
        // 经与原生导航回传相同的弱实体异步入口回到根视图分发。
        #[cfg(target_os = "ios")]
        {
            let accessory_owner = cx.weak_entity();
            let accessory_cx = RefCell::new(cx.to_async());
            let handler: Rc<gpui_ios::AccessoryCallback> = Rc::new(move |callback| {
                let gpui_ios::SystemInteractionCallback::OptionSelected { value, .. } = callback
                else {
                    return;
                };
                let mut accessory_cx = accessory_cx.borrow_mut();
                let _ = accessory_owner.update_in(&mut *accessory_cx, |root, window, cx| {
                    root.handle_accessory_action(&value, window, cx);
                });
            });
            gpui_ios::set_accessory_callback(Some(handler));
        }

        // 系统弹层/选择器回传预定义 id：只经弱实体异步入口写回各自所属实体，
        // 不在桥接层持有业务状态；取消与系统关闭共用 Dismissed 分发清掉待决状态。
        #[cfg(target_os = "ios")]
        {
            let ui_owner = cx.weak_entity();
            let ui_cx = RefCell::new(cx.to_async());
            let handler: Rc<gpui_ios::SystemUiCallback> = Rc::new(move |callback| {
                let mut ui_cx = ui_cx.borrow_mut();
                let _ = ui_owner.update_in(&mut *ui_cx, |root, _window, cx| {
                    root.handle_system_ui_callback(callback, cx);
                });
            });
            gpui_ios::set_system_ui_callback(Some(handler));
        }

        Self {
            shell: MobileShellState::new(),
            tokens,
            i18n,
            dark,
            focus,
            catalog,
            detail_form: None,
            submit_flow,
            connection_store,
            ssh_registry,
            runtime,
            pane_layout: crate::pane_layout::MobilePaneLayout::new(),
            sftp_page: None,
            forward_rules,
            forwards_page: None,
            quick_commands_page: None,
            notification_center: None,
            notifications: NotificationState::default(),
            notification_view: ActivityView::Notifications,
            notification_audit_view: None,
            audit_page: None,
            app_lock,
            app_lock_page: None,
            membership_page: None,
            palette,
            ai_drawer: None,
            settings,
            tabs,
            rails,
            strip,
            frame,
            frame_content,
            notification_async_cx: RefCell::new(cx.to_async()),
            native_navigation,
            compact_back_title: None,
        }
    }

    /// 从设置页重新读取主题与语言，并同步给连接页：两页必须使用同一份令牌。
    fn sync_environment(&mut self, dark: bool, cx: &mut Context<Self>) {
        let (tokens, i18n) = self.settings.read(cx).environment(dark, cx);
        let tokens = fonts::ios_theme_tokens(tokens);
        self.dark = dark;
        self.tokens = tokens;
        self.i18n = i18n.clone();
        let catalog_env = ConnectionsEnvironment {
            tokens,
            i18n: i18n.clone(),
        };
        self.catalog.update(cx, |catalog, cx| {
            catalog.set_environment(catalog_env.clone(), cx);
        });
        if let Some(detail) = &self.detail_form {
            detail.view.update(cx, |view, cx| view.set_environment(catalog_env, cx));
        }
        if let Some(page) = &self.sftp_page {
            page.update(cx, |page, cx| page.set_environment(tokens, i18n.clone(), cx));
        }
        if let Some(page) = &self.forwards_page {
            page.update(cx, |page, cx| page.set_environment(tokens, i18n.clone(), cx));
        }
        if let Some(page) = &self.quick_commands_page {
            page.update(cx, |page, cx| page.set_environment(tokens, i18n.clone(), cx));
        }
        if let Some(page) = &self.app_lock_page {
            page.update(cx, |page, cx| page.set_environment(tokens, i18n.clone(), cx));
        }
        if let Some(page) = &self.membership_page {
            page.update(cx, |page, cx| page.set_environment(tokens, i18n.clone(), cx));
        }
        if let Some(drawer) = &self.ai_drawer {
            drawer.update(cx, |drawer, cx| drawer.set_environment(tokens, i18n, cx));
        }
    }

    /// 构造详情表单并压栈；id 为空表示新建，编辑时由存储恢复真实草稿与身份。
    fn open_detail(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if id.is_empty() {
            self.open_new_detail(None, window, cx);
            return;
        }
        let Some(connection) = self.connection_store.get(&id).cloned() else {
            return;
        };
        let settings = self.settings.read(cx).settings(cx).clone();
        let mut env = PortableConnectionFormEnvironment::new(ConnectionsEnvironment {
            tokens: self.tokens,
            i18n: self.i18n.clone(),
        });
        env.form = ConnectionFormEnvironment::from_store(&self.connection_store, &settings);
        let (groups, _) = oxideterm_gpui_connections::session_manager::session_group_tree(
            &self.connection_store,
            &[],
        );
        env.form.groups = groups;
        let mut form = configuration::form_from_saved_connection(&connection, None);
        form.saved_identity = self.connection_store.saved_ssh_identity(&id);
        configuration::restore_legacy_jump_host_in_form(&mut form, &connection, &self.connection_store);
        let view = cx.new(|cx| {
            PortableConnectionFormView::edit_saved_ssh(id.clone(), form, env, cx)
        });
        let events = cx.subscribe_in(&view, window, |root, view, event, window, cx| {
            root.handle_detail_event(view.clone(), event, window, cx);
        });
        self.detail_form = Some(DetailForm {
            view,
            route_id: id.clone(),
            _events: events,
        });
            self.shell
                .navigation_mut()
                .push(MobileRoute::ConnectionDetail(id));
        cx.notify();
    }

    /// 新建表单也使用同一详情路由；空 id 作为路由标识，不对应任何存储记录。
    fn open_new_detail(
        &mut self,
        group: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = self.settings.read(cx).settings(cx).clone();
        let mut env = PortableConnectionFormEnvironment::new(ConnectionsEnvironment {
            tokens: self.tokens,
            i18n: self.i18n.clone(),
        });
        env.form = ConnectionFormEnvironment::from_store(&self.connection_store, &settings);
        let (groups, _) = oxideterm_gpui_connections::session_manager::session_group_tree(
            &self.connection_store,
            &[],
        );
        env.form.groups = groups;
        let view = cx.new(|cx| {
            let mut form = NewConnectionForm::for_transport(NewConnectionTransport::Ssh);
            if let Some(group) = group {
                form.group = group;
            }
            PortableConnectionFormView::from_form(form, env, cx)
        });
        let events = cx.subscribe_in(&view, window, |root, view, event, window, cx| {
            root.handle_detail_event(view.clone(), event, window, cx);
        });
        self.detail_form = Some(DetailForm {
            view,
            route_id: String::new(),
            _events: events,
        });
        self.shell
            .navigation_mut()
            .push(MobileRoute::ConnectionDetail(String::new()));
        cx.notify();
    }

    /// 详情表单不持有存储与注册表；提交与会话启动都由本视图统一装配。
    fn handle_detail_event(
        &mut self,
        view: Entity<PortableConnectionFormView>,
        event: &PortableConnectionFormEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PortableConnectionFormEvent::Cancel => self.close_detail(cx),
            PortableConnectionFormEvent::RequestPathPicker(field) => {
                if !matches!(
                    field,
                    NewConnectionField::KeyPath
                        | NewConnectionField::CertPath
                        | NewConnectionField::JumpKeyPath
                        | NewConnectionField::JumpCertPath
                ) {
                    return;
                }
                let field = *field;
                let receiver = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(SharedString::from(
                        self.i18n.t("sessionManager.edit_properties.browse"),
                    )),
                });
                let view = view.clone();
                cx.spawn(async move |root, cx| {
                    let path = match receiver.await {
                        Ok(Ok(Some(paths))) => paths.first().map(|path| path.to_string_lossy().into_owned()),
                        _ => None,
                    };
                    if let Some(path) = path {
                        let _ = view.update(cx, |view, cx| view.apply_path(field, path, cx));
                    }
                    let _ = root.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
            PortableConnectionFormEvent::RevealSavedPassword(_id) => {
                let store = self.connection_store.clone();
                self.submit_flow.update(cx, |flow, cx| flow.reveal_saved_password(&store, cx));
            }
            PortableConnectionFormEvent::Save(_)
            | PortableConnectionFormEvent::SaveAndConnect(_)
            | PortableConnectionFormEvent::Connect(_) => {
                let action = match event {
                    PortableConnectionFormEvent::Save(_) => NewConnectionSubmitAction::Save,
                    PortableConnectionFormEvent::SaveAndConnect(_) => {
                        NewConnectionSubmitAction::SaveAndConnect
                    }
                    _ => NewConnectionSubmitAction::Connect,
                };
                self.submit_detail(view, action, window, cx);
            }
            _ => {}
        }
    }

    /// 提交前把草稿临时交给提交实体；失败时原样归还，成功或已保存时释放页面草稿。
    fn submit_detail(
        &mut self,
        view: Entity<PortableConnectionFormView>,
        action: NewConnectionSubmitAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = view.update(cx, |view, cx| view.take_form(cx)) else {
            return;
        };
        let settings = self.settings.read(cx).settings(cx).clone();
        let i18n = self.i18n.clone();
        let result = self.submit_flow.update(cx, |flow, cx| {
            flow.replace_form(form, cx);
            flow.submit_form(
                action,
                &mut self.connection_store,
                &settings,
                &i18n,
                |_| Err(gpui::private::anyhow::anyhow!("移动端没有可用于下一跳的在线父节点")),
                |_| None,
                cx,
            )
        });
        let Some(result) = result else {
            // 校验失败时 form 已被提交实体改写（错误信息留在其中），从提交实体取回归档。
            let (restored, feedback) = self.submit_flow.update(cx, |flow, _cx| {
                let feedback = flow.form.form.as_ref().and_then(|form| {
                    form.error
                        .clone()
                        .filter(|_| !form.feedback_is_success())
                });
                (flow.form.form.take(), feedback)
            });
            if let Some(restored) = restored {
                view.update(cx, |view, cx| {
                    view.restore_form(restored, cx);
                    view.set_feedback(feedback, cx);
                });
            }
            return;
        };
        let (title, saved_id) = match &result.effect {
            Some(ConnectionSubmissionEffect::Preflight((_, title, intent))) => {
                let id = match intent {
                    SshConnectionIntent::ConnectSaved { id, .. } => Some(id.clone()),
                    SshConnectionIntent::DrillDown {
                        saved_connection_id: Some(id),
                        ..
                    } => Some(id.clone()),
                    _ => None,
                };
                (Some(title.clone()), id)
            }
            Some(ConnectionSubmissionEffect::SavedEdit { id, .. }) => (None, Some(id.clone())),
            _ => (None, None),
        };
        let persisted = result.persisted || saved_id.is_some();
        if persisted {
            self.refresh_catalog(cx);
        }
        if let (Some(title), Some(id)) = (title, saved_id) {
            self.close_detail(cx);
            if let Some(session) = MobileSession::try_open(
                &id,
                &self.connection_store,
                &settings,
                &self.ssh_registry,
                self.runtime.clone(),
                self.tokens,
                window,
                cx,
            ) {
                self.open_session_pane(id, title, session, window, cx);
            }
            cx.notify();
            return;
        }
        if matches!(
            result.effect,
            Some(ConnectionSubmissionEffect::CloseForm)
                | Some(ConnectionSubmissionEffect::Duplicate { .. })
        ) {
            self.refresh_catalog(cx);
            self.close_detail(cx);
        } else {
            let error = match &result.effect {
                Some(ConnectionSubmissionEffect::ReportSaveError(error)) => Some(error.clone()),
                _ => None,
            };
            view.update(cx, |view, cx| view.set_feedback(error, cx));
        }
    }

    /// 保存成功后由同一份存储重建目录快照，避免详情页与列表页显示不同数据。
    fn refresh_catalog(&mut self, cx: &mut Context<Self>) {
        let data = PortableCatalogData {
            items: saved_session_manager_items(&self.connection_store, Vec::new())
                .into_iter()
                .map(Into::into)
                .collect(),
            groups: Vec::new(),
            tunnel_status: Default::default(),
        };
        self.catalog.update(cx, |catalog, cx| catalog.set_catalog_data(data, cx));
    }

    /// 详情页只有退出和保存成功两种释放路径；此时表单中的草稿已由提交实体消费或零化。
    fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.detail_form = None;
        if matches!(self.shell.navigation().top(), MobileRoute::ConnectionDetail(_)) {
            self.shell.navigation_mut().go_back();
        }
        cx.notify();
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

    /// 会话页：窗格树占据安全区上方剩余高度，软键盘与工具栏从底部扣减。
    /// 快捷命令面板作为终端下方的停靠区，与桌面端同一视图；面板打开时终端让出空间，
    /// 避免面板被裁到不可见。分屏、焦点与分隔条都由共享的 `PaneTree` 渲染。
    fn session_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use gpui::{IntoElement, div, prelude::*, px};
        use oxideterm_gpui_shell::panes::PaneHost;
        let Some(root) = self.pane_layout.root().cloned() else {
            return self.sessions_empty();
        };
        let quick_commands_open = self
            .quick_commands_page
            .as_ref()
            .is_some_and(|page| page.read(cx).is_open(cx));
        // `PaneTree` 只在本次渲染内借用 i18n，克隆一份避免与 `&mut self` 的宿主借用冲突。
        let i18n = self.i18n.clone();
        let tree = oxideterm_gpui_shell::panes::PaneTree {
            tab: self.pane_layout.tab_id(),
            active: self.pane_layout.active_pane_id(),
            zoomed: self.pane_layout.zoomed(),
            drag: self.pane_layout.drag(),
            supports_detach: false,
            drop_regions: None,
            tokens: self.tokens,
            i18n: &i18n,
            header_background: rgb(self.tokens.ui.bg_panel),
            divider: gpui::rgba(
                (self.tokens.ui.divider << 8)
                    | oxideterm_gpui_shell::panes::SPLIT_HANDLE_LINE_ALPHA,
            ),
        };
        let tree = tree.render(&root, self, window, cx);
        // 拖动分隔条期间整页盖一层透明捕获层：分隔条很窄，手指一旦滑出就收不到
        // move/up 事件；由外层统一转发位移并在抬手时结束拖动。
        let dragging = self.pane_layout.drag().is_some();
        div()
            .id("mobile-terminal-page")
            .w_full()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .when(dragging, |body| {
                body.relative()
                    .on_mouse_move(cx.listener(
                        |root, event: &gpui::MouseMoveEvent, window, cx| {
                            if let Some(drag) = root.pane_layout.drag() {
                                let request = drag.resize_at(event.position);
                                root.pane_request(request, window, cx);
                            }
                        },
                    ))
                    .on_mouse_up(
                        gpui::MouseButton::Left,
                        cx.listener(|root, _: &gpui::MouseUpEvent, window, cx| {
                            root.finish_split_drag(window, cx);
                        }),
                    )
            })
            .when(quick_commands_open, |body| body.min_h(px(180.0)))
            .child(div().flex_1().min_h(px(0.0)).child(tree))
            .children(
                self.quick_commands_page
                    .as_ref()
                    .map(|page| page.clone().into_any_element()),
            )
            .into_any_element()
    }

    /// 当前活动窗格的终端；触屏工具栏等单目标入口都从这里取。
    pub(crate) fn active_session(&self) -> Option<&Entity<oxideterm_gpui_terminal::TerminalPane>> {
        self.pane_layout.active_pane().map(|pane| &pane.pane)
    }

    /// 当前会话页对应的已保存连接 id；同一分屏的所有窗格共享它。
    fn active_connection_id(&self) -> Option<String> {
        self.pane_layout
            .active_pane()
            .map(|pane| pane.connection_id.clone())
    }

    /// 打开会话页：整页布局重置为单窗格，并订阅每个窗格的退出事件。
    fn open_session_pane(
        &mut self,
        connection_id: String,
        title: String,
        session: MobileSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane_id = self.pane_layout.reset(crate::pane_layout::MobilePaneSession {
            connection_id: connection_id.clone(),
            title: title.clone(),
            pane: session.pane,
        });
        self.subscribe_pane_exit(pane_id, window, cx);
        self.shell.navigation_mut().push(MobileRoute::Session {
            connection_id,
            title,
        });
        cx.notify();
    }

    /// 单个窗格退出只关掉该窗格；最后一个窗格退出才回退路由。
    fn subscribe_pane_exit(&mut self, pane_id: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.pane_layout.pane(pane_id).map(|pane| pane.pane.clone()) else {
            return;
        };
        cx.subscribe_in(&pane, window, move |root, _, event, window, cx| {
            if matches!(event, TerminalPaneEvent::Exited { .. }) {
                root.close_pane(pane_id, window, cx);
            }
        })
        .detach();
    }

    /// 在活动窗格旁分出新的终端窗格。
    ///
    /// 新窗格在已连接的节点上再开一个终端通道（`SshSessionConfig::for_existing_connection`），
    /// 复用同一物理连接；节点尚未连上时不分屏，原窗格保持不变。
    pub(crate) fn split_active_pane(
        &mut self,
        direction: SplitDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((connection_id, source)) = self
            .pane_layout
            .active_pane()
            .map(|pane| (pane.connection_id.clone(), pane.pane.clone()))
        else {
            return;
        };
        // 先只读取出连接句柄，再在 `&mut App` 上创建新终端。
        let handle = source.read_with(cx, |pane, _| pane.ssh_connection_handle());
        let Some(handle) = handle else {
            return;
        };
        // 先取出闭包要用的字段，避免在 `read_with` 内再次借用 `self`。
        let Some(session) = MobileSession::try_split(
            handle,
            &connection_id,
            &self.connection_store,
            &self.ssh_registry,
            self.runtime.clone(),
            self.tokens,
            window,
            cx,
        ) else {
            return;
        };
        let pane_id = self.pane_layout.alloc_pane_id();
        let session_id = self.pane_layout.alloc_session_id();
        // 先让树接受新叶子再登记会话：树拒绝（已达上限）时直接丢弃新会话，
        // 终端实体随之释放，不会留下没有消费者的窗格。
        if self
            .pane_layout
            .split_active(direction, pane_id, session_id)
            .is_none()
        {
            return;
        }
        self.pane_layout.insert_pane(
            pane_id,
            crate::pane_layout::MobilePaneSession {
                connection_id: connection_id.clone(),
                title: session.title.clone(),
                pane: session.pane,
            },
        );
        self.subscribe_pane_exit(pane_id, window, cx);
        if let Some(pane) = self.pane_layout.pane(pane_id) {
            pane.pane.update(cx, |pane, cx| pane.focus(window, cx));
        }
        cx.notify();
    }

    /// 关闭一个窗格；最后一个窗格关闭时退出会话路由。
    fn close_pane(&mut self, pane_id: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        let remaining = self.pane_layout.close_pane(pane_id);
        if !remaining {
            self.go_back(cx);
        } else if let Some(pane) = self.pane_layout.active_pane() {
            let pane = pane.pane.clone();
            pane.update(cx, |pane, cx| pane.focus(window, cx));
        }
        cx.notify();
    }

    /// 结束分隔条拖动：抬手或指针捕获丢失后都必须清掉，否则会一直转发位移。
    fn finish_split_drag(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.pane_layout.drag().is_some() {
            self.pane_layout.set_drag(None);
            cx.notify();
        }
    }

    fn focus_pane(&mut self, pane_id: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane_layout.set_active(pane_id) {
            if let Some(pane) = self.pane_layout.pane(pane_id) {
                let pane = pane.pane.clone();
                pane.update(cx, |pane, cx| pane.focus(window, cx));
            }
            cx.notify();
        }
    }

    /// 出栈时只释放当前页持有的消费者；物理连接仍由注册表按其它消费者决定存活。
    fn go_back(&mut self, _cx: &mut Context<Self>) -> bool {
        let leaving_sftp = matches!(self.shell.navigation().top(), MobileRoute::SftpFiles(_));
        let leaving_forwards = matches!(self.shell.navigation().top(), MobileRoute::Forwards(_));
        let leaving_session = matches!(self.shell.navigation().top(), MobileRoute::Session { .. });
        let popped = self.shell.navigation_mut().go_back();
        if leaving_sftp
            && !matches!(self.shell.navigation().top(), MobileRoute::SftpFiles(_))
        {
            self.sftp_page = None;
        }
        if leaving_forwards
            && !matches!(self.shell.navigation().top(), MobileRoute::Forwards(_))
        {
            self.forwards_page = None;
        }
        // 快捷命令面板持有终端面板引用；离开会话必须一并释放，否则会留下消费者。
        // 会话路由只对应一个连接，整棵窗格树随路由一起收起，各窗格的消费者同时释放。
        if leaving_session
            && !matches!(self.shell.navigation().top(), MobileRoute::Session { .. })
        {
            self.quick_commands_page = None;
            self.pane_layout.clear();
        }
        // 凭证页的口令流程随页面释放而零化，返回后不得残留。
        if !matches!(
            self.shell.navigation().top(),
            MobileRoute::AppLockSettings
        ) {
            self.app_lock_page = None;
        }
        popped
    }

    /// 原生栈转场后的唯一状态同步入口：按回传路径出栈或切换 Tab，并释放离开页面的消费者。
    fn handle_native_event(
        &mut self,
        event: NativeBridgeEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            NativeBridgeEvent::RouteChanged(route) => {
                let Some((tab, target)) = NativeRoute::parse(&route) else {
                    return;
                };
                let Some(tab) = MobileTab::ALL.get(tab).copied() else {
                    return;
                };
                if tab != self.shell.navigation().active_tab() {
                    self.shell.navigation_mut().select_from_native(tab);
                    self.rails.section = section_for_tab(tab);
                    self.select_regular_tab(kind_for_tab(tab));
                    cx.notify();
                    return;
                }
                let mut popped = false;
                while self.shell.navigation().depth() > 1
                    && self.shell.navigation().top() != &target
                {
                    if !self.go_back(cx) {
                        break;
                    }
                    popped = true;
                }
                // 历史残留的连续同值层一并清掉，否则返回会逐层停在同一页。
                self.shell.navigation_mut().trim_consecutive_duplicates();
                // 原生 pop 后用当前栈顶的路由目标同步设置内部状态，避免回写栈形成环路。
                if matches!(target, MobileRoute::Knowledge)
                    || target.settings_target().is_some()
                {
                    let top = self.shell.navigation().top();
                    let synced = if popped {
                        match top {
                            MobileRoute::Knowledge => Some(
                                SettingsRouteTarget::default().with_tab(SettingsTab::Knowledge),
                            ),
                            _ => top.settings_target().flatten(),
                        }
                    } else {
                        match target {
                            MobileRoute::Knowledge => Some(
                                SettingsRouteTarget::default().with_tab(SettingsTab::Knowledge),
                            ),
                            _ => target.settings_target().flatten(),
                        }
                    };
                    self.settings
                        .update(cx, |surface, cx| surface.sync_navigation_route(synced, cx));
                }
                cx.notify();
            }
        }
    }

    /// 把当前工具栏按钮同步到系统 input accessory；非会话页不呈现附件。
    ///
    /// Compact 与 Regular 共用同一入口，布局切换不改变按钮集合；文案与规格
    /// 仍来自 session 模块，这里只做系统承载同步。
    fn sync_keyboard_accessory(&self, cx: &mut Context<Self>) {
        #[cfg(target_os = "ios")]
        {
            let items = if matches!(
                self.shell.navigation().top(),
                MobileRoute::Session { .. }
            ) {
                let settings = self.settings.read(cx).settings(cx).clone();
                touch_toolbar_items(&self.i18n, &settings)
                    .into_iter()
                    .map(|item| gpui_ios::AccessoryItem {
                        id: item.id,
                        label: item.label,
                    })
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            gpui_ios::sync_keyboard_accessory(&items);
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = cx;
        }
    }

    /// 系统附件按钮的唯一分发入口：动作与原 GPUI 工具栏逐项对应，
    /// 控制序列只由预定义 id 映射，不接受任意文本输入。
    fn handle_accessory_action(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(sequence) = touch_toolbar_sequence(id) {
            if let Some(pane) = self.active_session().cloned() {
                pane.update(cx, |pane, cx| {
                    pane.send_command_sender_raw_bytes(sequence, cx);
                });
            }
            return;
        }
        match id {
            "mobile-terminal-split-horizontal" => {
                self.split_active_pane(SplitDirection::Horizontal, window, cx)
            }
            "mobile-terminal-split-vertical" => {
                self.split_active_pane(SplitDirection::Vertical, window, cx)
            }
            "mobile-terminal-sftp-entry" => self.open_sftp(cx),
            "mobile-terminal-forwards-entry" => self.open_forwards(cx),
            "mobile-terminal-quick-commands-entry" => self.open_quick_commands(window, cx),
            _ => {}
        }
    }

    /// 连接目录删除落盘：目标只来自既有待决状态取出事件，逐项走连接存储的删除路径后
    /// 保存并重建目录快照，与桌面端消费同一事件的合同一致；隧道行来自转发规则而非
    /// 连接存储条目，移动端无独立落盘删除路径，只清待决状态后刷新快照。
    fn apply_catalog_delete_targets(
        &mut self,
        targets: Vec<SessionManagerSelectionTarget>,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        for target in &targets {
            let deleted = match target {
                SessionManagerSelectionTarget::Connection(id) => {
                    self.connection_store.delete(id)
                }
                SessionManagerSelectionTarget::Serial(id) => {
                    self.connection_store.delete_serial_profile(id)
                }
                SessionManagerSelectionTarget::Container(id) => {
                    self.connection_store.delete_container_profile(id)
                }
                SessionManagerSelectionTarget::Ble(id) => {
                    self.connection_store.delete_ble_profile(id)
                }
                SessionManagerSelectionTarget::LocalTerminal(id) => {
                    self.connection_store.delete_local_terminal_profile(id)
                }
                SessionManagerSelectionTarget::Telnet(id) => {
                    self.connection_store.delete_telnet_profile(id)
                }
                SessionManagerSelectionTarget::Ftp(id) => {
                    self.connection_store.delete_ftp_profile(id)
                }
                SessionManagerSelectionTarget::Mosh(id) => {
                    self.connection_store.delete_mosh_profile(id)
                }
                SessionManagerSelectionTarget::StandaloneSftp(id) => {
                    self.connection_store.delete_standalone_sftp_profile(id)
                }
                SessionManagerSelectionTarget::RemoteDesktop(id) => {
                    self.connection_store.delete_remote_desktop_profile(id)
                }
                SessionManagerSelectionTarget::Plugin(id) => {
                    self.connection_store.delete_plugin_profile(id)
                }
                SessionManagerSelectionTarget::Tunnel(_) => Ok(false),
            };
            changed |= deleted.unwrap_or(false);
        }
        if changed {
            let _ = self.connection_store.save();
        }
        self.refresh_catalog(cx);
    }

    fn apply_catalog_delete_group(&mut self, name: String, cx: &mut Context<Self>) {
        let _ = self.connection_store.delete_group(&name);
        let _ = self.connection_store.save();
        self.refresh_catalog(cx);
    }

    /// 连接目录待删确认：宿主在渲染期桥接系统动作表，呈现期间目录页不再渲染 GPUI
    /// 对话框；桥接层未接受时不置标记，下帧重试，待删状态不丢失。
    #[cfg(target_os = "ios")]
    fn present_catalog_delete_if_needed(&mut self, cx: &mut Context<Self>) {
        let Some((title, label)) = self.catalog.read(cx).pending_catalog_delete(cx) else {
            return;
        };
        if self.catalog.read(cx).delete_native_presented() {
            return;
        }
        let presented = gpui_ios::present_action_sheet(
            Some(title),
            None,
            vec![gpui_ios::SystemAction {
                id: "catalog-delete".to_string(),
                label,
                destructive: true,
            }],
            Some(self.i18n.t("common.actions.cancel")),
            None,
        );
        if presented {
            self.catalog
                .update(cx, |catalog, cx| catalog.set_delete_native_presented(true, cx));
        }
    }

    /// 系统弹层/选择器的唯一回写入口：只接受各页呈现时给出的预定义 id，
    /// 取消与系统关闭都走 `Dismissed` 清掉全部待决状态，不接受任意文本。
    #[cfg(target_os = "ios")]
    fn handle_system_ui_callback(
        &mut self,
        callback: gpui_ios::SystemInteractionCallback,
        cx: &mut Context<Self>,
    ) {
        use gpui_ios::SystemInteractionCallback;
        match callback {
            SystemInteractionCallback::OptionSelected { value, .. } => {
                match value.as_str() {
                    // 转发规则删除确认（阶段 4 合同，保持不变）。
                    "delete" => {
                        if let Some(page) = self.forwards_page.clone() {
                            page.update(cx, |page, cx| page.handle_system_delete(&value, cx));
                        }
                    }
                    // 连接目录删除确认：取出待决事件后与 GPUI 确认路径同一落盘。
                    "catalog-delete" => {
                        let event = self.catalog.update(cx, |catalog, cx| {
                            catalog.set_delete_native_presented(false, cx);
                            catalog.take_pending_catalog_deletion(cx)
                        });
                        match event {
                            Some(PortableCatalogEvent::Delete(targets)) => {
                                self.apply_catalog_delete_targets(targets, cx);
                            }
                            Some(PortableCatalogEvent::DeleteGroup(name)) => {
                                self.apply_catalog_delete_group(name, cx);
                            }
                            _ => {}
                        }
                    }
                    "quick-category-delete" => {
                        if let Some(page) = self.quick_commands_page.clone() {
                            page.update(cx, |page, cx| {
                                page.handle_system_category_delete(&value, cx)
                            });
                        }
                    }
                    "membership:purchase" | "membership:restore" => {
                        if let Some(page) = self.membership_page.clone() {
                            page.update(cx, |page, cx| page.handle_system_confirm(&value, cx));
                        }
                    }
                    // AI 清空对话/删除消息确认。
                    "confirm" => {
                        if let Some(drawer) = self.ai_drawer.clone() {
                            drawer.update(cx, |drawer, cx| {
                                drawer.handle_system_confirm(&value, cx)
                            });
                        }
                    }
                    "forward-type:local" | "forward-type:remote" | "forward-type:dynamic" => {
                        if let Some(page) = self.forwards_page.clone() {
                            page.update(cx, |page, cx| {
                                page.apply_system_forward_type(&value, cx)
                            });
                        }
                    }
                    // AI 两级串行选择第一级：提供方选定后立即呈现该提供方模型选择器；
                    // 基座在回传前已释放本次呈现，串行呈现不冲突。
                    s if s.starts_with("ai-provider:") => {
                        if let Some(drawer) = self.ai_drawer.clone() {
                            let provider_id = s.strip_prefix("ai-provider:").unwrap_or_default();
                            drawer.update(cx, |drawer, cx| {
                                drawer.present_model_picker(provider_id, cx)
                            });
                        }
                    }
                    s if s.starts_with("ai-model:") => {
                        if let Some(drawer) = self.ai_drawer.clone() {
                            drawer.update(cx, |drawer, cx| {
                                drawer.apply_system_model(&value, cx)
                            });
                        }
                    }
                    s if s.starts_with("sftp:") => {
                        if let Some(page) = self.sftp_page.clone() {
                            page.update(cx, |page, cx| {
                                page.handle_system_file_action(&value, cx)
                            });
                        }
                    }
                    _ => {
                        // 设置页选项回写：有待决设置选项时由设置页按预定义 id 写回；
                        // 无待决时 apply_host_select 直接返回，再走语言标签回退——
                        // 「我的」Tab 语言行仍经 open_language_picker 直弹系统选择器，
                        // 其 id 即持久化语言标签，与设置页语言选项共用同一集合。
                        self.settings
                            .update(cx, |surface, cx| surface.apply_system_select(&value, cx));
                        let language = oxideterm_gpui_settings_view::language_options()
                            .into_iter()
                            .find(|language| language.as_str() == value);
                        if let Some(language) = language {
                            self.settings.update(cx, |surface, cx| {
                                surface.edit_preferences(cx, |prefs| {
                                    prefs.general.language = language;
                                });
                            });
                        }
                    }
                }
            }
            SystemInteractionCallback::Dismissed => {
                // 系统关闭与取消共用同一分发：到各页只清各自待决状态；
                // 单次呈现只属于一页，其余页面的清理均为无待决时的无操作。
                if self.settings.read(cx).has_pending_select(cx) {
                    self.settings
                        .update(cx, |surface, cx| surface.cancel_system_select(cx));
                }
                // 目录取消只在确有待删确认时走取消路径；无待决时不触碰目录状态，
                // 避免统一关闭分发顺带恢复分组管理器等无关状态。
                let catalog_pending = self
                    .catalog
                    .read(cx)
                    .pending_catalog_delete(cx)
                    .is_some();
                if catalog_pending {
                    self.catalog.update(cx, |catalog, cx| {
                        catalog.set_delete_native_presented(false, cx);
                        catalog.cancel_pending_catalog_delete(cx);
                    });
                }
                if let Some(page) = self.forwards_page.clone() {
                    page.update(cx, |page, cx| {
                        page.cancel_system_delete(cx);
                        page.cancel_system_forward_type(cx);
                    });
                }
                if let Some(page) = self.quick_commands_page.clone()
                    && page.read(cx).has_pending_category_delete(cx)
                {
                    page.update(cx, |page, cx| page.cancel_system_category_delete(cx));
                }
                if let Some(page) = self.membership_page.clone() {
                    page.update(cx, |page, cx| page.cancel_system_confirm(cx));
                }
                if let Some(drawer) = self.ai_drawer.clone() {
                    drawer.update(cx, |drawer, cx| drawer.cancel_system_confirm(cx));
                }
            }
            _ => {}
        }
    }

    /// 从终端工具栏进入远端文件页：页面自己登记 SFTP 消费者，不另建 SSH 连接。
    pub(crate) fn open_sftp(&mut self, cx: &mut Context<Self>) {
        let Some(connection_id) = self.active_connection_id() else {
            return;
        };
        if matches!(
            self.shell.navigation().top(),
            MobileRoute::SftpFiles(id) if *id == connection_id
        ) {
            return;
        }
        let page = cx.new(|cx| {
            crate::sftp::MobileSftpPage::new(
                connection_id.clone(),
                &self.ssh_registry,
                self.runtime.clone(),
                self.tokens,
                self.i18n.clone(),
                cx,
            )
        });
        self.sftp_page = Some(page);
        self.shell
            .navigation_mut()
            .push(MobileRoute::SftpFiles(connection_id));
        cx.notify();
    }

    /// 从终端工具栏进入转发规则页；不另建 SSH 连接，也不恢复桌面监听器。
    pub(crate) fn open_forwards(&mut self, cx: &mut Context<Self>) {
        let Some(connection_id) = self.active_connection_id() else {
            return;
        };
        if matches!(
            self.shell.navigation().top(),
            MobileRoute::Forwards(id) if *id == connection_id
        ) {
            return;
        }
        let page = cx.new(|cx| {
            crate::forwards::MobileForwardsPage::new(
                connection_id.clone(),
                self.forward_rules.clone(),
                self.tokens,
                self.i18n.clone(),
                cx,
            )
        });
        self.forwards_page = Some(page);
        self.shell
            .navigation_mut()
            .push(MobileRoute::Forwards(connection_id));
        cx.notify();
    }

    /// 从终端工具栏进入快捷命令页；命令只发给当前会话的终端。
    pub(crate) fn open_quick_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.pane_layout.active_pane() else {
            return;
        };
        let connection_id = session.connection_id.clone();
        let pane = session.pane.clone();
        if let Some(page) = self.quick_commands_page.as_ref() {
            page.update(cx, |page, cx| page.open(window, cx));
            return;
        }
        let Some(target) =
            crate::quick_commands::target_context(&self.connection_store, &connection_id)
        else {
            return;
        };
        let settings = self.settings.read(cx).settings(cx).clone();
        let tokens = self.tokens;
        let i18n = self.i18n.clone();
        let page = cx.new(|cx| {
            crate::quick_commands::MobileQuickCommandsPage::new(
                &settings, target, pane, tokens, i18n, cx,
            )
        });
        self.quick_commands_page = Some(page.clone());
        page.update(cx, |page, cx| page.open(window, cx));
        cx.notify();
    }

    /// 执行命令面板选中的命令：全部转成壳里既有的入口。
    fn run_palette_action(
        &mut self,
        action: crate::command_palette::MobilePaletteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::command_palette::MobilePaletteAction;
        match action {
            MobilePaletteAction::GoBack => {
                if self.go_back(cx) {
                    cx.notify();
                }
            }
            MobilePaletteAction::OpenTab(tab) => {
                self.activate_tab(tab, cx);
                cx.notify();
            }
            MobilePaletteAction::OpenAppLock => self.open_app_lock_settings(cx),
            MobilePaletteAction::OpenAudit => self.open_audit(cx),
            MobilePaletteAction::ToggleAi => self.toggle_ai_drawer(window, cx),
            MobilePaletteAction::OpenSftp => self.open_sftp(cx),
            MobilePaletteAction::OpenForwards => self.open_forwards(cx),
            MobilePaletteAction::OpenQuickCommands => self.open_quick_commands(window, cx),
            MobilePaletteAction::SplitHorizontal => {
                self.split_active_pane(SplitDirection::Horizontal, window, cx)
            }
            MobilePaletteAction::SplitVertical => {
                self.split_active_pane(SplitDirection::Vertical, window, cx)
            }
            MobilePaletteAction::ClosePane => {
                if let Some(pane) = self.pane_layout.active_pane_id() {
                    self.close_pane(pane, window, cx);
                }
            }
        }
    }

    /// 打开命令面板；会话页与否决定命令表里是否出现会话内入口。
    pub(crate) fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let in_session = matches!(self.shell.navigation().top(), MobileRoute::Session { .. });
        self.palette
            .update(cx, |palette, cx| palette.set_in_session(in_session, cx));
        self.palette
            .update(cx, |palette, cx| palette.toggle(window, cx));
    }

    /// 打开或关闭 AI 抽屉；首次打开时构造实体，之后保留其会话与草稿。
    ///
    /// 打开前记录当前焦点，关闭后由抽屉还回原页；抽屉只采样当前终端上下文，
    /// 不持有会话，也不推断连接存活状态。
    pub(crate) fn toggle_ai_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drawer) = self.ai_drawer.clone() {
            let open = drawer.read(cx).is_open();
            if open {
                drawer.update(cx, |drawer, cx| drawer.close(window, cx));
            } else {
                let previous = window.focused(cx);
                drawer.update(cx, |drawer, cx| drawer.open(previous, window, cx));
            }
            cx.notify();
            return;
        }
        let settings = self.settings.clone();
        let runtime = self.runtime.clone();
        let tokens = self.tokens;
        let i18n = self.i18n.clone();
        let context_owner = cx.weak_entity();
        let terminal_context = Rc::new(move |cx: &App| {
            let root = context_owner.upgrade()?;
            let root = root.read(cx);
            let session = root.active_session()?;
            let pane = session.read(cx);
            build_single_terminal_context(
                pane.selected_text_snapshot(),
                Some(pane.visible_text_snapshot().as_str()),
                crate::ai_drawer::TERMINAL_CONTEXT_BUDGET,
            )
        });        let drawer = cx.new(|cx| {
            crate::ai_drawer::MobileAiDrawer::new(
                settings,
                runtime,
                tokens,
                i18n,
                terminal_context,
                cx,
            )
        });
        let previous = window.focused(cx);
        drawer.update(cx, |drawer, cx| drawer.open(previous, window, cx));
        self.ai_drawer = Some(drawer);
        cx.notify();
    }


    fn handle_palette_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.palette.read(cx).is_open(cx) {
            return false;
        }
        self.palette
            .update(cx, |palette, cx| palette.handle_key(event, window, cx))
    }

    /// 从 Profile 入口列表压入既有页面；已在栈顶或栈中存在时直接回到该层。
    fn push_profile_route(&mut self, route: MobileRoute, cx: &mut Context<Self>) {
        if self.shell.navigation().top() == &route {
            return;
        }
        self.shell.navigation_mut().push(route);
        cx.notify();
    }

    /// 用户从设置列表、搜索或下钻卡片导航时压入对应分组/子页；不在渲染期写路由，避免重入。
    fn push_settings_detail(&mut self, target: SettingsRouteTarget, cx: &mut Context<Self>) {
        let route = MobileRoute::SettingsDetail(target);
        if self.shell.navigation().top() == &route {
            return;
        }
        // 栈中已有同一目标时弹回那一层，不再叠一份同页副本（滚动起手重复触发时防叠栈）。
        if self
            .shell
            .navigation()
            .stack()
            .iter()
            .any(|item| item == &route)
        {
            while self.shell.navigation().depth() > 1
                && self.shell.navigation().top() != &route
            {
                if !self.go_back(cx) {
                    break;
                }
            }
            cx.notify();
            return;
        }
        self.shell.navigation_mut().push(route);
        cx.notify();
    }

    /// 把当前栈顶的设置目标单向同步到设置页内部状态；Regular 分支直接显示该分组。
    fn sync_settings_from_route(&self, cx: &mut App) {
        let top = self.shell.navigation().stack_for_tab(MobileTab::Profile).top();
        let settings_target = match top {
            MobileRoute::Knowledge => {
                Some(SettingsRouteTarget::default().with_tab(SettingsTab::Knowledge))
            }
            _ => top.settings_target().flatten(),
        };
        self.settings.update(cx, |surface, cx| {
            surface.sync_navigation_route(settings_target, cx);
        });
    }

    /// Profile 入口列表：卡片式呈现 Settings / Knowledge / Notifications，
    /// 只分发到既有页面，不直接铺 macOS 设置分组。
    fn profile_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let ui = self.tokens.ui;
        let spacing = self.tokens.spacing;
        let entries = [
            ("sidebar.panels.settings", LucideIcon::Settings, MobileRoute::SettingsSurface),
            ("sidebar.panels.knowledge", LucideIcon::BookOpen, MobileRoute::Knowledge),
            ("sidebar.panels.notifications", LucideIcon::Bell, MobileRoute::Notifications),
        ];
        let mut rows = div()
            .flex()
            .flex_col()
            .bg(rgb(ui.bg_card))
            .rounded(px(12.0))
            .overflow_hidden();
        for (index, (label_key, icon, route)) in entries.iter().enumerate() {
            if index > 0 {
                rows = rows.child(
                    div()
                        .h(px(1.0))
                        .ml(px(56.0))
                        .bg(rgb(ui.divider)),
                );
            }
            let target = route.clone();
            let label = self.i18n.t(label_key).to_string();
            rows = rows.child(
                div()
                    .id(gpui::ElementId::Name(format!("mobile-profile-route-{index}").into()))
                    .w_full()
                    .min_h(px(MIN_TOUCH_TARGET))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .on_click(cx.listener(move |root, _: &ClickEvent, _, cx| {
                        root.push_profile_route(target.clone(), cx);
                    }))
                    .child(
                        div()
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(7.0))
                            .bg(rgb(ui.accent))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon.path())
                                    .size(px(16.0))
                                    .text_color(rgb(ui.bg_card)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(15.0))
                            .text_color(rgb(ui.text))
                            .child(label),
                    )
                    .child(
                        svg()
                            .path(LucideIcon::ChevronRight.path())
                            .size(px(16.0))
                            .text_color(rgb(ui.text_muted)),
                    ),
            );
        }
        div()
            .size_full()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(spacing.three))
            .px(px(16.0))
            .pt(px(16.0))
            .bg(rgb(ui.bg))
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(ui.text_heading))
                    .child(self.i18n.t("sidebar.panels.profile")),
            )
            .child(rows)
            .into_any_element()
    }

    /// 运行时概览：直接读取共享 SSH 连接池的统计与连接摘要，复用桌面运行时的语义。
    fn runtime_overview(&self, _cx: &Context<Self>) -> AnyElement {
        let ui = self.tokens.ui;
        let stats = self.ssh_registry.stats();
        let summaries = self.ssh_registry.list_connection_summaries();
        let mut rows = div()
            .flex()
            .flex_col()
            .bg(rgb(ui.bg_card))
            .rounded(px(12.0))
            .overflow_hidden()
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(15.0))
                            .text_color(rgb(ui.text))
                            .child(self.i18n.t("sidebar.panels.connection_pool")),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(ui.text_muted))
                            .child(format!("{}", stats.total)),
                    ),
            );
        for summary in summaries {
            rows = rows.child(
                div()
                    .px(px(16.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(rgb(ui.divider))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(rgb(ui.text))
                            .child(summary.id),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(ui.text_muted))
                            .child(format!("{:?}", summary.state)),
                    ),
            );
        }
        div()
            .size_full()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(16.0))
            .pt(px(16.0))
            .bg(rgb(ui.bg))
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(ui.text_heading))
                    .child(self.i18n.t("sidebar.panels.runtime")),
            )
            .child(rows)
            .into_any_element()
    }

    /// 通知与审计页：复用桌面 `NotificationCenter`，含通知与审计标签页；
    /// 通知状态与活动标签由本视图持有，切换标签与筛选都走桌面同一套请求分发。
    fn notifications_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use oxideterm_gpui_shell::notifications::{NotificationActions, NotificationFrame};

        let host = cx.weak_entity();
        let async_cx = self.notification_async_cx.clone();
        let frame = NotificationFrame {
            tokens: self.tokens,
            i18n: self.i18n.clone(),
            notifications: self.notifications.clone(),
            active_view: self.notification_view,
            has_background: false,
            transition: false,
            actions: NotificationActions::Audit,
            request: Rc::new(move |request, _window, _| {
                let mut async_cx = async_cx.borrow_mut();
                let _ = host.update_in(&mut *async_cx, |root, window, cx| {
                    root.notification_request(request, window, cx)
                });
            }),
        };
        if self.notification_audit_view.is_none() {
            let service = oxideterm_audit::AuditService::start(
                oxideterm_settings::default_settings_path().with_file_name("audit.sqlite3"),
            );
            let state = oxideterm_gpui_audit::AuditState::new(service);
            let tokens = self.tokens;
            let i18n = self.i18n.clone();
            let audit = cx.new(|cx| {
                let frame_i18n = i18n.clone();
                let bindings = oxideterm_gpui_audit::AuditBindings {
                    frame: Rc::new(move |_| {
                        Some(oxideterm_gpui_audit::AuditFrame {
                            tokens,
                            i18n: frame_i18n.clone(),
                            has_background: false,
                        })
                    }),
                    is_showing: Rc::new(|_| true),
                    dispatch: Rc::new(|_, _| {}),
                    // 只读宿主既不提供导出落盘，也不提供回放终端。
                    save_export: Rc::new(|_, cx| cx.background_executor().spawn(async { None })),
                    playback: Rc::new(|_, _| None),
                    read_only: true,
                };
                oxideterm_gpui_audit::AuditView::new(
                    state,
                    bindings,
                    oxideterm_gpui_audit::AuditFrame {
                        tokens,
                        i18n,
                        has_background: false,
                    },
                    cx,
                )
            });
            self.notification_audit_view = Some(audit);
        }
        if let Some(page) = self.notification_center.as_ref() {
            page.update(cx, |center, cx| center.update_frame(frame, cx));
            return page.clone().into_any_element();
        }
        let page = cx.new(|_| {
            oxideterm_gpui_shell::notifications::NotificationCenter::new(
                frame,
                self.notification_audit_view
                    .clone()
                    .map(|audit| audit.into()),
            )
        });
        self.notification_center = Some(page.clone());
        page.into_any_element()
    }

    fn notification_request(
        &mut self,
        request: oxideterm_gpui_shell::notifications::NotificationRequest,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use oxideterm_gpui_shell::notifications::NotificationRequest;

        match request {
            NotificationRequest::SelectView(view) => {
                if self.notification_view != view {
                    self.notification_view = view;
                    if view == ActivityView::EventLog
                        && let Some(page) = self.notification_audit_view.clone()
                    {
                        page.update(cx, |audit, cx| audit.show_page(cx));
                    }
                    cx.notify();
                }
                return;
            }
            NotificationRequest::MarkRead(id) => self.notifications.mark_read(id),
            NotificationRequest::MarkAllRead => self.notifications.mark_all_read(),
            NotificationRequest::ToggleDnd => self.notifications.toggle_dnd(),
            NotificationRequest::CycleStatus => self.notifications.cycle_status_filter(),
            NotificationRequest::CycleSeverity => self.notifications.cycle_severity_filter(),
            NotificationRequest::CycleKind => self.notifications.cycle_kind_filter(),
            NotificationRequest::Clear => self.notifications.clear(),
            NotificationRequest::Dismiss(id) => self.notifications.remove(id),
            NotificationRequest::InvokeAction(_) => {}
        }
        cx.notify();
    }

    /// 一个路由对应的真实页面。
    fn page(
        &mut self,
        route: &MobileRoute,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match route {
            MobileRoute::ConnectionsCatalog => self.catalog.clone().into_any_element(),
            MobileRoute::SessionsList => self.sessions_empty(),
            MobileRoute::RuntimeOverview => self.runtime_overview(cx),
            MobileRoute::Profile => self.profile_page(cx),
            MobileRoute::SettingsSurface => div()
                .size_full()
                .flex_1()
                .min_h(px(0.0))
                .child(self.settings.clone())
                .into_any_element(),
            MobileRoute::SettingsDetail(_) => div()
                .size_full()
                .flex_1()
                .min_h(px(0.0))
                .child(self.settings.clone())
                .into_any_element(),
            MobileRoute::Knowledge => div()
                .size_full()
                .flex_1()
                .min_h(px(0.0))
                .child(self.settings.clone())
                .into_any_element(),
            MobileRoute::Notifications => self.notifications_page(cx),
            MobileRoute::Session { connection_id, .. } => {
                if self.pane_layout.contains_connection(connection_id) {
                    self.session_page(window, cx)
                } else {
                    self.sessions_empty()
                }
            }
            MobileRoute::ConnectionDetail(id) => self
                .detail_form
                .as_ref()
                .filter(|detail| detail.route_id == *id)
                .map(|detail| detail.view.clone().into_any_element())
                .unwrap_or_else(|| self.catalog.clone().into_any_element()),
            MobileRoute::SftpFiles(connection_id) => self
                .sftp_page
                .as_ref()
                .filter(|page| page.read(cx).connection_id() == connection_id)
                .map(|page| page.clone().into_any_element())
                .unwrap_or_else(|| self.sessions_empty()),
            MobileRoute::Forwards(connection_id) => self
                .forwards_page
                .as_ref()
                .filter(|page| page.read(cx).connection_id() == connection_id)
                .map(|page| page.clone().into_any_element())
                .unwrap_or_else(|| self.sessions_empty()),
            MobileRoute::Audit => self
                .audit_page
                .as_ref()
                .map(|page| page.clone().into_any_element())
                .unwrap_or_else(|| self.audit_entry(cx)),
            MobileRoute::AppLockSettings => self
                .app_lock_page
                .as_ref()
                .map(|page| page.clone().into_any_element())
                .unwrap_or_else(|| self.app_lock_entry(cx)),
            MobileRoute::Membership => self
                .membership_page
                .as_ref()
                .map(|page| page.clone().into_any_element())
                .unwrap_or_else(|| self.membership_entry(cx)),
        }
    }

    /// 会员入口：「我的」Tab 设置页下方一行触屏目标，压入会员与支付路由。
    fn membership_entry(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("mobile-membership-entry")
            .w_full()
            .min_h(px(MIN_TOUCH_TARGET))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_t_1()
            .border_color(rgb(self.tokens.ui.divider))
            .text_color(rgb(self.tokens.ui.text))
            .on_click(cx.listener(|root, _: &ClickEvent, _, cx| root.open_membership(cx)))
            .child(
                svg()
                    .path(LucideIcon::Sparkles.path())
                    .size(px(20.0))
                    .text_color(rgb(self.tokens.ui.accent)),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .child(self.i18n.t("settings_view.account.subscription_title")),
            )
            .into_any_element()
    }

    /// 会员页首次进入时构造：部署配置与登录态都在页面内部解析，
    /// 本视图只持有实体，离开路由后仍保留最近一次的服务端权益结果。
    pub(crate) fn open_membership(&mut self, cx: &mut Context<Self>) {
        if matches!(self.shell.navigation().top(), MobileRoute::Membership) {
            return;
        }
        if self.membership_page.is_none() {
            let tokens = self.tokens;
            let i18n = self.i18n.clone();
            let page = cx.new(|cx| crate::membership::MembershipPage::new(tokens, i18n, cx));
            self.membership_page = Some(page);
        }
        self.shell.navigation_mut().push(MobileRoute::Membership);
        cx.notify();
    }

    /// 语言入口：设置页下方一行触屏目标，点开系统选择器直接写回持久化语言，
    /// 不另建语言页面；与设置页既有语言下拉写入同一字段。
    fn language_entry(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("mobile-language-entry")
            .w_full()
            .min_h(px(MIN_TOUCH_TARGET))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_t_1()
            .border_color(rgb(self.tokens.ui.divider))
            .text_color(rgb(self.tokens.ui.text))
            .on_click(cx.listener(|root, _: &ClickEvent, _, cx| root.open_language_picker(cx)))
            .child(
                svg()
                    .path(LucideIcon::BookOpen.path())
                    .size(px(20.0))
                    .text_color(rgb(self.tokens.ui.accent)),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .child(self.i18n.t("settings_view.general.language")),
            )
            .into_any_element()
    }

    /// 语言选择器：选项 id 为持久化语言标签，回写由 `handle_system_ui_callback` 统一处理。
    fn open_language_picker(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "ios")]
        {
            let current = self.settings.read(cx).settings(cx).general.language;
            let languages = oxideterm_gpui_settings_view::language_options();
            let selected = languages.iter().position(|language| *language == current);
            let options = languages
                .iter()
                .map(|language| gpui_ios::SystemOption {
                    id: language.as_str().to_string(),
                    label: oxideterm_gpui_settings_view::select_menu::language_label(*language),
                })
                .collect();
            gpui_ios::present_option_picker(
                self.i18n.t("settings_view.general.language"),
                options,
                selected,
                self.i18n.t("common.actions.cancel"),
                self.i18n.t("common.actions.confirm"),
                None,
            );
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = cx;
        }
    }

    /// 应用锁入口：与审计入口同规格的 44pt 触屏行，压入凭证管理路由。
    fn app_lock_entry(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("mobile-app-lock-entry")
            .w_full()
            .min_h(px(MIN_TOUCH_TARGET))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_t_1()
            .border_color(rgb(self.tokens.ui.divider))
            .text_color(rgb(self.tokens.ui.text))
            .on_click(cx.listener(|root, _: &ClickEvent, _, cx| root.open_app_lock_settings(cx)))
            .child(
                svg()
                    .path(LucideIcon::Lock.path())
                    .size(px(20.0))
                    .text_color(rgb(self.tokens.ui.accent)),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .child(self.i18n.t("settings_view.general.app_lock_title")),
            )
            .into_any_element()
    }

    /// 应用锁设置页复用壳自持的锁实体：设置页改动后启动拦截立即读到新状态。
    pub(crate) fn open_app_lock_settings(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.shell.navigation().top(),
            MobileRoute::AppLockSettings
        ) {
            return;
        }
        if self.app_lock_page.is_none() {
            let lock = self.app_lock.clone();
            let tokens = self.tokens;
            let i18n = self.i18n.clone();
            let page = cx.new(|cx| {
                crate::app_lock::AppLockSettingsPage::new(lock, tokens, i18n, cx)
            });
            self.app_lock_page = Some(page);
        }
        self.shell
            .navigation_mut()
            .push(MobileRoute::AppLockSettings);
        cx.notify()
    }

    /// 审计入口：「我的」Tab 的设置页下方一行 44pt 触屏目标，压入只读审计路由。
    fn audit_entry(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("mobile-audit-entry")
            .w_full()
            .min_h(px(MIN_TOUCH_TARGET))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_t_1()
            .border_color(rgb(self.tokens.ui.divider))
            .text_color(rgb(self.tokens.ui.text))
            .on_click(cx.listener(|root, _: &ClickEvent, _, cx| root.open_audit(cx)))
            .child(
                svg()
                    .path(LucideIcon::History.path())
                    .size(px(20.0))
                    .text_color(rgb(self.tokens.ui.accent)),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .child(self.i18n.t("event_log.audit.title")),
            )
            .into_any_element()
    }

    /// 只读审计页复用桌面 `AuditView`：只读能力由 `AuditBindings::read_only` 声明，
    /// 不另建移动端审计模型，也不新增上报路径。
    pub(crate) fn open_audit(&mut self, cx: &mut Context<Self>) {
        if matches!(self.shell.navigation().top(), MobileRoute::Audit) {
            return;
        }
        if self.audit_page.is_none() {
            let service = oxideterm_audit::AuditService::start(
                oxideterm_settings::default_settings_path().with_file_name("audit.sqlite3"),
            );
            let state = oxideterm_gpui_audit::AuditState::new(service);
            let tokens = self.tokens;
            let i18n = self.i18n.clone();
            let page = cx.new(|cx| {
                let frame_i18n = i18n.clone();
                let bindings = oxideterm_gpui_audit::AuditBindings {
                    frame: Rc::new(move |_| {
                        Some(oxideterm_gpui_audit::AuditFrame {
                            tokens,
                            i18n: frame_i18n.clone(),
                            has_background: false,
                        })
                    }),
                    is_showing: Rc::new(|_| true),
                    dispatch: Rc::new(|_, _| {}),
                    // 只读宿主既不提供导出落盘，也不提供回放终端。
                    save_export: Rc::new(|_, cx| cx.background_executor().spawn(async { None })),
                    playback: Rc::new(|_, _| None),
                    read_only: true,
                };
                oxideterm_gpui_audit::AuditView::new(
                    state,
                    bindings,
                    oxideterm_gpui_audit::AuditFrame {
                        tokens,
                        i18n,
                        has_background: false,
                    },
                    cx,
                )
            });
            self.audit_page = Some(page);
        }
        // 每次进入都重新查询本地数据库，保证看到的是最新记录。
        if let Some(page) = self.audit_page.clone() {
            page.update(cx, |page, cx| page.show_page(cx));
        }
        self.shell.navigation_mut().push(MobileRoute::Audit);
        cx.notify();
    }

    fn page_for_kind(
        &mut self,
        kind: &TabKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match kind {
            TabKind::SessionManager => self.catalog.clone().into_any_element(),
            TabKind::Runtime => self.runtime_overview(cx),
            TabKind::Settings => self.profile_page(cx),
            TabKind::Workspace => {
                let route = self.shell.navigation().top().clone();
                self.page(&route, window, cx)
            }
            _ => self.sessions_empty(),
        }
    }

    /// 原生导航栏的页面标题：复用紧凑壳的标题文案规则，不新增文案键。
    fn route_title_for(&self, route: &MobileRoute) -> String {
        match route {
            MobileRoute::ConnectionDetail(id) if id.is_empty() => {
                self.i18n.t("sessionManager.toolbar.new_connection").to_string()
            }
            MobileRoute::ConnectionDetail(id) => self
                .connection_store
                .get(id)
                .map(|connection| connection.name.clone())
                .unwrap_or_else(|| self.i18n.t(route.title_key()).to_string()),
            MobileRoute::SftpFiles(connection_id) | MobileRoute::Forwards(connection_id) => self
                .connection_store
                .get(connection_id)
                .map(|connection| connection.name.clone())
                .unwrap_or_else(|| self.i18n.t(route.title_key()).to_string()),
            MobileRoute::Session { title, .. } => title.clone(),
            _ => self.i18n.t(route.title_key()).to_string(),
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
        // 紧凑布局的原生导航栏与底部 Tab 由 UIKit 绘制；GPUI 只渲染内容区与叠加面板，
        // 因此这里不再自绘顶部返回按钮，也不再挂 GPUI 返回手势监听。
        let insets = window.insets();
        // 键盘（含系统附件）高度由底部 Tab 栏让出，工具栏不再在内容区另占一段高度。
        let safe_bottom = f32::from(insets.safe_area.bottom);
        let ime_bottom = f32::from(insets.ime.bottom);
        let page = div()
            .id("mobile-compact-body")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .flex()
            .flex_col()
            .pl(px(f32::from(window.insets().safe_area.left)))
            .pr(px(f32::from(window.insets().safe_area.right)))
            .when(self.compact_back_title.is_none(), |page| {
                page.pt(px(f32::from(window.insets().safe_area.top)))
            })
            .on_key_down(cx.listener(|root, event: &KeyDownEvent, window, cx| {
                // 外接键盘在 iPhone 上同样可用：面板按键统一在这里先认领。
                if root.handle_palette_key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child({
                let route = self.shell.navigation().top().clone();
                let page = self.page(&route, window, cx);
                #[cfg(target_os = "ios")]
                if let Some(title) = self.compact_back_title.clone() {
                    let ui = self.tokens.ui;
                    let back_label = self.i18n.t("modals.import.back").to_string();
                    // 二级页高度链全程为 flex_1（0% basis）时在不定高父级上解析为 0，
                    // 内容行永不预绘制；显式给出根容器按底部让位扣除后的可用高度。
                    let back_wrapper_height =
                        f32::from(window.viewport_size().height) - safe_bottom - ime_bottom;
                    return div()
                        .flex_1()
                        .h(px(back_wrapper_height))
                        .min_h(px(0.0))
                        .flex()
                        .flex_col()
                        .pt(px(f32::from(window.insets().safe_area.top)))
                        .child(
                            div()
                                .h(px(44.0))
                                .px(px(16.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .border_b_1()
                                .border_color(rgb(ui.divider))
                                .child(
                                    div()
                                        .id("mobile-compact-back")
                                        .min_h(px(MIN_TOUCH_TARGET))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .on_click(cx.listener(|root, _: &ClickEvent, _, cx| {
                                            root.go_back(cx);
                                            cx.notify();
                                        }))
                                        .child(
                                            svg()
                                                .path(LucideIcon::ChevronLeft.path())
                                                .size(px(18.0))
                                                .text_color(rgb(ui.accent)),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(15.0))
                                                .text_color(rgb(ui.accent))
                                                .child(back_label),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_align(gpui::TextAlign::Center)
                                        .pr(px(64.0))
                                        .text_size(px(16.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(ui.text_heading))
                                        .child(title),
                                ),
                        )
                        .child(page)
                        .into_any_element();
                }
                page
            });
        // 触屏工具栏已改为系统 input accessory：随键盘升起，不再占 GPUI 内容区，
        // 底部仍按安全区加键盘高度让位，不对工具栏重复让位。
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .pb(px(safe_bottom + ime_bottom))
            .bg(rgb(self.tokens.ui.bg))
            .text_color(rgb(self.tokens.ui.text))
            .child(page)
            .when(self.palette.read(cx).is_open(cx), |body| {
                body.child(self.palette.clone())
            })
            .children(
                self.ai_drawer
                    .as_ref()
                    .filter(|drawer| drawer.read(cx).is_open())
                    .map(|drawer| drawer.clone()),
            )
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
        let mut overlays = OverlayStack::default();
        overlays.at(1);
        if self.palette.read(cx).is_open(cx) {
            overlays.extend([self.palette.clone().into_any_element()]);
        }
        if let Some(drawer) = self
            .ai_drawer
            .as_ref()
            .filter(|drawer| drawer.read(cx).is_open())
        {
            overlays.extend([drawer.clone().into_any_element()]);
        }
        let content = ShellFrameSlots {
            environment,
            // 触摸目标不依赖键盘导航，但仍跟踪焦点句柄，便于后续阶段接入输入。
            root: div()
                .id("mobile-regular-root")
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|root, event: &KeyDownEvent, window, cx| {
                    // 外接键盘在 iPad 上是主要输入：命令面板的快捷键在根视图统一认领。
                    if root.handle_palette_key(event, window, cx) {
                        cx.stop_propagation();
                    }
                }))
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
                // 触屏工具栏同样走系统 input accessory（见 sync_keyboard_accessory），
                // 这里不再绘制 GPUI 工具栏，底部由根插槽的安全区/键盘让位处理。
                .child(self.page_for_kind(&self.active_kind(), window, cx))
                .into_any_element(),
            right_panel: RailElements::default(),
            right_rail: None,
            overlays,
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

    /// 常规布局侧栏中的导航列表：四行 44pt 触屏目标，对应紧凑布局的四个 Tab。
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
        // 本阶段标签页就是四个移动端主页，不提供新建、关闭与拖拽。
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
                // 侧栏选中的页面决定主导航；移动端有四个主页面，其余分区归入会话。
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

impl oxideterm_gpui_shell::panes::PaneHost for RootView {
    fn mount_pane(
        &mut self,
        _tab: oxideterm_workspace::TabId,
        pane: oxideterm_workspace::PaneId,
        content: oxideterm_gpui_shell::panes::PaneContent,
        split: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<oxideterm_gpui_shell::panes::MountedPane> {
        use oxideterm_gpui_shell::panes::{MountedPane, PaneContent};
        // 移动端会话页只承载终端：页面内容走各自的路由，不进入窗格树。
        let PaneContent::Terminal(_) = content else {
            return None;
        };
        let session = self.pane_layout.pane(pane)?;
        Some(MountedPane {
            // 分屏后每个窗格都需要标题条区分身份；单窗格时不占空间。
            title: if split {
                session.title.clone()
            } else {
                String::new()
            },
            body: session.pane.clone().into_any_element(),
            // 终端自带输入处理，点击时按捕获阶段选中窗格。
            capture_focus: true,
            toolbar: None,
            overlays: Vec::new(),
        })
    }

    fn pane_request(
        &mut self,
        request: oxideterm_gpui_shell::panes::ShellPaneRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use oxideterm_gpui_shell::panes::ShellPaneRequest;
        match request {
            ShellPaneRequest::Focus(_, pane, _) => {
                self.focus_pane(pane, window, cx);
                true
            }
            ShellPaneRequest::ToggleZoom(_, _) => {
                if self.pane_layout.toggle_zoom() {
                    cx.notify();
                }
                true
            }
            ShellPaneRequest::Swap(_, source, target) => {
                if self.pane_layout.swap_panes(source, target) {
                    cx.notify();
                }
                true
            }
            ShellPaneRequest::ClosePane(_, pane, _) => {
                self.close_pane(pane, window, cx);
                true
            }
            ShellPaneRequest::StartResize(drag) => {
                self.pane_layout.set_drag(Some(drag));
                cx.notify();
                true
            }
            ShellPaneRequest::Resize(_, group, sizes) => {
                if self.pane_layout.update_group_sizes(group, &sizes) {
                    cx.notify();
                }
                true
            }
            ShellPaneRequest::Reset(_, group) => {
                if self.pane_layout.reset_group_sizes(group) {
                    cx.notify();
                }
                true
            }
            // 移动端没有跨窗口拖出与拖放合流。
            ShellPaneRequest::MoveOut(..) | ShellPaneRequest::Drop { .. } => false,
        }
    }
}

impl NativeContentAdapter for RootView {
    fn title_for(&self, route: &str) -> String {
        NativeRoute::parse(route)
            .map(|(_, route)| self.route_title_for(&route))
            .unwrap_or_default()
    }

    fn tab_titles(&self) -> [String; 4] {
        MobileTab::ALL.map(|tab| self.i18n.t(tab.label_key()).to_string())
    }

    fn tab_symbol_names(&self) -> [String; 4] {
        MobileTab::ALL.map(|tab| tab.native_symbol_name().to_string())
    }
}

impl RootView {
    /// 每帧把四栈的路径与当前 Tab 同步给原生导航；原生侧会复用已存在的页面控制器。
    #[cfg(target_os = "ios")]
    fn sync_native_navigation(&self) {
        if self.shell.layout() == LayoutMode::Regular {
            self.native_navigation.restore_regular();
            return;
        }
        let stacks: [Vec<String>; 4] = std::array::from_fn(|index| {
            let tab = MobileTab::ALL[index];
            self.shell
                .navigation()
                .stack_for_tab(tab)
                .iter()
                .map(|route| NativeRoute::new(index, route).as_str().to_owned())
                .collect::<Vec<_>>()
        });
        let refs = stacks.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let routes: [&[String]; 4] = [refs[0], refs[1], refs[2], refs[3]];
        self.native_navigation
            .sync(routes, self.shell.navigation().active_tab().index(), self);
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 每帧按当前可用尺寸重算：旋转、分屏与 Slide Over 都会改变它。
        let layout_changed = self.shell.apply_viewport(window.viewport_size());
        // Compact 栈由 UINavigationController 承载转场与返回手势；Regular 恢复 GPUI 外壳。
        #[cfg(target_os = "ios")]
        self.sync_native_navigation();
        #[cfg(target_os = "ios")]
        self.present_catalog_delete_if_needed(cx);
        // 布局模式变化时把当前栈顶设置目标同步到设置页：Regular 直接显示该分组，
        // 切回 Compact 时按当前目标决定停在列表或分组页；三栈内容不清空。
        if layout_changed {
            self.sync_settings_from_route(cx);
        }
        // 系统外观可能在两次设置事件之间变化，渲染时补一次同步。
        self.sync_keyboard_accessory(cx);
        let dark = is_dark(window.appearance());
        if dark != self.dark {
            self.sync_environment(dark, cx);
        }
        let compact = self.shell.layout() == LayoutMode::Compact;
        // 导航栏隐藏后二级页的返回入口由 GPUI 自绘；按当前栈深度决定是否显示。
        #[cfg(target_os = "ios")]
        if compact && self.shell.navigation().depth() > 1 {
            let title = self.route_title_for(self.shell.navigation().top());
            self.compact_back_title = Some(title);
        } else {
            self.compact_back_title = None;
        }
        self.settings.update(cx, |surface, cx| {
            surface.set_compact_stack_mode(compact, cx);
            // 非设置页的路由不要把设置内部目标复位为默认分组，避免从其它 Tab 返回时丢失分组。
            let top = self.shell.navigation().top();
            if matches!(top, MobileRoute::Knowledge) {
                surface.sync_navigation_route(
                    Some(SettingsRouteTarget::default().with_tab(SettingsTab::Knowledge)),
                    cx,
                );
            } else if let Some(settings_target) = top.settings_target() {
                surface.sync_navigation_route(settings_target, cx);
            }
        });
        match self.shell.layout() {
            LayoutMode::Compact => self.compact(window, cx),
            LayoutMode::Regular => self.regular(window, cx),
        }
    }
}
