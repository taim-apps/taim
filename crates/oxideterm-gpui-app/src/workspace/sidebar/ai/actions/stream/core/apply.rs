impl WorkspaceApp {
    /// 一条流式失败在界面上显示的文案。
    ///
    /// 两级判定：先查传输类别的固定标记（`chat_timeout` 之类），再查失败类别
    /// （托管网关错误码、余额不足、未登录）。托管网关错误码不在传输标记表里，
    /// 只查传输表会让它落到「未知错误」兜底——用户看到的是一句没有信息量的
    /// 提示，而不是「未登录」或「余额不足」这种能引导动作的结论。
    pub(in crate::workspace) fn ai_stream_error_text(&self, error: &str) -> Option<String> {
        if let Some(label) = oxideterm_ai::stream_error_label(error) {
            let text = self.i18n.t(label);
            return Some(match oxideterm_ai::stream_error_http_status(error) {
                Some(status) => format!("{text} (HTTP {status})"),
                None => text,
            });
        }
        let outcome = oxideterm_ai::ai_failure_outcome(
            error,
            "settings_view.ai.acp_agent_error_unknown",
        );
        // 兜底类别没有可展示的信息：让它继续落到调用方的兜底文案，
        // 不要在这里就把「未知错误」当成一个已知结论返回。
        if outcome.label_key == "settings_view.ai.acp_agent_error_unknown" {
            return None;
        }
        Some(self.i18n.t(outcome.label_key))
    }

    pub(in crate::workspace) fn apply_ai_stream_event(
        &mut self,
        generation: u64,
        conversation_id: &str,
        message_id: &str,
        event: AiStreamEvent,
        cx: &mut Context<Self>,
    ) {
        use oxideterm_gpui_ai::conversation::AiChatCompletion;
        let safe_error = match &event {
            AiStreamEvent::Error(error) => Some(
                self.ai_stream_error_text(error)
                    .unwrap_or_else(|| self.i18n.t("settings_view.ai.acp_agent_error_unknown")),
            ),
            _ => None,
        };
        let completion = self.ai.conversations.apply_stream_event(
            generation,
            conversation_id,
            message_id,
            event,
            safe_error,
            self.settings_store.settings().ai.enabled,
            |payload| self.ai_diagnostic_base(payload),
            cx,
        );
        match completion {
            AiChatCompletion::None => {}
            AiChatCompletion::NextTurn(pending) => self.launch_prepared_queued_turn(pending, cx),
            AiChatCompletion::AutoCompact => {
                self.maybe_start_ai_auto_compaction(conversation_id, cx)
            }
            AiChatCompletion::AgentFailed => {
                self.notify_ai_agent_attention(conversation_id, message_id, "ai.agents.failed", cx)
            }
            AiChatCompletion::Error(message) => {
                self.push_ai_settings_toast(message, TerminalNoticeVariant::Error, cx)
            }
        }
    }

    fn report_ai_tool_progress(
        &mut self, owner: &AiToolRunContext, call: &str, name: &str,
        status: &str, data: Option<serde_json::Value>, risk: &str, cx: &mut Context<Self>,
    ) {
        if status == "pending_user_approval" && self.ai.state.read(cx).is_chat_stream_generation(owner.generation) {
            self.notify_ai_agent_attention(&owner.conversation_id, &owner.assistant_id, "ai.agents.approval", cx);
        }
        self.ai.state.update(cx, |ai, cx| {
            ai.apply_owned_tool_progress(owner, call, name, status, data, risk, |value| self.ai_diagnostic_base(value), cx);
        });
    }
}
