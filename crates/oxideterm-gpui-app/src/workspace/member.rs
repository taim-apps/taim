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
//! `鉴权和用户数据加密/身份认证/detail/gui-接入.md` and
//! `帐号页/Account-MVP.md`.

use std::cell::RefCell;
use std::rc::Rc;
use taim_member::{
    AccountInfoPayload, AccountSession, TaimMemberConfig, TaimMemberError,
    spawn_account_info_fetch, start_taim_sign_in,
};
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
///
/// The session is the authoritative "am I signed in" bit; `member` holds
/// the identity fields read back from `/app-api/member/user/get`.
/// `member` is intentionally **not** persisted: after a restart the page
/// shows the `—` placeholder until a fresh fetch lands, rather than reading
/// a stale identity out of the keychain.
pub struct AccountState {
    config: TaimMemberConfig,
    session: Rc<RefCell<Option<AccountSession>>>,
    member: Rc<RefCell<Option<AccountInfoPayload>>>,
    /// 会话代次：每次会话被建立或清空都自增。
    ///
    /// 在途请求用它判断「这份响应属于哪一代会话」：登录成功后新会话的代次
    /// 与旧请求发起时不同，旧请求的 401 就不该把新会话清掉。
    /// 单纯的 `is_signed_in()` 判断不了这件事——登录前后都是「已登录」。
    session_generation: u64,
}

impl AccountState {
    /// Build the account state at workspace construction.
    pub fn try_load() -> Result<Self, String> {
        let config = TaimMemberConfig::from_env().map_err(|e| e.to_string())?;
        Ok(Self {
            config,
            session: Rc::new(RefCell::new(None)),
            member: Rc::new(RefCell::new(None)),
            session_generation: 0,
        })
    }

    /// 当前会话代次。
    ///
    /// 请求发起时记下这个值，响应回来时比对：代次变了说明期间换过会话，
    /// 这次响应属于旧会话，不能写回也不能据此清理当前会话。
    pub fn session_generation(&self) -> u64 {
        self.session_generation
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
                // 恢复出来的会话也是一代：在途请求据此识别自己属于哪一代。
                self.session_generation = self.session_generation.wrapping_add(1);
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

    /// 是否存在会话（不判断过期）。
    ///
    /// 续期窗口内令牌已过期但续期在途，此时仍算已登录：图标闪成「未登录」
    /// 会让用户以为会话丢了。用这个方法而不是 [`Self::is_signed_in`]。
    pub fn has_session(&self) -> bool {
        self.session.borrow().is_some()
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
    pub async fn run_sign_in(mut self) -> (Self, SignInOutcome) {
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
                        // 新会话是新的一代：旧会话期间在途的请求回来时
                        // 代次对不上，不会把这份新会话当成失效会话清掉。
                        self.session_generation = self.session_generation.wrapping_add(1);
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
    ///
    /// The fetched identity is dropped alongside the session: keeping it
    /// would leave the previous member's email on screen after sign-out,
    /// and any in-flight fetch would repopulate it from a token that no
    /// longer exists.
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        *self.session.borrow_mut() = None;
        *self.member.borrow_mut() = None;
        // 清空也是换代：旧请求回来时不能认清新会话。
        self.session_generation = self.session_generation.wrapping_add(1);
        let _ = token_store::clear();
    }

    /// Identity read back from `/app-api/member/user/get`, if a fetch has
    /// landed since sign-in. `None` means "not fetched yet, or the fetch
    /// failed" — both render the `—` placeholder, so the UI does not need
    /// to distinguish them.
    pub fn member_info(&self) -> Option<AccountInfoPayload> {
        self.member.borrow().clone()
    }

    /// Shared handle to the fetched identity, so an async task can write the
    /// result back without borrowing `AccountState` itself. Same pattern as
    /// [`Self::session_handle`].
    pub fn member_handle(&self) -> Rc<RefCell<Option<AccountInfoPayload>>> {
        Rc::clone(&self.member)
    }

    /// Configuration snapshot. Async fetch tasks cannot borrow `AccountState`,
    /// so they clone this before moving into the task.
    pub fn config(&self) -> TaimMemberConfig {
        self.config.clone()
    }

    /// Start the identity fetch on the process-wide Tokio runtime.
    ///
    /// Returns a handle for a request already running on a Tokio worker.
    /// This must **not** be awaited on GPUI's executor: `reqwest` resolves
    /// its timeout through `tokio::time::sleep`, and `Handle::current()`
    /// panics when polled outside a Tokio context. The caller awaits the
    /// `JoinHandle` here (a plain waker, no timer), which is safe from a
    /// `cx.spawn` body.
    ///
    /// The bearer is never passed in: `AuthHeaderMiddleware` installs it per
    /// request from `token-store::current_token()`.
    pub fn fetch_member(
        config: TaimMemberConfig,
    ) -> tokio::task::JoinHandle<Result<AccountInfoPayload, TaimMemberError>> {
        spawn_account_info_fetch(process_runtime::api_client(), config)
    }
}

fn map_error(err: &TaimMemberError) -> SignInOutcome {
    match err {
        TaimMemberError::Cancelled => SignInOutcome::Cancelled,
        TaimMemberError::BridgeExpired => SignInOutcome::BridgeExpired,
        TaimMemberError::Timeout(_) => SignInOutcome::Timeout,
        TaimMemberError::IdentityTokenRejected(_) => SignInOutcome::IdentityTokenRejected,
        TaimMemberError::SessionExpired(_) => SignInOutcome::BackendRejected,
        // 续期的可恢复失败是网络类问题：按通用失败上报，不走「后端拒绝」。
        // 它更不能走会话失效——那会让工作区清会话并弹登录引导，而网络抖动时
        // 重新登录依然失败。
        TaimMemberError::RenewalRetryable(error) => {
            SignInOutcome::Other(format!("{error:#}"))
        }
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
    /// 标题栏登录状态图标的点击动作。
    ///
    /// 已登录开帐号页，未登录直接发起登录。登录判定与图标一致，
    /// 都只看会话存在性：续期窗口内不应把在途续期当成未登录。
    pub(in crate::workspace) fn activate_account_status(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(AccountState::has_session);
        if signed_in {
            self.open_account_settings(window, cx);
            return;
        }
        self.begin_taim_member_sign_in(cx);
    }

    /// Begin a Sign in with Apple attempt. Called from the menu
    /// action registered in `main.rs`. Idempotent — clicks during an
    /// in-flight attempt are ignored.
    ///
    /// 返回是否真的发起了登录：调用方据此决定后续动作是否还成立。
    /// 「未发起」的三种情形是：已有登录在途、账号配置缺失、登录状态尚未就绪。
    pub(crate) fn begin_taim_member_sign_in(&mut self, cx: &mut gpui::Context<Self>) -> bool {
        if self.signin_task.is_some() {
            // A previous attempt is still running; ignore the
            // second click rather than stacking concurrent Apple
            // sign-in sheets.
            return false;
        }
        // Take the account state out so we can move it into the
        // async task. A missing state means configuration was not
        // available at startup.
        let state = match self.account.take() {
            Some(state) => state,
            None => {
                self.push_signin_outcome(SignInOutcome::Misconfigured);
                return false;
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
                // 登录成功后会话才存在,此时拉一次身份;失败或取消时
                // `is_signed_in()` 为 false,`refresh_account_member` 会自行跳过。
                workspace.refresh_account_member(cx);
                // 交易监听同样要等会话存在:没有会员身份就没有认证头,
                // 监听会持续 401。
                workspace.start_payment_listener(cx);
                // 登录后预取目录：用户点充值时数据多半已在。
                workspace.prefetch_payment_catalog(cx);
                // 余额不足时发起过登录的，接着开付费墙。
                // 登录没有成功时，这次充值引导的意图到此为止：
                // 待办属于这一次引导，不属于账号，留着会让用户下次
                // 正常登录时莫名弹出付费墙。
                workspace.settle_paywall_after_sign_in(cx);
                // 登录后恢复账号数据：余额按账号给，立即重拉；
                // 商品目录已在上面预取，模型目录是租户级的，不随登录重拉。
                if workspace
                    .account
                    .as_ref()
                    .is_some_and(|account| account.is_signed_in())
                {
                    workspace.refresh_account_balance(cx);
                    // 订阅状态与余额是两路独立信号，登录后各自取一次。
                    workspace.refresh_subscription_status(cx);
                }
                // 在途标记最后才清：登录后的这批取数期间，旧会话的在途请求
                // 仍可能陆续返回 401，标记在位时它们不会再顶起一个登录引导。
                // 清掉后用户可以再次发起登录。
                workspace.signin_task = None;
            });
        });
        self.signin_task = Some(task);
        true
    }

    /// Fetch the signed-in member's identity from `/member/user/get` and
    /// store it on `AccountState`.
    ///
    /// Guarded by `member_fetch_task` so repeated triggers — the nav click
    /// plus the post-sign-in hook — cannot stack requests. Skips entirely
    /// when signed out: the endpoint would 401, and the placeholder is the
    /// correct rendering for that state anyway.
    ///
    /// Failures are deliberately swallowed. The page is specified to fall
    /// back to `—` for network / 401 / parse errors without an error
    /// notification, so there is nothing to report and `member` simply stays
    /// `None`.
    pub(in crate::workspace) fn refresh_account_member(
        &mut self,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.member_fetch_task.is_some() {
            return;
        }
        let Some(state) = self.account.as_ref() else {
            return;
        };
        if !state.is_signed_in() {
            return;
        }
        let config = state.config();
        let member_handle = state.member_handle();
        // 记下发起时会话的代次：期间换过会话时，这份 401 属于旧会话。
        let request_generation = Some(state.session_generation());
        let task = cx.spawn(async move |weak, cx| {
            let handle = AccountState::fetch_member(config);
            let result = handle.await;
            let _ = weak.update(cx, |workspace, cx| {
                // 会话失效走统一入口：身份查询是通用认证路径，清理无条件先行。
                if matches!(
                    &result,
                    Ok(Err(taim_member::TaimMemberError::SessionExpired(_)))
                ) {
                    workspace.handle_session_expired(
                        crate::workspace::sign_in_prompt::SignInPromptReason::Generic,
                        request_generation,
                        cx,
                    );
                    return;
                }
                // 写回前重新确认仍处于登录态:登出会取消本任务,但取消与
                // 完成可能同帧竞态,不能只依赖取消。一旦用户已登出,这次
                // 响应属于上一个账号,落盘会把邮箱重新显示在空态页面上。
                let still_signed_in = workspace
                    .account
                    .as_ref()
                    .is_some_and(AccountState::is_signed_in);
                // 两层 Result:外层是 Tokio 任务本身是否跑完(取消/panic),
                // 内层是请求结果。任一层失败都静默回落 `—`。
                let fetched = result.ok().and_then(|inner| inner.ok());
                if still_signed_in && let Some(payload) = fetched {
                    let user_id = payload.id;
                    *member_handle.borrow_mut() = Some(payload);
                    // 身份到手才能按 `user_id` 查钥匙串,门禁的判定依赖它。
                    // 冷启动路径靠这次取数补齐 `user_id`。
                    workspace.remember_vault_user_id(user_id);
                    workspace.refresh_vault_gate(cx);
                }
                workspace.member_fetch_task = None;
                cx.notify();
            });
        });
        self.member_fetch_task = Some(task);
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
    fn clearing_the_session_advances_its_generation() {
        // 清空会话也是换代：旧会话期间在途的请求回来时，
        // 代次对不上，不能拿它的 401 去清掉当前会话。
        let mut state = AccountState {
            config: TaimMemberConfig::for_env(base_config::TaimEnv::Prod)
                .expect("prod profile builds"),
            session: Rc::new(RefCell::new(None)),
            member: Rc::new(RefCell::new(None)),
            session_generation: 0,
        };
        let before = state.session_generation();
        state.clear();
        assert_ne!(
            state.session_generation(),
            before,
            "清空会话必须换代，否则旧请求的 401 会误伤当前会话"
        );
    }

    #[test]
    fn session_expiry_is_handled_locally() {
        let now = chrono::Utc::now();
        let live = AccountSession {
            token: Zeroizing::new("live".into()),
            refresh_token: None,
            expires_at: now + chrono::Duration::seconds(120),
            issued_at: now,
            tenant_id: 1,
        };
        assert!(!live.is_expired_at(now));
        let expired = AccountSession {
            token: Zeroizing::new("dead".into()),
            refresh_token: None,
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
            refresh_token: None,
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