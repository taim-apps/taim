// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! macOS security-scoped bookmark persistence for `~/.ssh/`.
//!
//! In the Mac App Store build the sandbox refuses to let the app
//! silently read `~/.ssh/`. The user grants access once via
//! NSOpenPanel; Powerbox hands the process an implicit security
//! scope for the current session, and we persist a security-scoped
//! bookmark inside the sandbox container so subsequent launches can
//! resolve the same path without re-prompting. The bookmark data is
//! stored at `Library/Application Support/taim/ssh_dir.bookmark`,
//! which is reachable via `dirs_compat::sandbox_writable_home()` and
//! is the only home the sandboxed process can write to.
//!
//! Every public function in this module is `cfg(target_os = "macos")`
//! gated and uses the typed `objc2 0.3` Foundation wrappers directly
//! rather than raw `msg_send!`, so the `Encode` trait is satisfied at
//! compile time.

#![cfg(target_os = "macos")]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use app_store_distribution::dirs_compat as dirs;
use objc2::rc::Retained;
use objc2_foundation::{
    NSData, NSURL, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions,
};
use tracing::{info, warn};

const SSH_DIR_BOOKMARK_FILENAME: &str = "ssh_dir.bookmark";

/// Bridges the NSURL that resolves the `~/.ssh/` directory to
/// the rest of the codebase that works with `PathBuf`.
///
/// The path is the only stable anchor the settings UI needs;
/// subsequent launches use the persisted bookmark to recover the
/// same path without re-prompting.
#[derive(Debug)]
pub(crate) struct AuthorizedSshDir {
    pub path: PathBuf,
    /// The NSURL that produced the path. Always `Some` — both the
    /// NSOpenPanel pick path and the persisted-bookmark path hold
    /// onto the resolved URL so the caller can pair it with a
    /// `start_security_scope` / `stop_security_scope` round-trip.
    pub url: Option<Retained<NSURL>>,
}

/// Returns the on-disk path of the bookmark file, derived from the
/// sandbox-writable home. The directory is created on first call.
pub fn ssh_dir_bookmark_path() -> Result<PathBuf> {
    let home = dirs::sandbox_writable_home()
        .ok_or_else(|| anyhow!("sandbox_writable_home returned None"))?;
    let app_support = home
        .join("Library")
        .join("Application Support")
        .join("taim");
    fs::create_dir_all(&app_support)
        .with_context(|| format!("failed to create {}", app_support.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(&app_support, permissions).ok();
    }
    Ok(app_support.join(SSH_DIR_BOOKMARK_FILENAME))
}

/// Reads the persisted bookmark bytes, if any.
pub fn load_ssh_dir_bookmark() -> Option<Vec<u8>> {
    let path = ssh_dir_bookmark_path().ok()?;
    match fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            warn!("failed to read {}: {error}", path.display());
            None
        }
    }
}

/// Persists the bookmark bytes with 0600 permissions. The directory
/// has already been created by `ssh_dir_bookmark_path`.
pub fn save_ssh_dir_bookmark(data: &[u8]) -> Result<()> {
    let path = ssh_dir_bookmark_path()?;
    fs::write(&path, data)
        .with_context(|| format!("failed to write {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = std::fs::Permissions::from_mode(0o600);
        std::fs::set_permissions(&path, permissions)
            .with_context(|| format!("failed to chmod 0600 {}", path.display()))?;
    }
    info!("persisted SSH directory bookmark at {}", path.display());
    Ok(())
}

/// Removes the persisted bookmark, if any. Idempotent.
pub fn revoke_ssh_dir_authorization() -> Result<()> {
    let path = ssh_dir_bookmark_path()?;
    match fs::remove_file(&path) {
        Ok(()) => {
            info!("removed SSH directory bookmark at {}", path.display());
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(anyhow!(
            "failed to remove {}: {error}",
            path.display()
        )),
    }
}

/// Creates a security-scoped app-scope bookmark for the given `NSURL`.
/// Used immediately after NSOpenPanel returns the URL the user
/// picked.
///
/// # Safety
/// `url` must point at a file or directory the calling process is
/// allowed to reference; on the App Store build this means the URL
/// that Powerbox just handed back from NSOpenPanel.
pub fn make_app_scope_bookmark(url: &NSURL) -> Result<Vec<u8>> {
    let options = NSURLBookmarkCreationOptions::WithSecurityScope;
    let data: Retained<NSData> = url
        .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            options,
            None,
            None,
        )
        .map_err(|error| {
            anyhow!(
                "NSURL::bookmarkDataWithOptions failed: {}",
                error.localizedDescription()
            )
        })?;
    Ok(copy_nsdata_to_vec(&data))
}

/// Resolves a previously persisted bookmark back to an `NSURL` and
/// reports whether the underlying file has moved or been deleted
/// since the bookmark was created.
///
/// # Safety
/// `data` must have been produced by `make_app_scope_bookmark` (or
/// any other code that followed the security-scoped bookmark
/// contract on the same host).
pub unsafe fn resolve_app_scope_bookmark(
    data: &[u8],
) -> Result<(Retained<NSURL>, bool)> {
    let ns_data = unsafe {
        NSData::dataWithBytes_length(data.as_ptr().cast::<std::ffi::c_void>(), data.len())
    };
    let options = NSURLBookmarkResolutionOptions::WithSecurityScope;
    let mut is_stale_objc: objc2::runtime::Bool = objc2::runtime::Bool::NO;
    let url: Retained<NSURL> = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            &ns_data,
            options,
            None,
            &mut is_stale_objc,
        )
    }
    .map_err(|error| {
        anyhow!(
            "NSURL::URLByResolvingBookmarkData failed: {}",
            error.localizedDescription()
        )
    })?;
    Ok((url, is_stale_objc.as_bool()))
}

/// Best-effort directory existence check, used to decide whether a
/// resolved bookmark still points at a real directory.
pub fn directory_exists(path: &Path) -> bool {
    path.is_dir()
}

/// Tells callers whether the resolved path lives inside `~/.ssh/`.
/// Used by the SSH settings UI to display the authorization status
/// to the user.
pub fn is_user_authorized_ssh_dir(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    file_name == ".ssh"
}

/// Calls `startAccessingSecurityScopedResource` on the given URL.
///
/// The caller is responsible for keeping the URL alive (e.g. by
/// holding the `Retained<NSURL>` that produced it) until
/// [`stop_security_scope`] is called, otherwise the system may
/// reclaim the underlying resource before the scope is released.
///
/// # Safety
///
/// `url` must be a security-scoped URL whose scope has not yet
/// been started by this process. Pair every call to this function
/// with a call to [`stop_security_scope`] for the same URL when
/// the caller no longer needs the resource; otherwise repeated
/// reauthorisations will leak scope slots until the process exits.
pub unsafe fn start_security_scope(url: &NSURL) {
    // SAFETY: see the function-level contract.
    let _started: bool = unsafe { url.startAccessingSecurityScopedResource() };
}

/// Calls `stopAccessingSecurityScopedResource` on the given URL.
///
/// # Safety
///
/// `url` must have been previously passed to [`start_security_scope`]
/// in the same process and must not already have been stopped.
pub fn stop_security_scope(url: &NSURL) {
    // SAFETY: see the contract on `start_security_scope`. The
    // caller is required to pair every start with exactly one
    // stop; passing an already-stopped URL would leave the
    // Foundation refcount mis-paired but is otherwise harmless.
    unsafe { url.stopAccessingSecurityScopedResource() };
}

/// Copies an `NSData`'s contents into a freshly allocated `Vec<u8>`.
fn copy_nsdata_to_vec(data: &NSData) -> Vec<u8> {
    let length = data.length();
    let mut bytes = vec![0u8; length];
    if length == 0 {
        return bytes;
    }
    // SAFETY: `bytes` is sized to `length` and exclusively written
    // here. The pointer is never read after this call.
    unsafe {
        use std::ptr::NonNull;
        let buf = NonNull::new_unchecked(bytes.as_mut_ptr().cast::<std::ffi::c_void>());
        data.getBytes_length(buf, length);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmark_path_is_inside_sandbox_writable_home() {
        let path = ssh_dir_bookmark_path().expect("path resolves in test environment");
        let Some(home) = dirs::sandbox_writable_home() else {
            // Outside a sandbox the helper returns None; the test
            // only pins the contract when a home is available.
            return;
        };
        assert!(
            path.starts_with(&home),
            "bookmark path {} must live under sandbox-writable home {}",
            path.display(),
            home.display(),
        );
        assert!(
            path.ends_with(SSH_DIR_BOOKMARK_FILENAME),
            "bookmark file name must match",
        );
    }

    #[test]
    fn revoke_is_idempotent() {
        // Revoke before any save: must succeed silently.
        let path = ssh_dir_bookmark_path().expect("path resolves");
        let _ = fs::remove_file(&path);
        revoke_ssh_dir_authorization().expect("first revoke ok");
        revoke_ssh_dir_authorization().expect("second revoke ok");
    }

    #[test]
    fn is_user_authorized_ssh_dir_matches_dot_ssh() {
        assert!(is_user_authorized_ssh_dir(Path::new("/Users/alice/.ssh")));
        assert!(!is_user_authorized_ssh_dir(Path::new("/Users/alice/.sshx")));
        assert!(!is_user_authorized_ssh_dir(Path::new("/Users/alice/config")));
    }
}
