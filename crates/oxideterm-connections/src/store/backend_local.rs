// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 本地存储后端：整文件 `ChaCha20-Poly1305` + OS 钥匙串主密钥。
//!
//! 这是**非登录用户**走的路径，也是 vault 迁移的来源。迁移之后，原散落
//! 格式不再作为权威来源，登录用户改走 [`super::backend_vault`]。
//!
//! 这个后端的存在意义是让两条路径共用同一份领域模型：调用方不需要知道
//! 当前用的是哪条路径存数据。

use std::{fs, path::PathBuf};

use anyhow::{Context, Result};

use super::ConnectionStoreData;

/// 本地整文件存储后端。
pub struct LocalBackend {
    /// 数据文件路径。
    path: PathBuf,
    /// 当前的存储格式。
    ///
    /// 首次落盘时决定用明文还是加密格式，之后保持不变——中途换格式会让
    /// 已有文件的解密路径失效。
    format: super::ConnectionStoreStorageFormat,
}

impl LocalBackend {
    /// 构造后端。
    pub fn new(path: PathBuf, format: super::ConnectionStoreStorageFormat) -> Self {
        Self { path, format }
    }

    /// 保存整份数据。
    ///
    /// 保存必须原子：要么新内容完整落盘，要么旧内容原样保留。
    pub fn save(&self, data: &ConnectionStoreData) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let bytes = super::encode_connection_store_data(data, self.format)?;
        super::atomic_write_file(&self.path, &bytes)
            .with_context(|| format!("failed to replace {}", self.path.display()))
    }
}
