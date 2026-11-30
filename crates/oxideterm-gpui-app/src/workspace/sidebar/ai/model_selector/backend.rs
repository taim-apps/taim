impl WorkspaceApp {
    /// 托管模型在上下文窗口配置里的 provider 维度：后端平台加前缀。
    ///
    /// 目录未到手时返回 `None`，此时窗口值按模型标识兜底匹配。
    pub(in crate::workspace) fn ai_backend_context_window_provider(
        &self,
        cx: &App,
    ) -> Option<String> {
        let model = active_model_selection(self.settings_store.settings().ai.active_model.as_deref())?;
        let catalog = self.ai.state.read(cx).backend_catalog()?;
        catalog
            .entries()
            .iter()
            .find(|entry| entry.id == model)
            .map(|entry| cloud_ai::managed_provider_dimension(&entry.taim_platform))
    }

    /// 托管向量的运行时依赖；配置未指向云端时返回 `None`。
    ///
    /// 目录未到手时仍返回运行时：配置里持久化了后端模型编号，重启后目录尚未拉取
    /// 也能定位后端模型。目录在手时以目录为准，避免配置与后端不一致。
    pub(in crate::workspace) fn ai_managed_embedding_runtime(
        &self,
        cx: &App,
    ) -> Option<oxideterm_ai::ManagedEmbeddingRuntime> {
        let settings = self.settings_store.settings();
        if !oxideterm_ai::is_managed_embedding_config(settings.ai.embedding_config.as_ref()) {
            return None;
        }
        let client =
            cloud_ai::build_managed_client(process_runtime::api_client().config().tenant_id).ok()?;
        let endpoint = cloud_ai::managed_embedding_root(
            process_runtime::api_client().config().backend_base_url.as_str(),
        );
        Some(oxideterm_ai::ManagedEmbeddingRuntime {
            client,
            endpoint,
            // 向量路径只关心「模型标识到后端模型编号」的映射，其余目录字段用不上。
            catalog: self
                .ai
                .state
                .read(cx)
                .backend_embedding_catalog()
                .map(|catalog| catalog.backend_model_ids()),
        })
    }

    /// 拉取托管目录；已缓存且正在拉取时直接跳过，避免重复请求。
    pub(in crate::workspace) fn refresh_ai_backend_catalog(&mut self, cx: &mut Context<Self>) {
        if self.ai.state.read(cx).backend_catalog_is_loading() {
            return;
        }
        if self.ai.state.read(cx).backend_catalog().is_some() {
            return;
        }
        let gateway_root = cloud_ai::managed_chat_root(
            process_runtime::api_client().config().backend_base_url.as_str(),
        );
        let Ok(client) =
            cloud_ai::build_managed_client(process_runtime::api_client().config().tenant_id)
        else {
            return;
        };
        self.ai.state.update(cx, |ai, _cx| {
            ai.request_backend_catalog(client, gateway_root);
        });
        cx.notify();
    }

    /// 拉取托管向量目录；已缓存且正在拉取时直接跳过，避免重复请求。
    ///
    /// 向量目录与对话目录是两个独立端点：向量目录只含可做 embedding 的模型，
    /// 混进对话目录会让对话选择器出现不能对话的模型。
    pub(in crate::workspace) fn refresh_ai_backend_embedding_catalog(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if self.ai.state.read(cx).backend_embedding_catalog_is_loading() {
            return;
        }
        if self.ai.state.read(cx).backend_embedding_catalog().is_some() {
            return;
        }
        let gateway_root = cloud_ai::managed_embedding_models_root(
            process_runtime::api_client().config().backend_base_url.as_str(),
        );
        let Ok(client) =
            cloud_ai::build_managed_client(process_runtime::api_client().config().tenant_id)
        else {
            return;
        };
        self.ai.state.update(cx, |ai, _cx| {
            ai.request_backend_embedding_catalog(client, gateway_root);
        });
        cx.notify();
    }

}
