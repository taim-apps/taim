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
use taim_member::{
    AccountInfoPayload, AccountSession, TaimMemberConfig, TaimMemberError, fetch_account_info,
    start_taim_sign_in,
};
use token_store as token_store;
#[cfg(test)]
use zeroize::Zeroizing;

/// 在 UI 里展示 `AccountInfoPayload` 的中间形态。`Loaded` 之外的三态承载
/// "有登录 session 但 fetch 还没成功" 的状态机,UI 读这一层而不是直接读
/// `Option<AccountInfoPayload>`,避免异步拉取过程中把"加载中"和"已加载"
/// 压成同一个值。
///
/// **持久化边界**:本枚举只活在 `AccountState.member` 这个 `Rc<RefCell<_>>`
/// 里,不进 `token-store`、不进 `SessionBlob`、不进 AppKit preferences。
/// 重启后回到 `Refresh::Idle`,UI 自然落到 `—` 占位,后台发起一次 fetch。
///
/// 整个枚举在当前 PR 内 A4(状态机)阶段实现,A5/A6 (UI 接入) 阶段被读,
/// 因此允许当前 PR 期间处于"已写但未消费" —— `#[allow(dead_code)]` 跟随
/// 公开 API 的 `member_handle()` 路径上的消费方落地后即可收回。
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) enum MemberAccountRefresh {
    /// 重启后、或登出后,等待 UI/事件触发 fetch。
    Idle,
    /// 已经在异步拉取 `fetch_account_info` 上,UI 可渲染 `loading_account`。
    InFlight,
    /// 最近一次 fetch 失败;UI 维持 `—` 占位,不弹通知中心。
    /// 失败原因通常由 `failed_at` 给出,但 `Debug` 之外**不**外露到 UI。
    Failed { failed_at: chrono::DateTime<chrono::Utc> },
    /// 最近一次 fetch 成功,带 email + id。
    Loaded(AccountInfoPayload),
}

impl MemberAccountRefresh {
    #[allow(dead_code)]
    pub fn loaded(&self) -> Option<&AccountInfoPayload> {
        match self {
            Self::Loaded(payload) => Some(payload),
            _ => None,
        }
    }
}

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
pub struct AccountState {
    config: TaimMemberConfig,
    session: Rc<RefCell<Option<AccountSession>>>,
    /// v1.1 Account 页签的状态机。**不持久化**:
    /// `try_load` 时初始化为 `Idle`,`clear()` 时重置为 `Idle`,
    /// `start_taim_sign_in` 成功后由调用方驱动一次 `refresh_member`。
    member: Rc<RefCell<MemberAccountRefresh>>,
}

impl AccountState {
    /// Build the account state at workspace construction.
    pub fn try_load() -> Result<Self, String> {
        let config = TaimMemberConfig::from_env().map_err(|e| e.to_string())?;
        Ok(Self {
            config,
            session: Rc::new(RefCell::new(None)),
            member: Rc::new(RefCell::new(MemberAccountRefresh::Idle)),
        })
    }

    /// Build an empty `AccountState` that owns no session. Used by the
    /// workspace to leave the slot populated while a sign-in task owns
    /// the real state.
    pub fn empty() -> Option<Self> {
        let config = TaimMemberConfig::from_env().ok()?;
        Some(Self {
            config,
            session: Rc::new(RefCell::new(None)),
            member: Rc::new(RefCell::new(MemberAccountRefresh::Idle)),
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

    /// v1.1:Account 页签的可观察状态。UI 用这一个 `Rc` 在渲染时读
    /// `MemberAccountRefresh::Loaded/Idle/InFlight/Failed` 决定显示什么。
    #[allow(dead_code)]
    pub fn member_handle(&self) -> Rc<RefCell<MemberAccountRefresh>> {
        Rc::clone(&self.member)
    }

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
    pub async fn run_sign_in(self) -> SignInOutcome {
        let config = self.config.clone();
        let session_ref = Rc::clone(&self.session);
        let result = start_taim_sign_in(&config).await;
        match result {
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
        }
    }

    /// Drop the current session in memory and clear the process-wide
    /// `token-store` entry (keychain + memory).
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        *self.session.borrow_mut() = None;
        // member 字段跟随 session 一起复位:登出后不可能继续持有
        // 已登录态的 email / id。两条 borrow_mut **不重叠**,用顺序
        // borrow 即可,不会触发 RefCell 的动态借用检查。
        *self.member.borrow_mut() = MemberAccountRefresh::Idle;
        let _ = token_store::clear();
    }

    /// v1.1:fetch 当前登录用户的 `AccountInfoPayload`,把结果写回
    /// `member` 字段。
    ///
    /// 设计上保持"只发起一次、不自动重试、不消费失败预算"的语义:
    /// - 进入函数时把状态推到 `InFlight`,UI 渲染 `loading_account`;
    /// - 调用 [`fetch_account_info`];成功写回 `Loaded`,失败写回 `Failed { failed_at }`;
    /// - **不**自动重连,§F0 文档对齐:失败就保持占位 `—`,
    ///   由下一次显式触发(打开 Account 页签 / 点击"刷新"按钮 / 登录成功)
    ///   再发起。
    ///
    /// 这个函数是同步阻塞的;调用方应在 `cx.spawn` 块里调用,函数本身不引用
    /// `cx`,避免测试时需要构建 GPUI 的 `Context`。
    ///
    /// HTTP 句柄不通过参数注入 —— `process_runtime::api_client()` 是 `taim-member`
    /// 内部的进程级单例,签名在这里刻意收紧以阻止 GUI 侧把外部句柄塞进来,
    /// `oxideterm-gpui-app` 没有也不应当有 `handle-api-client` 的直接依赖
    /// (Cargo 边界核对;`taim-app/Cargo.toml` 与 `taim-member/Cargo.toml` 不重叠)。
    #[allow(dead_code)]
    pub async fn refresh_member(&self) -> Result<(), TaimMemberError> {
        // 在拉取开始前先把状态推到 InFlight,即便同步返回错误,
        // UI 也能看到"刚刚拉过,失败了"而不是停留 Idle。
        *self.member.borrow_mut() = MemberAccountRefresh::InFlight;
        let client = process_runtime::api_client();
        match fetch_account_info(&client, &self.config).await {
            Ok(payload) => {
                *self.member.borrow_mut() = MemberAccountRefresh::Loaded(payload);
                Ok(())
            }
            Err(err) => {
                *self.member.borrow_mut() = MemberAccountRefresh::Failed {
                    failed_at: chrono::Utc::now(),
                };
                Err(err)
            }
        }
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
            let outcome = state.run_sign_in().await;
            let _ = weak.update(cx, |workspace, cx| {
                // Reattach the account state so subsequent reads
                // see the (now possibly refreshed) session. If the
                // env is no longer loadable we leave the slot empty;
                // that mirrors the post-startup state and the menu
                // handler will surface a `Misconfigured`
                // notification on the next click.
                workspace.account = AccountState::empty();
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