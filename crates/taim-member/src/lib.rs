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

pub mod apple;
pub mod backend;
pub mod callbacks;
pub mod config;
pub mod error;
pub mod os;

pub use apple::AppleIdCredential;
pub use backend::session::AccountSession;
pub use config::TaimMemberConfig;
pub use error::{TaimMemberError, TaimMemberResult};
pub use os::AppleLoginPath;

use crate::apple::web::WebLoginHandle;
use crate::backend::http_client;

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
pub async fn start_taim_sign_in(config: &TaimMemberConfig) -> TaimMemberResult<AccountSession> {
    let http = http_client::build_http_client(config)?;

    match AppleLoginPath::detect() {
        AppleLoginPath::Native => {
            #[cfg(target_os = "macos")]
            {
                let credential =
                    crate::apple::native::request_apple_id_credential_for_current_focus().await?;
                let issued =
                    http_client::post_oauth_callback(&http, config, &credential).await?;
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
            let handle = WebLoginHandle::start(config).await?;
            let issued = handle.await_session(&http, config).await?;
            Ok(AccountSession::from_issued(issued, config.tenant_id))
        }
    }
}
