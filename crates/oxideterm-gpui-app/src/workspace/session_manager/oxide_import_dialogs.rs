use super::*;

#[derive(Clone)]
struct OxideImportConnectionPreviewRenderer {
    // The Entity remains the source of truth; each list callback clones one visible name.
    session_manager: Entity<SessionManagerState>,
    tokens: ThemeTokens,
}

impl OxideImportConnectionPreviewRenderer {
    fn render(&self, index: usize, cx: &App) -> AnyElement {
        let name = self
            .session_manager
            .read(cx)
            .oxide_import_dialog
            .as_ref()
            .and_then(|dialog| dialog.metadata.as_ref())
            .and_then(|metadata| metadata.connection_names.get(index))
            .cloned();
        name.map(|name| {
            div()
                .text_size(px(self.tokens.metrics.ui_text_xs))
                .text_color(rgb(self.tokens.ui.text_muted))
                .child(format!("• {name}"))
                .into_any_element()
        })
        .unwrap_or_else(|| div().into_any_element())
    }
}

pub(super) fn oxide_import_connection_preview_signature(name: &String) -> u64 {
    let mut hasher = DefaultHasher::new();
    // The file-info preview is read-only; the connection name is both identity
    // and visible text for each virtual row.
    name.hash(&mut hasher);
    hasher.finish()
}

impl WorkspaceApp {
    pub(in crate::workspace) fn render_oxide_import_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.tokens.ui;
        let Some((
            dialog_visible,
            has_file,
            busy,
            progress_stage,
            has_metadata,
            preview,
            result,
            error,
        )) = ({
            self.session_manager
                .read(cx)
                .oxide_import_dialog
                .as_ref()
                .map(|dialog| {
                    (
                        dialog.presence.phase() == oxideterm_gpui_ui::motion::ExitPhase::Visible,
                        dialog.file_data.is_some(),
                        dialog.busy,
                        dialog.progress_stage.clone(),
                        dialog.metadata.is_some(),
                        dialog.preview.clone(),
                        dialog.result.clone(),
                        dialog.error.clone(),
                    )
                })
        })
        else {
            return div().into_any_element();
        };
        let has_result = result.is_some();
        dismissible_dialog_backdrop()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    // Tauri OxideImportModal wires Dialog onOpenChange through
                    // handleClose, which clears the dialog state on backdrop click.
                    this.begin_oxide_import_dialog_exit(cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(oxideterm_gpui_ui::motion::form_transition(
                &self.tokens,
                "oxide-import-dialog-transition",
                material_surface(&self.tokens, div(), MaterialRole::Dialog)
                    .w(px(OXIDE_MODAL_WIDTH))
                    .max_h(relative(OXIDE_MODAL_MAX_HEIGHT_RATIO))
                    .flex()
                    .flex_col()
                    .rounded(px(self.tokens.radii.lg))
                    .border_1()
                    .border_color(rgb(theme.border))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .px(px(OXIDE_MODAL_HEADER_PX))
                            .py(px(OXIDE_MODAL_HEADER_PY))
                            .flex()
                            .items_center()
                            .justify_between()
                            .border_b_1()
                            .border_color(rgb(theme.border))
                            .child(
                                div()
                                    .text_size(px(20.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme.text_heading))
                                    .child(self.render_display_text_with_role(
                                        SelectableTextRole::PlainDocument,
                                        "oxide-import-dialog",
                                        "title",
                                        self.i18n.t("modals.import.title"),
                                        theme.text_heading,
                                        cx,
                                    )),
                            )
                            .child(self.render_oxide_close_button(true, cx)),
                    )
                    .child(
                        div()
                            .id("oxide-import-dialog-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .selectable_overflow_y_scroll(
                                &self.selectable_text_scroll_handle("oxide-import-dialog-scroll"),
                            )
                            .p(px(OXIDE_MODAL_BODY_P))
                            .flex()
                            .flex_col()
                            .gap(px(OXIDE_MODAL_SECTION_GAP))
                            .when(!has_file, |body| {
                                body.child(
                                    div()
                                        .py(px(32.0))
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .gap(px(24.0))
                                        .child(
                                            // Tauri OxideImportModal uses the
                                            // default accent Button for first
                                            // file selection; keep the shape on
                                            // the shared button primitive.
                                            self.workspace_toolbar_action_button(
                                                self.i18n.t("modals.import.select_file"),
                                                None,
                                                ToolbarButtonOptions {
                                                    button: ButtonOptions {
                                                        variant: ButtonVariant::Default,
                                                        size: ButtonSize::Default,
                                                        radius: ButtonRadius::Md,
                                                    disabled: busy,
                                                    },
                                                    ..ToolbarButtonOptions::default()
                                                },
                                                cx.listener(|this, _event, _window, cx| {
                                                    this.select_oxide_import_file(cx);
                                                    cx.stop_propagation();
                                                }),
                                            ),
                                        )
                                        .child(self.render_oxide_tone_notice(
                                            OXIDE_BLUE_500,
                                            self.i18n.t("modals.import.instructions_title"),
                                            vec![
                                                self.i18n.t("modals.import.instructions_1"),
                                                self.i18n.t("modals.import.instructions_2"),
                                                self.i18n.t("modals.import.instructions_3"),
                                                self.i18n.t("modals.import.instructions_4"),
                                            ],
                                            cx,
                                        )),
                                )
                            })
                            .when_some(progress_stage.filter(|_| !has_result), |body, progress| {
                                body.child(self.render_oxide_progress(progress, None, cx))
                            })
                            .when(has_metadata && !has_result, |body| {
                                body.child(self.render_oxide_import_file_info(cx))
                            })
                            .when(has_file && !has_result, |body| {
                                body.child(self.render_oxide_labeled_input(
                                    self.i18n.t("modals.import.password"),
                                    self.render_session_password_input(
                                        SessionManagerInput::OxideImportPassword,
                                        self.i18n.t("modals.import.password_placeholder"),
                                        cx,
                                    ),
                                    cx,
                                ))
                                .child(self.render_oxide_conflict_strategy(cx))
                            })
                            .when(has_file && preview.is_none() && !has_result, |body| {
                                body.child(self.render_oxide_import_warning(cx))
                            })
                            .when_some(preview.clone().filter(|_| !has_result), |body, preview| {
                                body.child(self.render_oxide_import_preview(preview, cx))
                            })
                            .when_some(result, |body, result| {
                                body.child(self.render_oxide_import_result_summary(
                                    result,
                                    preview.clone(),
                                    cx,
                                ))
                            })
                            .when_some(error.filter(|_| !has_result), |body, error| {
                                body.child(self.render_oxide_error_banner(error, cx))
                            })
                            .when(has_file && !has_result, |body| {
                                body.child(self.render_oxide_import_footer(cx))
                            })
                            .when(has_file && has_result, |body| {
                                body.child(self.render_oxide_import_result_footer(cx))
                            }),
                    ),
                dialog_visible,
            ))
            .into_any_element()
    }

    pub(super) fn render_oxide_import_file_info(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some((rows, connection_count, connection_signatures)) = ({
            let manager = self.session_manager.read(cx);
            manager
                .oxide_import_dialog
                .as_ref()
                .and_then(|dialog| dialog.metadata.as_ref())
                .map(|metadata| {
                    let mut rows = vec![
                        (
                            self.i18n.t("modals.import.exported_at"),
                            metadata
                                .exported_at
                                .with_timezone(&Local)
                                .format("%Y-%m-%d %H:%M:%S")
                                .to_string(),
                        ),
                        (self.i18n.t("modals.import.exported_by"), metadata.exported_by.clone()),
                        (
                            self.i18n.t("modals.import.contains"),
                            self.i18n
                                .t("modals.import.connections_count")
                                .replace("{{count}}", &metadata.num_connections.to_string()),
                        ),
                    ];
                    if let Some(description) = metadata
                        .description
                        .clone()
                        .filter(|value| !value.trim().is_empty())
                    {
                        rows.insert(2, (self.i18n.t("modals.import.description"), description));
                    }
                    if metadata.has_app_settings.unwrap_or(false) {
                        rows.push((
                            self.i18n.t("modals.import.contains_app_settings"),
                            self.i18n.t("modals.import.contains_app_settings_partial"),
                        ));
                    }
                    if metadata.has_quick_commands.unwrap_or(false) {
                        rows.push((
                            self.i18n.t("modals.import.contains_quick_commands"),
                            self.i18n
                                .t("modals.import.quick_commands_count")
                                .replace(
                                    "{{count}}",
                                    &metadata.quick_commands_count.unwrap_or(0).to_string(),
                                ),
                        ));
                    }
                    if let Some(count) = metadata.serial_profiles_count.filter(|count| *count > 0) {
                        rows.push((
                            self.i18n.t("modals.import.contains_serial_profiles"),
                            self.i18n
                                .t("modals.import.serial_profiles_count")
                                .replace("{{count}}", &count.to_string()),
                        ));
                    }
                    if let Some(count) = metadata.telnet_profiles_count.filter(|count| *count > 0) {
                        rows.push((
                            self.i18n.t("modals.import.contains_telnet_profiles"),
                            self.i18n
                                .t("modals.import.telnet_profiles_count")
                                .replace("{{count}}", &count.to_string()),
                        ));
                    }
                    if let Some(count) = metadata.mosh_profiles_count.filter(|count| *count > 0) {
                        rows.push((
                            self.i18n.t("modals.import.contains_mosh_profiles"),
                            self.i18n
                                .t("modals.import.mosh_profiles_count")
                                .replace("{{count}}", &count.to_string()),
                        ));
                    }
                    if let Some(count) = metadata.plugin_settings_count.filter(|count| *count > 0) {
                        rows.push((
                            self.i18n.t("modals.import.contains_plugin_settings"),
                            self.i18n
                                .t("modals.import.plugin_settings_count")
                                .replace("{{count}}", &count.to_string()),
                        ));
                    }
                    if let Some(count) = metadata.portable_secret_count.filter(|count| *count > 0) {
                        rows.push((
                            self.i18n.t("modals.import.contains_portable_secrets"),
                            self.i18n
                                .t("modals.import.portable_secrets_count")
                                .replace("{{count}}", &count.to_string()),
                        ));
                    }
                    if let Some(count) = metadata.managed_key_count.filter(|count| *count > 0) {
                        rows.push((
                            self.i18n.t("modals.import.contains_managed_keys"),
                            self.i18n
                                .t("modals.import.managed_keys_count")
                                .replace("{{count}}", &count.to_string()),
                        ));
                    }
                    let signatures = metadata
                        .connection_names
                        .iter()
                        .map(oxide_import_connection_preview_signature)
                        .collect::<Vec<_>>();
                    (rows, metadata.connection_names.len(), signatures)
                })
        }) else {
            return div().into_any_element();
        };

        let mut children = vec![
            div()
                .text_size(px(self.tokens.metrics.ui_text_sm))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(self.tokens.ui.text))
                .child(self.render_selectable_text_scoped(
                    "oxide-import-file-info-heading",
                    (),
                    self.i18n.t("modals.import.file_info"),
                    self.tokens.ui.text,
                    cx,
                ))
                .into_any_element(),
        ];
        children.extend(rows.into_iter().enumerate().map(|(index, (label, value))| {
            div()
                .flex()
                .items_baseline()
                .gap(px(4.0))
                .text_size(px(self.tokens.metrics.ui_text_sm))
                .text_color(rgb(self.tokens.ui.text))
                .child(div().text_color(rgb(self.tokens.ui.text_muted)).child(
                    self.render_selectable_text_scoped(
                        "oxide-import-file-info-label",
                        index,
                        label,
                        self.tokens.ui.text_muted,
                        cx,
                    ),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(self.render_selectable_text_scoped(
                            "oxide-import-file-info-value",
                            index,
                            value,
                            self.tokens.ui.text,
                            cx,
                        )),
                )
                .into_any_element()
        }));
        children.push(
            div()
                .mt(px(4.0))
                .text_size(px(self.tokens.metrics.ui_text_xs))
                .line_height(px(16.0))
                .text_color(rgb(self.tokens.ui.text_muted))
                .child(self.render_selectable_text_scoped(
                    "oxide-import-file-info-note",
                    (),
                    self.i18n.t("modals.import.partial_import_hint"),
                    self.tokens.ui.text_muted,
                    cx,
                ))
                .into_any_element(),
        );
        if connection_count > 0 {
            self.sync_oxide_import_connection_preview_list_state(&connection_signatures, cx);
            let state = self
                .session_manager
                .read(cx)
                .oxide_import_connection_preview_list_state
                .clone();
            let spec = self.oxide_import_connection_preview_list_spec();
            let renderer = OxideImportConnectionPreviewRenderer {
                session_manager: self.session_manager.clone(),
                tokens: self.tokens,
            };
            let list_height = (connection_count as f32
                * OXIDE_IMPORT_CONNECTION_PREVIEW_LIST_ESTIMATED_HEIGHT)
                .min(128.0);
            let list = div()
                .id("oxide-import-connections-preview")
                .mt(px(4.0))
                .h(px(list_height))
                .child(tauri_virtual_list(
                    state,
                    spec,
                    move |index, _window, cx| renderer.render(index, cx),
                ));
            children.push(
                div()
                    .mt(px(4.0))
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(self.tokens.ui.text))
                    .child(self.render_selectable_text_scoped(
                        "oxide-import-file-info-connections-heading",
                        (),
                        self.i18n.t("modals.import.connection_list"),
                        self.tokens.ui.text,
                        cx,
                    ))
                    .into_any_element(),
            );
            children.push(list.into_any_element());
        }

        self.render_oxide_padded_card(16.0, None, children, cx)
    }

    pub(super) fn sync_oxide_import_connection_preview_list_state(
        &self,
        signatures: &[u64],
        cx: &App,
    ) {
        let manager = self.session_manager.read(cx);
        sync_tauri_variable_list_state_by_signatures(
            &manager.oxide_import_connection_preview_list_state,
            &mut manager
                .oxide_import_connection_preview_list_cache
                .borrow_mut(),
            "oxide-import-connection-preview",
            signatures,
            self.oxide_import_connection_preview_list_spec(),
        );
    }

    pub(super) fn oxide_import_connection_preview_list_spec(&self) -> TauriVirtualListSpec {
        TauriVirtualListSpec::new(
            px(OXIDE_IMPORT_CONNECTION_PREVIEW_LIST_ESTIMATED_HEIGHT),
            OXIDE_IMPORT_CONNECTION_PREVIEW_LIST_OVERSCAN,
        )
    }

    pub(super) fn render_oxide_conflict_strategy(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self
            .session_manager
            .read(cx)
            .oxide_import_dialog
            .as_ref()
            .map(|dialog| dialog.conflict_strategy)
            .unwrap_or(ImportConflictStrategy::Rename);
        let strategies = [
            (
                ImportConflictStrategy::Rename,
                self.i18n.t("modals.import.strategy_rename"),
            ),
            (
                ImportConflictStrategy::Skip,
                self.i18n.t("modals.import.strategy_skip"),
            ),
            (
                ImportConflictStrategy::Replace,
                self.i18n.t("modals.import.strategy_replace"),
            ),
            (
                ImportConflictStrategy::Merge,
                self.i18n.t("modals.import.strategy_merge"),
            ),
        ];
        let mut row = div().grid().grid_cols(2).gap(px(8.0));
        for (strategy, label) in strategies {
            let selected = current == strategy;
            let strategy_key = match strategy {
                ImportConflictStrategy::Rename => "rename",
                ImportConflictStrategy::Skip => "skip",
                ImportConflictStrategy::Replace => "replace",
                ImportConflictStrategy::Merge => "merge",
            };
            row = row.child(
                div()
                    .rounded(px(self.tokens.radii.md))
                    .border_1()
                    .border_color(rgb(if selected {
                        self.tokens.ui.accent
                    } else {
                        self.tokens.ui.border
                    }))
                    .bg(if selected {
                        rgba((self.tokens.ui.accent << 8) | OXIDE_TONE_BG_ALPHA)
                    } else {
                        rgb(self.tokens.ui.bg)
                    })
                    .px_3()
                    .py_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .text_size(px(self.tokens.metrics.ui_text_sm))
                            .text_color(rgb(if selected {
                                self.tokens.ui.text
                            } else {
                                self.tokens.ui.text_muted
                            }))
                            // Source tabs are selectable rows, so the visible label follows Tauri select-none behavior.
                            .child(self.render_display_text_with_role(
                                SelectableTextRole::NonSelectable,
                                "oxide-import-source-tab",
                                strategy_key,
                                label,
                                if selected {
                                    self.tokens.ui.text
                                } else {
                                    self.tokens.ui.text_muted
                                },
                                cx,
                            )),
                    )
                    .hover(|button| button.bg(rgb(self.tokens.ui.bg_hover)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event, _window, cx| {
                            this.session_manager.update(cx, |manager, cx| {
                                if let Some(dialog) = manager.oxide_import_dialog.as_mut() {
                                    dialog.conflict_strategy = strategy;
                                    dialog.preview = None;
                                    cx.notify();
                                }
                            });
                            cx.stop_propagation();
                        }),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(self.tokens.ui.text))
                    .child(self.render_display_text_with_role(
                        SelectableTextRole::PlainDocument,
                        "oxide-import-conflict",
                        "title",
                        self.i18n.t("modals.import.conflict_strategy"),
                        self.tokens.ui.text,
                        cx,
                    )),
            )
            .child(row)
            .into_any_element()
    }

    pub(super) fn render_oxide_import_warning(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .px_3()
            .py_2()
            .rounded(px(self.tokens.radii.sm))
            .border_1()
            .border_color(rgba((OXIDE_YELLOW_500 << 8) | OXIDE_TONE_BORDER_ALPHA))
            .bg(rgba((OXIDE_YELLOW_500 << 8) | OXIDE_TONE_BG_ALPHA))
            .text_color(rgb(OXIDE_YELLOW_500))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(self.render_display_text_with_role(
                        SelectableTextRole::PlainDocument,
                        "oxide-import-warning",
                        "title",
                        self.i18n.t("modals.import.warning_title"),
                        OXIDE_YELLOW_500,
                        cx,
                    )),
            )
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .line_height(px(16.0))
                    .opacity(0.9)
                    .child(self.render_display_text_with_role_and_alpha(
                        SelectableTextRole::PlainDocument,
                        "oxide-import-warning",
                        "conflict",
                        self.i18n.t("modals.import.warning_text"),
                        OXIDE_YELLOW_500,
                        0.9,
                        cx,
                    )),
            )
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .line_height(px(16.0))
                    .opacity(0.9)
                    .child(self.render_display_text_with_role_and_alpha(
                        SelectableTextRole::PlainDocument,
                        "oxide-import-warning",
                        "passwords",
                        self.i18n.t("modals.import.passwords_not_included"),
                        OXIDE_YELLOW_500,
                        0.9,
                        cx,
                    )),
            )
            .into_any_element()
    }
}
