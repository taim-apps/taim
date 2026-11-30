// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! App Store 沙箱下宿主目录的授权状态管理。
//!
//! 用户此前通过 NSOpenPanel 授权的 `~/.ssh/` 以安全作用域书签保存在沙箱容器内；
//! 启动时解析书签并开启安全作用域，工作区销毁时由所有者关闭。
//! 解析、持久化与作用域持有分别放在三个子模块中。

use super::*;

pub(crate) mod ssh_auth_picker;
pub(crate) mod ssh_authorization_card;
pub(crate) mod ssh_bookmark;
