impl AiModelPickerView {
    fn render_ai_model_selector_list(
        &self,
        providers: &[AiProviderView],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let search_query = self.state.read(cx).model_selector_search_query().to_owned();
        let groups = model_selector_visible_provider_groups(providers, &search_query);
        let mut list = ai_model_selector_list("ai-model-selector-list");
        // 云端分组与自管 provider 是两套来源，任一有命中就不能显示「无结果」。
        let cloud_groups = self.display().cloud_groups.clone();
        if groups.is_empty() && cloud_groups.is_empty() {
            return list
                .child(ai_model_selector_empty_search(
                    &self.display().tokens,
                    self.display().i18n.t("ai.model_selector.no_search_results"),
                ))
                .into_any_element();
        }

        let mut rendered_any = false;
        for group in groups {
            let provider = group.provider;
            let status = self.ai_model_selector_status(&provider);
            let has_key = status.is_some_and(|status| status.has_key);
            let key_status_known = status.is_some_and(|status| status.key_status_known);
            // 已确认没有 Key 的自有 provider 不占列表：它展开后也只有一条
            // 「请先配置 Key」提示，留着只会把云端模型挤到下面。
            if ai_model_selector_provider_hidden(&provider, key_status_known, has_key) {
                continue;
            }
            let first = !rendered_any;
            rendered_any = true;
            let online = self.ai_model_selector_provider_is_online(&provider, cx);
            let expanded = !search_query.trim().is_empty()
                || self
                    .state
                    .read(cx)
                    .model_selector_provider_expanded(&provider.id);
            let active_provider = self.ai_active_model_selector_provider_id().as_deref()
                == Some(provider.id.as_str());
            let active_provider_model = (active_provider
                && ai_acp_agent_id_from_provider_id(&provider.id).is_none())
            .then(|| {
                self.display()
                    .active_model
                    .as_deref()
                    .and_then(|model| model.rsplit('/').next())
                    .map(str::to_string)
            })
            .flatten();
            let status = self.render_ai_model_selector_provider_status(&provider, has_key, online);
            let refresh = (has_key
                && online
                && ai_acp_agent_id_from_provider_id(&provider.id).is_none())
            .then(|| {
                let provider_for_refresh = provider.clone();
                ai_model_selector_refresh_button(
                    &self.display().tokens,
                    render_lucide_icon(
                        LucideIcon::RefreshCw,
                        10.0,
                        rgb(self.display().tokens.ui.text_muted),
                    ),
                )
                .opacity(if self.state.read(cx).model_is_refreshing(&provider.id) {
                    0.45
                } else {
                    1.0
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event, window, cx| {
                        (this.bindings.request)(
                            AiModelPickerRequest::Refresh(provider_for_refresh.clone()),
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                )
                .into_any_element()
            });

            let provider_id = provider.id.clone();
            let header = ai_model_selector_provider_header(
                &self.display().tokens,
                provider.name.clone(),
                self.render_animated_chevron(
                    (
                        gpui::SharedString::from(format!("model-provider-chevron-{}", provider.id)),
                        expanded as usize,
                    ),
                    expanded,
                    12.0,
                    rgb(self.display().tokens.ui.accent),
                ),
                active_provider_model,
                status,
                refresh,
                has_key,
                first,
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, window, cx| {
                    let expanded = this.state.update(cx, |ai, _cx| {
                        ai.toggle_model_selector_provider(provider_id.clone())
                    });
                    if expanded
                        && let Some(agent_id) = ai_acp_agent_id_from_provider_id(&provider_id)
                    {
                        (this.bindings.request)(
                            AiModelPickerRequest::Discover(agent_id.to_string()),
                            window,
                            cx,
                        );
                    }
                    // Collapsing/expanding changes which model rows are
                    // focusable, so clear the active item like Radix does when
                    // menu content is restructured.
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

            let mut section = div().child(header);
            if expanded {
                section = section.child(self.render_ai_model_selector_models(
                    provider,
                    group.visible_models,
                    has_key,
                    online,
                    cx,
                ));
            }
            list = list.child(section);
        }
        // 全部自有 provider 都被隐藏时，列表里只剩云端分组；若云端也没有，
        // 仍要给出「无结果」而不是一个空面板。
        if !rendered_any && self.display().cloud_groups.is_empty() {
            return list
                .child(ai_model_selector_empty_search(
                    &self.display().tokens,
                    self.display().i18n.t("ai.model_selector.no_search_results"),
                ))
                .into_any_element();
        }
        list = list.child(self.render_ai_model_selector_cloud_groups(&search_query, cx));
        list.into_any_element()
    }

    /// 云端平台分组。
    ///
    /// 云端模型单独成组：它们的凭据在服务端，本机既没有 API Key 也没有
    /// `base_url` 可探测，套用自管 provider 的「无密钥 / 离线」判定只会
    /// 给出误导性的状态。
    ///
    /// 目录未到手时这一节不渲染任何内容：空目录不是错误状态，而是「还没
    /// 拉到」，此时界面应保持安静，等目录到了自然出现。
    fn render_ai_model_selector_cloud_groups(
        &self,
        search_query: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let groups = self.display().cloud_groups.clone();
        if groups.is_empty() {
            return div().into_any_element();
        }
        let normalized = search_query.trim().to_ascii_lowercase();
        let searching = !normalized.is_empty();
        let mut list = ai_model_selector_list("ai-model-selector-cloud-list");
        let mut rendered_any = false;
        for group in groups {
            let provider_matches = group.name.to_ascii_lowercase().contains(&normalized);
            let visible_models: Vec<(String, String)> = group
                .models
                .iter()
                .filter(|(model_id, label)| {
                    !searching
                        || provider_matches
                        || model_id.to_ascii_lowercase().contains(&normalized)
                        || label.to_ascii_lowercase().contains(&normalized)
                })
                .cloned()
                .collect();
            if searching && visible_models.is_empty() {
                continue;
            }
            rendered_any = true;
            let expanded = searching
                || self
                    .state
                    .read(cx)
                    .model_selector_provider_expanded(&group.id);
            let active_provider =
                self.ai_active_model_selector_provider_id().as_deref() == Some(group.id.as_str());
            let active_model_label = (active_provider
                && self
                    .display()
                    .active_model
                    .as_deref()
                    .is_some_and(|model| {
                        visible_models
                            .iter()
                            .any(|(model_id, _)| model_id == model)
                    }))
            .then(|| {
                self.display()
                    .active_model
                    .as_deref()
                    .and_then(|model| {
                        visible_models
                            .iter()
                            .find(|(model_id, _)| model_id == model)
                            .map(|(_, label)| label.clone())
                    })
            })
            .flatten();
            let group_id = group.id.clone();
            let header = ai_model_selector_provider_header(
                &self.display().tokens,
                group.name.clone(),
                self.render_animated_chevron(
                    (
                        gpui::SharedString::from(format!("cloud-provider-chevron-{}", group.id)),
                        expanded as usize,
                    ),
                    expanded,
                    12.0,
                    rgb(self.display().tokens.ui.accent),
                ),
                active_model_label,
                // 托管路径由后端持有凭据，客户端不展示 key 状态。
                ai_model_selector_local_status(
                    &self.display().tokens,
                    true,
                    self.display().i18n.t("ai.model_selector.cloud_hosted"),
                ),
                None,
                false,
                false,
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, _window, cx| {
                    this.state.update(cx, |ai, _cx| {
                        ai.toggle_model_selector_provider(group_id.clone());
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
            let mut section = div().child(header);
            if expanded {
                section = section.child(self.render_ai_model_selector_cloud_models(
                    &group.id,
                    &visible_models,
                    cx,
                ));
            }
            list = list.child(section);
        }
        if !rendered_any {
            return div().into_any_element();
        }
        list.into_any_element()
    }

    /// 云端平台下的模型行。
    ///
    /// 行上显示展示名，写回的是模型标识：目录里的标识是发请求用的参数
    /// （`gpt-4o`），展示名是给人看的（`GPT-4o`），两者不能互换。
    fn render_ai_model_selector_cloud_models(
        &self,
        group_id: &str,
        models: &[(String, String)],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = ai_model_selector_models_panel(&self.display().tokens);
        for (model_id, label) in models {
            let active = self.display().active_provider.as_deref() == Some(group_id)
                && self.display().active_model.as_deref() == Some(model_id.as_str());
            let model_for_click = model_id.clone();
            let group_for_click = group_id.to_string();
            let highlighted = self
                .state
                .read(cx)
                .model_selector_highlight()
                .as_ref()
                .is_some_and(|(id, highlighted_model)| {
                    id == group_id && highlighted_model == model_id
                });
            panel = panel.child(
                ai_model_selector_model_row(
                    &self.display().tokens,
                    label.clone(),
                    active,
                    highlighted,
                    active.then(|| {
                        render_lucide_icon(
                            LucideIcon::Check,
                            12.0,
                            rgb(self.display().tokens.ui.accent),
                        )
                    }),
                )
                .on_mouse_move({
                    let model_for_hover = model_for_click.clone();
                    let group_for_hover = group_for_click.clone();
                    cx.listener(move |this, _event: &MouseMoveEvent, _window, cx| {
                        let next = Some((group_for_hover.clone(), model_for_hover.clone()));
                        if this
                            .state
                            .update(cx, |ai, _cx| ai.set_model_selector_highlight(next))
                        {
                            cx.notify();
                        }
                    })
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _event, window, cx| {
                        (this.bindings.request)(
                            AiModelPickerRequest::Select(
                                group_for_click.clone(),
                                model_for_click.clone(),
                            ),
                            window,
                            cx,
                        );
                        this.state.update(cx, |ai, _cx| {
                            ai.set_model_selector_highlight(None);
                        });
                        cx.stop_propagation();
                    }),
                ),
            );
        }
        panel.into_any_element()
    }

    fn render_ai_model_selector_provider_status(
        &self,
        provider: &AiProviderView,
        has_key: bool,
        online: bool,
    ) -> AnyElement {
        if provider.id == oxideterm_ai::MANAGED_BACKEND_PROVIDER_ID {
            // 托管路径由后端持有凭据，客户端不展示 key 状态。
            return ai_model_selector_local_status(
                &self.display().tokens,
                online,
                if online {
                    self.display().i18n.t("ai.model_selector.ok")
                } else {
                    self.display().i18n.t("ai.model_selector.offline")
                },
            )
            .into_any_element();
        }
        match resolve_model_selector_provider_probe(provider) {
            ModelSelectorProviderProbe::ImplicitKey { .. } => ai_model_selector_local_status(
                &self.display().tokens,
                online,
                if online {
                    self.display().i18n.t("ai.model_selector.ok")
                } else {
                    self.display().i18n.t("ai.model_selector.offline")
                },
            )
            .into_any_element(),
            _ if !ai_provider_chat_requires_key(&provider.provider_type) => {
                ai_model_selector_local_status(
                    &self.display().tokens,
                    online,
                    if online {
                        self.display().i18n.t("ai.model_selector.ok")
                    } else {
                        self.display().i18n.t("ai.model_selector.offline")
                    },
                )
                .into_any_element()
            }
            _ => ai_model_selector_key_status(
                &self.display().tokens,
                has_key,
                render_lucide_icon(
                    LucideIcon::Key,
                    10.0,
                    rgb(if has_key {
                        self.display().tokens.ui.success
                    } else {
                        self.display().tokens.ui.warning
                    }),
                ),
                if has_key {
                    self.display().i18n.t("ai.model_selector.ok")
                } else {
                    self.display().i18n.t("ai.model_selector.no_key")
                },
            )
            .into_any_element(),
        }
    }
}
