//! 移动端单会话：持有真实终端视图，并提供触屏控制序列工具栏。
//!
//! 连接的物理生命周期由 `SshConnectionRegistry` 持有，本模块只登记终端消费者，
//! 因此退出页面不会连带断开仍被其它消费者使用的节点。

use std::sync::Arc;

use gpui::{AppContext, Entity};
use oxideterm_connections::ConnectionStore;
use oxideterm_gpui_terminal::{TerminalPane, TerminalUiPreferences, TerminalUiTheme};
use oxideterm_i18n::I18n;
use oxideterm_session_adapter::{
    managed_key_resolver_from_store, ssh_config_from_saved_connection,
};
use oxideterm_settings::PersistedSettings;
use oxideterm_ssh::{ConnectionConsumer, SshConnectionRegistry, SshPromptHandler};
use oxideterm_terminal::SshSessionConfig;
use oxideterm_theme::ThemeTokens;

/// 工具栏按钮对应的原始控制序列；直接送进 PTY，不经过键盘事件层。
const CONTROL_SEQUENCES: [(&str, &[u8]); 7] = [
    ("ctrl", b"\x03"),
    ("esc", b"\x1b"),
    ("tab", b"\t"),
    ("up", b"\x1b[A"),
    ("down", b"\x1b[B"),
    ("left", b"\x1b[D"),
    ("right", b"\x1b[C"),
];

pub struct MobileSession {
    pub title: String,
    pub pane: Entity<TerminalPane>,
}

impl MobileSession {
    /// 从已保存连接构造 SSH 会话；连接不存在或配置不可用时不压入会话页。
    pub fn try_open(
        connection_id: &str,
        store: &ConnectionStore,
        settings: &PersistedSettings,
        registry: &SshConnectionRegistry,
        runtime: Arc<tokio::runtime::Runtime>,
        prompt_handler: Arc<dyn SshPromptHandler>,
        tokens: ThemeTokens,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> Option<Self> {
        let connection = store.get(connection_id)?;
        let ssh_config = ssh_config_from_saved_connection(store, settings, connection)?;
        let title = connection.name.clone();
        let config = SshSessionConfig::for_dedicated_connection(ssh_config, None)
            .with_registry(
                registry.clone(),
                ConnectionConsumer::Terminal(next_consumer_id(connection_id)),
            )
            .with_prompt_handler(prompt_handler)
            .with_managed_key_resolver(managed_key_resolver_from_store(store))
            .with_deferred_pty(true)
            .with_runtime(runtime);
        let pane = cx
            .new(|cx| {
                TerminalPane::new_ssh_with_preferences(config, terminal_preferences(tokens), window, cx)
                    .expect("failed to start the mobile SSH terminal")
            });
        Some(Self {
            title,
            pane,
        })
    }

    /// 在已连接的节点上再开一个终端通道：复用同一物理连接，不重复认证。
    ///
    /// 节点尚未连上（没有连接句柄）时返回 `None`，调用方保持原窗格不变，
    /// 不去新建一条无人管理的连接。
    pub fn try_split(
        handle: oxideterm_ssh::SshConnectionHandle,
        connection_id: &str,
        store: &ConnectionStore,
        registry: &SshConnectionRegistry,
        runtime: Arc<tokio::runtime::Runtime>,
        tokens: ThemeTokens,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> Option<Self> {
        let handle_connection_id = handle.connection_id().to_owned();
        let connection = store.get(connection_id)?;
        let config = SshSessionConfig::for_existing_connection(
            handle_connection_id,
            connection.host.clone(),
            connection.port,
            connection.username.clone(),
        )
        .with_registry(
            registry.clone(),
            ConnectionConsumer::Terminal(next_consumer_id(connection_id)),
        )
        .with_deferred_pty(true)
        .with_runtime(runtime);
        let pane = cx
            .new(|cx| {
                TerminalPane::new_ssh_with_preferences(config, terminal_preferences(tokens), window, cx)
                    .expect("failed to start the split mobile SSH terminal")
            });
        Some(Self {
            title: connection.name.clone(),
            pane,
        })
    }
}

/// 同一连接可以有多个终端窗格，注册表按消费者身份计数；
/// 重复身份会让第二个窗格少登记一次租约，因此每次开终端都取一个新序号。
fn next_consumer_id(connection_id: &str) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    format!(
        "mobile:{connection_id}:{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

fn terminal_preferences(tokens: ThemeTokens) -> TerminalUiPreferences {
    let mut preferences = TerminalUiPreferences::default();
    preferences.theme = TerminalUiTheme::from_tokens(tokens);
    preferences
}

/// 附件工具栏中的一个按钮规格；文案已完成国际化，动作只以预定义 id 回传。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TouchToolbarItem {
    pub id: String,
    pub label: String,
}

/// 控制序列按钮对应的原始字节；直接送进 PTY，不经过键盘事件层。
pub fn touch_toolbar_sequence(id: &str) -> Option<&'static [u8]> {
    CONTROL_SEQUENCES
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, bytes)| *bytes)
}

/// 触屏工具栏的按钮序列：控制序列、分屏、SFTP、转发与快捷命令入口，文案键不变。
/// 工具栏本身由系统 input accessory 承载（见 gpui_ios 的 keyboard_accessory），
/// 这里只给出按钮规格，不再绘制 GPUI 工具栏。
pub fn touch_toolbar_items(
    i18n: &I18n,
    settings: &PersistedSettings,
) -> Vec<TouchToolbarItem> {
    let mut items = CONTROL_SEQUENCES
        .iter()
        .map(|(id, _)| TouchToolbarItem {
            id: (*id).to_owned(),
            label: i18n.t(&format!("terminal.touch_toolbar.{id}")),
        })
        .collect::<Vec<_>>();
    // 分屏入口放在触屏工具栏：iPad 上没有硬件键盘，面板之外也需要一键分屏。
    for (id, label_key) in [
        (
            "mobile-terminal-split-horizontal",
            "menu.terminal.split_horizontal",
        ),
        (
            "mobile-terminal-split-vertical",
            "menu.terminal.split_vertical",
        ),
    ] {
        items.push(TouchToolbarItem {
            id: id.to_owned(),
            label: i18n.t(label_key),
        });
    }
    items.push(TouchToolbarItem {
        id: "mobile-terminal-sftp-entry".to_owned(),
        label: i18n.t("sidebar.panels.sftp"),
    });
    items.push(TouchToolbarItem {
        id: "mobile-terminal-forwards-entry".to_owned(),
        label: i18n.t("sidebar.panels.forwards"),
    });
    if settings.terminal.command_bar.quick_commands_enabled {
        items.push(TouchToolbarItem {
            id: "mobile-terminal-quick-commands-entry".to_owned(),
            label: i18n.t("terminal.quick_commands.title"),
        });
    }
    items
}
