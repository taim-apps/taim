use super::*;
use crate::{
    appearance_page::{
        APPEARANCE_BORDER_RADIUS_MAX, APPEARANCE_BORDER_RADIUS_MIN, APPEARANCE_UI_FONT_SIZE_MAX,
        APPEARANCE_UI_FONT_SIZE_MIN, AppearanceAction,
    },
    components::{SettingsWindowDispatch, SettingsWindowRequest},
    keybinding_page::{
        KeybindingOwner, KeybindingRecordingKeyAction, KeybindingRequest,
        KeybindingResetConfirmSnapshot,
    },
    keybindings::KeybindingSide,
    select_menu::{CoreSelectOwner, SelectMenuRequest},
    theme_editor::{ThemeEditorOwner, ThemeEditorRequest},
    theme_picker::SettingsThemePickerFrame,
};
use gpui::WeakEntity;
use oxideterm_gpui_ui::{motion::ExitPhase, slider::slider_pointer_percent};
use oxideterm_settings_model::{
    ThemeEditorSection, app_ui_colors_to_colors, editor_terminal_theme, terminal_theme_to_colors,
};

pub(super) fn ai_providers_view(
    owner: &Entity<PageState>,
    picker: &Entity<SettingsThemePicker>,
    cx: &mut Context<PortableSettingsSurface>,
) -> Entity<crate::ai::providers::AiProviderSettingsView> {
    use crate::ai::{
        confirm::AiSettingsConfirmIntent,
        providers::{AiProviderBindings, AiProviderRequest, AiProviderSettingsView},
    };
    let controls_owner = owner.downgrade();
    let controls_picker = picker.downgrade();
    let status_owner = owner.downgrade();
    let req_owner = owner.downgrade();
    cx.new(|cx| {
        let view_weak: WeakEntity<AiProviderSettingsView> = cx.weak_entity();
        AiProviderSettingsView::for_session(AiProviderBindings {
            controls: Rc::new(move |cx| {
                let entity = controls_owner.upgrade()?;
                let state = entity.read(cx);
                Some(state.controls(
                    &state.tokens_cache,
                    window_dispatch(controls_owner.clone(), controls_picker.clone()),
                ))
            }),
            status: Rc::new(move |id, cx| {
                let has_key = status_owner
                    .upgrade()
                    .is_some_and(|s| s.read(cx).ai_api_keys.contains_key(id));
                (has_key, false)
            }),
            request: Rc::new(move |req, cx| {
                let view_weak = view_weak.clone();
                let _ = req_owner.update(cx, |s, cx| match req {
                    AiProviderRequest::Edit(edit) => {
                        edit(&mut s.settings);
                        s.changed(cx);
                    }
                    AiProviderRequest::SaveKey { index, provider_id } => {
                        if s.provider_id_at(index) != Some(provider_id.as_str()) {
                            return;
                        }
                        if s.fields.active == Some(SettingsInput::AiProviderApiKey(index)) {
                            s.fields.blur();
                        }
                        if let Some(key) = s.ai_api_key_drafts.remove(&provider_id)
                            && !key.trim().is_empty()
                        {
                            s.ai_api_keys.insert(provider_id, key);
                            s.changed(cx);
                        }
                    }
                    AiProviderRequest::ClearModelDraft(SettingsInput::AiProviderNewModel(
                        index,
                    )) => {
                        if s.fields.active == Some(SettingsInput::AiProviderNewModel(index)) {
                            s.fields.blur();
                        }
                        if let Some(id) = s.provider_id_at(index).map(str::to_owned) {
                            s.ai_new_model_drafts.remove(&id);
                        }
                        cx.notify();
                    }
                    AiProviderRequest::Confirm(intent, _) => match intent {
                        AiSettingsConfirmIntent::Enable => {
                            crate::options::set_ai_enabled(&mut s.settings, true);
                            s.changed(cx);
                        }
                        AiSettingsConfirmIntent::RemoveProviderKey { provider_id } => {
                            s.ai_api_keys.remove(&provider_id);
                            s.changed(cx);
                        }
                        AiSettingsConfirmIntent::RemoveProvider { provider_id } => {
                            s.fields.blur();
                            s.ai_new_model_drafts.remove(&provider_id);
                            s.ai_api_key_drafts.remove(&provider_id);
                            s.ai_api_keys.remove(&provider_id);
                            if let Some(index) = s.settings.ai.providers.iter().position(|p| {
                                oxideterm_ai::provider_view(p)
                                    .is_some_and(|view| view.id == provider_id)
                            }) {
                                oxideterm_ai::remove_provider_at(
                                    &mut s.settings.ai.providers,
                                    &mut s.settings.ai.active_provider_id,
                                    &mut s.settings.ai.active_model,
                                    index,
                                );
                            }
                            let _ =
                                view_weak.update(cx, |v, cx| v.remove_provider(&provider_id, cx));
                            s.changed(cx);
                        }
                    },
                    AiProviderRequest::RefreshModels(_)
                    | AiProviderRequest::LoadKeyStatus(_)
                    | AiProviderRequest::ClearModelDraft(_) => {}
                });
            }),
        })
    })
}

pub(super) fn theme_picker(
    owner: &Entity<PageState>,
    cx: &mut Context<PortableSettingsSurface>,
) -> Entity<SettingsThemePicker> {
    let frame = owner.downgrade();
    let apply = owner.downgrade();
    cx.new(|_| {
        SettingsThemePicker::for_surface(
            Rc::new(move |window, cx| {
                let state = frame.upgrade()?.read(cx);
                let select = state.select?;
                let anchor = state.anchors.get(&select.anchor_id())?;
                Some(SettingsThemePickerFrame {
                    select,
                    width: f32::from(anchor.bounds.size.width),
                    i18n: state.i18n.clone(),
                    tokens: pages::tokens(&state.settings, system_dark(window)),
                })
            }),
            Rc::new(move |select, id, cx| {
                let _ = apply.update(cx, |state, cx| state.apply_theme(select, id, cx));
            }),
        )
    })
}

pub(super) fn window_dispatch(
    owner: WeakEntity<PageState>,
    picker: WeakEntity<SettingsThemePicker>,
) -> SettingsWindowDispatch {
    Rc::new(move |request, window, cx| {
        let _ = owner.update(cx, |s, cx| {
            use SettingsWindowRequest::*;
            match request {
                Edit(edit) => {
                    edit(&mut s.settings);
                    s.fields.blur();
                    s.changed(cx);
                }
                OpenSelect(select) => {
                    s.focus.focus(window, cx);
                    s.fields.blur();
                    s.select = (s.select != Some(select)).then_some(select);
                    if s.select.is_some() && select.theme_target().is_some() {
                        let _ = picker.update(cx, |p, cx| p.open(select, &s.settings, cx));
                    }
                    cx.notify();
                }
                SelectAnchor(anchor) | SliderAnchor(anchor) => {
                    let previous = s.anchors.insert(anchor.id, anchor);
                    if previous != Some(anchor)
                        && s.select.is_some_and(|id| id.anchor_id() == anchor.id)
                    {
                        cx.notify();
                    }
                }
                BeginInputSelection(id, event) => {
                    s.select = None;
                    s.focus.focus(window, cx);
                    s.focus_input(id);
                    s.fields
                        .select_at(event.position, event.click_count, event.modifiers.shift);
                    cx.notify();
                }
                DragInputSelection(event) if event.dragging() => {
                    s.fields.drag_to(event.position);
                    cx.notify();
                }
                DismissInput(id) if s.fields.active == Some(id) => {
                    s.fields.blur();
                    cx.notify();
                }
                BeginSlider(slider, x) => {
                    s.fields.blur();
                    s.slider = Some(slider);
                    s.move_slider(x, system_dark(window), cx);
                }
                MoveSlider(event) if event.dragging() => {
                    s.move_slider(f32::from(event.position.x), system_dark(window), cx)
                }
                FinishSlider => s.slider = None,
                ConfirmAiEnable => {
                    s.fields.blur();
                    s.focus.focus(window, cx);
                    s.ai_confirm.update(cx, |dialog, cx| {
                        dialog.open(
                            crate::ai::confirm::AiSettingsConfirmIntent::Enable,
                            None,
                            s.tokens_cache,
                            s.i18n.clone(),
                            cx,
                        )
                    });
                    cx.notify();
                }
                _ => {}
            }
        });
    })
}

impl PageState {
    fn move_slider(&mut self, x: f32, dark: bool, cx: &mut Context<Self>) {
        let Some(slider) = self.slider else { return };
        let thumb = pages::tokens(&self.settings, dark)
            .metrics
            .ui_slider_thumb_size;
        if slider == SettingsSlider::AppearanceBackgroundOpacity {
            let Some(anchor) = self
                .anchors
                .get(&SelectAnchorId::SettingsAppearanceBackgroundOpacitySlider)
            else {
                return;
            };
            let position = slider_pointer_percent(
                x - f32::from(anchor.bounds.left()),
                f32::from(anchor.bounds.size.width).max(1.),
                thumb,
            );
            let min = (oxideterm_settings::MIN_TERMINAL_BACKGROUND_OPACITY * 100.) as f32;
            let max = (oxideterm_settings::MAX_TERMINAL_BACKGROUND_OPACITY * 100.) as f32;
            let opacity = f64::from((min + (max - min) * position).round()) / 100.;
            if self.settings.terminal.background_opacity != opacity {
                self.settings.terminal.background_opacity = opacity;
                self.changed(cx);
            }
            return;
        }
        let (anchor, min, max, field) = match slider {
            SettingsSlider::TerminalFontSize => (
                SelectAnchorId::SettingsTerminalFontSizeSlider,
                8.0,
                32.0,
                &mut self.settings.terminal.font_size,
            ),
            SettingsSlider::AppearanceBorderRadius => (
                SelectAnchorId::SettingsAppearanceBorderRadiusSlider,
                APPEARANCE_BORDER_RADIUS_MIN,
                APPEARANCE_BORDER_RADIUS_MAX,
                &mut self.settings.appearance.border_radius,
            ),
            SettingsSlider::AppearanceUiFontSize => (
                SelectAnchorId::SettingsAppearanceUiFontSizeSlider,
                APPEARANCE_UI_FONT_SIZE_MIN,
                APPEARANCE_UI_FONT_SIZE_MAX,
                &mut self.settings.appearance.ui_font_size,
            ),
            _ => return,
        };
        let Some(anchor) = self.anchors.get(&anchor) else {
            return;
        };
        let position = slider_pointer_percent(
            x - f32::from(anchor.bounds.left()),
            f32::from(anchor.bounds.size.width).max(1.0),
            thumb,
        );
        let value = (min + (max - min) * position).round() as i64;
        if *field != value {
            *field = value;
            self.changed(cx);
        }
    }

    pub(super) fn menu_action(&mut self, request: SelectMenuRequest, cx: &mut Context<Self>) {
        match request {
            SelectMenuRequest::Close => { self.select = None; self.select_presented.set(false); }
            SelectMenuRequest::Blur => self.fields.blur(),
            SelectMenuRequest::Focus(id) => {
                self.select = None;
                self.focus_input(id);
            }
            SelectMenuRequest::Edit(edit) => {
                edit(&mut self.settings);
                self.changed(cx);
            }
            SelectMenuRequest::ProxyAuth(mode) => {
                self.proxy_action(crate::proxy_page::ProxyRequest::Auth(mode), cx);
            }
            SelectMenuRequest::SftpPresentation(p) => {
                self.settings.sftp.presentation = p;
                self.changed(cx);
            }
            #[cfg(not(target_family = "wasm"))]
            _ => unreachable!("desktop selectors are not mounted"),
        }
        cx.notify();
    }

    fn apply_theme(&mut self, select: SettingsSelect, id: String, cx: &mut Context<Self>) {
        if let Some(target) = select.theme_target() {
            target.apply_for_scheme(&mut self.settings, select.theme_system_dark(), id);
            self.select = None;
            self.changed(cx);
        }
    }

    pub(super) fn appearance(
        &mut self,
        action: AppearanceAction,
        dark: bool,
        cx: &mut Context<Self>,
    ) {
        self.fields.blur();
        self.select = None;
        match action {
            AppearanceAction::Mode(scheme) => {
                oxideterm_settings_model::apply_appearance_mode(&mut self.settings, scheme);
                self.scheme = scheme.map(|s| s.is_dark());
            }
            AppearanceAction::Scheme(dark) => {
                self.scheme = Some(dark);
                cx.notify();
                return;
            }
            AppearanceAction::Assign(d) => oxideterm_settings_model::assign_current_appearance(
                &mut self.settings,
                oxideterm_settings::AppearanceScheme::from_dark(d),
                dark,
            ),
            AppearanceAction::Corner(style) => self.settings.appearance.corner_style = style,
            AppearanceAction::Icon(variant) => self.settings.appearance.app_icon = variant,
            AppearanceAction::ZenModeKeepTabbar(keep) => {
                self.settings.appearance.zen_mode_keep_tabbar = keep
            }
            AppearanceAction::New(target) | AppearanceAction::Edit(target) => {
                let scheme = self.edit_scheme(dark);
                let base = scheme.map_or_else(
                    || target.selected_id(&self.settings),
                    |d| target.scheme_id(&self.settings, d),
                );
                let id = matches!(action, AppearanceAction::Edit(_)).then(|| base.to_owned());
                self.editor = Some(crate::theme_editor::prepare_theme_editor_with_base(
                    &self.settings,
                    target,
                    base,
                    id,
                    scheme,
                    self.i18n.t("settings_view.custom_theme.new_theme_name"),
                ));
                self.editor_scroll = ScrollHandle::new();
                cx.notify();
                return;
            }
            _ => unreachable!("desktop appearance controls are not mounted"),
        }
        self.changed(cx);
    }

    pub(super) fn editor_action(&mut self, request: ThemeEditorRequest, cx: &mut Context<Self>) {
        self.select = None;
        match request {
            ThemeEditorRequest::Focus(id) => self.focus_input(id),
            ThemeEditorRequest::ChangeSection => self.fields.blur(),
            ThemeEditorRequest::Close => {
                self.fields.blur();
                self.editor = None;
            }
            ThemeEditorRequest::Save => {
                if let Some(editor) = self.editor.as_ref()
                    && oxideterm_settings_model::save_theme_editor_snapshot_to_settings(
                        &mut self.settings,
                        editor,
                    )
                    .is_some()
                {
                    self.fields.blur();
                    self.editor = None;
                    self.changed(cx);
                }
            }
            ThemeEditorRequest::Delete => {
                if let Some(editor) = self.editor.take()
                    && let Some(id) = editor.edit_theme_id
                {
                    oxideterm_settings_model::delete_custom_theme_from_settings(
                        &mut self.settings,
                        &id,
                        &editor.duplicate_theme,
                    );
                    self.fields.blur();
                    self.changed(cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn shortcut(&mut self, request: KeybindingRequest, cx: &mut Context<Self>) {
        use serde_json::Value;
        let side = KeybindingSide::current();
        let (id, new) = match request {
            KeybindingRequest::Reset(id) => (id, None),
            KeybindingRequest::Unbind(id) => (id, Some(Value::Null)),
            KeybindingRequest::CommitRecording => {
                let Some(commit) = self.shortcuts.take_keybinding_recording_commit(cx) else {
                    return;
                };
                let Some(action) = self.catalog.iter().find(|a| a.id == commit.action_id) else {
                    return;
                };
                let value = (&commit.combo != action.default_combo(side))
                    .then(|| serde_json::json!(commit.combo));
                (commit.action_id, value)
            }
            KeybindingRequest::CloseReset { apply } => {
                self.reset_open = false;
                if apply {
                    for action in &self.catalog {
                        self.settings
                            .keybindings
                            .overrides
                            .remove(action.id.as_ref());
                    }
                    self.changed(cx);
                }
                cx.notify();
                return;
            }
            KeybindingRequest::Import | KeybindingRequest::Export => {
                unreachable!("file actions are hidden")
            }
        };
        let overrides = &mut self.settings.keybindings.overrides;
        if let Some(value) = new {
            let mut entry = overrides
                .remove(&id)
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            entry.insert(side.json_key().into(), value);
            overrides.insert(id, Value::Object(entry));
        } else if let Some(entry) = overrides.get_mut(&id).and_then(Value::as_object_mut) {
            entry.remove(side.json_key());
            if entry.is_empty() {
                overrides.remove(&id);
            }
        }
        self.shortcuts.stop_keybinding_recording(cx);
        self.changed(cx);
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        picker: &Entity<SettingsThemePicker>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if self.ai_confirm.read(cx).state().is_some() {
            self.ai_confirm
                .update(cx, |d, cx| d.handle_footer_key(&event.keystroke, cx));
            window.prevent_default();
        } else if self.document.is_some() {
            if key == "escape" {
                self.document = None;
                cx.notify();
            } else {
                return;
            }
        } else if let Some(select) = self.select {
            if key == "escape" {
                self.select = None;
                cx.notify();
            } else if select.theme_target().is_some() {
                if key == "enter" {
                    if let Some(id) = picker.read(cx).preview().map(str::to_owned) {
                        self.apply_theme(select, id, cx);
                    }
                } else {
                    picker.update(cx, |p, cx| p.navigate(key, cx));
                }
            }
        } else if self.reset_open {
            if key == "escape" {
                self.shortcut(KeybindingRequest::CloseReset { apply: false }, cx);
            }
        } else if self.shortcuts.keybinding_recording_action_id().is_some() {
            self.fields.blur();
            if matches!(
                self.shortcuts.handle_keybinding_recording_key(
                    event,
                    &self.settings.keybindings.overrides,
                    &self.catalog,
                    cx
                ),
                Some(KeybindingRecordingKeyAction::Confirm)
            ) {
                self.shortcut(KeybindingRequest::CommitRecording, cx);
            }
        } else if self.fields.active.is_some() {
            if !self.field_key(event, window, cx) {
                return;
            }
        } else if self.editor.is_some() && key == "escape" {
            self.editor_action(ThemeEditorRequest::Close, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }
}

impl CoreSelectOwner for PageState {
    fn custom_cjk(&self, ide: bool) -> bool {
        if ide {
            self.ide_custom
        } else {
            self.terminal_custom
        }
    }
    fn set_custom_cjk(&mut self, ide: bool, custom: bool) {
        if ide {
            self.ide_custom = custom
        } else {
            self.terminal_custom = custom
        }
    }
    fn duplicate_id(&self) -> Option<&str> {
        self.editor.as_ref().map(|e| e.duplicate_theme.as_str())
    }
    fn duplicate(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            let theme = oxideterm_theme::theme_by_id(id);
            editor.duplicate_theme = theme.id.into();
            editor.duplicate_theme_touched = true;
            editor.terminal_colors = terminal_theme_to_colors(theme.terminal);
            editor.ui_colors = app_ui_colors_to_colors(ThemeTokens::from_builtin(theme).ui);
            cx.notify();
        }
    }
}

impl ThemeEditorOwner for PageState {
    fn settings_entity_input_value(&self, id: SettingsInput) -> Option<&str> {
        self.fields.value(id)
    }
    fn settings_entity_focused_input(&self) -> Option<SettingsInput> {
        self.fields.active
    }
    fn select_theme_editor_section(&mut self, section: ThemeEditorSection, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.active_section = section;
            cx.notify();
        }
    }
    fn derive_theme_editor_ui_colors(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.ui_colors =
                app_ui_colors_to_colors(oxideterm_theme::derive_ui_colors_from_terminal(
                    editor_terminal_theme(&editor.terminal_colors),
                ));
            cx.notify();
        }
    }
}

impl KeybindingOwner for PageState {
    const FILE_ACTIONS: bool = false;
    fn shortcuts(&self) -> &KeybindingState {
        &self.shortcuts
    }
    fn shortcuts_mut(&mut self) -> &mut KeybindingState {
        self.fields.blur();
        &mut self.shortcuts
    }
    fn open_keybinding_reset_confirm(&mut self, cx: &mut Context<Self>) {
        self.fields.blur();
        self.reset_open = true;
        cx.notify();
    }
    fn keybinding_reset_confirm_snapshot(&self) -> Option<KeybindingResetConfirmSnapshot> {
        self.reset_open.then_some(KeybindingResetConfirmSnapshot {
            phase: ExitPhase::Visible,
            focused_action: None,
        })
    }
}

impl PageState {
    /// 宿主接管用的平台无关描述：选项顺序与 GPUI 弹层完全一致（同一组 *_options 与标签函数），
    /// 返回 None 表示该选项不支持系统接管（如移动端未挂载的桌面专属选择），仍走 GPUI 路径。
    pub(super) fn host_options(&self, select: SettingsSelect) -> Option<SettingsSelectPresentation> {
        let settings = &self.settings;
        let i18n = &self.i18n;
        let idx = |labels: Vec<String>, current: Option<usize>| SettingsSelectPresentation {
            select,
            title: String::new(),
            options: labels.into_iter().enumerate().map(|(i, l)| (i.to_string(), l)).collect(),
            selected: current,
        };
        let p = match select {
            SettingsSelect::Language => {
                let opts: Vec<(String,String)> = crate::language_options()
                    .iter()
                    .map(|l| (*l).as_str().to_string())
                    .enumerate()
                    .map(|(i, id)| (id.clone(), crate::select_menu::language_label(crate::language_options()[i])))
                    .collect();
                let pos = crate::language_options().iter().position(|l| *l == settings.general.language);
                SettingsSelectPresentation { select, title: i18n.t("settings_view.general.language"), options: opts, selected: pos }
            }
            SettingsSelect::UpdateChannel => {
                let vals = [oxideterm_settings::UpdateChannel::Stable, oxideterm_settings::UpdateChannel::Beta];
                let mut q = idx(vals.iter().map(|c| crate::update_channel_label(*c, i18n)).collect(), vals.iter().position(|c| *c == settings.general.update_channel));
                q.title = i18n.t("settings_view.general.update_channel"); q
            }
            SettingsSelect::UpdateProxyMode => {
                let vals = [oxideterm_settings::UpdateProxyMode::Direct, oxideterm_settings::UpdateProxyMode::Application, oxideterm_settings::UpdateProxyMode::System, oxideterm_settings::UpdateProxyMode::Custom];
                let mut q = idx(vals.iter().map(|m| crate::update_proxy_mode_label(*m, i18n)).collect(), vals.iter().position(|m| *m == settings.general.update_proxy.mode));
                q.title = i18n.t("settings_view.help.update_proxy"); q
            }
            SettingsSelect::UpdateProxyProtocol => {
                let vals = [oxideterm_settings::UpdateProxyProtocol::Http, oxideterm_settings::UpdateProxyProtocol::Https, oxideterm_settings::UpdateProxyProtocol::Socks5];
                let mut q = idx(vals.iter().map(|m| crate::update_proxy_protocol_label(*m, i18n)).collect(), vals.iter().position(|m| *m == settings.general.update_proxy.protocol));
                q.title = i18n.t("settings_view.help.update_proxy_protocol"); q
            }
            SettingsSelect::AppearanceTheme | SettingsSelect::AppearanceThemeLight | SettingsSelect::AppearanceThemeDark | SettingsSelect::AppearanceTerminalTheme | SettingsSelect::AppearanceTerminalThemeLight | SettingsSelect::AppearanceTerminalThemeDark => {
                let ids = crate::theme_picker::appearance_theme_option_ids(settings);
                let pos = ids.iter().position(|id| Some(id.as_str()) == select.selected_theme_id(settings));
                SettingsSelectPresentation {
                    select,
                    title: i18n.t("settings_view.appearance.theme"),
                    options: ids.iter().map(|id| (id.clone(), oxideterm_settings_model::custom_theme_display_name(settings, id))).collect(),
                    selected: pos,
                }
            }
            SettingsSelect::AppearanceDensity => {
                let vals = crate::density_options();
                let mut q = idx(vals.iter().map(|d| crate::density_label(*d, i18n)).collect(), vals.iter().position(|d| *d == settings.appearance.ui_density));
                q.title = i18n.t("settings_view.appearance.density"); q
            }
            SettingsSelect::AppearanceAnimation => {
                let vals = crate::animation_options();
                let mut q = idx(vals.iter().map(|s| crate::animation_label(*s, i18n)).collect(), vals.iter().position(|s| *s == settings.appearance.animation_speed));
                q.title = i18n.t("settings_view.appearance.animation"); q
            }
            SettingsSelect::AppearanceRenderProfile => {
                let vals = crate::render_profile_options();
                let mut q = idx(vals.iter().map(|pr| crate::render_profile_label(*pr, i18n)).collect(), vals.iter().position(|pr| *pr == settings.appearance.render_profile));
                q.title = i18n.t("settings_view.appearance.render_profile"); q
            }
            SettingsSelect::CustomThemeDuplicate => {
                let mut themes: Vec<_> = oxideterm_theme::BUILT_IN_THEMES.iter().collect();
                themes.sort_by_key(|t| t.id);
                let dup = self.duplicate_id().map(str::to_owned);
                SettingsSelectPresentation {
                    select,
                    title: i18n.t("settings_view.appearance.theme"),
                    options: themes.iter().map(|t| (t.id.to_string(), oxideterm_settings_model::theme_display_name(t.id))).collect(),
                    selected: themes.iter().position(|t| dup.as_deref() == Some(t.id)),
                }
            }
            SettingsSelect::TerminalFontFamily => {
                let vals = crate::font_family_options();
                let mut q = idx(vals.iter().map(|f| crate::font_family_label(*f)).collect(), vals.iter().position(|f| *f == settings.terminal.font_family));
                q.title = i18n.t("settings_view.terminal.font_family"); q
            }
            SettingsSelect::TerminalCjkFontFamily => {
                let vals = crate::terminal_cjk_font_options();
                let cur = settings.terminal.cjk_font_family.trim();
                let custom = self.custom_cjk(false) || crate::cjk_font_is_custom(cur);
                let mut labels: Vec<String> = vals.iter().map(|f| crate::terminal_cjk_font_label(f, i18n)).collect();
                labels.push(i18n.t("settings_view.terminal.cjk_font_custom"));
                let pos = if custom { Some(vals.len()) } else { vals.iter().position(|f| *f == cur) };
                let mut q = idx(labels, pos); q.title = i18n.t("settings_view.terminal.cjk_font_family"); q
            }
            SettingsSelect::TerminalEncoding => {
                let vals = crate::terminal_encoding_options();
                let mut q = idx(vals.iter().map(|e| crate::terminal_encoding_label(*e).to_string()).collect(), vals.iter().position(|e| *e == settings.terminal.terminal_encoding));
                q.title = i18n.t("settings_view.terminal.encoding"); q
            }
            SettingsSelect::TerminalBackspaceSequence => {
                let vals = crate::terminal_backspace_sequence_options();
                let mut q = idx(vals.iter().map(|s| crate::terminal_backspace_sequence_label(*s).to_string()).collect(), vals.iter().position(|s| *s == settings.terminal.backspace_sequence));
                q.title = i18n.t("settings_view.terminal.backspace_sequence"); q
            }
            SettingsSelect::TerminalDeleteSequence => {
                let vals = crate::terminal_delete_sequence_options();
                let mut q = idx(vals.iter().map(|s| crate::terminal_delete_sequence_label(*s).to_string()).collect(), vals.iter().position(|s| *s == settings.terminal.delete_sequence));
                q.title = i18n.t("settings_view.terminal.delete_sequence"); q
            }
            SettingsSelect::TerminalRightClickAction => {
                let vals = crate::TERMINAL_RIGHT_CLICK_ACTIONS;
                let mut q = idx(vals.iter().map(|a| crate::terminal_right_click_action_label(*a, i18n)).collect(), vals.iter().position(|a| *a == settings.terminal.right_click_action()));
                q.title = i18n.t("settings_view.terminal.right_click_paste"); q
            }
            SettingsSelect::TerminalCursorStyle => {
                let vals = crate::cursor_style_options();
                let mut q = idx(vals.iter().map(|s| crate::cursor_style_label(*s, i18n)).collect(), vals.iter().position(|s| *s == settings.terminal.cursor_style));
                q.title = i18n.t("settings_view.terminal.cursor_style"); q
            }
            SettingsSelect::TerminalBellStyle => {
                let vals = crate::terminal_bell_style_options();
                let mut q = idx(vals.iter().map(|s| crate::terminal_bell_style_label(*s, i18n)).collect(), vals.iter().position(|s| *s == settings.terminal.bell_style));
                q.title = i18n.t("settings_view.terminal.bell_style"); q
            }
            SettingsSelect::RemoteShellIntegrationMode => {
                let vals = [oxideterm_settings::RemoteShellIntegrationMode::Ask, oxideterm_settings::RemoteShellIntegrationMode::Enabled, oxideterm_settings::RemoteShellIntegrationMode::Disabled];
                let mut q = idx(vals.iter().map(|m| crate::remote_shell_integration_mode_label(*m, i18n)).collect(), vals.iter().position(|m| *m == settings.terminal.remote_shell_integration_mode));
                q.title = i18n.t("terminal.command_bar.remote_shell"); q
            }
            SettingsSelect::XmodemBlockSize => {
                let vals = [oxideterm_settings::XmodemBlockSize::Bytes128, oxideterm_settings::XmodemBlockSize::Bytes1024];
                let mut q = idx(vals.iter().map(|s| crate::xmodem_block_size_label(*s, i18n)).collect(), vals.iter().position(|s| *s == settings.terminal.xmodem_block_size));
                q.title = i18n.t("settings_view.terminal.xmodem.block_size"); q
            }
            SettingsSelect::TerminalSemanticScheme => {
                let vals = crate::terminal_semantic_scheme_options();
                let mut q = idx(vals.iter().map(|s| crate::terminal_semantic_scheme_label(*s, i18n)).collect(), vals.iter().position(|s| !settings.terminal.semantic_custom_scheme.is_some() && *s == settings.terminal.semantic_scheme));
                q.title = i18n.t("settings_view.terminal.highlight_rules.semantic_scheme"); q
            }
            SettingsSelect::SshLatencyInterval => {
                let vals: Vec<u16> = vec![5, 10, 15, 30, 60];
                let mut q = idx(vals.iter().map(|s| s.to_string()).collect(), vals.iter().position(|s| *s == settings.terminal.command_bar.ssh_latency_interval_secs));
                q.title = i18n.t("settings_view.terminal.ssh_latency_interval"); q
            }
            SettingsSelect::TerminalSessionLogFileMode => {
                let vals = crate::terminal_session_log_file_mode_options();
                let mut q = idx(vals.iter().map(|m| crate::terminal_session_log_file_mode_label(*m, i18n)).collect(), vals.iter().position(|m| *m == settings.terminal.session_log.file_mode));
                q.title = i18n.t("settings_view.terminal.session_log_file_mode"); q
            }
            SettingsSelect::SftpPresentation => {
                let vals = [oxideterm_settings::SftpPresentationPreference::Ask, oxideterm_settings::SftpPresentationPreference::Tab, oxideterm_settings::SftpPresentationPreference::Sidebar];
                let mut q = idx(vals.iter().map(|pr| crate::sftp_page::sftp_presentation_label(*pr, i18n)).collect(), vals.iter().position(|pr| *pr == settings.sftp.presentation));
                q.title = i18n.t("settings_view.sftp.presentation"); q
            }
            SettingsSelect::SftpProtocol => {
                let vals = [oxideterm_settings::FileTransferProtocolPreference::Auto, oxideterm_settings::FileTransferProtocolPreference::Sftp, oxideterm_settings::FileTransferProtocolPreference::Scp];
                let mut q = idx(vals.iter().map(|pr| crate::file_transfer_protocol_label(*pr, i18n)).collect(), vals.iter().position(|pr| *pr == settings.sftp.transfer_protocol));
                q.title = i18n.t("settings_view.sftp.protocol"); q
            }
            SettingsSelect::SftpConcurrent => {
                let vals = crate::sftp_concurrent_options();
                let mut q = idx(vals.iter().map(|c| crate::sftp_transfer_count_label(i18n, *c)).collect(), vals.iter().position(|c| *c == settings.sftp.max_concurrent_transfers));
                q.title = i18n.t("settings_view.sftp.concurrent"); q
            }
            SettingsSelect::SftpDirectoryParallelism => {
                let vals = crate::sftp_directory_parallelism_options();
                let mut q = idx(vals.iter().map(|c| crate::sftp_transfer_count_label(i18n, *c)).collect(), vals.iter().position(|c| *c == settings.sftp.directory_parallelism));
                q.title = i18n.t("settings_view.sftp.directory_parallelism"); q
            }
            SettingsSelect::SftpConflict => {
                let vals = [oxideterm_settings::ConflictAction::Ask, oxideterm_settings::ConflictAction::Overwrite, oxideterm_settings::ConflictAction::Skip, oxideterm_settings::ConflictAction::Rename];
                let mut q = idx(vals.iter().map(|a| crate::conflict_label(*a, i18n)).collect(), vals.iter().position(|a| *a == settings.sftp.conflict_action));
                q.title = i18n.t("settings_view.sftp.conflict"); q
            }
            SettingsSelect::NetworkProxyAuth => {
                use crate::proxy_page::NetworkProxyAuthMode;
                let vals = [NetworkProxyAuthMode::None, NetworkProxyAuthMode::Password];
                let cur = settings.network.upstream_proxy.as_ref().map(|pr| match pr.auth { oxideterm_settings::SettingsUpstreamProxyAuth::None => NetworkProxyAuthMode::None, oxideterm_settings::SettingsUpstreamProxyAuth::Password { .. } => NetworkProxyAuthMode::Password }).unwrap_or(NetworkProxyAuthMode::None);
                idx(vals.iter().map(|m| crate::proxy_page::network_proxy_auth_label(*m, i18n)).collect(), vals.iter().position(|m| *m == cur))
            }
            SettingsSelect::NetworkApplicationProxyMode => {
                let vals = [oxideterm_settings::SettingsApplicationProxyMode::System, oxideterm_settings::SettingsApplicationProxyMode::Direct, oxideterm_settings::SettingsApplicationProxyMode::Shared];
                let mut q = idx(vals.iter().map(|m| crate::select_menu::network_application_proxy_mode_label(*m, i18n)).collect(), vals.iter().position(|m| *m == settings.network.application_proxy_mode));
                q.title = i18n.t("modals.upstream_proxy.policy"); q
            }
            SettingsSelect::NetworkProxyProtocol => {
                let vals = [oxideterm_settings::SettingsUpstreamProxyProtocol::Socks5, oxideterm_settings::SettingsUpstreamProxyProtocol::HttpConnect];
                let cur = settings.network.upstream_proxy.as_ref().map(|pr| pr.protocol).unwrap_or(oxideterm_settings::SettingsUpstreamProxyProtocol::Socks5);
                let mut q = idx(vals.iter().map(|m| crate::select_menu::network_proxy_protocol_label(*m, i18n)).collect(), vals.iter().position(|m| *m == cur));
                q.title = i18n.t("settings_view.help.update_proxy_protocol"); q
            }
            _ => return None,
        };
        if p.options.is_empty() { return None; }
        Some(p)
    }

    /// 系统选择器回写：与 GPUI 点击走同一批字段赋值（SelectMenuRequest::Edit 的等价逻辑），
    /// 只接受 host_options 给出的预定义 id（下标串或真实 id），不接受任意文本。
    pub(super) fn apply_host_select(&mut self, value: &str, cx: &mut Context<Self>) {
        let Some(select) = self.select else { return };
        self.select_presented.set(false);
        let ix: Option<usize> = value.parse().ok();
        let at = |ix: Option<usize>| ix.and_then(|i| usize::try_from(i).ok());
        match select {
            SettingsSelect::Language => {
                if let Some(l) = crate::language_options().into_iter().find(|l| l.as_str() == value) {
                    self.settings.general.language = l;
                } else if let Some(i) = at(ix) {
                    if let Some(l) = crate::language_options().get(i) { self.settings.general.language = *l; }
                }
            }
            SettingsSelect::UpdateChannel => if let Some(v) = [oxideterm_settings::UpdateChannel::Stable, oxideterm_settings::UpdateChannel::Beta].get(at(ix).unwrap_or(usize::MAX)) { self.settings.general.update_channel = *v; },
            SettingsSelect::UpdateProxyMode => if let Some(v) = [oxideterm_settings::UpdateProxyMode::Direct, oxideterm_settings::UpdateProxyMode::Application, oxideterm_settings::UpdateProxyMode::System, oxideterm_settings::UpdateProxyMode::Custom].get(at(ix).unwrap_or(usize::MAX)) { self.settings.general.update_proxy.mode = *v; },
            SettingsSelect::UpdateProxyProtocol => if let Some(v) = [oxideterm_settings::UpdateProxyProtocol::Http, oxideterm_settings::UpdateProxyProtocol::Https, oxideterm_settings::UpdateProxyProtocol::Socks5].get(at(ix).unwrap_or(usize::MAX)) { self.settings.general.update_proxy.protocol = *v; },
            SettingsSelect::AppearanceTheme | SettingsSelect::AppearanceThemeLight | SettingsSelect::AppearanceThemeDark | SettingsSelect::AppearanceTerminalTheme | SettingsSelect::AppearanceTerminalThemeLight | SettingsSelect::AppearanceTerminalThemeDark => {
                self.apply_theme(select, value.to_string(), cx);
                return;
            }
            SettingsSelect::AppearanceDensity => if let Some(v) = crate::density_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.appearance.ui_density = *v; },
            SettingsSelect::AppearanceAnimation => if let Some(v) = crate::animation_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.appearance.animation_speed = *v; },
            SettingsSelect::AppearanceRenderProfile => if let Some(v) = crate::render_profile_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.appearance.render_profile = *v; },
            SettingsSelect::CustomThemeDuplicate => { self.duplicate(value, cx); self.select = None; cx.notify(); return; }
            SettingsSelect::TerminalFontFamily => if let Some(v) = crate::font_family_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.font_family = *v; },
            SettingsSelect::TerminalCjkFontFamily => {
                let vals = crate::terminal_cjk_font_options();
                match at(ix) {
                    Some(i) if i < vals.len() => { self.set_custom_cjk(false, false); self.settings.terminal.cjk_font_family = vals[i].to_string(); }
                    Some(i) if i == vals.len() => { self.set_custom_cjk(false, true); self.select = None; self.focus_input(SettingsInput::TerminalCjkFontFamily); cx.notify(); return; }
                    _ => { self.select = None; cx.notify(); return; }
                }
            }
            SettingsSelect::TerminalEncoding => if let Some(v) = crate::terminal_encoding_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.terminal_encoding = *v; },
            SettingsSelect::TerminalBackspaceSequence => if let Some(v) = crate::terminal_backspace_sequence_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.backspace_sequence = *v; },
            SettingsSelect::TerminalDeleteSequence => if let Some(v) = crate::terminal_delete_sequence_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.delete_sequence = *v; },
            SettingsSelect::TerminalRightClickAction => if let Some(v) = crate::TERMINAL_RIGHT_CLICK_ACTIONS.get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.set_right_click_action(*v); },
            SettingsSelect::TerminalCursorStyle => if let Some(v) = crate::cursor_style_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.cursor_style = *v; },
            SettingsSelect::TerminalBellStyle => if let Some(v) = crate::terminal_bell_style_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.bell_style = *v; },
            SettingsSelect::RemoteShellIntegrationMode => if let Some(v) = [oxideterm_settings::RemoteShellIntegrationMode::Ask, oxideterm_settings::RemoteShellIntegrationMode::Enabled, oxideterm_settings::RemoteShellIntegrationMode::Disabled].get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.remote_shell_integration_mode = *v; },
            SettingsSelect::XmodemBlockSize => if let Some(v) = [oxideterm_settings::XmodemBlockSize::Bytes128, oxideterm_settings::XmodemBlockSize::Bytes1024].get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.xmodem_block_size = *v; },
            SettingsSelect::TerminalSemanticScheme => if let Some(v) = crate::terminal_semantic_scheme_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.semantic_scheme = *v; self.settings.terminal.semantic_custom_scheme = None; },
            SettingsSelect::SshLatencyInterval => if let Some(v) = [5u16, 10, 15, 30, 60].get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.command_bar.ssh_latency_interval_secs = *v; },
            SettingsSelect::TerminalSessionLogFileMode => if let Some(v) = crate::terminal_session_log_file_mode_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.terminal.session_log.file_mode = *v; },
            SettingsSelect::SftpPresentation => if let Some(v) = [oxideterm_settings::SftpPresentationPreference::Ask, oxideterm_settings::SftpPresentationPreference::Tab, oxideterm_settings::SftpPresentationPreference::Sidebar].get(at(ix).unwrap_or(usize::MAX)) { self.settings.sftp.presentation = *v; },
            SettingsSelect::SftpProtocol => if let Some(v) = [oxideterm_settings::FileTransferProtocolPreference::Auto, oxideterm_settings::FileTransferProtocolPreference::Sftp, oxideterm_settings::FileTransferProtocolPreference::Scp].get(at(ix).unwrap_or(usize::MAX)) { self.settings.sftp.transfer_protocol = *v; },
            SettingsSelect::SftpConcurrent => if let Some(v) = crate::sftp_concurrent_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.sftp.max_concurrent_transfers = *v; },
            SettingsSelect::SftpDirectoryParallelism => if let Some(v) = crate::sftp_directory_parallelism_options().get(at(ix).unwrap_or(usize::MAX)) { self.settings.sftp.directory_parallelism = *v; },
            SettingsSelect::SftpConflict => if let Some(v) = [oxideterm_settings::ConflictAction::Ask, oxideterm_settings::ConflictAction::Overwrite, oxideterm_settings::ConflictAction::Skip, oxideterm_settings::ConflictAction::Rename].get(at(ix).unwrap_or(usize::MAX)) { self.settings.sftp.conflict_action = *v; },
            SettingsSelect::NetworkProxyAuth => {
                use crate::proxy_page::NetworkProxyAuthMode;
                if let Some(v) = [NetworkProxyAuthMode::None, NetworkProxyAuthMode::Password].get(at(ix).unwrap_or(usize::MAX)) {
                    self.proxy_action(crate::proxy_page::ProxyRequest::Auth(*v), cx);
                    self.select = None; cx.notify(); return;
                }
            }
            SettingsSelect::NetworkApplicationProxyMode => if let Some(v) = [oxideterm_settings::SettingsApplicationProxyMode::System, oxideterm_settings::SettingsApplicationProxyMode::Direct, oxideterm_settings::SettingsApplicationProxyMode::Shared].get(at(ix).unwrap_or(usize::MAX)) {
                // 与 GPUI 弹层一致：共享代理无配置时禁用该项。
                if !(*v == oxideterm_settings::SettingsApplicationProxyMode::Shared && self.settings.network.upstream_proxy.is_none()) { self.settings.network.application_proxy_mode = *v; }
            },
            SettingsSelect::NetworkProxyProtocol => if let Some(v) = [oxideterm_settings::SettingsUpstreamProxyProtocol::Socks5, oxideterm_settings::SettingsUpstreamProxyProtocol::HttpConnect].get(at(ix).unwrap_or(usize::MAX)) { if let Some(pr) = self.settings.network.upstream_proxy.as_mut() { pr.protocol = *v; } },
            _ => { self.select = None; cx.notify(); return; }
        }
        self.select = None;
        self.changed(cx);
        cx.notify();
    }
}
