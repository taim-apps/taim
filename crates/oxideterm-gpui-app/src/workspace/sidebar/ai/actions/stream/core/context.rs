impl WorkspaceApp {
    pub(in crate::workspace) fn ai_active_model_context_window(
        &self,
        config: &AiChatStreamConfig,
    ) -> usize {
        let settings = self.settings_store.settings();
        // 托管路径没有自管 provider id，用平台维度承载用户配置的窗口值。
        config
            .context_window_provider
            .as_deref()
            .or(config.provider_id.as_deref())
            .and_then(|provider_id| {
                ai_context_window_from_maps(
                    &settings.ai.user_context_windows,
                    &settings.ai.model_context_windows,
                    provider_id,
                    &config.model,
                )
            })
            .unwrap_or(AI_COMPACTION_DEFAULT_CONTEXT_WINDOW)
    }
}
