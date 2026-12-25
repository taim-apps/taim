//! 移动端远端文件页：复用 SSH 注册表里的真实连接与 SFTP 工作区状态。
//!
//! 页面只持有自己的消费者租约；退出页面只释放这份租约，不关闭终端仍在使用的物理连接。

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{
    AnyElement, ClickEvent, Context, Entity, PathPromptOptions, Render, SharedString, div,
    prelude::*, px, rgb,
};
use oxideterm_gpui_sftp::{
    SftpRemoteId, SftpSurfaceId, SftpWorkerResult, SftpWorkspaceEntity,
};
use oxideterm_gpui_ui::button::{
    ButtonOptions, ButtonRadius, ButtonSize, ButtonVariant, ToolbarButtonOptions, toolbar_button,
};
use oxideterm_i18n::I18n;
use oxideterm_sftp::{SftpFileEntry, SftpFileType, join_remote_path, load_sftp_listing, local_download_name};
use oxideterm_ssh::{ConnectionConsumer, ConnectionConsumerLease, SshConnectionHandle, SshConnectionRegistry};
use oxideterm_theme::ThemeTokens;

use crate::navigation::MIN_TOUCH_TARGET;

const SURFACE: SftpSurfaceId = SftpSurfaceId::Sidebar;

fn transfer_id(prefix: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("{prefix}-{millis}")
}

pub struct MobileSftpPage {
    connection_id: String,
    remote_id: SftpRemoteId,
    /// 与终端消费者并列登记；租约随页面释放，注册表才可能回收这条连接。
    _lease: Option<ConnectionConsumerLease>,
    handle: Option<SshConnectionHandle>,
    runtime: Arc<tokio::runtime::Runtime>,
    sftp: Entity<SftpWorkspaceEntity>,
    tokens: ThemeTokens,
    i18n: I18n,
    selected: Option<SftpFileEntry>,
    notice: Option<(String, Option<String>)>,
    load_inflight: bool,
    /// 等待在途请求回包时只保留最后一次重刷标记，避免并发覆盖目录结果。
    pending_reload: bool,
}

impl MobileSftpPage {
    pub fn new(
        connection_id: String,
        registry: &SshConnectionRegistry,
        runtime: Arc<tokio::runtime::Runtime>,
        tokens: ThemeTokens,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) -> Self {
        // 消费者 id 与连接 id 绑定：同一连接只允许一个移动端文件页持有 SFTP 租约。
        let consumer = ConnectionConsumer::Sftp(format!("mobile:{connection_id}"));
        let lease = registry.lease_consumer(&connection_id, consumer);
        let handle = lease.as_ref().map(|lease| lease.handle().clone());
        let remote_id = SftpRemoteId::Standalone(connection_id.clone());
        let sftp = cx.new(SftpWorkspaceEntity::new);
        sftp.update(cx, |sftp, _| sftp.activate_view(SURFACE, remote_id.clone()));
        let mut page = Self {
            connection_id,
            remote_id,
            _lease: lease,
            handle,
            runtime,
            sftp,
            tokens,
            i18n,
            selected: None,
            notice: None,
            load_inflight: false,
            pending_reload: false,
        };
        if page.handle.is_some() {
            page.request_load(cx);
        } else {
            let title = page.i18n.t("sftp.errors.connection_lost");
            page.set_notice(title, None, cx);
        }
        page
    }

    pub fn connection_id(&self) -> &str {
        &self.connection_id
    }

    pub fn set_environment(
        &mut self,
        tokens: ThemeTokens,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    fn set_notice(&mut self, title: String, detail: Option<String>, cx: &mut Context<Self>) {
        self.notice = Some((title, detail));
        cx.notify();
    }

    fn request_load(&mut self, cx: &mut Context<Self>) {
        if self.load_inflight {
            // 已有请求在途时只记一次后续刷新，避免覆盖正在返回的目录结果。
            self.pending_reload = true;
            return;
        }
        self.sftp.update(cx, |sftp, _| sftp.request_remote_load());
        self.spawn_load(cx);
    }

    fn spawn_load(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let Some(request) = self
            .sftp
            .update(cx, |sftp, _| sftp.start_remote_load(SURFACE, &self.remote_id))
        else {
            return;
        };
        self.load_inflight = true;
        let runtime = self.runtime.clone();
        let weak = cx.weak_entity();
        let i18n = self.i18n.clone();
        let session_id = format!("{}:sftp", request.remote_id.storage_key());
        let path = request.path.clone();
        let task = runtime.spawn(async move {
            load_sftp_listing(
                {
                    let handle = handle.clone();
                    move || {
                        let handle = handle.clone();
                        async move {
                            handle
                                .acquire_transfer_sftp()
                                .await
                                .map_err(|error| error.to_string())
                        }
                    }
                },
                &path,
            )
            .await
        });
        cx.spawn(async move |weak_entity, cx| {
            let result = match task.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            if let Err(error) = &result {
                let detail = Some(error.clone());
                let _ = weak.update(cx, |page, cx| {
                    page.set_notice(i18n.t("sftp.errors.directory_load_failed"), detail, cx)
                });
            }
            let _ = weak_entity.update(cx, |page, cx| {
                page.load_inflight = false;
                let mut effects = VecDeque::new();
                page.sftp.update(cx, |sftp, cx| {
                    sftp.reduce_worker_result(
                        SftpWorkerResult::RemoteList {
                            surface_id: request.surface_id,
                            remote_id: request.remote_id,
                            view_generation: request.view_generation,
                            session_id,
                            path: request.path,
                            result,
                        },
                        &mut effects,
                        cx,
                    );
                });
                if page.pending_reload {
                    page.pending_reload = false;
                    page.request_load(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn navigate(&mut self, path: String, cx: &mut Context<Self>) {
        self.selected = None;
        self.notice = None;
        self.sftp.update(cx, |sftp, _| sftp.apply_remote_path(path));
        self.request_load(cx);
    }

    fn go_up(&mut self, cx: &mut Context<Self>) {
        let path = self.sftp.read(cx).remote_path.clone();
        let parent = oxideterm_gpui_sftp::parent_path(&path, true);
        if parent != path {
            self.navigate(parent, cx);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.request_load(cx);
    }

    fn activate_file(&mut self, file: SftpFileEntry, cx: &mut Context<Self>) {
        if file.file_type == SftpFileType::Directory {
            self.navigate(file.path, cx);
            return;
        }
        self.selected = Some(file);
        self.notice = None;
        cx.notify();
    }

    fn upload(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let remote_dir = self.sftp.read(cx).remote_path.clone();
        let remote_dir = if remote_dir.trim().is_empty() {
            "/".to_owned()
        } else {
            remote_dir
        };
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from(self.i18n.t("sftp.context.upload"))),
        });
        cx.spawn(async move |weak_prompt, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let _ = weak_prompt.update(cx, |page, cx| {
                page.start_upload(handle, paths, remote_dir, cx)
            });
        })
        .detach();
    }

    fn start_upload(
        &self,
        handle: SshConnectionHandle,
        paths: Vec<PathBuf>,
        remote_dir: String,
        cx: &mut Context<Self>,
    ) {
        let runtime = self.runtime.clone();
        let weak = cx.weak_entity();
        let title = self.i18n.t("sftp.toast.upload_failed");
        let task = runtime.spawn(async move {
            let session = handle
                .acquire_transfer_sftp()
                .await
                .map_err(|error| error.to_string())?;
            for (index, path) in paths.into_iter().enumerate() {
                let Some(name) = path.file_name().map(|name| name.to_string_lossy().into_owned())
                else {
                    continue;
                };
                let local = path.to_string_lossy().into_owned();
                let remote = join_remote_path(&remote_dir, &name);
                session
                    .upload_file(
                        &local,
                        &remote,
                        &format!("{}-{}", transfer_id("mobile-upload"), index),
                        None,
                        None,
                    )
                    .await
                    .map_err(|error| error.to_string())?;
            }
            Ok::<(), String>(())
        });
        cx.spawn(async move |weak_page, cx| {
            match task.await {
                Ok(Ok(())) => {
                    let _ = weak_page.update(cx, |page, cx| {
                        page.notice = None;
                        page.request_load(cx);
                    });
                }
                Ok(Err(error)) => {
                    let detail = error;
                    let _ = weak.update(cx, |page, cx| {
                        page.set_notice(title, Some(detail), cx)
                    });
                }
                Err(error) => {
                    let detail = error.to_string();
                    let _ = weak.update(cx, |page, cx| {
                        page.set_notice(title, Some(detail), cx)
                    });
                }
            }
        })
        .detach();
    }

    /// 文件操作入口：iOS 用系统动作表选择下载/预览/分享，非 iOS 保持既有直接下载路径。
    /// 动作表只回传预定义 id；桥接层未接受呈现时不执行任何动作，用户可再次点击。
    fn open_file_actions(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.selected.clone() else {
            return;
        };
        #[cfg(target_os = "ios")]
        {
            let _ = cx;
            gpui_ios::present_action_sheet(
                Some(file.name.clone()),
                None,
                vec![
                    gpui_ios::SystemAction {
                        id: "sftp:download".to_string(),
                        label: self.i18n.t("sftp.context.download"),
                        destructive: false,
                    },
                    gpui_ios::SystemAction {
                        id: "sftp:preview".to_string(),
                        label: self.i18n.t("sftp.context.preview"),
                        destructive: false,
                    },
                    gpui_ios::SystemAction {
                        id: "sftp:share".to_string(),
                        label: self.i18n.t("sidebar.host_container.actions.export"),
                        destructive: false,
                    },
                ],
                Some(self.i18n.t("common.actions.cancel")),
                None,
            );
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = file;
            self.download_selected(cx);
        }
    }

    /// 系统动作表回写：只接受本页呈现的预定义动作 id，操作对象仍是当前选中文件。
    pub fn handle_system_file_action(&mut self, value: &str, cx: &mut Context<Self>) {
        match value {
            "sftp:download" => self.download_selected(cx),
            "sftp:preview" => self.preview_selected(cx),
            "sftp:share" => self.share_selected(cx),
            _ => {}
        }
    }

    fn download_selected(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.selected.clone() else {
            return;
        };
        let receiver = cx.prompt_for_new_path(
            Path::new(&oxideterm_gpui_sftp::default_download_path()),
            Some(&local_download_name(&file.name)),
        );
        cx.spawn(async move |weak_prompt, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                return;
            };
            let _ = weak_prompt.update(cx, |page, cx| {
                if let Some(handle) = page.handle.clone() {
                    page.spawn_download(file, path, false, false, handle, cx)
                }
            });
        })
        .detach();
    }

    fn preview_selected(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.selected.clone() else {
            return;
        };
        let name = format!(
            "taim-sftp-preview-{}-{}",
            transfer_id("file"),
            local_download_name(&file.name)
        );
        let path = std::env::temp_dir().join(name);
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.spawn_download(file, path, true, false, handle, cx);
    }

    /// 已下载到临时预览文件的分享入口：复用同一下载路径，完成后交给系统分享面板，
    /// 不替换仍由 `preview` 承担的 open-in 打开方式。
    fn share_selected(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.selected.clone() else {
            return;
        };
        let name = format!(
            "taim-sftp-share-{}-{}",
            transfer_id("file"),
            local_download_name(&file.name)
        );
        let path = std::env::temp_dir().join(name);
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.spawn_download(file, path, false, true, handle, cx);
    }

    fn spawn_download(
        &self,
        file: SftpFileEntry,
        path: PathBuf,
        open_after: bool,
        share_after: bool,
        handle: SshConnectionHandle,
        cx: &mut Context<Self>,
    ) {
        let runtime = self.runtime.clone();
        let weak = cx.weak_entity();
        let title = self.i18n.t("sftp.toast.download_failed");
        let task = runtime.spawn(async move {
            let session = handle
                .acquire_transfer_sftp()
                .await
                .map_err(|error| error.to_string())?;
            let destination = path.to_string_lossy().into_owned();
            session
                .download_file(
                    &file.path,
                    &destination,
                    &transfer_id("mobile-download"),
                    None,
                    None,
                )
                .await
                .map_err(|error| error.to_string())?;
            Ok::<PathBuf, String>(path)
        });
        cx.spawn(async move |weak_page, cx| {
            match task.await {
                Ok(Ok(path)) => {
                    // 系统打开/分享都需要拥有所有权的路径，不能借用回调外的临时切片。
                    if open_after {
                        cx.update(|app| app.open_with_system(&path));
                    }
                    if share_after {
                        #[cfg(target_os = "ios")]
                        {
                            gpui_ios::present_activity_sheet(
                                vec![path.to_string_lossy().into_owned()],
                                None,
                            );
                        }
                    }
                    let _ = weak_page.update(cx, |page, cx| {
                        page.notice = None;
                        page.request_load(cx);
                    });
                }
                Ok(Err(error)) => {
                    let detail = error;
                    let _ = weak.update(cx, |page, cx| {
                        page.set_notice(title, Some(detail), cx)
                    });
                }
                Err(error) => {
                    let detail = error.to_string();
                    let _ = weak.update(cx, |page, cx| {
                        page.set_notice(title, Some(detail), cx)
                    });
                }
            }
        })
        .detach();
    }

    fn touch_button(
        &self,
        id: &'static str,
        label: String,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let options = ToolbarButtonOptions {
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
        };
        toolbar_button(&self.tokens, label.clone(), None, options)
            .id(id)
            .aria_label(SharedString::from(label))
            .on_click(cx.listener(move |page, _: &ClickEvent, _, cx| action(page, cx)))
            .into_any_element()
    }
}

impl Render for MobileSftpPage {
    fn render(&mut self, _window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.sftp.read(cx);
        let files = state.remote_files.clone();
        let path = state.remote_path.clone();
        let loading = state.remote_loading || self.load_inflight;
        let selected = self.selected.as_ref().map(|file| file.path.clone());

        let mut body = div()
            .id("mobile-sftp-files")
            .w_full()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(self.tokens.ui.bg))
            .child(
                div()
                    .id("mobile-sftp-toolbar")
                    .flex_none()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .bg(rgb(self.tokens.ui.bg_panel))
                    .border_b_1()
                    .border_color(rgb(self.tokens.ui.divider))
                    .child(self.touch_button(
                        "mobile-sftp-up",
                        self.i18n.t("sftp.toolbar.go_up"),
                        cx,
                        |page, cx| page.go_up(cx),
                    ))
                    .child(self.touch_button(
                        "mobile-sftp-refresh",
                        self.i18n.t("sftp.toolbar.refresh"),
                        cx,
                        |page, cx| page.refresh(cx),
                    ))
                    .child(self.touch_button(
                        "mobile-sftp-upload",
                        self.i18n.t("sftp.context.upload"),
                        cx,
                        |page, cx| page.upload(cx),
                    )),
            )
            .child(
                div()
                    .id("mobile-sftp-path")
                    .flex_none()
                    .w_full()
                    .truncate()
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_size(px(13.0))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(path),
            );

        if let Some((title, detail)) = self.notice.clone() {
            body = body.child(
                div()
                    .id("mobile-sftp-notice")
                    .flex_none()
                    .w_full()
                    .px(px(12.0))
                    .pb(px(8.0))
                    .text_size(px(12.0))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(title)
                    .when_some(detail, |row, detail| row.child(div().child(detail))),
            );
        }

        body = body.child(
            div()
                .id("mobile-sftp-list")
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .overflow_y_scroll()
                .when(loading, |list| {
                    list.child(
                        div()
                            .w_full()
                            .py(px(16.0))
                            .flex()
                            .justify_center()
                            .text_size(px(13.0))
                            .text_color(rgb(self.tokens.ui.text_muted))
                            .child(self.i18n.t("sftp.file_list.loading")),
                    )
                })
                .when(!loading && files.is_empty(), |list| {
                    list.child(
                        div()
                            .w_full()
                            .py(px(32.0))
                            .flex()
                            .justify_center()
                            .text_size(px(13.0))
                            .text_color(rgb(self.tokens.ui.text_muted))
                            .child(self.i18n.t("sftp.file_list.empty")),
                    )
                }),
        );
        for (index, file) in files.into_iter().enumerate() {
            let name = file.name.clone();
            let is_dir = file.file_type == SftpFileType::Directory;
            let is_selected = selected.as_deref() == Some(file.path.as_str());
            body = body.child(
                div()
                    .id(("mobile-sftp-row", index as u64))
                    .w_full()
                    .h(px(MIN_TOUCH_TARGET))
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(rgb(self.tokens.ui.divider))
                    .bg(rgb(if is_selected {
                        self.tokens.ui.bg_active
                    } else {
                        self.tokens.ui.bg
                    }))
                    .text_size(px(15.0))
                    .text_color(rgb(self.tokens.ui.text))
                    .aria_label(SharedString::from(name.clone()))
                    .on_click(cx.listener(move |page, _: &ClickEvent, _, cx| {
                        page.activate_file(file.clone(), cx)
                    }))
                    .child(
                        div()
                            .w(px(20.0))
                            .flex_none()
                            .text_color(rgb(self.tokens.ui.accent))
                            .child(if is_dir { "/" } else { "·" }),
                    )
                    .child(div().flex_1().min_w(px(0.0)).truncate().child(name)),
            );
        }

        if selected.is_some() {
            body = body.child(
                div()
                    .id("mobile-sftp-actions")
                    .flex_none()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .bg(rgb(self.tokens.ui.bg_panel))
                    .border_t_1()
                    .border_color(rgb(self.tokens.ui.divider))
                    .child(self.touch_button(
                        "mobile-sftp-file-actions",
                        self.i18n.t("sftp.sidebar.actions"),
                        cx,
                        |page, cx| page.open_file_actions(cx),
                    )),
            );
        }
        body
    }
}
