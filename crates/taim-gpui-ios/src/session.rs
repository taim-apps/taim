//! 移动端单会话：持有真实终端视图，并提供触屏控制序列工具栏。
//!
//! 连接的物理生命周期由 `SshConnectionRegistry` 持有，本模块只登记终端消费者，
//! 因此退出页面不会连带断开仍被其它消费者使用的节点。

use std::sync::Arc;

use gpui::{AnyElement, AppContext, ClickEvent, Context, Entity, SharedString, px, rgb};
use oxideterm_connections::ConnectionStore;
use oxideterm_gpui_terminal::{
    TerminalPane, TerminalToolbarActionSpec, TerminalUiPreferences, TerminalUiTheme,
};
use oxideterm_i18n::I18n;
use oxideterm_session_adapter::{
    managed_key_resolver_from_store, ssh_config_from_saved_connection,
};
use oxideterm_settings::PersistedSettings;
use oxideterm_ssh::{ConnectionConsumer, SshConnectionRegistry};
use oxideterm_terminal::SshSessionConfig;
use oxideterm_theme::ThemeTokens;

use crate::navigation::MIN_TOUCH_TARGET;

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
    pub connection_id: String,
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
                ConnectionConsumer::Terminal(connection_id.to_owned()),
            )
            .with_managed_key_resolver(managed_key_resolver_from_store(store))
            .with_deferred_pty(true)
            .with_runtime(runtime);
        let mut preferences = TerminalUiPreferences::default();
        preferences.theme = TerminalUiTheme::from_tokens(tokens);
        let pane = cx
            .new(|cx| {
                TerminalPane::new_ssh_with_preferences(config, preferences, window, cx)
                    .expect("failed to start the mobile SSH terminal")
            });
        Some(Self {
            connection_id: connection_id.to_owned(),
            title,
            pane,
        })
    }
}

/// 触屏控制栏：按钮的文案与动作规格都来自通用终端组件，命中区不小于 44pt。
pub fn touch_toolbar(
    i18n: &I18n,
    tokens: ThemeTokens,
    settings: &PersistedSettings,
    cx: &mut Context<crate::root::RootView>,
) -> AnyElement {
    use gpui::{ElementId, IntoElement, div, prelude::*};
    use oxideterm_gpui_ui::button::{ButtonOptions, ButtonRadius, ButtonSize, ButtonVariant, ToolbarButtonOptions, toolbar_button};

    let mut row = div()
        .id("mobile-terminal-touch-toolbar")
        .flex_none()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .pt(px(8.0))
        .pb(px(8.0))
        .bg(rgb(tokens.ui.bg_panel))
        .border_t_1()
        .border_color(rgb(tokens.ui.divider));
    for (id, sequence) in CONTROL_SEQUENCES {
        let spec = TerminalToolbarActionSpec {
            id: (*id).into(),
            label: i18n.t(&format!("terminal.touch_toolbar.{id}")),
            enabled: true,
            active: false,
            disabled_hint: None,
        };
        let options = ToolbarButtonOptions {
            button: ButtonOptions {
                variant: ButtonVariant::Outline,
                size: ButtonSize::Default,
                radius: ButtonRadius::Md,
                disabled: !spec.enabled,
            },
            has_background: true,
            height: Some(MIN_TOUCH_TARGET),
            min_width: Some(MIN_TOUCH_TARGET),
            ..Default::default()
        };
        // 工具栏只发送预定义序列，不暴露指针或文本输入语义。
        row = row.child(
            toolbar_button(&tokens, spec.label, None, options)
                .id(ElementId::Name(spec.id))
                .on_click(cx.listener(move |root, _event, _window, cx| {
                    if let Some(session) = root.active_session() {
                        session.pane.update(cx, |pane, cx| {
                            pane.send_command_sender_raw_bytes(sequence, cx);
                        });
                    }
                })),
        );
    }
    let files_label = i18n.t("sidebar.panels.sftp");
    row = row.child(
        toolbar_button(
            &tokens,
            files_label.clone(),
            None,
            ToolbarButtonOptions {
                button: ButtonOptions {
                    variant: ButtonVariant::Secondary,
                    size: ButtonSize::Default,
                    radius: ButtonRadius::Md,
                    disabled: false,
                },
                has_background: true,
                height: Some(MIN_TOUCH_TARGET),
                min_width: Some(MIN_TOUCH_TARGET),
                ..Default::default()
            },
        )
        .id("mobile-terminal-sftp-entry")
        .aria_label(SharedString::from(files_label))
        .on_click(cx.listener(|root, _: &ClickEvent, _, cx| {
            root.open_sftp(cx);
        })),
    );
    let forwards_label = i18n.t("sidebar.panels.forwards");
    row = row.child(
        toolbar_button(
            &tokens,
            forwards_label.clone(),
            None,
            ToolbarButtonOptions {
                button: ButtonOptions {
                    variant: ButtonVariant::Secondary,
                    size: ButtonSize::Default,
                    radius: ButtonRadius::Md,
                    disabled: false,
                },
                has_background: true,
                height: Some(MIN_TOUCH_TARGET),
                min_width: Some(MIN_TOUCH_TARGET),
                ..Default::default()
            },
        )
        .id("mobile-terminal-forwards-entry")
        .aria_label(SharedString::from(forwards_label))
        .on_click(cx.listener(|root, _: &ClickEvent, _, cx| {
            root.open_forwards(cx);
        })),
    );
    if settings.terminal.command_bar.quick_commands_enabled {
        row = row.child(crate::quick_commands::quick_commands_entry(
            i18n, tokens, cx,
        ));
    }
    row.into_any_element()
}
