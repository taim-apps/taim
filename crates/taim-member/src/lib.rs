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
//! The two paths are surfaced through two async entry points:
//!
//! * [`start_taim_sign_in`] — Windows / Linux path. The platform
//!   flow is self-contained: open the browser, poll the bridge, and
//!   deliver the session.
//! * [`start_taim_sign_in_native`] — macOS path. The GUI must run on
//!   the main thread to talk to `AuthenticationServices`, so the
//!   caller passes in a [`MainThreadMarker`] and an
//!   [`ASPresentationAnchor`] (the `NSWindow` to anchor the system
//!   sheet against). The GUI knows which window is foreground; the
//!   crate does not, so it cannot pick the anchor on its own.
//!
//! The GUI typically dispatches based on [`os::AppleLoginPath`]; the
//! two entry points are kept as separate functions rather than one
//! branched one because the macOS one has extra parameters that do
//! not exist on the Web path, and collapsing them behind a single
//! signature would either force Windows / Linux to manufacture a
//! placeholder anchor or hide the platform requirement behind a
//! `cfg`-gated argument list.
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

#[cfg(target_os = "macos")]
pub use objc2::rc::Retained;
#[cfg(target_os = "macos")]
pub use objc2::MainThreadMarker;
#[cfg(target_os = "macos")]
pub use objc2_authentication_services::ASPresentationAnchor;

use crate::apple::web::WebLoginHandle;
use crate::backend::http_client;

/// Drive the Windows / Linux Web sign-in flow and return a session.
///
/// See the module-level documentation for the role this plays versus
/// [`start_taim_sign_in_native`]. On Windows and Linux this is the
/// only entry point — the Web flow is self-contained. On macOS the
/// function still compiles, but the GUI must call the native variant
/// directly so it can supply the presentation anchor; if the GUI
/// dispatches here by mistake we surface a `Misconfigured` error
/// rather than silently hanging on a thread the controller can never
/// reach.
pub async fn start_taim_sign_in(config: &TaimMemberConfig) -> TaimMemberResult<AccountSession> {
    let http = http_client::build_http_client(config)?;

    match AppleLoginPath::detect() {
        AppleLoginPath::Native => {
            // On macOS, the caller is expected to use
            // [`start_taim_sign_in_native`] so it can supply the
            // `MainThreadMarker` and presentation anchor. Falling
            // through to here means the GUI forgot the platform
            // branch, which we surface as a configuration error so
            // the GUI can fix its wiring rather than hang on a
            // thread that never gets a callback.
            Err(TaimMemberError::Misconfigured(
                "macOS native sign-in must be invoked via start_taim_sign_in_native with a \
                 MainThreadMarker and presentation anchor"
                    .into(),
            ))
        }
        AppleLoginPath::Web => {
            let handle = WebLoginHandle::start(config).await?;
            let issued = handle.await_session(&http, config).await?;
            Ok(AccountSession::from_issued(issued, config.tenant_id))
        }
    }
}

/// macOS-only: drive the native Sign in with Apple sheet and return a
/// session.
///
/// Must be called on the macOS main thread; the `MainThreadMarker` is
/// the runtime proof of that, and constructing it off-main panics
/// inside `objc2` before we ever touch Apple code.
///
/// `presentation_anchor` is the `NSWindow` the sheet should attach
/// to. The GUI picks it (it knows which window is foreground); the
/// crate clones the anchor into the delegate's ivars, so the caller
/// does not need to keep the window alive past the call.
///
/// On non-macOS targets the function is unavailable; the GUI should
/// dispatch on [`os::AppleLoginPath`] and call the appropriate entry
/// point.
#[cfg(target_os = "macos")]
pub async fn start_taim_sign_in_native(
    mtm: MainThreadMarker,
    presentation_anchor: Retained<ASPresentationAnchor>,
    config: &TaimMemberConfig,
) -> TaimMemberResult<AccountSession> {
    use crate::apple::native;

    let http = http_client::build_http_client(config)?;
    let credential = native::request_apple_id_credential(mtm, presentation_anchor).await?;
    let issued = http_client::post_oauth_callback(&http, config, &credential).await?;
    Ok(AccountSession::from_issued(issued, config.tenant_id))
}
