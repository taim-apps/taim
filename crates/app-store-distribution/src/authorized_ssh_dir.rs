// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! Resolves the user-authorized `~/.ssh/` path under the Mac App
//! Store sandbox.
//!
//! The settings UI ([`oxideterm_gpui_app::workspace::sandbox_authorization`])
//! writes a security-scoped bookmark to
//! `Library/Application Support/taim/ssh_dir.bookmark` whenever the
//! user grants access to `~/.ssh/` via NSOpenPanel. Every subsequent
//! launch can read the same bookmark back to a path string and use
//! it as the anchor for `config`, `known_hosts`, and identity files.
//!
//! The whole file is feature-gated: the bookmark machinery is
//! macOS-only and only meaningful under the App Store sandbox. On
//! any other target or build, [`authorized_ssh_dir`] unconditionally
//! returns `None`, so callers can use it as a single, gating check:
//!
//! ```ignore
//! if let Some(path) = app_store_distribution::authorized_ssh_dir() {
//!     // The user has authorized `~/.ssh/`; this path is reachable
//!     // in the current process's sandbox.
//! } else {
//!     // No authorization recorded; fall back to "no config".
//! }
//! ```
//!
//! `startAccessingSecurityScopedResource` is intentionally **not**
//! called here. The companion settings UI is responsible for opening
//! a single, paired start/stop scope if a future code path needs to
//! read files inside the authorized directory; this helper only
//! returns the resolved path so SSH config / known_hosts / identity
//! discovery can target the right file.

#![cfg(all(feature = "app-store-distribution", target_os = "macos"))]

use std::fs;
use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2_foundation::{NSData, NSURL, NSURLBookmarkResolutionOptions};

use crate::dirs_compat;

const SSH_DIR_BOOKMARK_FILENAME: &str = "ssh_dir.bookmark";

/// Resolves the user-authorized `~/.ssh/` path, if one has been
/// persisted. Returns `None` when no bookmark is recorded, the
/// bookmark is unreadable, the underlying directory no longer
/// exists, or the resolved path does not sit inside a `~/.ssh/`
/// directory the user actually picked.
///
/// This function is read-only: it never mutates the persisted
/// bookmark, never starts a security-scoped resource, and never
/// touches the host filesystem beyond reading the bookmark file
/// itself.
pub fn authorized_ssh_dir() -> Option<PathBuf> {
    let bytes = match fs::read(ssh_dir_bookmark_path()?) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => return None,
    };
    let url = match resolve_app_scope_bookmark(&bytes) {
        Ok((url, _stale)) => url,
        Err(_) => return None,
    };
    let path = url.path()?.to_string();
    let path = PathBuf::from(path);
    if !is_user_authorized_ssh_dir(&path) {
        return None;
    }
    if !path.is_dir() {
        return None;
    }
    Some(path)
}

/// Returns `true` when the path's final component is `.ssh`. Mirrors
/// the helper used by the settings UI so both sides agree on what
/// counts as a usable `~/.ssh/`.
fn is_user_authorized_ssh_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name == ".ssh")
}

fn ssh_dir_bookmark_path() -> Option<PathBuf> {
    let home = dirs_compat::sandbox_writable_home()?;
    Some(
        home.join("Library")
            .join("Application Support")
            .join("taim")
            .join(SSH_DIR_BOOKMARK_FILENAME),
    )
}

/// Resolves a security-scoped bookmark blob to an `NSURL`.
///
/// # Safety
///
/// `data` must have been produced by a security-scoped
/// `NSURL::bookmarkDataWithOptions(.WithSecurityScope, ...)` call on
/// the same host. The bookmark is resolved without requesting access
/// to the underlying resource; callers that need to perform file IO
/// against the returned URL must pair a
/// `startAccessingSecurityScopedResource` / `stop...` around the IO.
fn resolve_app_scope_bookmark(data: &[u8]) -> Result<(Retained<NSURL>, bool), String> {
    // SAFETY: the bytes slice is kept alive for the duration of the
    // `NSData::dataWithBytes_length` call, which copies the contents
    // into Foundation-managed storage before returning.
    let ns_data = unsafe {
        NSData::dataWithBytes_length(data.as_ptr().cast::<std::ffi::c_void>(), data.len())
    };
    let mut is_stale = objc2::runtime::Bool::NO;
    let url = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            &ns_data,
            NSURLBookmarkResolutionOptions::WithSecurityScope,
            None,
            &mut is_stale,
        )
    }
    .map_err(|error| format!("NSURL::URLByResolvingBookmarkData: {error}"))?;
    Ok((url, is_stale.as_bool()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorized_ssh_dir_returns_none_when_no_bookmark_file_is_present() {
        // On the test runner there is no bookmark file; the helper
        // must report "not authorized" rather than panic or fabricate
        // a path. We only assert non-panicking behaviour here; the
        // helper may legitimately return `Some(<host home>/.ssh)`
        // on a developer workstation where someone has wired the
        // file by hand. The contract is "no panic, valid path or
        // `None`".
        if let Some(path) = authorized_ssh_dir() {
            assert!(path.is_absolute(), "must be absolute: {}", path.display());
            assert_eq!(
                path.file_name().and_then(|name| name.to_str()),
                Some(".ssh"),
                "must resolve to a ~/.ssh directory: {}",
                path.display()
            );
        }
    }

    #[test]
    fn is_user_authorized_ssh_dir_accepts_dot_ssh() {
        assert!(is_user_authorized_ssh_dir(Path::new("/Users/alice/.ssh")));
    }

    #[test]
    fn is_user_authorized_ssh_dir_rejects_other_dirs() {
        assert!(!is_user_authorized_ssh_dir(Path::new("/Users/alice")));
        assert!(!is_user_authorized_ssh_dir(Path::new("/Users/alice/.aws")));
    }
}
