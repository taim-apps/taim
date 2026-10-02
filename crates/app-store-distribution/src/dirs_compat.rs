// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! Sandbox-aware re-export of the `dirs` API surface.
//!
//! All workspace code MUST go through this module instead of calling
//! `dirs::*` directly. The recommended pattern is to alias the module
//! to the upstream name so call sites read identically to upstream
//! `dirs` code:
//!
//! ```ignore
//! use app_store_distribution::dirs_compat as dirs;
//! // ...then keep using `dirs::home_dir()` etc. verbatim.
//! ```
//!
//! The `clippy.toml` `disallowed-methods` rule denies every `dirs::*`
//! function we wrap at build time, so future drift is caught at compile
//! time, not at review time.
//!
//! Behaviour matrix:
//! - macOS + `app-store-distribution` feature on: `home_dir` resolves
//!   via the passwd database (`getpwuid_r`), which the sandbox does not
//!   rewrite; `download_dir` resolves to `<host home>/Downloads` because
//!   the sandbox may relocate the inherited Downloads folder, and we
//!   have the `com.apple.security.files.downloads.read-write`
//!   entitlement on the host side anyway, so anchoring at the host
//!   home is the conservative correct choice.
//! - Other targets / feature off: identical to upstream `dirs::*`
//!   (Windows prefers `%USERPROFILE%` over `$HOME`, etc.).
//!
//! Only the four functions needed by the codebase are wrapped here.
//! If a future call site needs another `dirs::*` function, add it here
//! rather than calling `dirs::*` directly.

use std::path::PathBuf;

/// Returns the user's home directory, sandbox-aware.
///
/// In the Mac App Store build this resolves to `/Users/<name>` from
/// the passwd database; in any other build it is identical to
/// `dirs::home_dir()`.
pub fn home_dir() -> Option<PathBuf> {
    home_dir_inner()
}

/// Returns the user's download directory, sandbox-aware.
pub fn download_dir() -> Option<PathBuf> {
    download_dir_inner()
}

/// Returns the user's desktop directory, sandbox-aware.
pub fn desktop_dir() -> Option<PathBuf> {
    desktop_dir_inner()
}

/// Returns the user's document directory, sandbox-aware.
pub fn document_dir() -> Option<PathBuf> {
    document_dir_inner()
}

#[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
fn home_dir_inner() -> Option<PathBuf> {
    real_user_home_dir().or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

#[cfg(not(all(feature = "app-store-distribution", target_os = "macos")))]
#[allow(clippy::disallowed_methods)]
fn home_dir_inner() -> Option<PathBuf> {
    // Delegate to upstream `dirs` so Windows's `USERPROFILE`-first
    // ordering is preserved verbatim. We do not reimplement the
    // platform logic.
    dirs::home_dir()
}

#[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
fn download_dir_inner() -> Option<PathBuf> {
    // The sandbox may rewrite `~/Library/Containers/.../Data/Downloads/`;
    // the user expects `~/Downloads`. Anchor at the host home so the
    // returned path matches what the user sees in Finder.
    home_dir_inner().map(|home| home.join("Downloads"))
}

#[cfg(not(all(feature = "app-store-distribution", target_os = "macos")))]
#[allow(clippy::disallowed_methods)]
fn download_dir_inner() -> Option<PathBuf> {
    dirs::download_dir()
}

#[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
fn desktop_dir_inner() -> Option<PathBuf> {
    // macOS sandboxes do not rewrite `/Users/<name>/Desktop`. We keep
    // the upstream resolution rather than synthesizing our own home
    // join so iCloud Drive transparent redirects still work.
    dirs::desktop_dir()
}

#[cfg(not(all(feature = "app-store-distribution", target_os = "macos")))]
#[allow(clippy::disallowed_methods)]
fn desktop_dir_inner() -> Option<PathBuf> {
    dirs::desktop_dir()
}

#[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
fn document_dir_inner() -> Option<PathBuf> {
    dirs::document_dir()
}

#[cfg(not(all(feature = "app-store-distribution", target_os = "macos")))]
#[allow(clippy::disallowed_methods)]
fn document_dir_inner() -> Option<PathBuf> {
    dirs::document_dir()
}

#[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
fn real_user_home_dir() -> Option<PathBuf> {
    use std::ffi::CStr;

    // `_SC_GETPW_R_SIZE_MAX` returns -1 when there is no hard upper bound;
    // fall back to a generous buffer size so we always have room for the
    // entry plus path. `getpwuid_r` returns ERANGE if the buffer is too
    // small, but that would only happen for absurdly large login names.
    let buflen = unsafe { libc::sysconf(libc::_SC_GETPW_R_SIZE_MAX) };
    let buflen = if buflen > 0 { buflen as usize } else { 1024 };
    let mut buffer = vec![0u8; buflen];
    let mut pwd = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut result: *mut libc::passwd = std::ptr::null_mut();

    let uid = unsafe { libc::getuid() };
    // SAFETY: `pwd`, `buffer`, and `result` are valid output pointers; the
    // buffer is sized per `_SC_GETPW_R_SIZE_MAX`; `uid` is the current
    // process's real uid obtained from libc.
    let status = unsafe {
        libc::getpwuid_r(
            uid,
            pwd.as_mut_ptr(),
            buffer.as_mut_ptr().cast::<libc::c_char>(),
            buflen,
            &mut result,
        )
    };
    if status != 0 || result.is_null() {
        return None;
    }
    // SAFETY: `getpwuid_r` returned 0 and a non-null result pointer, so the
    // passwd entry is fully initialized.
    let entry = unsafe { pwd.assume_init() };
    if entry.pw_uid != uid || entry.pw_dir.is_null() {
        return None;
    }
    // SAFETY: `pw_dir` is a NUL-terminated C string owned by libc.
    let raw = unsafe { CStr::from_ptr(entry.pw_dir) };
    PathBuf::from(raw.to_str().ok()?).into()
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[test]
    fn home_dir_off_feature_matches_dirs_home_dir() {
        assert_eq!(home_dir(), dirs::home_dir());
    }

    #[test]
    fn download_dir_off_feature_matches_dirs_download_dir() {
        assert_eq!(download_dir(), dirs::download_dir());
    }

    #[test]
    fn desktop_dir_off_feature_matches_dirs_desktop_dir() {
        assert_eq!(desktop_dir(), dirs::desktop_dir());
    }

    #[test]
    fn document_dir_off_feature_matches_dirs_document_dir() {
        assert_eq!(document_dir(), dirs::document_dir());
    }

    #[test]
    fn home_dir_is_absolute_when_available() {
        if let Some(home) = home_dir() {
            assert!(
                home.is_absolute(),
                "host home must be absolute: {}",
                home.display()
            );
        }
    }

    #[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
    #[test]
    fn macos_app_store_home_dir_avoids_sandbox_container() {
        let dir = home_dir();
        let dir = dir.expect("passwd lookup should succeed for the test runner");
        let dir_str = dir.to_string_lossy();
        assert!(
            !dir_str.contains("/Library/Containers/"),
            "host home must not be inside the sandbox container: {dir_str}"
        );
    }
}
