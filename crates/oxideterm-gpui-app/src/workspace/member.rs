// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! GUI-side state and entry points for the `taim-member` sign-in flow.
//!
//! Owns:
//!
//! * The runtime configuration parsed from process environment via
//!   [`taim_member::TaimMemberConfig::from_env`].
//! * The current [`AccountSession`], if any, loaded from the platform
//!   keychain at startup and refreshed after a successful sign-in.
//! * The current [`taim_member::AccountInfoPayload`], fetched from
//!   `/app-api/member/user/get` after sign-in and dropped on sign-out.
//!   Per project decision (§F0), this is **not** persisted: the UI
//!   displays a `—` placeholder until a fresh fetch lands after start.
//! * The async sign-in task that runs when the user invokes the
//!   "Sign in with Apple" menu action.
//!
//! The heavy lifting (Apple protocol details, backend request
//! bodies, keychain write format) is in `taim-member` itself. This
//! module only owns the GUI-side integration per the doc
//! `鉴权和用户数据加密/taim-member-GUI-集成.md` and
//! `帐号页/Account-MVP.md`.

use std::cell::RefCell;
use std::rc::Rc;
use taim_member::{AccountSession, TaimMemberConfig, TaimMemberError, start_taim_sign_in};
use token_store as token_store;
#[cfg(test)]
use zeroize::Zeroizing;

/// Outcome of a sign-in attempt. The notification helper maps each
/// variant onto the i18n keys the GUI should surface.
///
/// The `String` payloads on `PersistedSessionInvalid` and `Other`
/// carry the underlying error text for diagnostic logs. They are
/// stored in the enum so consumers can format them later without
/// having to re-thread the source `TaimMemberError` through the
/// notification pipeline; `#[allow(dead_code)]` keeps the
/// `field-0-never-read` lint quiet until a downstream surface reads
/// them.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) enum SignInOutcome {
    /// The keychain load itself failed; we surface this once at
    /// startup so the user knows persisted sessions are not visible.
    PersistedSessionInvalid(String),
    /// Sign-in completed successfully. Carries the tenant id so the
    /// GUI can format the "signed in as tenant X" notification.
    Success(u64),
    Cancelled,
    Timeout,
    BridgeExpired,
    /// Apple sign-in was rejected as invalid (signature, claims, or
    /// nonce mismatch).
    IdentityTokenRejected,
    /// The backend returned a structured error that does not map
    /// onto a more specific variant.
    BackendRejected,
    /// A value required to talk to the backend is missing.
    Misconfigured,
    /// The system sign-in sheet was closed before a credential was
    /// produced, or the SPA bridge browser was closed mid-flow.
    Platform,
    /// Generic catch-all for I/O / serialization / network errors.
    Other(String),
}

impl SignInOutcome {
    /// Return `(title_key, body_key)` for this outcome.
    pub(crate) fn i18n_keys(&self) -> (&'static str, &'static str) {
        match self {
            Self::PersistedSessionInvalid(_) => (
                "account.error.misconfigured_modal_title",
                "account.error.misconfigured",
            ),
            Self::Success(_) => ("account.signed_in_as", "account.signed_in_as"),
            Self::Cancelled => ("account.error.cancelled", "account.error.cancelled"),
            Self::Timeout => ("account.error.timeout", "account.error.timeout"),
            Self::BridgeExpired => (
                "account.error.bridge_expired",
                "account.error.bridge_expired",
            ),
            Self::IdentityTokenRejected => (
                "account.error.identity_token_modal_title",
                "account.error.identity_token_rejected",
            ),
            Self::BackendRejected => (
                "account.error.backend_rejected",
                "account.error.backend_rejected",
            ),
            Self::Misconfigured => (
                "account.error.misconfigured_modal_title",
                "account.error.misconfigured",
            ),
            Self::Platform => ("account.error.platform", "account.error.platform"),
            Self::Other(_) => ("account.error.unknown", "account.error.unknown"),
        }
    }
}

/// Bundle of state the workspace keeps about Taim account sign-in.
/// MVP only stores the session; richer account fields like email / id
/// live behind §10.3 (out of scope for the Account-MVP page).
pub struct AccountState {
    config: TaimMemberConfig,
    session: Rc<RefCell<Option<AccountSession>>>,
}

impl AccountState {
    /// Build the account state at workspace construction.
    pub fn try_load() -> Result<Self, String> {
        let config = TaimMemberConfig::from_env().map_err(|e| e.to_string())?;
        Ok(Self {
            config,
            session: Rc::new(RefCell::new(None)),
        })
    }

    /// Restore any persisted session from the keychain. Called once
    /// at workspace construction; a load failure surfaces as
    /// `SignInOutcome::PersistedSessionInvalid` but does **not**
    /// block startup (doc §6).
    ///
    /// The keychain write format and the expiry gate live in
    /// `token-store`; here we only convert the loaded `SessionBlob`
    /// back into the in-memory `AccountSession` value object the GUI
    /// uses to read `expires_at` / `tenant_id`. An expired entry is
    /// already gone by the time we get here — `token-store::load_session`
    /// drops it as a side effect (invariant 8).
    pub fn restore_persisted_session(&mut self) -> Option<SignInOutcome> {
        match token_store::load_session() {
            Ok(Some(blob)) => {
                let session = AccountSession::from_blob(&blob);
                let tenant_id = session.tenant_id;
                *self.session.borrow_mut() = Some(session);
                // Loading a previously-persisted session counts as a
                // successful sign-in for the notification surface —
                // we never want to pop a "you're signed in" toast here.
                let _ = tenant_id;
                None
            }
            Ok(None) => None,
            Err(err) => Some(SignInOutcome::PersistedSessionInvalid(err.to_string())),
        }
    }

    /// Currently-persisted session, if any.
    #[allow(dead_code)]
    pub fn session_handle(&self) -> Rc<RefCell<Option<AccountSession>>> {
        Rc::clone(&self.session)
    }

    /// 配置快照。异步拉取任务不能借用 `AccountState`,因此调用方
    /// True if a session exists and has not expired yet.
    #[allow(dead_code)]
    pub fn is_signed_in(&self) -> bool {
        let borrow = self.session.borrow();
        borrow
            .as_ref()
            .is_some_and(|s| !s.is_expired_at(chrono::Utc::now()))
    }

    /// Tenant id of the currently-signed-in account, if any.
    #[allow(dead_code)]
    pub fn tenant_id(&self) -> Option<u64> {
        self.session.borrow().as_ref().map(|s| s.tenant_id)
    }

    /// Run the sign-in flow synchronously *up to* the await point
    /// and hand back a [`SignInOutcome`]. The workspace uses this
    /// inside its own `cx.spawn` block so it controls the executor
    /// and the notification push.
    ///
    /// On success, the new session is handed to `token-store`
    /// (which owns the keychain write and the in-memory store). The
    /// in-memory `AccountSession` here is only retained so the GUI
    /// can read `expires_at` / `tenant_id`.
    ///
    /// 交还 `AccountState` 而不是就地丢弃:`session` 是 `Rc<RefCell<..>>`,
    /// 只有被工作区继续持有时 GUI 才读得到。调用方必须在 await 之后把返回的
    /// 状态重新装配回去,否则登录成功后 `is_signed_in()` 仍为 false。
    pub async fn run_sign_in(self) -> (Self, SignInOutcome) {
        let config = self.config.clone();
        let session_ref = Rc::clone(&self.session);
        let result = start_taim_sign_in(&config).await;
        let outcome = match result {
            Ok(new_session) => {
                // Hand the new session to `token-store` first; the
                // HTTP client picks up the bearer transparently on
                // the next request because `AuthHeaderMiddleware`
                // reads `token-store::current_token()` per request.
                match token_store::install_session(&token_store::SessionBlob::from(&new_session)) {
                    Ok(()) => {
                        let tenant_id = new_session.tenant_id;
                        *session_ref.borrow_mut() = Some(new_session);
                        SignInOutcome::Success(tenant_id)
                    }
                    Err(err) => SignInOutcome::Other(format!(
                        "failed to persist session in token-store: {err}"
                    )),
                }
            }
            Err(err) => map_error(&err),
        };
        (self, outcome)
    }

    /// Drop the current session in memory and clear the process-wide
    /// `token-store` entry (keychain + memory).
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        *self.session.borrow_mut() = None;
        let _ = token_store::clear();
    }
}

fn map_error(err: &TaimMemberError) -> SignInOutcome {
    match err {
        TaimMemberError::Cancelled => SignInOutcome::Cancelled,
        TaimMemberError::BridgeExpired => SignInOutcome::BridgeExpired,
        TaimMemberError::Timeout(_) => SignInOutcome::Timeout,
        TaimMemberError::IdentityTokenRejected(_) => SignInOutcome::IdentityTokenRejected,
        TaimMemberError::BackendRejected(_) => SignInOutcome::BackendRejected,
        TaimMemberError::Misconfigured(_) => SignInOutcome::Misconfigured,
        TaimMemberError::Platform(_) => SignInOutcome::Platform,
        TaimMemberError::Other(err) => SignInOutcome::Other(format!("{err:#}")),
    }
}

/// Stable, non-secret label for the outcome; used to deduplicate
/// notifications so the same error does not pile up if the user
/// clicks repeatedly.
fn outcome_label(outcome: &SignInOutcome) -> &'static str {
    match outcome {
        SignInOutcome::PersistedSessionInvalid(_) => "persisted-invalid",
        SignInOutcome::Success(_) => "success",
        SignInOutcome::Cancelled => "cancelled",
        SignInOutcome::Timeout => "timeout",
        SignInOutcome::BridgeExpired => "bridge-expired",
        SignInOutcome::IdentityTokenRejected => "identity-token",
        SignInOutcome::BackendRejected => "backend-rejected",
        SignInOutcome::Misconfigured => "misconfigured",
        SignInOutcome::Platform => "platform",
        SignInOutcome::Other(_) => "other",
    }
}

impl super::WorkspaceApp {
    /// Begin a Sign in with Apple attempt. Called from the menu
    /// action registered in `main.rs`. Idempotent — clicks during an
    /// in-flight attempt are ignored.
    pub(crate) fn begin_taim_member_sign_in(&mut self, cx: &mut gpui::Context<Self>) {
        if self.signin_task.is_some() {
            // A previous attempt is still running; ignore the
            // second click rather than stacking concurrent Apple
            // sign-in sheets.
            return;
        }
        // Take the account state out so we can move it into the
        // async task. A missing state means configuration was not
        // available at startup.
        let state = match self.account.take() {
            Some(state) => state,
            None => {
                self.push_signin_outcome(SignInOutcome::Misconfigured);
                return;
            }
        };
        let task = cx.spawn(async move |weak, cx| {
            let (state, outcome) = state.run_sign_in().await;
            let _ = weak.update(cx, |workspace, cx| {
                // 把 `AccountState` 装回工作区,而不是新建一个空状态:
                // 登录成功后新 session 正存放在它的 `session` 字段里,替换成
                // `empty()` 会把刚拿到的会话丢掉,导致 Account 页仍显示未登录。
                workspace.account = Some(state);
                workspace.push_signin_outcome(outcome);
                cx.notify();
            });
        });
        self.signin_task = Some(task);
    }

    /// Push a sign-in outcome as a workspace notification.
    fn push_signin_outcome(&mut self, outcome: SignInOutcome) {
        let (title_key, body_key) = outcome.i18n_keys();
        let title = self.i18n.t(title_key);
        let body_text = self.i18n.t(body_key);
        let severity = match outcome {
            SignInOutcome::Success(_) => {
                oxideterm_notification_center::NotificationSeverity::Info
            }
            SignInOutcome::PersistedSessionInvalid(_)
            | SignInOutcome::Misconfigured
            | SignInOutcome::IdentityTokenRejected => {
                oxideterm_notification_center::NotificationSeverity::Critical
            }
            _ => oxideterm_notification_center::NotificationSeverity::Error,
        };
        self.notification_center.notifications.push(
            oxideterm_notification_center::NotificationKind::Security,
            severity,
            title,
            Some(body_text),
            oxideterm_notification_center::NotificationScope::Global,
            Some(format!("taim-member:{}", outcome_label(&outcome))),
        );
        // Clear the in-flight marker so subsequent clicks can fire.
        self.signin_task = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_mapping_distinguishes_recoverable_errors_from_config() {
        assert!(matches!(
            map_error(&TaimMemberError::Cancelled),
            SignInOutcome::Cancelled
        ));
        assert!(matches!(
            map_error(&TaimMemberError::Misconfigured("x".into())),
            SignInOutcome::Misconfigured
        ));
        assert!(matches!(
            map_error(&TaimMemberError::BridgeExpired),
            SignInOutcome::BridgeExpired
        ));
        assert!(matches!(
            map_error(&TaimMemberError::IdentityTokenRejected(10010)),
            SignInOutcome::IdentityTokenRejected
        ));
    }

    #[test]
    fn session_expiry_is_handled_locally() {
        let now = chrono::Utc::now();
        let live = AccountSession {
            token: Zeroizing::new("live".into()),
            expires_at: now + chrono::Duration::seconds(120),
            issued_at: now,
            tenant_id: 1,
        };
        assert!(!live.is_expired_at(now));
        let expired = AccountSession {
            token: Zeroizing::new("dead".into()),
            expires_at: now - chrono::Duration::seconds(1),
            issued_at: now - chrono::Duration::seconds(120),
            tenant_id: 1,
        };
        assert!(expired.is_expired_at(now));
    }

    #[test]
    fn session_debug_format_redacts_token_value() {
        // A regression that drops the `<redacted>` placeholder in the
        // `Debug` impl would let the bearer leak through diagnostic
        // output. Use a sentinel token value so we can distinguish
        // between the field name (which is allowed to appear) and
        // the secret value (which must not).
        let now = chrono::Utc::now();
        let session = AccountSession {
            token: Zeroizing::new("super-secret-bearer".into()),
            expires_at: now + chrono::Duration::seconds(60),
            issued_at: now,
            tenant_id: 7,
        };
        let dbg = format!("{session:?}");
        assert!(
            !dbg.contains("super-secret-bearer"),
            "Debug must not include the token value, got: {dbg}",
        );
        assert!(
            dbg.contains("<redacted>"),
            "Debug must include the redacted placeholder, got: {dbg}",
        );
        assert_eq!(session.tenant_id, 7);
    }

    #[test]
    fn outcome_labels_are_stable() {
        // The dedupe keys feed into the notification center; a
        // refactor that renames a variant must update the
        // dedupe-key table to keep the no-table contract working.
        assert_eq!(outcome_label(&SignInOutcome::Cancelled), "cancelled");
        assert_eq!(
            outcome_label(&SignInOutcome::BridgeExpired),
            "bridge-expired"
        );
        assert_eq!(
            outcome_label(&SignInOutcome::IdentityTokenRejected),
            "identity-token"
        );
    }
}