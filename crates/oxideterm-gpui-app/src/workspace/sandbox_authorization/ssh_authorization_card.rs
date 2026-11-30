// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! App Store 沙箱下 `~/.ssh/` 安全作用域的持有与释放。
//!
//! 启动解析得到的 NSURL 由工作区持有；只要授权目录仍在使用，作用域就必须保持开启，
//! 否则沙箱会拒绝读取 `config`、`known_hosts` 与密钥文件。

use super::*;

impl WorkspaceApp {
    /// 开启授权目录的安全作用域。作用域必须覆盖工作区生命周期内的所有
    /// `config`、`known_hosts` 与密钥读取，否则沙箱会拒绝访问。
    #[cfg(target_os = "macos")]
    pub(in crate::workspace) fn activate_ssh_dir_scope(&mut self, url: &objc2_foundation::NSURL) {
        use objc2::Message;

        // 先释放旧作用域，避免重复开启导致 Foundation 引用计数失衡。
        if let Some(previous) = self.ssh_dir_active_scope.take() {
            crate::workspace::sandbox_authorization::ssh_bookmark::stop_security_scope(&previous);
        }
        // SAFETY: URL 来自启动解析出的安全作用域书签，可安全开启。
        unsafe { crate::workspace::sandbox_authorization::ssh_bookmark::start_security_scope(url) };
        self.ssh_dir_active_scope = Some(url.retain());
    }

    #[cfg(not(target_os = "macos"))]
    #[allow(dead_code)]
    pub(in crate::workspace) fn activate_ssh_dir_scope(&mut self, _url: &()) {}

    /// 释放当前安全作用域；可重复调用，非 macOS 构建下为空操作。
    #[cfg(target_os = "macos")]
    pub(in crate::workspace) fn clear_ssh_dir_active_scope(&mut self) {
        if let Some(url) = self.ssh_dir_active_scope.take() {
            crate::workspace::sandbox_authorization::ssh_bookmark::stop_security_scope(&url);
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[allow(dead_code)]
    pub(in crate::workspace) fn clear_ssh_dir_active_scope(&mut self) {}
}
