//! 移动端连接列表的主机密钥预检：与桌面端共用同一信任存储与确认弹层。

use std::{rc::Rc, sync::Arc};

use gpui::{AnyElement, AnyWindowHandle, App, Context, Entity, Window, div, prelude::*, px, rgb};
use oxideterm_gpui_connections::views::{
    ConnectionsEnvironment, ConnectionsSelectableText, HostKeyFrame, HostKeyPresentation,
    PortableHostKeyDialog,
};
use oxideterm_i18n::I18n;
use oxideterm_ssh::{HostKeyRouteStatus, HostKeyStatus, PublicKey, check_host_key_route_with_key};
use oxideterm_theme::ThemeTokens;

use crate::root::RootView;

/// 预检通过后打开终端；由 GPUI 主线程回调，不跨线程捕获窗口与状态实体。
/// 仅传窗口句柄，由回调在脱离当前窗口更新栈后自行发起更新。
pub(super) type HostKeyContinue = Rc<dyn Fn(AnyWindowHandle, &mut App) + 'static>;

/// 一次主机密钥预检的所有输入；只含可跨线程移动的字段，不捕获 GPUI 对象。
struct PreflightRequest {
    host: String,
    port: u16,
    timeout_secs: u64,
    upstream_proxy: Option<oxideterm_ssh::UpstreamProxyConfig>,
    proxy_command: Option<oxideterm_ssh::ProxyCommandConfig>,
    legacy_compatibility: bool,
    algorithms: oxideterm_connections::SshAlgorithmPreferences,
    tokens: ThemeTokens,
    i18n: I18n,
    on_continue: HostKeyContinue,
}

pub(super) struct MobileHostKeyGate {
    dialog: Option<Entity<PortableHostKeyDialog>>,
    preflight_key: Option<PublicKey>,
}

impl MobileHostKeyGate {
    pub(super) fn new() -> Self {
        Self {
            dialog: None,
            preflight_key: None,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// 对已保存连接执行与桌面端相同的主机密钥预检；已信任时直接回调，否则弹出确认框。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn open(
        &mut self,
        config: oxideterm_ssh::SshConfig,
        runtime: Arc<tokio::runtime::Runtime>,
        tokens: ThemeTokens,
        i18n: I18n,
        on_continue: HostKeyContinue,
        window: &mut Window,
        cx: &mut Context<RootView>,
    ) {
        let request = PreflightRequest {
            host: config.host.clone(),
            port: config.port,
            timeout_secs: config.timeout_secs,
            upstream_proxy: config.upstream_proxy.clone(),
            proxy_command: config.proxy_command.clone(),
            legacy_compatibility: config.legacy_ssh_compatibility,
            algorithms: config.ssh_algorithms.clone(),
            tokens,
            i18n,
            on_continue,
        };
        let error_host = request.host.clone();
        let weak = cx.weak_entity();
        let window_handle = window.window_handle();
        cx.spawn_in(window, async move |_, cx| {
            // 预检需要 Tokio 的时钟与网络驱动；GPUI 后台执行器不在 Tokio runtime 中。
            let task = runtime.spawn(async move {
                check_host_key_route_with_key(
                    &request.host,
                    request.port,
                    request.timeout_secs,
                    request.upstream_proxy.as_ref(),
                    request.proxy_command.as_ref(),
                    request.legacy_compatibility,
                    &request.algorithms,
                )
                .await
            });
            let result = match task.await {
                Ok(result) => result,
                Err(error) => HostKeyRouteStatus {
                    host: error_host,
                    port: request.port,
                    status: HostKeyStatus::Error {
                        message: format!("host key preflight task failed: {error}"),
                    },
                    key: None,
                },
            };
            let _ = weak.update_in(cx, |root, window, cx| {
                root.finish_host_key_preflight(
                    result,
                    request.tokens,
                    request.i18n,
                    request.on_continue,
                    window_handle,
                    window,
                    cx,
                );
            });
        })
        .detach();
    }

    /// 复用共享的主机密钥确认弹层；用户选择后按桌面端同一策略学习或只信任本次。
    pub(super) fn show_dialog(
        &mut self,
        result: HostKeyRouteStatus,
        tokens: ThemeTokens,
        i18n: I18n,
        on_continue: HostKeyContinue,
        window_handle: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<RootView>,
    ) {
        let HostKeyRouteStatus {
            host,
            port,
            status,
            key,
        } = result;
        let presentation = match &status {
            HostKeyStatus::Verified => return,
            HostKeyStatus::Unknown {
                fingerprint,
                key_type,
            } => HostKeyPresentation::Unknown {
                fingerprint: fingerprint.clone(),
                key_type: key_type.clone(),
            },
            HostKeyStatus::Changed {
                expected_fingerprint,
                actual_fingerprint,
                key_type,
            } => HostKeyPresentation::Changed {
                expected_fingerprint: expected_fingerprint.clone(),
                actual_fingerprint: actual_fingerprint.clone(),
                key_type: key_type.clone(),
            },
            HostKeyStatus::Error { message } => HostKeyPresentation::Error {
                message: message.clone(),
            },
        };
        let frame = HostKeyFrame {
            host: host.clone(),
            port,
            status: presentation,
            visible: true,
        };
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
                ConnectionsEnvironment { tokens, i18n },
                frame,
                selectable_text,
                move |decision, cx| {
                    let _ = weak.update_in(cx, |root, window, cx| {
                        root.handle_host_key_decision(
                            decision,
                            host,
                            port,
                            status.clone(),
                            on_continue.clone(),
                            window_handle,
                            window,
                            cx,
                        );
                    });
                },
                window,
                cx,
            )
        });
        self.dialog = Some(view);
        self.preflight_key = key;
        cx.notify();
    }

    /// 仅保留本次预检捕获的公钥，关闭弹层即清除，不与后续会话混用。
    pub(super) fn key(&self) -> Option<PublicKey> {
        self.preflight_key.clone()
    }

    pub(super) fn element(&self) -> Option<AnyElement> {
        self.dialog
            .as_ref()
            .map(|dialog| dialog.clone().into_any_element())
    }

    pub(super) fn close(&mut self, cx: &mut Context<RootView>) {
        if self.dialog.take().is_some() {
            cx.notify();
        }
        self.preflight_key = None;
    }
}
