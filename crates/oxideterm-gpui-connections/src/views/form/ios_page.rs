//! iOS Compact 连接表单页：复用桌面表单字段与操作按钮，按系统设置分组卡片呈现。
//!
//! 原生导航栏已经提供标题与返回入口，这里不再绘制弹窗壳、协议侧栏与自绘遮罩；
//! 分组、认证方式等复杂弹层交由宿主的系统选择器处理。

use super::*;
use form_modal::ConnectionFormModalSnapshot;

impl ConnectionFormView {
    pub(in crate::views) fn render_ios_connection_page(
        &self,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(form) = self
            .connection_form_state(cx)
            .form
            .as_ref()
            .map(ConnectionFormModalSnapshot::from_form)
        else {
            return div().into_any_element();
        };
        let mode = new_connection_form_mode(
            self.connection_form_state(cx)
                .editing_saved_connection_id
                .as_deref(),
            self.connection_form_state(cx)
                .duplicating_saved_connection_id
                .as_deref(),
            self.connection_form_state(cx)
                .saved_connection_prompt_action,
        );
        let prompt_mode = mode == NewConnectionFormMode::SavedConnectionPrompt;
        let duplicate_mode = mode == NewConnectionFormMode::DuplicateTemplate;
        let edit_properties_mode = mode.submits_saved_connection_properties();
        let drill_down_mode = self
            .connection_form_state(cx)
            .drill_down_parent_node_id
            .is_some();
        let reauthentication_mode = self
            .connection_form_state(cx)
            .form
            .as_ref()
            .is_some_and(|form| form.standalone_connection_id.is_some());
        let saved_profile_edit_mode = form.remote_desktop_profile_id.is_some()
            || form.mosh_profile_id.is_some()
            || form.local_profile_id.is_some()
            || form.serial_profile_id.is_some()
            || form.telnet_profile_id.is_some()
            || form.standalone_sftp_profile_id.is_some()
            || form.ble_profile_id.is_some();
        let ssh_submission_mode = !prompt_mode
            && !duplicate_mode
            && !edit_properties_mode
            && !drill_down_mode
            && !saved_profile_edit_mode;
        let connect_timeout_valid = form
            .connect_timeout_seconds_text
            .trim()
            .parse::<u64>()
            .is_ok_and(|seconds| seconds > 0);
        let ssh_keepalive_valid = form
            .keep_alive_interval_seconds_text
            .trim()
            .parse::<u32>()
            .is_ok_and(|seconds| seconds > 0)
            && form
                .keep_alive_count_max_text
                .trim()
                .parse::<u32>()
                .is_ok_and(|count| count > 0);
        let has_required_fields = !form.host.trim().is_empty()
            && !form.username.trim().is_empty()
            && form.port.trim().parse::<u16>().is_ok()
            && connect_timeout_valid
            && ssh_keepalive_valid;
        let primary_disabled = form.pending || !has_required_fields;
        let save_disabled = form.pending || !has_required_fields;
        let theme = self.tokens.ui;
        let content_padding = 16.0;
        let card = || oxideterm_gpui_ui::ios_group_card(&self.tokens);

        let group_label = if edit_properties_mode {
            self.i18n.t("sessionManager.edit_properties.group")
        } else {
            self.i18n.t("ssh.form.group")
        };
        let general_card = card().child(
            div()
                .px(px(content_padding))
                .py(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(self.render_connection_field(
                    self.i18n.t("ssh.form.name"),
                    &form.name,
                    self.i18n.t("ssh.form.name_placeholder").to_string(),
                    NewConnectionField::Name,
                    false,
                    cx,
                ))
                .child(self.render_ios_group_row(group_label, &form.group, cx))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(10.0))
                        .child(
                            div().flex_1().min_w_0().child(self.render_connection_field(
                                self.i18n.t("ssh.form.host"),
                                &form.host,
                                self.i18n.t("ssh.form.host_placeholder").to_string(),
                                NewConnectionField::Host,
                                false,
                                cx,
                            )),
                        )
                        .child(
                            div()
                                .w(px(84.0))
                                .flex_none()
                                .child(self.render_connection_field(
                                    self.i18n.t("ssh.form.port"),
                                    &form.port,
                                    SSH_DEFAULT_PORT_TEXT.to_string(),
                                    NewConnectionField::Port,
                                    false,
                                    cx,
                                )),
                        ),
                )
                .child(self.render_connection_field(
                    self.i18n.t("ssh.form.username"),
                    &form.username,
                    self.i18n.t("modals.new_connection.target_username").to_string(),
                    NewConnectionField::Username,
                    false,
                    cx,
                )),
        );

        let auth_card = card().child(
            div()
                .px(px(content_padding))
                .py(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(self.render_ios_auth_row(form.auth_tab, cx))
                .when(form.auth_tab == SshAuthTab::Password, |auth| {
                    auth.child(self.render_connection_secret_field(
                        self.i18n.t("ssh.form.password"),
                        String::new(),
                        NewConnectionField::Password,
                        cx,
                    ))
                })
                .when(form.auth_tab == SshAuthTab::Password, |auth| {
                    auth.child(self.render_connection_switch_row(
                        "ios-save-password",
                        self.i18n.t("ssh.form.save_password"),
                        form.save_password,
                        false,
                        |form| form.save_password = !form.save_password,
                        cx,
                    ))
                    .child(self.render_connection_switch_row(
                        "ios-empty-password",
                        self.i18n.t("ssh.form.use_empty_password"),
                        form.empty_password,
                        false,
                        |form| form.empty_password = !form.empty_password,
                        cx,
                    ))
                }),
        );

        let show_test_button = self.environment.browser.is_none()
            && !form.discovery
            && !reauthentication_mode
            && !edit_properties_mode
            && self
                .connection_form_state(cx)
                .saved_connection_prompt_action
                .is_none()
            && !drill_down_mode
            && ssh_submission_mode;
        let footer_feedback = if prompt_mode {
            None
        } else {
            form.error.clone()
        };
        let has_left_cluster = show_test_button || footer_feedback.is_some();
        let left_cluster = has_left_cluster.then(|| {
            div()
                .when(footer_feedback.is_some(), |left| left.flex_1().min_w(px(0.0)))
                .when(footer_feedback.is_none(), |left| left.flex_none())
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(show_test_button, |left| {
                    left.child(self.render_connection_button(
                        self.i18n.t("ssh.form.test"),
                        false,
                        ConnectionButtonAction::Test,
                        primary_disabled,
                        cx,
                    ))
                })
                .when_some(footer_feedback, |left, error| {
                    let feedback_color = if form.feedback_success {
                        theme.success
                    } else {
                        theme.error
                    };
                    let icon = if form.feedback_success {
                        LucideIcon::CheckCircle
                    } else {
                        LucideIcon::AlertCircle
                    };
                    left.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(self.tokens.metrics.ui_text_xs))
                            .text_color(rgb(feedback_color))
                            .child(Self::render_lucide_icon(
                                icon,
                                13.0,
                                rgb(feedback_color),
                            ))
                            .child(div().min_w_0().truncate().child(error)),
                    )
                })
        });
        let right_cluster = div()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(8.0))
            .child(self.render_connection_button(
                self.i18n.t("ssh.form.cancel"),
                false,
                ConnectionButtonAction::Cancel,
                false,
                cx,
            ))
            .when(
                !reauthentication_mode
                    && !form.discovery
                    && !edit_properties_mode
                    && !saved_profile_edit_mode
                    && self
                        .connection_form_state(cx)
                        .saved_connection_prompt_action
                        .is_none(),
                |footer| {
                    footer
                        .child(self.render_connection_button(
                            self.i18n.t("ssh.form.save"),
                            false,
                            ConnectionButtonAction::Save,
                            save_disabled,
                            cx,
                        ))
                        .child(self.render_connection_button(
                            self.i18n.t("ssh.form.save_and_connect"),
                            true,
                            ConnectionButtonAction::SaveAndConnect,
                            primary_disabled,
                            cx,
                        ))
                },
            )
            .when(
                edit_properties_mode
                    || saved_profile_edit_mode
                    || reauthentication_mode
                    || self
                        .connection_form_state(cx)
                        .saved_connection_prompt_action
                        .is_some(),
                |footer| {
                    footer.child(self.render_connection_button(
                        if edit_properties_mode || saved_profile_edit_mode {
                            self.i18n.t("sessionManager.edit_properties.save")
                        } else {
                            self.i18n.t("ssh.form.connect")
                        },
                        true,
                        if edit_properties_mode || saved_profile_edit_mode {
                            ConnectionButtonAction::Save
                        } else {
                            ConnectionButtonAction::Connect
                        },
                        primary_disabled,
                        cx,
                    ))
                },
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme.bg))
            .child(
                div()
                    .id("ios-connection-form-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .track_scroll(
                        &self.selectable_text_scroll_handle("ios-connection-form-scroll"),
                    )
                    .on_scroll(cx.listener(|this, _event, _window, cx| {
                        if this.connection_form_state(cx).open_select.is_some() {
                            this.close_new_connection_select(cx);
                            this.clear_new_connection_select_anchor(cx);
                            cx.notify();
                        }
                    }))
                    .child(
                        oxideterm_gpui_ui::ios_grouped_list(&self.tokens)
                            .pb(px(20.0))
                            .child(general_card)
                            .child(auth_card),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(content_padding))
                    .py(px(12.0))
                    .bg(rgb(theme.bg_panel))
                    .border_t_1()
                    .border_color(rgb(theme.divider))
                    .when(has_left_cluster, |footer| footer.justify_between())
                    .when(!has_left_cluster, |footer| footer.justify_end())
                    .gap(px(12.0))
                    .when_some(left_cluster, |footer, left| footer.child(left))
                    .child(right_cluster),
            )
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            })
            .into_any_element()
    }

    /// 分组字段复用表单触发器；iOS 宿主注入系统选择器后不再弹出 GPUI 选项层。
    fn render_ios_group_row(
        &self,
        label: String,
        value: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(_sink) = self.select_host_sink.as_ref() else {
            return self.render_connection_group_select(label, value, cx);
        };
        let current = if crate::form_state::connection_group_is_ungrouped(value, &self.i18n) {
            self.connection_form_ungrouped_label()
        } else {
            value.trim().to_owned()
        };
        let ungrouped_label = self.connection_form_ungrouped_label();
        let mut options = vec![(ungrouped_label.clone(), ungrouped_label.clone())];
        for group in self.connection_form_group_options(value) {
            options.push((group.clone(), group));
        }
        let selected = options
            .iter()
            .position(|(_, option_label)| option_label == &current)
            .or(Some(0));
        let owner = cx.entity();
        let sink_label = label.clone();
        let trigger = self
            .new_connection_select_trigger(NewConnectionSelect::Group, current, false, false, cx)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, window, cx| {
                    this.update_connection_form_state(cx, |state| {
                        if let Some(form) = state.form.as_mut() {
                            form.field_focused = false;
                            form.selected_field = None;
                        }
                    });
                    this.request(FormAction::ClearComposition, None, cx);
                    if let Some(sink) = this.select_host_sink.as_ref() {
                        let async_app = cx.to_async();
                        let foreground_executor = cx.foreground_executor().clone();
                        let owner = owner.clone();
                        // 主线程的 UIKit 事件回调可能仍在 GPUI 事件分派栈内；
                        // 回写经主线程调度延后，避免重入同一 `AppCell` 可变借用。
                        let callback = Rc::new(move |selected: String| {
                            let owner = owner.clone();
                            let mut async_app = async_app.clone();
                            foreground_executor
                                .spawn(async move {
                                    let _ = owner.update(&mut async_app, |view, cx| {
                                        view.set_new_connection_group(selected, cx);
                                    });
                                })
                                .detach();
                        });
                        sink(sink_label.clone(), options.clone(), selected, callback);
                    }
                    this.request(
                        FormAction::FocusForm,
                        Some(&mut *window),
                        cx,
                    );
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        form_field(&self.tokens, label, trigger).into_any_element()
    }

    /// 认证方式在 iOS 上复用分组选择器行，走系统选择器，避免四段控件在窄屏拥挤。
    fn render_ios_auth_row(&self, active_tab: SshAuthTab, cx: &mut Context<Self>) -> AnyElement {
        let label = self.i18n.t("ssh.form.authentication");
        let Some(_sink) = self.select_host_sink.as_ref() else {
            return self.render_auth_selector(active_tab, AuthSelectorContext::Standard, false, cx);
        };
        let choices = Self::auth_family_choices(AuthSelectorContext::Standard);
        let active_family = auth_family_from_tab(active_tab);
        let selected = choices
            .iter()
            .position(|(family, _)| *family == active_family)
            .unwrap_or(0);
        let options = choices
            .iter()
            .map(|(family, key)| (format!("{family:?}"), self.i18n.t(key).to_string()))
            .collect::<Vec<_>>();
        let current_label = self.i18n.t(choices[selected].1);
        let owner = cx.entity();
        let sink_label = label.clone();
        let trigger = div()
            .id("ios-auth-method-trigger")
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, window, cx| {
                    if let Some(sink) = this.select_host_sink.as_ref() {
                        // 与分组选择器同理：回写延后到当前分派结束后，避免 `AppCell` 重入借用。
                        let async_app = cx.to_async();
                        let foreground_executor = cx.foreground_executor().clone();
                        let owner = owner.clone();
                        let callback = Rc::new(move |value: String| {
                            let owner = owner.clone();
                            let mut async_app = async_app.clone();
                            foreground_executor
                                .spawn(async move {
                                    let _ = owner.update(&mut async_app, |view, cx| {
                                        let family =
                                            choices[value.parse::<usize>().unwrap_or(0)].0;
                                        view.set_new_connection_auth_family(
                                            family,
                                            AuthSelectorContext::Standard,
                                            false,
                                            cx,
                                        );
                                    });
                                })
                                .detach();
                        });
                        sink(sink_label.clone(), options.clone(), Some(selected), callback);
                    }
                    this.request(
                        FormAction::FocusForm,
                        Some(&mut *window),
                        cx,
                    );
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                oxideterm_gpui_ui::select::select_trigger_with_focus_visible(
                    &self.tokens,
                    current_label.to_string(),
                    false,
                    false,
                    false,
                ),
            );
        form_field(&self.tokens, label, trigger).into_any_element()
    }
}
