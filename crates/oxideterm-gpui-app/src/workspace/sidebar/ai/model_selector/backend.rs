impl WorkspaceApp {
    /// 托管目录对应的伪 provider id。
    ///
    /// 托管模型不属于自管 provider 列表，因此用独立前缀把两条路径区分开：
    /// 前缀相同的 id 不可能出现在 `settings.ai.providers` 里。
    pub(in crate::workspace) fn ai_backend_provider_id() -> &'static str {
        "taim-backend"
    }

    pub(in crate::workspace) fn is_ai_backend_provider_id(provider_id: &str) -> bool {
        provider_id == Self::ai_backend_provider_id()
    }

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

    /// 托管目录的 provider 视图。
    ///
    /// 目录未到手时也返回视图：托管组必须始终可见，否则加载中、空目录与拉取失败
    /// 三种态对用户完全不可见，用户既看不到原因也点不到刷新。
    pub(in crate::workspace) fn ai_backend_provider_view(
        &self,
        cx: &App,
    ) -> Option<AiProviderView> {
        let catalog = self.ai.state.read(cx).backend_catalog();
        let models = catalog
            .as_ref()
            .map(|catalog| {
                catalog
                    .entries()
                    .iter()
                    .map(|entry| entry.id.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Some(AiProviderView {
            api_protocol: oxideterm_ai::AiApiProtocol::default(),
            id: Self::ai_backend_provider_id().to_string(),
            provider_type: "taim_backend".to_string(),
            name: self.i18n.t("settings_view.ai.taim_backend"),
            base_url: String::new(),
            models,
            enabled: true,
            custom: false,
        })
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

    /// 强制重新拉取托管目录；供刷新按钮与设置页复用。
    pub(in crate::workspace) fn reload_ai_backend_catalog(&mut self, cx: &mut Context<Self>) {
        if self.ai.state.read(cx).backend_catalog_is_loading() {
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

    /// 强制重新拉取托管向量目录。
    pub(in crate::workspace) fn reload_ai_backend_embedding_catalog(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if self.ai.state.read(cx).backend_embedding_catalog_is_loading() {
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

    /// 托管组的模型行：按后端平台分组，组内保持后端返回顺序。
    ///
    /// 展示名用后端给的 `taim_display_name`（权威名称），标识只是副标题。
    pub(in crate::workspace) fn render_ai_backend_model_selector_models(
        &self,
        provider: &AiProviderView,
        visible_models: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = ai_model_selector_models_panel(&self.tokens);
        let loading = self.ai.state.read(cx).backend_catalog_is_loading();
        let failure = self.ai.state.read(cx).backend_catalog_failure();
        let catalog = self.ai.state.read(cx).backend_catalog().cloned();
        let Some(catalog) = catalog else {
            // 目录端点已免登录：失败只有网络失败与后端业务失败两档，
            // 失败态只给刷新出口，不引导登录。
            let message = if loading {
                self.i18n.t("settings_view.ai.cloud_catalog_loading")
            } else {
                match failure {
                    Some(oxideterm_gpui_ai::state::backend_catalog::AiBackendCatalogFailure::Unavailable) => {
                        self.i18n.t("settings_view.ai.cloud_catalog_unavailable")
                    }
                    Some(oxideterm_gpui_ai::state::backend_catalog::AiBackendCatalogFailure::Backend(label)) => {
                        self.i18n.t(label)
                    }
                    None => self.i18n.t("settings_view.ai.cloud_catalog_unavailable"),
                }
            };
            let action_label = self.i18n.t("settings_view.ai.cloud_catalog_refresh");
            let message_row = ai_model_selector_provider_message(
                &self.tokens,
                message,
                AiModelSelectorProviderState::Offline,
                false,
            );
            return panel
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(self.tokens.spacing.one))
                        .child(message_row)
                        .child(
                            ai_model_selector_no_provider_button(
                                &self.tokens,
                                Self::render_lucide_icon(
                                    LucideIcon::Settings,
                                    12.0,
                                    rgb(self.tokens.ui.warning),
                                ),
                                action_label,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _event, _window, cx| {
                                    this.reload_ai_backend_catalog(cx);
                                    cx.stop_propagation();
                                }),
                            ),
                        ),
                )
                .into_any_element();
        };
        let groups = catalog.platform_groups();
        let visible = visible_models
            .iter()
            .map(|model| model.as_str())
            .collect::<std::collections::HashSet<_>>();
        let mut rendered = 0usize;
        for group in groups {
            let entries = group
                .entries
                .iter()
                .filter(|entry| visible.contains(entry.id.as_str()))
                .collect::<Vec<_>>();
            if entries.is_empty() {
                continue;
            }
            rendered += entries.len();
            panel = panel.child(
                div()
                    .w_full()
                    .px(px(self.tokens.spacing.three))
                    .pt(px(self.tokens.spacing.two))
                    .pb(px(self.tokens.spacing.one))
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(group.platform.clone()),
            );
            for entry in entries {
                panel = panel.child(self.ai_backend_model_selector_row(provider, entry, cx));
            }
        }
        if rendered == 0 {
            return panel
                .child(ai_model_selector_provider_message(
                    &self.tokens,
                    self.i18n.t("settings_view.ai.cloud_catalog_empty"),
                    AiModelSelectorProviderState::Ready,
                    false,
                ))
                .into_any_element();
        }
        panel.into_any_element()
    }

    fn ai_backend_model_selector_row(
        &self,
        provider: &AiProviderView,
        entry: &cloud_ai::BackendModelEntry,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let settings = self.settings_store.settings();
        let active = settings.ai.active_backend == AiActiveBackend::Backend
            && settings.ai.active_model.as_deref() == Some(entry.id.as_str());
        let provider_id = provider.id.clone();
        let model = entry.id.clone();
        let highlighted = self
            .ai
            .state
            .read(cx)
            .model_selector_highlight()
            .as_ref()
            .is_some_and(|(id, highlighted_model)| {
                id == &provider.id && highlighted_model == &entry.id
            });
        ai_model_selector_model_row(
            &self.tokens,
            entry.taim_display_name.clone(),
            active,
            highlighted,
            active.then(|| {
                Self::render_lucide_icon(
                    LucideIcon::Check,
                    12.0,
                    rgb(self.tokens.ui.accent),
                )
            }),
        )
        .on_mouse_move({
            let provider_id = provider_id.clone();
            let model_for_hover = model.clone();
            cx.listener(move |this, _event: &MouseMoveEvent, _window, cx| {
                let next = Some((provider_id.clone(), model_for_hover.clone()));
                if this
                    .ai
                    .state
                    .update(cx, |ai, _cx| ai.set_model_selector_highlight(next))
                {
                    cx.notify();
                }
            })
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _event, _window, cx| {
                this.select_ai_model_from_selector(provider_id.clone(), model.clone(), cx);
                this.ai.state.update(cx, |ai, _cx| {
                    ai.set_model_selector_highlight(None);
                });
                cx.stop_propagation();
            }),
        )
        .into_any_element()
    }
}
