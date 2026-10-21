//! Taim member sign-in.
//!
//! This crate owns the two physical flows that satisfy the
//! "Taim only supports Apple sign-in" requirement (see
//! `taim-doc/鉴权和用户数据加密/Apple 登录与 OAuth2 网页授权实施方案.md`):
//!
//! * On macOS, drive `ASAuthorizationAppleIDProvider` and post the
//!   resulting `identityToken` to `/member/auth/oauth-callback`.
//! * On Windows / Linux, open the SPA landing page in the system
//!   browser and poll `/member/auth/apple/login-status` until the
//!   bridge key resolves.
//!
//! Both paths are surfaced through a single async entry point:
//!
//! * [`start_taim_sign_in`] — the GUI always calls this. On macOS the
//!   function takes the main thread and the system `NSWindow` from
//!   the runtime, so the GUI never has to thread `MainThreadMarker`
//!   or `ASPresentationAnchor` through its own code paths.
//!
//! ## Crate naming
//!
//! The crate is named `taim-member` (not `taim-account`) to match the
//! backend's terminology: the yudao-java counterpart is
//! `yudao-module-member`, the URL namespace is `/member/auth/*`, and
//! the entity that ultimately owns the session is `member_user`. The
//! name `taim-account` is reserved for a future crate that will own
//! paid-membership / billing flows, which the current sign-in crate
//! has no business with.
//!
//! ## Session persistence
//!
//! Session persistence is not this crate's job — see the
//! `rust-api-token` document. After the `token-store` rewrite this
//! crate produces a fresh `AccountSession` on every sign-in and hands
//! it back to the GUI; the GUI forwards it to `token-store` via
//! `install_session`. `AccountSession` is the in-memory value object
//! the GUI uses for `expires_at` / `tenant_id` / `is_signed_in()`;
//! the keychain write format, the deployment contract, and the
//! expiry gate live in `token-store`.

pub mod apple;
pub mod backend;
pub mod callbacks;
pub mod config;
pub mod error;
mod os;

pub use apple::AppleIdCredential;
pub use backend::session::AccountSession;
pub use config::TaimMemberConfig;
pub use error::{TaimMemberError, TaimMemberResult};
pub use os::AppleLoginPath;

use crate::apple::web::WebLoginHandle;
use crate::backend::apple_oauth;
use process_runtime::spawn;

/// Drive the sign-in flow for the current platform and return a
/// session.
///
/// On Windows and Linux the Web flow is self-contained and this is
/// the only entry point. On macOS the function takes the main thread
/// and the foreground `NSWindow` from the runtime (the
/// `ASAuthorizationControllerPresentationContextProviding` /
/// `ASAuthorizationControllerDelegate` protocols require both), so
/// the GUI does not have to thread `MainThreadMarker` or
/// `ASPresentationAnchor` through its own code paths.
///
/// Must be first `await`-ed on the macOS main thread; calling it from
/// a background task surfaces [`TaimMemberError::Misconfigured`].
///
/// ## Runtime placement
///
/// The desktop app runs on GPUI's own scheduler (`gpui_scheduler`
/// inside `gpui-ce`), which is an independent executor with no Tokio
/// integration. The HTTP paths this entry point reaches (reqwest
/// plus the web bridge's `tokio::time::interval`) need a Tokio
/// `Handle` to await, or they panic the first time
/// `tokio::time::sleep` runs.
///
/// Two cooperating pieces keep the outer contract `async` while
/// satisfying that requirement:
///
/// * [`start_taim_sign_in`] itself runs on the caller's executor
///   (`gpui_scheduler` workers on the GUI side). The macOS native
///   credential step stays here because `MainThreadMarker` and the
///   `ASAuthorization*` types are `!Send` and cannot cross runtime
///   boundaries.
/// * The HTTP calls [`crate::backend::apple_oauth::post_oauth_callback`] and
///   [`crate::apple::web::WebLoginHandle::await_session`] need the
///   runtime. They are dispatched onto the **process-wide Tokio
///   runtime** owned by `oxideterm-gpui-app` and shared through
///   `process-runtime` (see [`process_runtime`]) and brought back through
///   a [`futures::channel::oneshot`], whose `Receiver::await` does not
///   require a Tokio runtime on the receiving side.
///
/// The Tokio runtime itself is leaked on shutdown to avoid noisy
/// worker-thread panics — see [`process_runtime`] for the rationale.
///
/// ## Token handoff
///
/// Returns a value-object [`AccountSession`] that the GUI is expected
/// to hand to `token_store::install_session`. This crate does **not**
/// persist the session itself.
pub async fn start_taim_sign_in(config: &TaimMemberConfig) -> TaimMemberResult<AccountSession> {
    // The application binary installs the process-wide client during
    // startup, so every backend call here shares one connection pool.
    let http = process_runtime::api_client();
    let config = config.clone();
    let path = AppleLoginPath::detect();

    match path {
        AppleLoginPath::Native => {
            #[cfg(target_os = "macos")]
            {
                // Main-thread step: stays on the caller's executor.
                let credential = crate::apple::native::request_apple_id_credential_for_current_focus()
                    .await?;
                // HTTP step: needs a Tokio runtime. We move owned
                // clones of the shared state (`http`, `config`) and
                // a reference to `credential` into the closure so
                // the resulting future is `'static`.
                let http_owned = http.clone();
                let config_owned = config.clone();
                let issued = run_on_signin_runtime(move || async move {
                    apple_oauth::post_oauth_callback(&http_owned, &config_owned, &credential).await
                })
                .await??;
                Ok(AccountSession::from_issued(issued, config.tenant_id))
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = http;
                Err(TaimMemberError::Misconfigured(
                    "native sign-in is only available on macOS".into(),
                ))
            }
        }
        AppleLoginPath::Web => {
            let handle = WebLoginHandle::start(&config).await?;
            // The whole poll loop uses `tokio::time::interval`, so it
            // also has to run on the Tokio runtime. The double `?`
            // unwraps both the runtime-bridge layer and the HTTP
            // result produced by the inner await.
            let http_owned = http.clone();
            let config_owned = config.clone();
            let issued = run_on_signin_runtime(move || async move {
                handle.await_session(&http_owned, &config_owned).await
            })
            .await??;
            Ok(AccountSession::from_issued(issued, config.tenant_id))
        }
    }
}

/// Drive a future factory on the global Tokio runtime and
/// return its output to the caller.
///
/// `make_fut` is a closure that returns a fresh `Future`. It is
/// called inside the runtime task so that everything it captures
/// (`make_fut` itself plus whatever the returned future borrows from
/// `make_fut`) can move into the `'static`-bounded `Runtime::spawn`
/// task. The pattern the caller uses is:
///
/// ```ignore
/// let owned_a = a.clone();
/// let owned_b = b.clone();
/// run_on_signin_runtime(move || async move {
///     inner_future(&owned_a, &owned_b).await
/// })
/// ```
///
/// The closure lets us avoid exposing the awkward
/// `Future + Send + 'static` bound on a future that takes borrowed
/// inputs; we only require `Send + 'static` on the closure itself.
///
/// `Handle::spawn` on the global Tokio runtime only panics if the
/// runtime's workers are gone — i.e. at process exit, which the
/// leak on shutdown (see `process_runtime`) rules out for the sign-in
/// flow's lifetime.
async fn run_on_signin_runtime<F, Fut>(make_fut: F) -> TaimMemberResult<Fut::Output>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future + Send + 'static,
    Fut::Output: Send + 'static,
{
    let (tx, rx) = futures::channel::oneshot::channel();
    let task = move || async move {
        let _ = tx.send(make_fut().await);
    };
    spawn(task());
    rx.await.map_err(|_| {
        // The receiver was dropped before the runtime produced a
        // result; the caller bailed out before the HTTP round-trip
        // finished. Surface this as a generic failure rather than
        // panicking so the GUI can decide how to render it.
        TaimMemberError::Other(anyhow::anyhow!(
            "sign-in HTTP task was cancelled before producing a result"
        ))
    })
}
