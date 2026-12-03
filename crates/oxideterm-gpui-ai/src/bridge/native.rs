use std::sync::Arc;

use oxideterm_ai::{
    AiProviderKeyStore, AiProviderRefreshKeyPolicy, AiProviderView, ProviderModelRefresh,
};
use tokio::runtime::Runtime;
use zeroize::Zeroizing;

use super::{AiModelRefreshFailure, AiProviderHost, HostFuture, HostReply};

pub(crate) struct DesktopProvider {
    pub runtime: Arc<Runtime>,
    pub keys: AiProviderKeyStore,
}

impl AiProviderHost for DesktopProvider {
    fn prepare_chat(
        &self,
        mut config: oxideterm_ai::AiChatStreamConfig,
    ) -> HostFuture<Result<oxideterm_ai::AiChatStreamConfig, super::ProviderKeyError>> {
        let runtime = self.runtime.clone();
        let keys = self.keys.clone();
        Box::pin(async move {
            if let Some(id) = config.provider_id.clone() {
                let required = oxideterm_ai::provider_chat_requires_key(&config.provider_type);
                match runtime
                    .spawn_blocking(move || keys.get_provider_key(&id))
                    .await
                {
                    Ok(Ok(None)) if required => return Err(super::ProviderKeyError::Missing),
                    Ok(Ok(key)) => config.api_key = key.map(oxideterm_ai::SharedAiProviderKey::new),
                    _ if required => return Err(super::ProviderKeyError::Unavailable),
                    _ => {}
                }
            }
            Ok(config)
        })
    }
    fn prepare_summary(
        &self,
        mut config: oxideterm_ai::AiChatStreamConfig,
        messages: Vec<oxideterm_ai::AiChatMessage>,
    ) -> HostFuture<Result<super::PreparedSummary, super::ProviderKeyError>> {
        let runtime = self.runtime.clone();
        let keys = self.keys.clone();
        Box::pin(async move {
            // 没有 `provider_id` 就是托管路径：provider 凭据只存在后端，客户端
            // 不索取也不携带。此时不得按「缺 key」失败——托管模型的会话摘要因此
            // 一直报「找不到 API key」，而它本来就不需要本地 key。
            //
            // 判定与 `prepare_chat` 一致：那里整个取 key 分支都包在
            // `if let Some(id)` 里，没有 provider id 时同样不查 key。
            if let Some(id) = config.provider_id.clone() {
                let required = oxideterm_ai::provider_chat_requires_key(&config.provider_type);
                let result = runtime
                    .spawn_blocking(move || keys.get_provider_key(&id))
                    .await
                    .map_err(|_| ())
                    .and_then(|r| r.map_err(|_| ()));
                match result {
                    Ok(None) if required => return Err(super::ProviderKeyError::Missing),
                    Err(()) if required => return Err(super::ProviderKeyError::Unavailable),
                    Ok(key) => config.api_key = key.map(oxideterm_ai::SharedAiProviderKey::new),
                    Err(()) => {}
                }
            }
            let start: super::PreparedSummary = Box::new(move |reply| {
                let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                let model = tokio_util::task::AbortOnDropHandle::new(
                    runtime.spawn(oxideterm_ai::stream_chat_completion(config, messages, tx)),
                );
                runtime
                    .spawn(async move {
                        let _model = model;
                        reply(oxideterm_ai::stream_state::collect_ai_compaction_summary(rx).await);
                    })
                    .into()
            });
            Ok(start)
        })
    }
    fn inline(
        &self,
        mut config: oxideterm_ai::AiChatStreamConfig,
        messages: Vec<oxideterm_ai::AiChatMessage>,
        deliver: Box<dyn Fn(super::InlineEvent) + Send>,
    ) -> super::HostTask {
        use super::InlineEvent;
        let keys = self.keys.clone();
        self.runtime
            .spawn(async move {
                if let Some(id) = config.provider_id.clone() {
                    let required = oxideterm_ai::provider_chat_requires_key(&config.provider_type);
                    match tokio::task::spawn_blocking(move || keys.get_provider_key(&id))
                        .await
                        .ok()
                        .and_then(Result::ok)
                    {
                        Some(key) => {
                            let has_key = key.as_ref().is_some_and(|k| !k.trim().is_empty());
                            deliver(InlineEvent::KeyStatus(has_key));
                            if required && !has_key {
                                return deliver(InlineEvent::MissingKey);
                            }
                            config.api_key = key.map(oxideterm_ai::SharedAiProviderKey::new);
                        }
                        None if required => return deliver(InlineEvent::KeyUnavailable),
                        None => {}
                    }
                }
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                let provider = oxideterm_ai::stream_chat_completion(config, messages, tx);
                let delivery = async move {
                    while let Some(event) = rx.recv().await {
                        match event {
                            oxideterm_ai::AiStreamEvent::Content(text) => {
                                deliver(InlineEvent::Content(text))
                            }
                            oxideterm_ai::AiStreamEvent::Done => return deliver(InlineEvent::Done),
                            oxideterm_ai::AiStreamEvent::Error(error) => {
                                // 错误类别必须原样带出：托管路径下未登录是
                                // `cloud_gateway:401`，换成通用文案后登录引导就再也触发不了。
                                // provider 原文不直达界面——脱敏在工作区侧完成。
                                return deliver(InlineEvent::Failed(error));
                            }
                            _ => {}
                        }
                    }
                };
                let _ = tokio::join!(provider, delivery);
            })
            .into()
    }
    fn models(
        &self,
        provider: AiProviderView,
        reply: HostReply<Result<ProviderModelRefresh, AiModelRefreshFailure>>,
    ) {
        let keys = self.keys.clone();
        self.runtime.spawn(async move {
            let policy = oxideterm_ai::provider_refresh_key_policy(&provider.provider_type);
            let key = match policy {
                AiProviderRefreshKeyPolicy::NoKey => None,
                AiProviderRefreshKeyPolicy::OptionalStoredKey
                | AiProviderRefreshKeyPolicy::RequiredStoredKey => {
                    let id = provider.id.clone();
                    let read =
                        tokio::task::spawn_blocking(move || keys.get_provider_key(&id)).await;
                    if matches!(policy, AiProviderRefreshKeyPolicy::OptionalStoredKey) {
                        read.ok().and_then(Result::ok).flatten()
                    } else {
                        match read
                            .map_err(|err| err.to_string())
                            .and_then(|r| r.map_err(|err| err.to_string()))
                        {
                            Ok(Some(key)) => Some(key),
                            Ok(None) => return reply(Err(AiModelRefreshFailure::MissingApiKey)),
                            Err(err) => {
                                return reply(Err(AiModelRefreshFailure::Failed(format!(
                                    "could not read the saved API key: {err}"
                                ))));
                            }
                        }
                    }
                }
            };
            reply(
                oxideterm_ai::fetch_provider_models(provider, key)
                    .await
                    .map_err(|err| {
                        AiModelRefreshFailure::Failed(crate::state::model_refresh_failure_message(
                            &err,
                        ))
                    }),
            );
        });
    }

    fn probe(&self, provider: AiProviderView, endpoint: &'static str, reply: HostReply<bool>) {
        let keys = self.keys.clone();
        self.runtime.spawn(async move {
            let online = if provider.provider_type == "openai_compatible" {
                let key = tokio::task::spawn_blocking(move || keys.get_provider_key(&provider.id))
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten();
                oxideterm_ai::check_openai_compatible_model_selector_provider_online(
                    &provider.base_url,
                    key,
                )
                .await
            } else {
                oxideterm_ai::check_model_selector_provider_online(&provider.base_url, endpoint)
                    .await
            };
            reply(online);
        });
    }

    fn key_status(&self, provider_id: String, reply: HostReply<bool>) {
        let keys = self.keys.clone();
        self.runtime.spawn(async move {
            reply(
                tokio::task::spawn_blocking(move || keys.has_provider_key(&provider_id))
                    .await
                    .unwrap_or(false),
            );
        });
    }

    fn update_key(&self, provider_id: String, key: Option<Zeroizing<String>>) -> HostFuture<bool> {
        let runtime = self.runtime.clone();
        let keys = self.keys.clone();
        Box::pin(async move {
            runtime
                .spawn_blocking(move || match key {
                    Some(key) => keys.store_provider_key(&provider_id, key),
                    None => keys.delete_provider_key(&provider_id),
                })
                .await
                .is_ok_and(|result| result.is_ok())
        })
    }
}

impl From<tokio::task::JoinHandle<()>> for super::HostTask {
    fn from(task: tokio::task::JoinHandle<()>) -> Self {
        Self(Some(super::Cancellation::Worker(task)))
    }
}

impl From<tokio::task::AbortHandle> for super::HostTask {
    fn from(task: tokio::task::AbortHandle) -> Self {
        Self::new(move || task.abort())
    }
}
use super::{AiAcpAgentProbeResult, AiAcpMetadataHost, AiHostBridge, AiMcpHost, HostTask};
use std::rc::Rc;
pub(crate) fn desktop_bridge(
    runtime: Arc<Runtime>,
    keys: AiProviderKeyStore,
    registry: oxideterm_ai::McpRegistry,
) -> AiHostBridge {
    let provider = Rc::new(DesktopProvider {
        runtime: runtime.clone(),
        keys,
    });
    AiHostBridge {
        provider: provider.clone(),
        acp_metadata: provider,
        mcp: Rc::new(DesktopMcp { runtime, registry }),
    }
}
impl AiAcpMetadataHost for DesktopProvider {
    fn probe_agent(
        &self,
        agent: oxideterm_settings::AcpAgentConfig,
        reply: HostReply<AiAcpAgentProbeResult>,
    ) -> HostTask {
        let capability_policy = oxideterm_ai::AcpHostCapabilityPolicy {
            fs_read_text_file: agent.capability_policy.fs_read_text_file,
            fs_write_text_file: agent.capability_policy.fs_write_text_file,
            terminal: agent.capability_policy.terminal,
        };
        // Move args and env into the zeroizing launch config. They may contain
        // local agent tokens and must not be cloned for worker convenience.
        let launch_config = oxideterm_ai::AcpLaunchConfig {
            id: agent.id,
            display_name: agent.display_name,
            command: agent.command,
            args: agent.args,
            env: agent.env,
            cwd: agent.cwd.map(std::path::PathBuf::from),
        };
        self.runtime
            .spawn(async move {
                let result = match oxideterm_ai::build_acp_stdio_launcher(launch_config) {
                    Ok(launcher) => {
                        if !oxideterm_ai::acp_launch_command_available(launcher.config())
                            .unwrap_or(false)
                        {
                            ai_acp_probe_error_result("command_not_found")
                        } else {
                            match oxideterm_ai::initialize_acp_agent(
                                launcher,
                                env!("CARGO_PKG_VERSION").to_string(),
                                capability_policy,
                            )
                            .await
                            {
                                Ok(response) => {
                                    AiAcpAgentProbeResult {
                                        // Initialize advertises available auth methods; it does
                                        // not prove that the current process still needs auth.
                                        // Only an AuthRequired protocol error can establish that.
                                        runtime_state:
                                            oxideterm_settings::AcpAgentRuntimeState::Ready,
                                        auth_status: if response.auth_methods.is_empty() {
                                            oxideterm_settings::AcpAgentAuthStatus::NotRequired
                                        } else {
                                            oxideterm_settings::AcpAgentAuthStatus::Unknown
                                        },
                                        last_error_kind: None,
                                    }
                                }
                                Err(_) => ai_acp_probe_error_result("initialize"),
                            }
                        }
                    }
                    Err(_) => ai_acp_probe_error_result("config"),
                };
                reply(result);
            })
            .into()
    }
    fn discover(
        &self,
        agent: oxideterm_settings::AcpAgentConfig,
        cwd: Option<std::path::PathBuf>,
        reply: HostReply<Option<Vec<oxideterm_ai::AcpSessionConfigOption>>>,
    ) -> HostTask {
        let session_cwd =
            cwd.unwrap_or_else(|| oxideterm_ai::tool_loop::acp_session_cwd_from_agent(&agent));
        let capability_policy = oxideterm_ai::AcpHostCapabilityPolicy {
            fs_read_text_file: agent.capability_policy.fs_read_text_file,
            fs_write_text_file: agent.capability_policy.fs_write_text_file,
            terminal: agent.capability_policy.terminal,
        };
        let display_name = if agent.display_name.trim().is_empty() {
            agent.id.clone()
        } else {
            agent.display_name
        };
        // Discovery uses the same zeroizing one-shot launch config as a real
        // ACP session and moves token-bearing args/env into the worker.
        let launch_config = oxideterm_ai::AcpLaunchConfig {
            id: agent.id,
            display_name,
            command: agent.command,
            args: agent.args,
            env: agent.env,
            cwd: agent.cwd.map(std::path::PathBuf::from),
        };
        self.runtime
            .spawn(async move {
                let config_options = match oxideterm_ai::build_acp_stdio_launcher(launch_config) {
                    Ok(launcher) => oxideterm_ai::discover_acp_session_config_options(
                        launcher,
                        env!("CARGO_PKG_VERSION").to_string(),
                        capability_policy,
                        session_cwd,
                    )
                    .await
                    .ok()
                    .filter(|options| {
                        oxideterm_ai::acp_model_config_option(options)
                            .is_some_and(|option| !option.choices.is_empty())
                    }),
                    Err(_) => None,
                };
                reply(config_options);
            })
            .into()
    }
}

pub(crate) fn ai_acp_probe_error_result(kind: &'static str) -> AiAcpAgentProbeResult {
    // Only stable categories cross the worker boundary; process errors may
    // include args, env values, or local authentication material.
    AiAcpAgentProbeResult {
        runtime_state: oxideterm_settings::AcpAgentRuntimeState::Error,
        auth_status: oxideterm_settings::AcpAgentAuthStatus::Unknown,
        last_error_kind: Some(kind.to_string()),
    }
}

struct DesktopMcp {
    runtime: Arc<Runtime>,
    registry: oxideterm_ai::McpRegistry,
}
impl AiMcpHost for DesktopMcp {
    fn bootstrap(&self, configs: Vec<serde_json::Value>) {
        let registry = self.registry.clone();
        self.runtime.spawn(async move {
            registry.connect_all_values(&configs).await;
        });
    }
    fn snapshots(&self) -> Vec<oxideterm_ai::McpServerStateSnapshot> {
        self.registry.snapshots()
    }
    fn tool_definitions(&self) -> Vec<oxideterm_ai::AiToolDefinition> {
        self.registry.tool_definitions()
    }
    fn save_token(&self, id: String, token: Zeroizing<String>) -> HostFuture<bool> {
        let registry = self.registry.clone();
        let runtime = self.runtime.clone();
        Box::pin(async move {
            runtime
                .spawn_blocking(move || registry.store_auth_token(&id, token))
                .await
                .is_ok_and(|r| r.is_ok())
        })
    }
    fn refresh(&self, id: String) -> HostFuture<()> {
        let registry = self.registry.clone();
        Box::pin(async move {
            let _ = registry.refresh_tools(&id).await;
        })
    }
    fn connect(&self, config: oxideterm_ai::McpServerConfig) -> HostFuture<()> {
        let registry = self.registry.clone();
        Box::pin(async move {
            registry.connect_config(config).await;
        })
    }
    fn disconnect(&self, id: String) -> HostFuture<()> {
        let registry = self.registry.clone();
        Box::pin(async move {
            registry.disconnect_server(&id).await;
        })
    }
    fn remove(&self, id: String) -> HostFuture<()> {
        let registry = self.registry.clone();
        let runtime = self.runtime.clone();
        Box::pin(async move {
            registry.disconnect_server(&id).await;
            let _ = runtime
                .spawn_blocking(move || registry.delete_auth_token(&id))
                .await;
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 托管路径的会话摘要不得报「找不到 API key」。
    ///
    /// 拦截的具体错误：托管配置的 `provider_id` 是 `None`（provider 凭据只存在
    /// 后端），而 `provider_chat_requires_key` 对 `anthropic` / `gemini` 这类
    /// 平台级 `provider_type` 一律要求 key。把「要不要 key」与「有没有
    /// provider 可查」解耦之后，托管模型的会话摘要直接失败并提示「找不到
    /// API key」——它本来就不需要本地 key。
    ///
    /// 断言：托管配置的摘要准备必须成功，且不索取任何 provider key。
    #[test]
    fn a_managed_summary_does_not_demand_a_provider_key() {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("the test runtime builds"),
        );
        let provider = DesktopProvider {
            runtime,
            keys: AiProviderKeyStore::new(),
        };

        // 托管配置：`provider_id` 为空，`provider_type` 是平台级取值。
        let config = oxideterm_ai::AiChatStreamConfig {
            provider_id: None,
            provider_type: "anthropic".to_string(),
            api_key: None,
            ..managed_test_config()
        };

        // 运行时必须在自己的上下文里驱动，不能在异步上下文里 drop。
        let result = provider
            .runtime
            .block_on(provider.prepare_summary(config, Vec::new()));

        // 必须成功，且不能是「缺 key」——那条路径正是本用例拦截的缺陷。
        //
        // 断言具体变体而不是「有没有错」：托管配置过去返回的是 `Missing`
        // （缺 API key），自管配置缺 key 时也应该返回 `Missing`。只断言
        // 「没报错」的话，把判定整个反过来同样能通过。
        match result {
            Ok(_) => {}
            Err(super::super::ProviderKeyError::Missing) => {
                panic!("托管路径的会话摘要不得报「缺 API key」——它本来就不需要本地 key")
            }
            Err(error) => panic!("托管路径的会话摘要失败，但原因不是缺 key: {error:?}"),
        }
    }

    /// 托管配置的最小可用形态。
    ///
    /// 只需要 `provider_id` / `provider_type` / `api_key` 之外的字段有合法值；
    /// 摘要准备只读前三个字段，其余填占位即可。
    fn managed_test_config() -> oxideterm_ai::AiChatStreamConfig {
        oxideterm_ai::AiChatStreamConfig {
            image_input: Default::default(),
            omit_history_images: false,
            api_protocol: oxideterm_ai::AiApiProtocol::default(),
            execution_backend: oxideterm_ai::AiExecutionBackend::Backend,
            provider_id: None,
            acp_agent_id: None,
            acp_session_id: None,
            acp_config_selection: None,
            provider_type: "anthropic".to_string(),
            protocol_type: None,
            context_window_provider: None,
            context_window: None,
            base_url: "https://api.example.test".to_string(),
            model: "claude-sonnet-4-5".to_string(),
            api_key: None,
            max_response_tokens: None,
            reasoning_effort: None,
            safety_mode: oxideterm_ai::AiPolicySafetyMode::Default,
            profile_id: None,
            memory_context: None,
            memory_entry_ids: Vec::new(),
            input_usage: Default::default(),
            prompt_cache_key: None,
            tool_policy: oxideterm_ai::AiToolUsePolicy::default(),
            tools: Vec::new(),
            tool_choice: oxideterm_ai::AiToolChoice::Auto,
            http_client: None,
            extra_headers: Vec::new(),
            backend_model_ids: std::collections::HashMap::new(),
            backend_model_id: Some(12),
        }
    }
}
