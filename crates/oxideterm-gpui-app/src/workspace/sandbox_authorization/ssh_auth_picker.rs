// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! App Store sandbox-aware entry point for resolving the `~/.ssh/`
//! directory. On the Mac App Store build the host home is not
//! directly readable; the user must grant access via NSOpenPanel and
//! we persist a security-scoped bookmark for subsequent launches.
//!
//! The whole flow is split into three pieces so the click handler
//! can fire the synchronous parts (bookmark resolution,
//! NSOpenPanel kick-off) inline, then bridge into a foreground
//! task that awaits the user's pick and persists the resulting
//! bookmark.

#![cfg(target_os = "macos")]

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use futures::channel::oneshot;
use gpui::{App, PathPromptOptions};
use objc2_foundation::NSURL;
use tracing::{info, warn};

use super::ssh_bookmark::{
    AuthorizedSshDir, directory_exists, is_user_authorized_ssh_dir, load_ssh_dir_bookmark,
    make_app_scope_bookmark, resolve_app_scope_bookmark, revoke_ssh_dir_authorization,
    save_ssh_dir_bookmark,
};

/// Synchronous half. If a usable persisted bookmark is present and
/// resolves to a real `~/.ssh/`, returns the authorized path.
/// Otherwise returns `None` and the caller must fall back to
/// NSOpenPanel.
///
/// No `startAccessingSecurityScopedResource` is requested here:
/// the path is consumed only as a display string by the settings
/// UI, which does not perform any IO against `~/.ssh/`. The
/// bookmark is the durable record; it is re-resolved on each
/// launch.
pub fn try_resolve_persisted_ssh_dir() -> Option<AuthorizedSshDir> {
    let bookmark_bytes = load_ssh_dir_bookmark()?;
    let (url, stale) = match unsafe { resolve_app_scope_bookmark(&bookmark_bytes) } {
        Ok(pair) => pair,
        Err(error) => {
            warn!("resolve_app_scope_bookmark failed: {error}");
            return None;
        }
    };
    // `NSURL::path` does not require an active security scope; the
    // value is the resolved filesystem path string itself.
    let path = match url.path() {
        Some(ns_string) => PathBuf::from(ns_string.to_string()),
        None => {
            warn!("resolved bookmark has no path");
            return None;
        }
    };
    if !directory_exists(&path) || !is_user_authorized_ssh_dir(&path) {
        warn!(
            "resolved bookmark points at {} which is not a usable ~/.ssh",
            path.display()
        );
        let _ = revoke_ssh_dir_authorization();
        return None;
    }
    if stale {
        // Refresh the bookmark so the next launch does not pay the
        // round-trip cost again.
        match make_app_scope_bookmark(&url) {
            Ok(new_bytes) => {
                if let Err(error) = save_ssh_dir_bookmark(&new_bytes) {
                    warn!("could not refresh stale bookmark: {error}");
                }
            }
            Err(error) => warn!("could not refresh stale bookmark: {error}"),
        }
    }
    info!("using persisted bookmark for {}", path.display());
    // The caller (the settings card) is responsible for pairing
    // this URL with a `start_security_scope` call when it wants
    // subsequent file IO against the authorized directory to be
    // permitted by the sandbox. Keeping the URL in the return value
    // lets the caller hold onto it for the lifetime of the active
    // scope and stop it explicitly.
    Some(AuthorizedSshDir {
        path,
        url: Some(url),
    })
}

/// Synchronous half. Pops the NSOpenPanel (via GPUI's
/// `prompt_for_paths` on the `App` context that `Context<T>` derefs
/// to) and returns a oneshot receiver that resolves with the user's
/// pick. The caller is responsible for `await`-ing the receiver on
/// the foreground executor.
pub fn prompt_user_for_ssh_dir(
    cx: &App,
) -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    // GPUI's `App::prompt_for_paths` returns a
    // `tokio::sync::oneshot::Receiver` whose payload is the
    // `anyhow::Result<Option<Vec<PathBuf>>>` produced by the
    // platform picker; we forward it as-is so the caller can
    // `await` it on whichever executor it is currently parked on.
    cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: None,
    })
}

/// Async half. Awaits the NSOpenPanel receiver and converts the raw
/// pick into an `AuthorizedSshDir` ready to drive the settings UI.
/// On success the caller is expected to call
/// `persist_ssh_dir_authorization` once it has the `NSURL` it
/// wants to remember.
pub async fn await_ssh_dir_pick(
    receiver: oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>>,
) -> Result<Option<AuthorizedSshDir>> {
    let picked = receiver
        .await
        .map_err(|error| anyhow!("prompt_for_paths channel dropped: {error}"))?;
    let urls = match picked {
        Ok(Some(paths)) => paths,
        Ok(None) => {
            info!("user cancelled NSOpenPanel; relying on Powerbox implicit scope");
            return Ok(None);
        }
        Err(error) => {
            return Err(anyhow!("NSOpenPanel returned an error: {error:?}"))
                .context("while prompting for ~/.ssh/");
        }
    };
    let Some(path) = urls.into_iter().next() else {
        info!("NSOpenPanel returned no paths");
        return Ok(None);
    };
    let path = ensure_dot_ssh(&path)?;
    let url = retained_url_from_path(&path)?;
    info!("user authorized {} via NSOpenPanel", path.display());
    Ok(Some(AuthorizedSshDir {
        path,
        url: Some(url),
    }))
}

/// NSOpenPanel returns the directory the user picked. We require
/// `~/.ssh/` specifically so the settings UI can describe a single
/// stable anchor.
fn ensure_dot_ssh(path: &std::path::Path) -> Result<PathBuf> {
    if is_user_authorized_ssh_dir(path) {
        return Ok(path.to_path_buf());
    }
    Err(anyhow!(
        "user picked {}, expected ~/.ssh/. Reopen the SSH settings and pick ~/.ssh/ directly.",
        path.display()
    ))
}

/// Captures a security-scoped bookmark for the given NSURL and
/// stores it in the sandbox container. Call this immediately after
/// `await_ssh_dir_pick` returns a successful NSOpenPanel pick.
pub fn persist_ssh_dir_authorization(url: &NSURL) -> Result<()> {
    let bytes = make_app_scope_bookmark(url)?;
    save_ssh_dir_bookmark(&bytes)
}

/// Returns the `NSURL` for a filesystem path. Used by
/// `await_ssh_dir_pick` to convert the path returned by
/// NSOpenPanel into the URL form expected by
/// `persist_ssh_dir_authorization`.
fn retained_url_from_path(path: &std::path::Path) -> Result<objc2::rc::Retained<NSURL>> {
    let url = NSURL::fileURLWithPath(&objc2_foundation::NSString::from_str(
        &path.to_string_lossy(),
    ));
    if url.path().is_none() {
        return Err(anyhow!(
            "NSURL::fileURLWithPath returned an empty path for {}",
            path.display()
        ));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn ensure_dot_ssh_accepts_dot_ssh() {
        let result = ensure_dot_ssh(Path::new("/Users/alice/.ssh"));
        assert!(result.is_ok());
    }

    #[test]
    fn ensure_dot_ssh_rejects_other_dirs() {
        let result = ensure_dot_ssh(Path::new("/Users/alice"));
        assert!(result.is_err());
    }
}
