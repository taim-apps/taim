//! Platform dispatch for the Apple sign-in flow.
//!
//! The only `cfg(target_os = ...)` boundary in the public surface;
//! [`crate::start_taim_sign_in`] consults it once and funnels into the right
//! submodule.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppleLoginPath {
    Native,
    Web,
}

impl AppleLoginPath {
    pub fn detect() -> Self {
        detect_apple_login_path()
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Web => "web",
        }
    }
}

pub fn detect_apple_login_path() -> AppleLoginPath {
    // Decided at compile time so the call site does not re-check the target
    // triple on every login attempt.
    #[cfg(target_os = "macos")]
    {
        AppleLoginPath::Native
    }
    #[cfg(not(target_os = "macos"))]
    {
        AppleLoginPath::Web
    }
}