// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! App Store sandbox-aware entry point for resolving the `~/.ssh/`
//! directory. On the Mac App Store build the host home is not
//! directly readable; the user must grant access via NSOpenPanel and
//! we persist a security-scoped bookmark for subsequent launches.
//!
//! The whole flow is split into three pieces so the click handler
//! can fire the synchronous parts (bookmark resolution, panel
//! kick-off) inline, then bridge into a foreground task that
//! awaits the user's pick and persists the resulting bookmark.
//! The NSOpenPanel itself is created via the typed `objc2_app_kit`
//! wrapper rather than the GPUI-routed `prompt_for_paths`, so we
//! can pre-set the panel's title, message, hidden-files flag, and
//! starting directory.

#![cfg(target_os = "macos")]

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use app_store_distribution::dirs_compat;
use futures::channel::oneshot;
use objc2::rc::Retained;
use objc2_foundation::NSURL;
use tracing::{info, warn};

use super::ssh_bookmark::{
    AuthorizedSshDir, directory_exists, is_user_authorized_ssh_dir, load_ssh_dir_bookmark,
    make_app_scope_bookmark, resolve_app_scope_bookmark, revoke_ssh_dir_authorization,
    save_ssh_dir_bookmark,
};

/// Returns `true` when the host `~/.ssh/` directory exists.
///
/// This is a host-filesystem probe; under the App Store sandbox the
/// kernel usually refuses the stat, so callers that want to surface a
/// "directory exists" hint to the user should treat `false` as "unknown"
/// rather than as a definitive answer. The card uses this to give
/// "found / not found" hints, not to gate any privileged operation.
pub fn ssh_dir_exists() -> bool {
    let Some(home) = dirs_compat::home_dir() else {
        return false;
    };
    directory_exists(&home.join(".ssh"))
}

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

/// Textual content the caller has pre-rendered in the user's active
/// locale and forwards to the `NSOpenPanel` driver. The panel is
/// driven by the typed `objc2_app_kit` wrapper rather than GPUI's
/// `prompt_for_paths`, so the panel labels have to be supplied as
/// pre-translated strings at call time.
#[derive(Debug, Clone)]
pub struct SshDirPromptTexts {
    pub panel_title: String,
    pub panel_message: String,
    pub panel_prompt: String,
}

/// Synchronous half. Spawns a foreground task that pops the
/// NSOpenPanel directly via the typed `objc2_app_kit` wrapper and
/// returns a oneshot receiver that resolves with the user's pick.
///
/// Unlike the previous GPUI-routed version, the panel is built here
/// so we can pre-set:
///   - `setDirectoryURL` to the host's `~/.ssh/` so the user does not
///     have to navigate from `~/Desktop` every time,
///   - `setShowsHiddenFiles(true)` as a safety net for hosts where the
///     user has not symlinked `.ssh` to a visible name,
///   - `setTitle` and `setMessage` so the panel reads as a deliberate
///     "authorize SSH directory" prompt rather than a generic file
///     picker.
///
/// `texts` carries the already-translated strings for `setTitle`,
/// `setMessage`, and `setPrompt`; the panel must be displayed in
/// the user's active locale, and `prompt_user_for_ssh_dir` has no
/// access to the workspace's `I18n` state, so the caller (the
/// settings card) resolves the strings before invoking this helper.
///
/// `cx` is the GPUI app context; we schedule the call on its
/// foreground executor so the panel runs on the main thread. The
/// panel uses `NSOpenPanel::runModal()`, which blocks the thread
/// until the user picks a directory or cancels; AppKit pumps its
/// own run loop while the modal is up, so other UI events continue
/// to be processed. We do not use `beginWithCompletionHandler:`
/// because that would require parking the executor on a sync
/// channel and would deadlock the run loop.
pub fn prompt_user_for_ssh_dir(
    cx: &gpui::App,
    texts: SshDirPromptTexts,
) -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    let (done_tx, done_rx) = oneshot::channel();
    let executor = cx.foreground_executor();
    executor
        .spawn(async move {
            // Resolve the host home on the foreground executor so
            // `NSOpenPanel::runModal` is invoked from a main-thread
            // AppKit context.
            let home = dirs_compat::home_dir();
            let outcome = unsafe { run_ssh_dir_open_panel(home.as_deref(), texts) };
            let _ = done_tx.send(outcome);
        })
        .detach();
    done_rx
}

/// Builds the NSOpenPanel and runs it synchronously via
/// `runModal()`. Must run on the main thread; the caller above
/// guarantees this by scheduling through `cx.foreground_executor()`.
///
/// # Safety
///
/// `NSOpenPanel::runModal` must run on the main thread. It blocks
/// the thread until the user picks a directory or cancels. AppKit
/// still pumps its own run loop while the panel is up, so other UI
/// events continue to be processed. We do not use
/// `beginWithCompletionHandler:` because that would require parking
/// the executor on a sync channel, which would deadlock.
unsafe fn run_ssh_dir_open_panel(
    home: Option<&std::path::Path>,
    texts: SshDirPromptTexts,
) -> anyhow::Result<Option<Vec<PathBuf>>> {
    use objc2::MainThreadMarker;
    use objc2::msg_send;
    use objc2_app_kit::{NSModalResponse, NSOpenPanel};
    use objc2_foundation::{NSString, NSURL};

    // `NSModalResponseOk` is the `NSFileHandlingPanelOKButton` value
    // (1). It is not re-exported from `objc2-app-kit 0.3` so we use
    // the numeric constant directly; the only other values the
    // panel returns are the cancel button (0) and the sheet stop
    // constants (`-1000..=-1002`) which are all distinct from `1`.
    const NS_MODAL_RESPONSE_OK: NSModalResponse = 1;

    let Some(mtm) = MainThreadMarker::new() else {
        return Err(anyhow!("NSOpenPanel requires the main thread"));
    };
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setAllowsMultipleSelection(false);
    panel.setCanCreateDirectories(false);
    panel.setResolvesAliases(false);
    panel.setShowsHiddenFiles(true);
    panel.setTitle(Some(&NSString::from_str(&texts.panel_title)));
    panel.setMessage(Some(&NSString::from_str(&texts.panel_message)));
    panel.setPrompt(Some(&NSString::from_str(&texts.panel_prompt)));
    if let Some(home) = home {
        let ssh_url = NSURL::fileURLWithPath(&NSString::from_str(
            &home.join(".ssh").to_string_lossy(),
        ));
        panel.setDirectoryURL(Some(&ssh_url));
    }

    let response: NSModalResponse = panel.runModal();
    if response != NS_MODAL_RESPONSE_OK {
        info!("user cancelled NSOpenPanel; relying on Powerbox implicit scope");
        return Ok(None);
    }
    // `URLs` is autoreleased and only valid inside the current run
    // loop iteration; read the paths out eagerly and drop the array
    // before returning so we do not keep stale Foundation objects
    // alive across the await.
    let urls = panel.URLs();
    let mut paths = Vec::new();
    for index in 0..urls.count() {
        let url: Retained<NSURL> = urls.objectAtIndex(index);
        // `isFileURL` returns `bool` in this crate, so we can compare
        // directly without going through `msg_send!`.
        let is_file: bool = unsafe { msg_send![&*url, isFileURL] };
        if is_file {
            if let Some(path) = url.path() {
                paths.push(PathBuf::from(path.to_string()));
            }
        }
    }
    if paths.is_empty() {
        info!("NSOpenPanel returned no paths");
        return Ok(None);
    }
    Ok(Some(paths))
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
