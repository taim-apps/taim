//! Platform dispatch for the Apple sign-in flow.
//!
//! The whole point of the design is that *the rest of the app should not
//! care which OS it is on*. This module is the only `cfg(target_os = ...)`
//! boundary in the public surface; the entry point
//! [`crate::start_taim_sign_in`] consults it once and then funnels the call
//! into the right submodule.

/// Which physical flow the desktop client must execute.
///
/// The variant is decided at compile time (macOS uses `ASAuthorization*`,
/// Windows / Linux opens the system browser). Callers receive the value as
/// part of an opaque dispatch and never need to inspect it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppleLoginPath {
    /// macOS: use `ASAuthorizationAppleIDProvider` and post the resulting
    /// `identityToken` directly to `/member/auth/oauth-callback`.
    Native,
    /// Windows / Linux: open the SPA landing page in the system browser and
    /// poll `/member/auth/apple/login-status` for the bridge session.
    Web,
}

impl AppleLoginPath {
    /// The path the current build is wired for. Determined once, at startup,
    /// by the `cfg` switches in [`detect_apple_login_path`].
    pub fn detect() -> Self {
        detect_apple_login_path()
    }

    /// Convenience accessor for tests and for log/UI displays.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Web => "web",
        }
    }
}

pub fn detect_apple_login_path() -> AppleLoginPath {
    // C1 + C3 + C4 from the plan only leave the native flow viable on macOS:
    // every other platform has to go through the SPA bridge. We let `cfg`
    // decide at compile time so the call site does not have to keep
    // re-reading the target triple on every login attempt.
    #[cfg(target_os = "macos")]
    {
        AppleLoginPath::Native
    }
    #[cfg(not(target_os = "macos"))]
    {
        AppleLoginPath::Web
    }
}
