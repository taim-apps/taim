impl WorkspaceApp {
    /// 托管路径发送前的目录闸门。
    ///
    /// 目录是发请求的前置条件：模型标识到后端模型编号的映射只在目录里。
    /// 目录不在手时把这次发送挂起并发起拉取，目录到手后重放。
    ///
    /// 返回 `false` 表示这次发送已被挂起，调用方应直接返回，不要继续解析
    /// 请求配置：目录不在手时解析必然失败，那条错误信息没有意义。
    pub(in crate::workspace) fn gate_ai_backend_send(
        &mut self,
        action: oxideterm_gpui_ai::state::backend_catalog::AiPendingBackendAction,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.ai_backend_catalog_ready(cx) {
            return true;
        }
        self.refresh_ai_backend_catalog(cx);
        self.ai.state.update(cx, |ai, _cx| ai.push_pending_backend_send(action));
        false
    }

    /// 启动后按持久化配置预热托管目录。
    ///
    /// 目录只存在内存里，冷启动后必然缺失。用户已经选了托管模型就直接发消息时，
    /// 没有目录就无法把模型标识解析成后端模型编号，因此启动时先把目录拉到手，
    /// 让第一次发送不必等待。
    ///
    /// 只有配置里明确选了托管后端才拉：自管与 ACP 路径用不到托管目录，
    /// 不该为它们在启动时发请求。
    pub(in crate::workspace) fn prewarm_ai_backend_catalog(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings_store.settings();
        if !settings.ai.enabled {
            return;
        }
        if settings.ai.active_backend != AiActiveBackend::Backend {
            return;
        }
        self.refresh_ai_backend_catalog(cx);
    }

    /// 托管目录是否已经就绪，可以据此解析模型归属。
    ///
    /// 目录是发请求的前置条件：模型标识到后端模型编号的映射只在目录里，
    /// 目录不在手就无法定位模型。这里只回答「能不能解析」，不回答「模型是否可用」。
    pub(in crate::workspace) fn ai_backend_catalog_ready(&self, cx: &App) -> bool {
        self.ai.state.read(cx).backend_catalog().is_some()
    }

    /// 托管目录的失败文案；没有失败态时返回 `None`。
    ///
    /// 目录端点已免登录：失败只有网络失败与后端业务失败两档，不产出会话失效。
    pub(in crate::workspace) fn ai_backend_catalog_failure_text(&self, cx: &App) -> Option<String> {
        let failure = self.ai.state.read(cx).backend_catalog_failure()?;
        Some(match failure {
            oxideterm_gpui_ai::state::backend_catalog::AiBackendCatalogFailure::Backend(label) => {
                self.i18n.t(label)
            }
            oxideterm_gpui_ai::state::backend_catalog::AiBackendCatalogFailure::Unavailable => {
                self.i18n.t("settings_view.ai.cloud_catalog_unavailable")
            }
        })
    }

    /// 目录到手后重放挂起的动作。
    ///
    /// 目录拉取失败时也要走到这里：此时没有目录可解析，重放只会再次失败，
    /// 因此直接把失败文案抛给用户，不让挂起的动作沉默消失。
    pub(in crate::workspace) fn resume_pending_ai_backend_sends(&mut self, cx: &mut Context<Self>) {
        let pending = self
            .ai
            .state
            .update(cx, |ai, _cx| ai.take_pending_backend_sends());
        if pending.is_empty() {
            return;
        }
        if !self.ai_backend_catalog_ready(cx) {
            let message = self
                .ai_backend_catalog_failure_text(cx)
                .unwrap_or_else(|| self.i18n.t("settings_view.ai.cloud_catalog_unavailable"));
            self.push_ai_settings_toast(message, TerminalNoticeVariant::Error, cx);
            return;
        }
        for pending in pending {
            match pending {
                oxideterm_gpui_ai::state::backend_catalog::AiPendingBackendAction::SendDraft => {
                    self.send_ai_chat_draft(cx);
                }
                oxideterm_gpui_ai::state::backend_catalog::AiPendingBackendAction::Regenerate => {
                    self.regenerate_ai_last_response(cx);
                }
                oxideterm_gpui_ai::state::backend_catalog::AiPendingBackendAction::EditAndResend => {
                    self.save_ai_message_edit(cx);
                }
                oxideterm_gpui_ai::state::backend_catalog::AiPendingBackendAction::CompactConversation {
                    conversation_id,
                    silent,
                    force,
                } => {
                    let _ = self.start_ai_compact_conversation_for(
                        conversation_id,
                        silent,
                        force,
                        None,
                        cx,
                    );
                }
                oxideterm_gpui_ai::state::backend_catalog::AiPendingBackendAction::SummarizeConversation {
                    conversation_id,
                } => {
                    self.start_ai_summarize_conversation_for(conversation_id, cx);
                }
            }
        }
    }
}
