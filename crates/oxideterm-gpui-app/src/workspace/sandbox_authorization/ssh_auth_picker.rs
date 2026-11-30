// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! App Store 沙箱启动时解析已授权的 `~/.ssh/` 目录。
//!
//! App Store 构建无法直接读取宿主目录，用户此前通过 NSOpenPanel 授权后，
//! 容器里保存了安全作用域书签；这里只负责在启动时解析书签并校验路径，
//! 实际打开安全作用域由调用方持有。

#![cfg(target_os = "macos")]

use std::path::PathBuf;

use tracing::{info, warn};

use super::ssh_bookmark::{
    AuthorizedSshDir, directory_exists, is_user_authorized_ssh_dir, load_ssh_dir_bookmark,
    make_app_scope_bookmark, resolve_app_scope_bookmark, revoke_ssh_dir_authorization,
    save_ssh_dir_bookmark,
};

/// 解析启动时可用的授权目录：书签失效或路径不符合 `~/.ssh/` 时返回 `None`。
///
/// 这里不打开安全作用域；调用方在读取目录前必须自行开启并在生命周期结束时关闭。
pub fn try_resolve_persisted_ssh_dir() -> Option<AuthorizedSshDir> {
    let bookmark_bytes = load_ssh_dir_bookmark()?;
    let (url, stale) = match unsafe { resolve_app_scope_bookmark(&bookmark_bytes) } {
        Ok(pair) => pair,
        Err(error) => {
            warn!("resolve_app_scope_bookmark failed: {error}");
            return None;
        }
    };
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
        // 书签已失效，立即刷新，避免后续启动重复解析旧书签。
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
    Some(AuthorizedSshDir { url: Some(url) })
}
