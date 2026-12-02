use oxideterm_ai::chat_tools::ai_active_tool_count;
impl WorkspaceApp {
    pub(in crate::workspace) fn record_ai_memory_usage(
        &mut self,
        entry_ids: &[String],
        cx: &mut Context<Self>,
    ) {
        if entry_ids.is_empty() {
            return;
        }
        self.edit_settings(|settings| {
            oxideterm_ai::tool_resources::record_memory_usage(&mut settings.ai.memory, entry_ids);
        }, cx);
    }

    pub(in crate::workspace) fn resolve_ai_stream_config(
        &self,
        cx: &App,
    ) -> Result<AiChatStreamConfig, String> {
        let settings = &self.settings_store.settings().ai;
        // 托管路径的配置在应用层装配：模型归属来自后端目录，认证由后端承担，
        // 两者都需要 `cloud-ai` 与运行时配置，AI 状态实体够不到。
        if settings.active_backend == AiActiveBackend::Backend {
            return self.resolve_ai_backend_stream_config(cx);
        }
        let uses_scoped_memory = settings.memory.enabled && !settings.memory.entries.is_empty();
        let project = uses_scoped_memory
            .then(|| self.active_terminal_cwd_snapshot(cx))
            .flatten()
            .map(|snapshot| snapshot.path().to_string());
        let host = self.active_ssh_terminal_node_id(cx)
            .and_then(|id| self.node_router.resolve_connection_now(&id).ok())
            .map(|connection| connection.connection_id);
        let user = uses_scoped_memory.then(whoami::username);
        self.ai.state.read(cx).resolve_ai_stream_config(
            self.global_agent_options().enabled,
            settings,
            &self.i18n,
            self.ai_web_provider_id().is_ok(),
            host.clone(),
            oxideterm_gpui_ai::conversation::AiMemoryScope {
                user: user.as_deref(),
                project: project.as_deref(),
                host: host.as_deref(),
            },
        )
    }

    pub(in crate::workspace) fn resolve_ai_summary_stream_config(
        &self,
        compact: bool,
        cx: &App,
    ) -> Result<AiChatStreamConfig, String> {
        let settings = &self.settings_store.settings().ai;
        if settings.active_backend == AiActiveBackend::Backend {
            return self.resolve_ai_backend_summary_stream_config(compact, cx);
        }
        self.ai.state.read(cx).resolve_ai_summary_stream_config(settings, &self.i18n, compact)
    }

    /// 托管路径的请求配置：模型来自后端目录，认证由后端承担。
    ///
    /// 目录是唯一的模型来源：查不到模型就报错，不猜 id 硬发；provider key 只存在
    /// 后端，客户端不索取也不携带。
    pub(in crate::workspace) fn resolve_ai_backend_stream_config(
        &self,
        cx: &App,
    ) -> Result<AiChatStreamConfig, String> {
        let settings = self.settings_store.settings();
        let model = active_model_selection(settings.ai.active_model.as_deref()).ok_or_else(|| {
            self.i18n.t("ai.model_selector.no_model_selected")
        })?;
        let (entry, catalog, gateway_root, client) = self.ai_backend_model_target(&model, cx)?;
        let tool_policy = ai_tool_use_policy_from_settings(&settings.ai.tool_use);
        let active_profile_id = self
            .active_ssh_terminal_node_id(cx)
            .and_then(|node_id| self.node_router.resolve_connection_now(&node_id).ok())
            .map(|connection| connection.connection_id);
        // 托管路径的 provider 维度是后端平台加前缀，窗口值与推理档位都挂在该维度上。
        let provider_type = cloud_ai::platform_provider_type(&entry.taim_platform);
        let provider_dimension = cloud_ai::managed_provider_dimension(&entry.taim_platform);
        let (memory_context, memory_entry_ids) = self.ai_scoped_memory_context(
            Some(&provider_dimension),
            &model,
            entry.taim_context_window,
            cx,
        );
        let tools = ai_stream_tool_definitions(
            tool_policy.enabled,
            settings.ai.skills.enabled,
            self.ai_web_provider_id().is_ok(),
            &tool_policy,
            self.ai.state.read(cx).mcp_registry(),
        );
        let configured_reasoning_effort = settings
            .ai
            .reasoning_model_overrides
            .get(&provider_dimension)
            .and_then(|models| models.get(&model))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("auto");
        let reasoning_effort = self.ai.state.read(cx).conversation_state()
            .active_conversation()
            .and_then(|conversation| {
                ai_conversation_reasoning_effort(conversation, &provider_dimension, &model)
            })
            .unwrap_or(configured_reasoning_effort);
        let reasoning_effort = oxideterm_ai::normalize_reasoning_level_for_model(
            provider_type,
            &model,
            reasoning_effort,
        )
        .as_str()
        .to_string();
        let config = AiChatStreamConfig {
            api_protocol: oxideterm_ai::AiApiProtocol::default(),
            image_input: Default::default(),
            omit_history_images: false,
            execution_backend: AiExecutionBackend::Backend,
            provider_id: None,
            acp_agent_id: None,
            acp_session_id: None,
            acp_config_selection: None,
            provider_type: provider_type.to_string(),
            protocol_type: Some(entry.taim_protocol.as_provider_type().to_string()),
            context_window_provider: Some(provider_dimension),
            context_window: None,
            base_url: String::new(),
            model: model.clone(),
            api_key: None,
            max_response_tokens: None,
            reasoning_effort: Some(reasoning_effort),
            safety_mode: match self.ai.state.read(cx).active_conversation_safety_mode() {
                AiSafetyMode::Bypass => AiPolicySafetyMode::Bypass,
                AiSafetyMode::ReadOnly => AiPolicySafetyMode::ReadOnly,
                AiSafetyMode::Auto => AiPolicySafetyMode::Auto,
                AiSafetyMode::Default => AiPolicySafetyMode::Default,
            },
            profile_id: active_profile_id,
            memory_context,
            memory_entry_ids,
            input_usage: Default::default(),
            prompt_cache_key: None,
            tool_policy,
            tools,
            tool_choice: oxideterm_ai::AiToolChoice::Auto,
            http_client: None,
            extra_headers: Vec::new(),
            backend_model_ids: std::collections::HashMap::new(),
            backend_model_id: None,
        };
        Ok(cloud_ai::select_backend_model(
            config,
            &entry,
            &gateway_root,
            client,
            &catalog,
        ))
    }

    /// 托管路径的摘要/压缩配置：不带工具与记忆，只复用模型归属与认证。
    pub(in crate::workspace) fn resolve_ai_backend_summary_stream_config(
        &self,
        compact: bool,
        cx: &App,
    ) -> Result<AiChatStreamConfig, String> {
        let settings = self.settings_store.settings();
        let model = active_model_selection(settings.ai.active_model.as_deref()).ok_or_else(|| {
            self.i18n.t("ai.model_selector.no_model_selected")
        })?;
        let (entry, catalog, gateway_root, client) = self.ai_backend_model_target(&model, cx)?;
        let max_response_tokens = if compact {
            // 托管路径的 provider 维度是「平台 + 前缀」；用户按该维度配的窗口值必须能查到。
            let provider_dimension = cloud_ai::managed_provider_dimension(&entry.taim_platform);
            let window = oxideterm_gpui_ai::conversation::ai_active_model_context_window(
                &settings.ai,
                None,
                Some(&provider_dimension),
                &model,
                entry.taim_context_window.and_then(|tokens| usize::try_from(tokens).ok()),
            );
            Some(oxideterm_ai::agent::checkpoint_output_budget(window) as i64)
        } else {
            None
        };
        let config = AiChatStreamConfig {
            api_protocol: oxideterm_ai::AiApiProtocol::default(),
            image_input: Default::default(),
            omit_history_images: false,
            execution_backend: AiExecutionBackend::Backend,
            provider_id: None,
            acp_agent_id: None,
            acp_session_id: None,
            acp_config_selection: None,
            provider_type: cloud_ai::platform_provider_type(&entry.taim_platform).to_string(),
            protocol_type: Some(entry.taim_protocol.as_provider_type().to_string()),
            context_window_provider: Some(cloud_ai::managed_provider_dimension(
                &entry.taim_platform,
            )),
            context_window: None,
            base_url: String::new(),
            model: model.clone(),
            api_key: None,
            max_response_tokens,
            reasoning_effort: None,
            safety_mode: AiPolicySafetyMode::Default,
            profile_id: None,
            memory_context: None,
            memory_entry_ids: Vec::new(),
            input_usage: Default::default(),
            prompt_cache_key: None,
            tool_policy: AiToolUsePolicy::default(),
            tools: Vec::new(),
            tool_choice: oxideterm_ai::AiToolChoice::Auto,
            http_client: None,
            extra_headers: Vec::new(),
            backend_model_ids: std::collections::HashMap::new(),
            backend_model_id: None,
        };
        Ok(cloud_ai::select_backend_model(
            config,
            &entry,
            &gateway_root,
            client,
            &catalog,
        ))
    }

    /// 作用域记忆的上下文与条目 id。
    ///
    /// 托管路径没有自管 provider id，窗口值挂在后端平台维度上，因此按平台维度取值。
    fn ai_scoped_memory_context(
        &self,
        context_window_provider: Option<&str>,
        model: &str,
        authoritative_window: Option<u64>,
        cx: &App,
    ) -> (Option<String>, Vec<String>) {
        let settings = &self.settings_store.settings().ai;
        let window = oxideterm_gpui_ai::conversation::ai_active_model_context_window(
            settings,
            None,
            context_window_provider,
            model,
            authoritative_window.and_then(|tokens| usize::try_from(tokens).ok()),
        );
        let characters = window
            .saturating_mul(4)
            .saturating_div(8)
            .clamp(4_000, 32_000);
        let uses_scoped_memory = settings.memory.enabled && !settings.memory.entries.is_empty();
        let project = uses_scoped_memory
            .then(|| self.active_terminal_cwd_snapshot(cx))
            .flatten()
            .map(|snapshot| snapshot.path().to_string());
        let host = self
            .active_ssh_terminal_node_id(cx)
            .and_then(|id| self.node_router.resolve_connection_now(&id).ok())
            .map(|connection| connection.connection_id);
        let user = uses_scoped_memory.then(whoami::username);
        oxideterm_ai::tool_resources::ai_scoped_memory_context(
            &settings.memory,
            characters,
            user.as_deref(),
            project.as_deref(),
            host.as_deref(),
        )
    }

    /// 解析托管模型的路由目标：目录条目、目录、透传端点根与认证客户端。
    fn ai_backend_model_target(        &self,
        model: &str,
        cx: &App,
    ) -> Result<
        (
            cloud_ai::BackendModelEntry,
            cloud_ai::BackendModelCatalog,
            String,
            reqwest_middleware::ClientWithMiddleware,
        ),
        String,
    > {
        let catalog = self
            .ai
            .state
            .read(cx)
            .backend_catalog()
            .cloned()
            .ok_or_else(|| self.i18n.t("settings_view.ai.cloud_catalog_unavailable"))?;
        let entry = catalog
            .entries()
            .iter()
            .find(|entry| entry.id == model)
            .cloned()
            .ok_or_else(|| self.i18n.t("settings_view.ai.cloud_model_not_found"))?;
        let gateway_root = cloud_ai::managed_chat_root(
            process_runtime::api_client().config().backend_base_url.as_str(),
        );
        let client = cloud_ai::build_managed_client(process_runtime::api_client().config().tenant_id)
            .map_err(|_| self.i18n.t("settings_view.ai.cloud_catalog_unavailable"))?;
        Ok((entry, catalog, gateway_root, client))
    }

    pub(in crate::workspace) fn ai_conversation_prompt<'a>(&'a self, cx: &'a App) -> oxideterm_gpui_ai::conversation::AiConversationPrompt<'a> {
        oxideterm_gpui_ai::conversation::AiConversationPrompt {
            state: self.ai.state.read(cx),
            settings: &self.settings_store.settings().ai,
            settings_updated_at: self.settings_store.updated_at(),
            skills: &self.ai.skills,
        }
    }

    pub(in crate::workspace) fn ai_diagnostic_base(
        &self,
        data: serde_json::Value,
    ) -> serde_json::Value {
        let ai = &self.settings_store.settings().ai;
        oxideterm_gpui_ai::stream::ai_stream_diagnostic(
            data, ai.tool_use.enabled, ai.active_provider_id.as_deref(), ai.active_model.as_deref(),
        )
    }

    pub(in crate::workspace) fn ai_skill_catalog_prompt(&self) -> Option<String> {
        self.ai.skills.prompt(self.settings_store.settings().ai.skills.enabled)
    }
}
