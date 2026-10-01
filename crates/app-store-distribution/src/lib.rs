// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! Adapters for the Mac App Store distribution of Taim.
//!
//! The Mac App Store build runs under the App Sandbox, which transparently
//! rewrites `$HOME` to point inside the app container
//! (`~/Library/Containers/<bundle>/Data/`). Code that needs to anchor
//! persisted state in the user's real host home — connections, secret
//! stores, RAG index, autostart LaunchAgents, environment variables
//! inherited by external MCP servers — must not read `$HOME` directly,
//! because that would silently land writes inside the container and
//! violate App Store Guideline 2.4.5(i).
//!
//! [`host_home_dir`] is the single sanctioned way to obtain a host-anchored
//! home directory. With the `app-store-distribution` feature enabled it
//! reads the passwd database via `getpwuid_r`, which the sandbox does not
//! rewrite; without the feature it falls back to `$HOME`, matching the
//! developer build. Future App Store helpers (e.g. entitlements-aware
//! Downloads resolution, container-path remapping) belong in this crate.

use std::path::PathBuf;

/// Return the user's real host home directory.
///
/// In the Mac App Store build (under `--features app-store-distribution`)
/// this bypasses the sandboxed `$HOME` by reading `pw_dir` from the
/// passwd database, so callers get `/Users/<name>` rather than
/// `~/Library/Containers/<bundle>/Data/`. On non-macOS targets, or when
/// the feature is disabled, this is equivalent to reading `$HOME`.
pub fn host_home_dir() -> Option<PathBuf> {
    #[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
    {
        real_user_home_dir().or_else(fallback_home)
    }
    #[cfg(not(all(feature = "app-store-distribution", target_os = "macos")))]
    {
        fallback_home()
    }
}

fn fallback_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Resolve the macOS user's real home directory without consulting `$HOME`,
/// which the App Sandbox transparently relocates to the sandbox container.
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
mod tests {
    use super::*;

    #[test]
    fn host_home_dir_falls_back_to_home_env_var() {
        // With the feature disabled the helper must read whatever $HOME
        // currently points at — including paths the sandbox rewrites it to,
        // since we cannot synthesize a sandbox in a unit test. This guards
        // against future refactors that accidentally bypass the env var.
        let from_helper = host_home_dir();
        let from_env = std::env::var_os("HOME").map(PathBuf::from);
        assert_eq!(from_helper, from_env);
    }

    #[test]
    fn host_home_dir_is_absolute_when_available() {
        // If we resolved any home directory at all it must be absolute —
        // relative paths would mean the sandbox or passwd lookup returned
        // garbage, which would silently misroute writes.
        if let Some(home) = host_home_dir() {
            assert!(
                home.is_absolute(),
                "host home must be absolute: {}",
                home.display()
            );
        }
    }
}
