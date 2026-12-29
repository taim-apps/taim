//! 共享连接预检与认证流程的宿主侧适配：统一已保存连接打开、密码保存回调与会话节点身份。

use std::{sync::Arc, time::Duration};

use gpui::{App, Context, Window};
use oxideterm_connections::ConnectionStore;
use oxideterm_gpui_connections::{
    SshConnectionIntent, SshConnectionWorkerResult,
    entity::ConnectionFlowEntity,
    launch::NativeSshPromptHandler,
    preflight::{RoutePreflight, SshPreflightPlan},
    profiles::{SavedSshOpen, prepare_saved_ssh_open},
    prompts::{HostKeyApproval, NativeSshPromptSender},
    saved_auth::{SavedAuthSaveTarget, SavedPasswordTarget},
    views::ConnectionsWindowRequest,
    workers,
};
use oxideterm_i18n::I18n;
use oxideterm_session_adapter::managed_key_resolver_from_store;
use oxideterm_settings::PersistedSettings;
use oxideterm_ssh::{
    ConnectionConsumer, ConnectionProgressReporter, NodeId, NodeOrigin,
    SshConfig, SshConnectionRegistry, SshPasswordResponse, SshPromptError,
    SshTransportClient,
};
use oxideterm_terminal::SshSessionConfig;
use oxideterm_workspace::delivery::ActiveDeliverySender;
use tokio::sync::oneshot;

/// 宿主侧消费共享 `ConnectionFlowEntity` 派发的操作；只接收平台无关的数据与回调。
pub(super) trait FlowHost: Sized + 'static {
    fn flow(&self, cx: &App) -> &gpui::Entity<ConnectionFlowEntity>;
    fn connection_store(&self) -> &ConnectionStore;
    fn settings(&self) -> &PersistedSettings;
    fn i18n(&self) -> &I18n;
    fn ssh_registry(&self) -> &SshConnectionRegistry;
    fn task_runtime(&self) -> Arc<tokio::runtime::Runtime>;
    fn prompt_handler(&self, cx: &App) -> Arc<dyn oxideterm_ssh::SshPromptHandler>;

    /// 已验证的已保存连接：宿主负责页面导航与会话装配，凭据与节点身份由共享入口决定。
    fn open_verified_saved_connection(
        &mut self,
        id: String,
        config: SshConfig,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    );

    /// 报告预检失败或凭据不足；文案由共享 i18n 键给出。
    fn report_flow_message(&mut self, message: String, cx: &mut Context<Self>);

    fn flow_sender(&self, cx: &App) -> ActiveDeliverySender<SshConnectionWorkerResult> {
        self.flow(cx).read(cx).ssh_worker_sender()
    }

    /// 与桌面一致的已保存连接打开入口：缺凭据时走提示补齐，有凭据时走共享预检。
    fn open_saved_connection(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((plan, _open_sftp)) = prepare_saved_ssh_open(
            self.connection_store(),
            self.settings(),
            id,
            false,
        ) else {
            self.report_flow_message(self.i18n().t("sessionManager.toast.connection_not_found").to_string(), cx);
            return;
        };
        match plan {
            SavedSshOpen::Authenticate(connection) => {
                // 保存连接缺少密码时，由共享提交实体打开补齐表单，与桌面同源。
                let prompt = self
                    .i18n()
                    .t("sessionManager.edit_properties.password_required")
                    .to_string();
                let store = self.connection_store();
                let form = self.flow(cx).update(cx, |flow, cx| {
                    let opened = flow.open_saved_form(
                        store,
                        &connection.id,
                        Some(oxideterm_gpui_connections::SavedConnectionPromptAction::Connect),
                        Some(prompt.clone()),
                        cx,
                    );
                    opened.then(|| {
                        let form = flow.form.form.take();
                        let draft = form.map(|form| (connection.id.clone(), form));
                        (flow.form.editing_saved_connection_id.clone(), draft)
                    })
                });
                let (editing_id, draft) = form.unwrap_or((None, None));
                self.present_saved_auth_form(editing_id, draft, prompt, window, cx);
            }
            SavedSshOpen::Connect { config, title } => {
                self.start_saved_connection_flow(id.to_string(), config, title, window, cx);
            }
        }
    }

    fn start_saved_connection_flow(
        &mut self,
        id: String,
        config: SshConfig,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_connection_preflight_plan(
            config,
            title,
            SshConnectionIntent::ConnectSaved {
                id,
                auth_save_target: None,
                open_sftp_on_connect: false,
            },
            window,
            cx,
        );
    }

    /// 与桌面 `start_connection_preflight_plan` 相同的共享计划与 worker 启动。
    fn start_connection_preflight_plan(
        &mut self,
        config: SshConfig,
        title: String,
        intent: SshConnectionIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let i18n = self.i18n().clone();
        let plan = self.flow(cx).update(cx, |flow, cx| {
            flow.plan_preflight(config, title, intent, true, &i18n, cx)
        });
        let SshPreflightPlan {
            route,
            config,
            title,
            intent,
        } = match plan {
            Ok(plan) => plan,
            Err(Some(message)) => {
                self.report_flow_message(message, cx);
                return;
            }
            Err(None) => return,
        };
        match route {
            RoutePreflight::Test => {}
            RoutePreflight::AlreadyVerified => {
                if let SshConnectionIntent::ConnectSaved { id, .. } = &intent {
                    self.open_verified_saved_connection(
                        id.clone(),
                        config,
                        title,
                        window,
                        cx,
                    );
                }
            }
            RoutePreflight::Routed | RoutePreflight::Direct => {
                workers::preflight(
                    config,
                    title,
                    intent,
                    self.flow_sender(cx),
                    managed_key_resolver_from_store(self.connection_store()),
                    self.i18n().clone(),
                );
            }
        }
    }

    /// 逐条消费 `apply_ssh_worker_result` 的操作；更新共享挑战状态机并驱动平台 UI。
    fn dispatch_worker_results(
        &mut self,
        results: std::collections::VecDeque<SshConnectionWorkerResult>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for result in results {
            let i18n = self.i18n().clone();
            let request = self.flow(cx).update(cx, |flow, cx| {
                flow.apply_ssh_worker_result(result, &i18n, cx)
            });
            if let Some(request) = request {
                let _ = self.dispatch_flow_request(request, window, cx);
            }
        }
        cx.notify();
    }

    /// 返回 `true` 表示需要触发 iOS 认证提示弹层。
    fn dispatch_flow_request(
        &mut self,
        request: ConnectionsWindowRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use ConnectionsWindowRequest as Req;
        match request {
            Req::VerifiedSsh {
                config,
                title,
                intent,
            } => {
                if let SshConnectionIntent::ConnectSaved { id, .. } = &intent {
                    self.open_verified_saved_connection(id.clone(), config, title, window, cx);
                }
                false
            }
            Req::FocusHostKey | Req::AdvanceProxyChain => false,
            Req::PreflightFailed { message, .. }
            | Req::AbortProxyChain(message)
            | Req::ConnectionStatus(Some(message)) => {
                self.report_flow_message(message, cx);
                false
            }
            Req::ConnectionStatus(None) => false,
            Req::FocusAuthentication => true,
            Req::PasswordPrompt {
                node_id,
                prompt,
                response_tx,
            } => {
                self.open_password_prompt(node_id, prompt, response_tx, window, cx);
                true
            }
            Req::SaveAuthenticatedPassword { target, password } => {
                self.save_authenticated_prompt_password(target, password, cx);
                false
            }
            Req::SaveConfirmedAuthentication {
                node_id,
                connection_id,
                configured_credentials_confirmed,
            } => {
                self.save_confirmed_connection_auth(
                    node_id,
                    connection_id,
                    configured_credentials_confirmed,
                    cx,
                );
                false
            }
            _ => false,
        }
    }

    /// 与桌面 `WorkspaceApp::open_password_prompt` 同源的凭据保存回调构造。
    fn open_password_prompt(
        &mut self,
        node_id: Option<NodeId>,
        prompt: oxideterm_ssh::SshPasswordPrompt,
        response_tx: oneshot::Sender<Result<SshPasswordResponse, SshPromptError>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tx = self.flow_sender(cx);
        let origin = |node_id: &NodeId| {
            let node = self.node_router().node_metadata(node_id)?;
            let saved_id = node
                .origin
                .saved_connection_id()
                .map(str::to_string);
            Some((node, saved_id))
        };
        let on_authenticated = oxideterm_gpui_connections::saved_auth::password_prompt_save_target(
            node_id,
            &prompt,
            origin,
            self.connection_store(),
            tx,
        );
        let opened = self.flow(cx).update(cx, |flow, cx| {
            flow.open_keyboard_interactive_challenge(
                prompt.challenge(),
                NativeSshPromptSender::Password {
                    response_tx,
                    on_authenticated,
                },
                cx,
            )
        });
        if opened {
            window.focus(&self.focus_handle(), cx);
            cx.notify();
        }
    }

    fn node_router(&self) -> &oxideterm_ssh::NodeRouter;
    fn focus_handle(&self) -> &gpui::FocusHandle;
    fn take_pending_auth_save_target(&mut self) -> Option<SavedAuthSaveTarget>;
    fn pending_auth_save_connection_id(&self) -> Option<&str>;
    /// 缺凭据时由共享 `open_saved_form` 生成补齐表单，宿主只决定呈现页面与提示。
    fn present_saved_auth_form(
        &mut self,
        editing_id: Option<String>,
        draft: Option<(String, oxideterm_gpui_connections::NewConnectionForm)>,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    );

    fn save_authenticated_prompt_password(
        &mut self,
        target: SavedPasswordTarget,
        password: zeroize::Zeroizing<String>,
        cx: &mut Context<Self>,
    ) {
        let router = self.node_router().clone();
        let saved = {
            let store = self.connection_store_mut();
            oxideterm_gpui_connections::saved_auth::persist_authenticated_prompt_password(
                store,
                &router,
                &target,
                password,
                &mut [],
            )
        };
        if !saved {
            self.report_flow_message(
                self.i18n().t("ssh.kbi.save_password_failed").to_string(),
                cx,
            );
            return;
        }
        self.report_flow_message(self.i18n().t("ssh.kbi.password_saved").to_string(), cx);
        self.refresh_catalog(cx);
    }

    /// 认证成功后按与桌面相同的 consent 判定，把已确认的凭据写入钥匙串。
    fn save_confirmed_connection_auth(
        &mut self,
        node_id: NodeId,
        authenticated_connection_id: String,
        configured_credentials_confirmed: bool,
        cx: &mut Context<Self>,
    ) {
        let mut pending = self.take_pending_auth_save_target();
        let router = self.node_router().clone();
        let current_connection_id = router
            .node_runtime_snapshot(&node_id)
            .and_then(|snapshot| snapshot.connection_id);
        let config = router
            .node_runtime_snapshot(&node_id)
            .map(|snapshot| snapshot.config)
            .unwrap_or_default();
        let saved = {
            let store = self.connection_store_mut();
            oxideterm_gpui_connections::saved_auth::SavedAuthSaveTarget::persist_confirmed_auth(
                &mut pending,
                store,
                config,
                current_connection_id.as_deref(),
                &authenticated_connection_id,
                configured_credentials_confirmed,
            )
        };
        if saved == Some(true) {
            self.report_flow_message(self.i18n().t("ssh.form.credentials_saved").to_string(), cx);
            self.refresh_catalog(cx);
        } else if saved == Some(false) {
            self.report_flow_message(
                self.i18n().t("ssh.form.save_credentials_failed").to_string(),
                cx,
            );
        }
    }

    fn connection_store_mut(&mut self) -> &mut ConnectionStore;
    fn refresh_catalog(&mut self, cx: &mut Context<Self>);

    /// 主机密钥决策；与桌面 `accept_host_key_challenge` 同一状态机与同一信任策略。
    fn accept_host_key(
        &mut self,
        persist: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let i18n = self.i18n().clone();
        let approval = self.flow(cx).update(cx, |flow, cx| {
            flow.accept_host_key(persist, &i18n, cx)
        });
        match approval {
            None => {}
            Some(HostKeyApproval::Tree { status, .. }) => {
                if let Some(message) = status {
                    self.report_flow_message(message, cx);
                }
            }
            Some(HostKeyApproval::Retry {
                config,
                title,
                intent,
            }) => self.start_connection_preflight_plan(config, title, intent, window, cx),
            Some(HostKeyApproval::Continue {
                config,
                title,
                intent,
            }) => {
                if let SshConnectionIntent::ConnectSaved { id, .. } = &intent {
                    self.open_verified_saved_connection(id.clone(), config, title, window, cx);
                }
            }
            Some(HostKeyApproval::Report(message)) => self.report_flow_message(message, cx),
        }
    }

    fn cancel_host_key(&mut self, cx: &mut Context<Self>) {
        let delay = Duration::ZERO;
        self.flow(cx)
            .update(cx, |flow, cx| flow.start_host_key_cancellation(delay, cx));
        cx.notify();
    }

    /// 共享节点身份、租约 admission 与传输启动：与桌面 `runtime_entity` 使用同一
    /// `SshConnectionRegistry` + `NodeRouter` 所有权模型，不再自建消费者身份。
    fn ssh_terminal_session_config(
        &self,
        id: &str,
        config: SshConfig,
        session_id: String,
        progress_reporter: ConnectionProgressReporter,
        cx: &App,
    ) -> Option<SshSessionConfig> {
        let connection = self.connection_store().get(id)?;
        let node_id = shared_saved_node_id(id);
        // 节点身份的创建与配置快照由 NodeRouter 统一持有；重试复用同一逻辑节点。
        if self.node_router().node_metadata(&node_id).is_none() {
            self.node_router().upsert_node_with_origin(
                node_id.clone(),
                config.clone(),
                NodeOrigin::Restored {
                    saved_connection_id: id.to_string(),
                },
            );
        }
        let consumer = ConnectionConsumer::NodeRouter(node_id.0.clone());
        let connection_id = match self.node_router().connection_id_for_node(&node_id) {
            Some(existing) if self.ssh_registry().get(&existing).is_some() => existing,
            _ => {
                let handle = self.ssh_registry().acquire(config, consumer.clone());
                let connection_id = handle.connection_id().to_owned();
                let _ = self.node_router().bind_connection(&node_id, &connection_id);
                let _ = self.node_router().sync_node_readiness_event(
                    &node_id,
                    oxideterm_ssh::NodeReadiness::Connecting,
                    "connection attempt started",
                );
                let node_progress = ConnectionProgressReporter::new(move |stage| {
                    progress_reporter.report(stage);
                });
                let router = self.node_router().clone();
                let registry = self.ssh_registry().clone();
                let runtime = self.task_runtime();
                let prompt_handler = self.prompt_handler(cx);
                let managed_key_resolver =
                    managed_key_resolver_from_store(self.connection_store());
                let release_connection_id = connection_id.clone();
                runtime.spawn(async move {
                    let client = SshTransportClient::new(
                        router
                            .node_runtime_snapshot(&node_id)
                            .map(|snapshot| snapshot.config)
                            .unwrap_or_default(),
                    )
                    .with_prompt_handler(prompt_handler)
                    .with_managed_key_resolver(managed_key_resolver)
                    .with_connection_progress(node_progress);
                    let result = client
                        .establish_node_transport(
                            &registry,
                            &consumer,
                            &handle,
                            None,
                        )
                        .await;
                    if let Err(error) = result {
                        let _ = router.sync_node_readiness_event(
                            &node_id,
                            oxideterm_ssh::NodeReadiness::Error,
                            error.to_string(),
                        );
                        registry.release(&release_connection_id, &consumer);
                    }
                });
                connection_id
            }
        };
        let admission = self
            .ssh_registry()
            .admit_initial_terminal(&connection_id)?;
        Some(
            SshSessionConfig::for_existing_connection(
                connection_id.clone(),
                connection.host.clone(),
                connection.port,
                connection.username.clone(),
            )
            .with_terminal_route(connection_id.clone(), Some(admission))
            .with_registry(
                self.ssh_registry().clone(),
                ConnectionConsumer::Terminal(session_id),
            )
            .with_deferred_pty(true)
            .with_runtime(self.task_runtime()),
        )
    }
}

/// 已保存连接对应的逻辑节点身份与桌面 `saved_ssh_nodes` 索引保持同构。
pub(super) fn shared_saved_node_id(connection_id: &str) -> NodeId {
    NodeId(format!("saved:{connection_id}"))
}

/// 供移动端认证弹层复用的共享提示发送端。
pub(super) fn native_prompt_handler(
    tx: ActiveDeliverySender<SshConnectionWorkerResult>,
) -> NativeSshPromptHandler {
    NativeSshPromptHandler::new(tx)
}
