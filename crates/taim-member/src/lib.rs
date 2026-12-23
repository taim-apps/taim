//! Taim member sign-in.
//!
//! Two physical flows satisfy the "Taim only supports Apple sign-in" requirement:
//! macOS drives `ASAuthorizationAppleIDProvider` and posts the resulting
//! `identityToken`; Windows / Linux open the SPA landing page and poll
//! `/member/auth/apple/login-status`. Both are surfaced through the single async
//! entry point [`start_taim_sign_in`].
//!
//! Session persistence is not this crate's job: it produces a fresh
//! [`AccountSession`] per sign-in and the GUI forwards it to `token-store`.

pub mod apple;
pub mod backend;
pub mod callbacks;
pub mod config;
pub mod error;
mod os;

#[cfg(target_os = "macos")]
pub use apple::AppleIdCredential;
pub use backend::account::{
    fetch_account_info, spawn_account_info_fetch, AccountInfoPayload,
};
pub use backend::balance::{
    BalanceAccountPayload, BalanceGrantPayload, BalancePagePayload, BalanceTransactionPayload,
    fetch_balance, fetch_balance_grants, fetch_balance_transactions, spawn_balance_fetch,
    spawn_balance_grants_fetch,
};
pub use backend::session::AccountSession;
pub use backend::subscription::{
    SubscriptionStatusPayload, fetch_subscription_status, spawn_subscription_status_fetch,
};
pub use config::{Oauth2Profile, TaimMemberConfig};
pub use error::{TaimMemberError, TaimMemberResult};
pub use os::AppleLoginPath;

use crate::apple::web::WebLoginHandle;
#[cfg(target_os = "macos")]
use crate::backend::apple_oauth;
use process_runtime::spawn;

/// Drive the sign-in flow for the current platform and return a session.
///
/// On macOS the function takes the main thread and the foreground `NSWindow`
/// from the runtime (both `!Send`), so the GUI does not have to thread
/// `MainThreadMarker` or `ASPresentationAnchor` through its own code paths. Must
/// be first `await`-ed on the macOS main thread.
///
/// The desktop app runs on GPUI's own scheduler, an independent executor with no
/// Tokio integration, so every HTTP step is dispatched onto the process-wide
/// Tokio runtime and brought back through a `futures::channel::oneshot` whose
/// `Receiver::await` has no runtime requirement.
///
/// Returns a value-object [`AccountSession`] that the GUI is expected to hand to
/// `token_store::install_session`. This crate does **not** persist the session.
pub async fn start_taim_sign_in(config: &TaimMemberConfig) -> TaimMemberResult<AccountSession> {
    let http = process_runtime::api_client();
    let config = config.clone();
    let path = AppleLoginPath::detect();

    match path {
        AppleLoginPath::Native => {
            #[cfg(target_os = "macos")]
            {
                let credential =
                    crate::apple::native::request_apple_id_credential_for_current_focus().await?;
                // Owned clones keep the resulting future `'static` without making
                // the credential cross the runtime boundary.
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
            // The double `?` unwraps both the runtime-bridge layer and the HTTP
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

/// `make_fut` is called inside the runtime task so everything it captures can move
/// into the `'static`-bounded task; this lets callers pass borrowed inputs
/// without exposing an awkward `Future + Send + 'static` bound on them.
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
        // The receiver was dropped before the runtime produced a result. Surfaced
        // as a generic failure rather than panicking so the GUI can decide how to
        // render it.
        TaimMemberError::Other(anyhow::anyhow!(
            "sign-in HTTP task was cancelled before producing a result"
        ))
    })
}
