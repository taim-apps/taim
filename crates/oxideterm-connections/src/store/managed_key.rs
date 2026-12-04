// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 托管 SSH 私钥的读取入口。
//!
//! vault 模式下托管密钥只存在于逐记录密文里，整文件里没有它。因此读取
//! 私钥必须同时认这两种落点：挂了 vault 后端就从记录里读，没挂就读整文件。
//!
//! 这与 `TotpResolver` 是同一套形状。少了 vault 那一半，读取路径只会看到
//! 整文件，而 vault 模式下整文件里没有托管密钥——表现为「密钥不存在」。
//!
//! 后端是**按调用时查找**的，不是创建时抓一份：托管密钥的读取器在工作区
//! 启动时就被创建，而 vault 后端要等用户过完加密口令门禁才挂上。创建时
//! 抓一份的话，读取器永远看不到后来挂上的那个。

use anyhow::{Result, bail};

use crate::SecretString;

use super::backend_vault::{VaultBackend, vault_backend_for_data_dir};
use super::{ConnectionStore, ManagedSshKey, recover_legacy_hex_managed_private_key};

/// 托管 SSH 密钥的读取器。
///
/// 名字避开 `oxideterm_ssh::ManagedKeyResolver`：那是把读取器包成闭包的
/// 类型别名，两个 crate 里同名不同物会让人以为可以直接互换。
#[derive(Clone)]
pub struct ManagedKeyReader {
    path: std::path::PathBuf,
    /// 创建时已知的 vault 后端。
    ///
    /// 多数调用点在存储已经挂上后端之后才创建读取器，这时后端直接可用。
    /// 早于挂载创建的读取器靠按路径查找补上。
    vault: Option<std::sync::Arc<VaultBackend>>,
}

impl ManagedKeyReader {
    /// 取当前可用的 vault 后端。
    ///
    /// 先用创建时拿到的，没有就按路径找挂载中的那一个。按路径找得到的前提
    /// 是后端已被登记——`ConnectionStore` 挂载后端时会登记。
    fn vault(&self) -> Option<std::sync::Arc<VaultBackend>> {
        self.vault
            .clone()
            .or_else(|| self.data_dir().and_then(vault_backend_for_data_dir))
    }

    /// 数据根目录：记录目录的父目录。
    fn data_dir(&self) -> Option<&std::path::Path> {
        self.path.parent()
    }

    /// 取元数据，并顺带交出已经装好的存储。
    ///
    /// 本地模式下私钥在受保护存储里，得靠存储本身去取。返回已装好的存储
    /// 是为了只读一次整文件——装两次会让每次读密钥都多一次磁盘读。
    fn metadata_and_store(&self, id: &str) -> Result<(ManagedSshKey, Option<ConnectionStore>)> {
        if let Some(vault) = self.vault() {
            let records = vault.list_records()?;
            let entry = records
                .of_kind(super::vault_record::VaultRecordKind::ManagedKey)
                .into_iter()
                .find(|entry| entry.entity_id == id)
                .ok_or_else(|| anyhow::anyhow!("Managed SSH key not found"))?;
            let (key, private_key) = super::vault_codec::record_to_managed_key(entry)?;
            // 私钥值随记录走，合并时已被清空：放回明文字段，读路径才拿得到。
            return Ok((
                ManagedSshKey {
                    plaintext_private_key: private_key.map(SecretString::from),
                    ..key
                },
                None,
            ));
        }
        let store = ConnectionStore::load_read_only(&self.path)?;
        let key = store.managed_ssh_key_metadata(id)?;
        Ok((key, Some(store)))
    }

    /// 按编号取一把托管密钥的私钥。
    pub fn resolve_private_key(&self, id: &str) -> Result<SecretString> {
        self.resolve_material(id).map(|(private_key, _)| private_key)
    }

    /// 按编号取一把托管密钥的私钥与证书。
    ///
    /// 两样东西来自同一份读取结果，分开取要把整文件（或记录集）读两遍。
    pub fn resolve_material(&self, id: &str) -> Result<(SecretString, Option<String>)> {
        let (managed_key, store) = self.metadata_and_store(id)?;
        let private_key = match managed_key.plaintext_private_key.clone() {
            Some(private_key) => private_key,
            // 本地模式私钥在受保护存储里，对象只留引用。
            None => {
                let Some(store) = store else {
                    // vault 模式下私钥随记录走，记录里没有值就是没有值：
                    // 受保护存储里不存在这份密钥可读。这是一次凭据缺失，
                    // 不是编程错误——报出来让上层当作认证失败处理。
                    bail!("托管 SSH 密钥 {} 的私钥在 vault 记录里缺失", id);
                };
                return Ok((
                    store.resolve_managed_ssh_key_private_key(id)?,
                    store.managed_ssh_key_metadata(id)?.certificate,
                ));
            }
        };
        // vault 模式下私钥没有受保护存储可修复，但旧版 macOS 存进去的十六进制
        // 文本仍可能随记录迁过来：解出来的值要过一遍指纹校验才拿去认证，
        // 否则拿一份坏密钥去连只会得到一个含义不明的认证失败。
        let private_key = match recover_legacy_hex_managed_private_key(
            &private_key,
            &managed_key.fingerprint,
            managed_key.requires_passphrase,
        )? {
            Some(recovery) => recovery.private_key,
            None => private_key,
        };
        Ok((private_key, managed_key.certificate))
    }
}

impl ConnectionStore {
    /// 取托管密钥的读取器。
    ///
    /// vault 模式下密钥在记录里，读取器要能拿到后端——只带路径的读取路径
    /// 只能看到整文件，而整文件里没有托管密钥。
    pub fn managed_key_reader(&self) -> ManagedKeyReader {
        ManagedKeyReader {
            path: self.path.clone(),
            vault: self.vault.clone(),
        }
    }
}
