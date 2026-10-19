// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! Mac App Store authorization card for the `~/.ssh/` directory.
//!
//! The Mac App Store build runs under the App Sandbox, which refuses
//! to read the user's real `~/.ssh/` until they grant access via
//! NSOpenPanel. This file owns the settings-side surface of that
//! flow: the authorization card rendered in the SSH keys settings
//! page, and the actions that drive the NSOpenPanel-based pick and
//! persist the resulting security-scoped bookmark. The NSOpenPanel
//! orchestration lives in [`super::ssh_auth_picker`]; the bookmark
//! persistence and the security-scoped resource guard live in
//! [`super::ssh_bookmark`].

use super::*;

use app_store_distribution::dirs_compat;
use tracing::warn;

impl WorkspaceApp {
    /// Card shown only in the Mac App Store build that walks the user
    /// through authorizing ~/.ssh/ via NSOpenPanel and persisting the
    /// security-scoped bookmark. The dev build and direct-installer
    /// builds skip this card because the sandbox does not restrict
    /// them.
    pub(in crate::workspace) fn ssh_app_store_authorization_card(&self, cx: &mut Context<Self>) -> AnyElement {
        if !dirs_compat::is_app_store_build() {
            return div().into_any_element();
        }
        // Detect authorization state at render time. The bookmark
        // lives inside the sandbox container so checking for its
        // presence is enough to drive the UI. The host `~/.ssh/`
        // existence probe is best-effort: the sandbox usually
        // refuses it, so the card treats `ssh_dir_exists() == false`
        // as "unknown" rather than "definitely missing".
        let has_bookmark = self.has_ssh_dir_bookmark();
        let ssh_dir_present = !has_bookmark
            && crate::workspace::sandbox_authorization::ssh_auth_picker::ssh_dir_exists();
        let status_text = if has_bookmark {
            self.i18n
                .t("settings_view.ssh_keys.app_store_status_authorized")
                .replace("{{path}}", "~/.ssh/")
        } else if ssh_dir_present {
            self.i18n
                .t("settings_view.ssh_keys.app_store_status_available")
        } else {
            self.i18n
                .t("settings_view.ssh_keys.app_store_status_missing")
        };
        div()
            .w_full()
            .rounded(px(self.tokens.radii.md))
            .border_1()
            .border_color(rgba((self.tokens.ui.info << 8) | 0x33))
            .bg(rgba((self.tokens.ui.info << 8) | 0x1a))
            .px(px(12.0))
            .py(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_sm))
                    .text_color(rgb(self.tokens.ui.info))
                    .child(self.i18n.t("settings_view.ssh_keys.app_store_authorize_title")),
            )
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text_muted))
                    .child(self.i18n.t("settings_view.ssh_keys.app_store_authorize_description")),
            )
            .child(
                div()
                    .text_size(px(self.tokens.metrics.ui_text_xs))
                    .text_color(rgb(self.tokens.ui.text))
                    .child(status_text),
            )
            .child(self.render_ssh_app_store_actions(has_bookmark, cx))
            .into_any_element()
    }

    fn has_ssh_dir_bookmark(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            crate::workspace::sandbox_authorization::ssh_bookmark::load_ssh_dir_bookmark().is_some()
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }

    fn render_ssh_app_store_actions(
        &self,
        has_bookmark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let authorize_label = self.i18n.t("settings_view.ssh_keys.app_store_authorize_button");
        let revoke_label = self.i18n.t("settings_view.ssh_keys.app_store_revoke_button");
        let mut row = div().flex().flex_row().gap(px(8.0));
        let authorize_button =
            self.ssh_app_store_action_chip(1, authorize_label, cx, |this, cx| {
                this.start_ssh_app_store_authorization(cx);
            });
        row = row.child(authorize_button);
        if has_bookmark {
            let revoke_button =
                self.ssh_app_store_action_chip(2, revoke_label, cx, |this, cx| {
                    this.revoke_ssh_app_store_authorization(cx);
                });
            row = row.child(revoke_button);
        }
        row.into_any_element()
    }

    /// Minimal action chip used by the App Store authorization card.
    /// The settings page already has button variants but they live
    /// inside `SettingsWorkspaceEntity`; rather than expand its
    /// public API we draw a thin tappable row that matches the
    /// existing info-card style. The body still runs on the
    /// settings entity, so the existing async + tracing logging
    /// paths keep working.
    ///
    /// `kind` distinguishes the two chips (authorize vs. revoke) so
    /// GPUI keeps them as separate `ElementId`s even when the user
    /// has not yet typed the localized labels.
    fn ssh_app_store_action_chip(
        &self,
        kind: u64,
        label: String,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        div()
            .id(("ssh-app-store-chip", kind))
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(self.tokens.radii.sm))
            .border_1()
            .border_color(rgba((self.tokens.ui.info << 8) | 0x55))
            .bg(rgba((self.tokens.ui.info << 8) | 0x22))
            .text_size(px(self.tokens.metrics.ui_text_xs))
            .text_color(rgb(self.tokens.ui.info))
            .cursor(gpui::CursorStyle::PointingHand)
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _event, _window, cx| {
                cx.stop_propagation();
                on_click(this, cx);
            }))
            .child(label)
            .into_any_element()
    }

    /// Begin the NSOpenPanel-based authorization flow. Resolves the
    /// `~/.ssh/` path, persists a security-scoped bookmark, and
    /// surfaces a status message via the existing settings toast
    /// channel.
    ///
    /// `prompt_user_for_ssh_dir` is called synchronously on the
    /// `&App` reachable through `Context`'s `Deref` impl, which
    /// posts the panel immediately. The returned oneshot receiver
    /// is moved into a foreground task that awaits the user's
    /// pick and then re-enters this entity with the outcome.
    pub(in crate::workspace) fn start_ssh_app_store_authorization(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if !dirs_compat::is_app_store_build() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            // Fast path: a usable bookmark is already on disk, so
            // the user does not need to re-pick. Just notify and
            // activate the security scope so subsequent SSH IO
            // against the authorized directory is permitted.
            if let Some(authorized) =
                crate::workspace::sandbox_authorization::ssh_auth_picker::try_resolve_persisted_ssh_dir()
            {
                if let Some(url) = authorized.url.as_ref() {
                    self.activate_ssh_dir_scope(url);
                }
                let path_str = authorized.path.display().to_string();
                let message = self
                    .i18n
                    .t("settings_view.ssh_keys.app_store_status_authorized")
                    .replace("{{path}}", &path_str);
                self.notify_status_message(message, cx);
                return;
            }
            // Pop the NSOpenPanel now. The receiver is the only
            // piece of state that needs to cross the await
            // boundary, so we keep the panel call synchronous and
            // hand the receiver to a foreground task. The
            // pre-translated panel strings come from the active
            // i18n catalog so the user sees a localized prompt
            // even though `prompt_user_for_ssh_dir` runs outside
            // the workspace's `I18n` context.
            let texts = crate::workspace::sandbox_authorization::ssh_auth_picker::SshDirPromptTexts {
                panel_title: self
                    .i18n
                    .t("settings_view.ssh_keys.app_store_panel_title"),
                panel_message: self
                    .i18n
                    .t("settings_view.ssh_keys.app_store_panel_message"),
                panel_prompt: self
                    .i18n
                    .t("settings_view.ssh_keys.app_store_panel_prompt"),
            };
            let receiver = crate::workspace::sandbox_authorization::ssh_auth_picker::prompt_user_for_ssh_dir(cx, texts);
            cx.spawn(async move |entity, cx| {
                let outcome = crate::workspace::sandbox_authorization::ssh_auth_picker::await_ssh_dir_pick(
                    receiver,
                )
                .await;
                let _ = entity.update(cx, |this, cx| {
                    let message = match &outcome {
                        Ok(Some(authorized)) => {
                            if let Some(url) = authorized.url.as_ref() {
                                if let Err(error) =
                                    crate::workspace::sandbox_authorization::ssh_auth_picker::persist_ssh_dir_authorization(
                                        url,
                                    )
                                {
                                    warn!(
                                        "failed to persist bookmark after NSOpenPanel pick: {error}"
                                    );
                                }
                                // Activate the security scope on
                                // the NSURL we just persisted so
                                // subsequent SSH config /
                                // known_hosts / identity IO is
                                // permitted by the sandbox for the
                                // remainder of the process.
                                this.activate_ssh_dir_scope(url);
                            }
                            let path_str = authorized.path.display().to_string();
                            this.i18n
                                .t("settings_view.ssh_keys.app_store_status_authorized")
                                .replace("{{path}}", &path_str)
                        }
                        Ok(None) => this
                            .i18n
                            .t("settings_view.ssh_keys.app_store_status_unauthorized"),
                        Err(error) => this
                            .i18n
                            .t("settings_view.errors.generic")
                            .replace("{{error}}", &error.to_string()),
                    };
                    this.notify_status_message(message, cx);
                });
            })
            .detach();
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = cx;
        }
    }

    /// Drop the persisted bookmark. The next launch will re-prompt
    /// via NSOpenPanel.
    pub(in crate::workspace) fn revoke_ssh_app_store_authorization(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if !dirs_compat::is_app_store_build() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            // Release the active security scope first so the user
            // sees the access revocation take effect immediately
            // rather than at process exit. The URL stored in
            // `ssh_dir_active_scope` is dropped afterwards, which
            // decrements the Foundation refcount; the paired stop
            // call above is what actually closes the security
            // scope.
            self.clear_ssh_dir_active_scope();
            let result = crate::workspace::sandbox_authorization::ssh_bookmark::revoke_ssh_dir_authorization();
            let message = match result {
                Ok(()) => self
                    .i18n
                    .t("settings_view.ssh_keys.app_store_revoke_success"),
                Err(error) => self
                    .i18n
                    .t("settings_view.errors.generic")
                    .replace("{{error}}", &error.to_string()),
            };
            self.notify_status_message(message, cx);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = cx;
        }
    }

    /// Activate the security-scoped resource for the user-authorized
    /// `~/.ssh/` directory. Once active, every subsequent
    /// `fs::File::open` against `config` / `known_hosts` / identity
    /// files inside this directory is permitted by the sandbox for
    /// the remainder of the process lifetime (or until
    /// [`Self::clear_ssh_dir_active_scope`] runs). On non-macOS or
    /// in non-App-Store builds this is a no-op.
    #[cfg(target_os = "macos")]
    pub(in crate::workspace) fn activate_ssh_dir_scope(&mut self, url: &objc2_foundation::NSURL) {
        use objc2::Message;

        // Release any previously active scope first so the
        // Foundation refcount stays balanced across reauthorisations.
        if let Some(previous) = self.ssh_dir_active_scope.take() {
            crate::workspace::sandbox_authorization::ssh_bookmark::stop_security_scope(&previous);
        }
        // SAFETY: `url` is a fresh NSURL that just came back from
        // NSOpenPanel (or a freshly resolved security-scoped
        // bookmark); starting its scope is safe.
        unsafe { crate::workspace::sandbox_authorization::ssh_bookmark::start_security_scope(url) };
        self.ssh_dir_active_scope = Some(url.retain());
    }

    #[cfg(not(target_os = "macos"))]
    #[allow(dead_code)]
    pub(in crate::workspace) fn activate_ssh_dir_scope(&mut self, _url: &()) {}

    /// Release the active security scope for `~/.ssh/`, if any.
    /// Idempotent. On non-macOS or in non-App-Store builds this is
    /// a no-op.
    #[cfg(target_os = "macos")]
    pub(in crate::workspace) fn clear_ssh_dir_active_scope(&mut self) {
        if let Some(url) = self.ssh_dir_active_scope.take() {
            crate::workspace::sandbox_authorization::ssh_bookmark::stop_security_scope(&url);
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[allow(dead_code)]
    pub(in crate::workspace) fn clear_ssh_dir_active_scope(&mut self) {}

    /// Emit a status line into the settings view. The settings module
    /// does not yet have a text-bearing toast channel, so we route the
    /// message through `tracing` with a level chosen from the message
    /// prefix: errors are logged at `warn`, everything else at
    /// `info`. A future task can add a text-bearing toast variant
    /// without changing call sites.
    fn notify_status_message(&self, message: String, cx: &mut Context<Self>) {
        let _ = cx;
        if message.contains("{{error}}") || message.contains("failed") {
            tracing::warn!("{message}");
        } else {
            tracing::info!("{message}");
        }
    }
}
