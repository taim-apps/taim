// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! vault 记录的同步计划（B6/B7 的纯逻辑部分）。
//!
//! 同步有三条不变量，任何改动都要守住它们：
//!
//! - **密文原样**：本地那份已经是 `encryption_key` 加密的，与云端同一把钥匙、
//!   同一套记录格式。上传不重新加密——重新加密会换掉 nonce，让本地与云端的
//!   密文不再逐字节一致，也让「内容没变」的判断失效。
//! - **版本跟内容走**：记录版本是客户端自管的合并依据（云端合并取版本大者），
//!   内容变了才推进一格。内容没变却推进版本，会让云端把另一台设备上的真实
//!   修改当成旧的覆盖掉。
//! - **串行上传**：服务端每次写都推进 `vault_version`，第 N 条的 `If-Match`
//!   必须用第 N-1 条返回的版本号，并行必然大面积版本冲突。
//!
//! 合并方向是**单向**的：拉取只补齐与覆盖本地，推回云端是上传的职责。
//!
//! 这一层**不做网络访问**：它只回答「该传哪些、该删哪些、该装哪些」。
//! 网络编排在工作区层，那里持有 vault 客户端与订阅资格。

use std::collections::BTreeMap;

use anyhow::Result;
use e2ee_vault::crypto::NONCE_LEN;

use super::backend_vault::RawVaultRecord;
use super::vault_record::{VaultRecordKind, VaultTombstone};

/// 云端的一条记录（客户端视角）。
///
/// 服务端只回密文与随机数：种类由 `record_id` 的前缀决定，见
/// [`VaultRecordKind::from_record_id`]。
#[derive(Clone, Debug)]
pub struct RemoteVaultRecord {
    /// 记录标识。
    pub record_id: String,
    /// AEAD 密文。
    pub ciphertext: Vec<u8>,
    /// AEAD 随机数，与 `ciphertext` 成对。
    pub nonce: [u8; NONCE_LEN],
    /// 记录内置版本，由客户端自管。
    pub version: u32,
}

/// 一条待上传的记录。
#[derive(Clone, Debug)]
pub struct VaultUpload {
    /// 记录标识。
    pub record_id: String,
    /// AEAD 密文。
    pub ciphertext: Vec<u8>,
    /// AEAD 随机数，与 `ciphertext` 成对。
    pub nonce: [u8; NONCE_LEN],
    /// 记录内置版本。
    pub version: u32,
}

/// 一次同步的动作计划。
#[derive(Clone, Debug, Default)]
pub struct VaultSyncPlan {
    /// 待上传的记录。
    pub uploads: Vec<VaultUpload>,
    /// 待物理删除的记录标识。
    pub deletes: Vec<String>,
}

/// 规划上传与删除。
///
/// 密文逐字节相同即视为「云端已有这条」，跳过上传：重新加密会换掉 nonce，
/// 逐字节相同才是「同一条内容」的可靠判据。
///
/// 删除走**物理删除**：云端不留行。本地留墓碑，墓碑带版本——远端那条的
/// 版本比墓碑新，说明它是在删除之后被改过的，那是更新的修改，不该再删。
pub fn plan_upload(
    local: &[RawVaultRecord],
    remote: &[RemoteVaultRecord],
    tombstones: &[VaultTombstone],
) -> VaultSyncPlan {
    let remote_index: BTreeMap<&str, &RemoteVaultRecord> = remote
        .iter()
        .map(|record| (record.record_id.as_str(), record))
        .collect();
    let mut plan = VaultSyncPlan::default();
    for record in local {
        let already_synced = remote_index
            .get(record.record_id.as_str())
            .is_some_and(|remote| remote.ciphertext == record.ciphertext);
        if already_synced {
            continue;
        }
        plan.uploads.push(VaultUpload {
            record_id: record.record_id.clone(),
            ciphertext: record.ciphertext.clone(),
            nonce: record.nonce,
            version: record.record_version,
        });
    }
    for tombstone in tombstones {
        let Some(remote_record) = remote_index.get(tombstone.record_id.as_str()) else {
            // 云端已经没有这条：删除已经生效，无需再发一次。
            continue;
        };
        if remote_record.version > tombstone.version {
            // 远端版本更新：那是删除之后的修改，保留远端。
            continue;
        }
        plan.deletes.push(tombstone.record_id.clone());
    }
    plan
}

/// 规划拉取：挑出该落到本地的记录。
///
/// 规则是「版本大者胜」：两边都有时取版本大的一方；只有一边有就保留那一边。
/// 拉取**不删本地**——删除由上传方向的物理删除负责。
///
/// 本地墓碑比远端版本新时也不装回来：那条已经在本机删掉，装回来等于撤销删除。
pub fn plan_pull(
    local: &[RawVaultRecord],
    remote: &[RemoteVaultRecord],
    tombstones: &[VaultTombstone],
) -> Vec<RemoteVaultRecord> {
    let local_index: BTreeMap<&str, &RawVaultRecord> = local
        .iter()
        .map(|record| (record.record_id.as_str(), record))
        .collect();
    let tombstone_index: BTreeMap<&str, &VaultTombstone> = tombstones
        .iter()
        .map(|tombstone| (tombstone.record_id.as_str(), tombstone))
        .collect();
    let mut installs = Vec::new();
    for record in remote {
        if let Some(tombstone) = tombstone_index.get(record.record_id.as_str())
            && tombstone.version >= record.version
        {
            continue;
        }
        match local_index.get(record.record_id.as_str()) {
            Some(local_record) if local_record.record_version >= record.version => continue,
            _ => installs.push(record.clone()),
        }
    }
    installs
}

/// 从记录标识判定记录种类。
///
/// 种类由 `record_id` 前缀决定：前缀是判定种类的唯一依据，业务标识的形状
/// 各实体不同，靠它反推不可靠。
pub fn kind_of(record_id: &str) -> Result<VaultRecordKind> {
    VaultRecordKind::from_record_id(record_id).ok_or_else(|| {
        anyhow::anyhow!("vault 记录 {record_id} 的标识格式非法,无法判定记录种类")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(record_id: &str, ciphertext: &[u8], version: u32) -> RawVaultRecord {
        RawVaultRecord {
            record_id: record_id.to_string(),
            kind: VaultRecordKind::Connection,
            ciphertext: ciphertext.to_vec(),
            nonce: [0u8; NONCE_LEN],
            record_version: version,
        }
    }

    fn remote(record_id: &str, ciphertext: &[u8], version: u32) -> RemoteVaultRecord {
        RemoteVaultRecord {
            record_id: record_id.to_string(),
            ciphertext: ciphertext.to_vec(),
            nonce: [0u8; NONCE_LEN],
            version,
        }
    }

    #[test]
    fn a_record_already_on_the_cloud_is_not_uploaded_again() {
        // 密文逐字节相同即视为已同步：重新加密会换掉 nonce，逐字节相同才是
        // 「同一条内容」的可靠判据。
        let plan = plan_upload(
            &[local("conn:a", b"same", 3)],
            &[remote("conn:a", b"same", 3)],
            &[],
        );
        assert!(plan.uploads.is_empty());
    }

    #[test]
    fn a_changed_record_is_uploaded_again() {
        let plan = plan_upload(
            &[local("conn:a", b"new", 4)],
            &[remote("conn:a", b"old", 3)],
            &[],
        );
        assert_eq!(plan.uploads.len(), 1);
        assert_eq!(plan.uploads[0].record_id, "conn:a");
        assert_eq!(plan.uploads[0].version, 4);
        assert_eq!(plan.uploads[0].ciphertext, b"new".to_vec());
    }

    #[test]
    fn a_local_only_record_is_uploaded() {
        let plan = plan_upload(&[local("conn:a", b"x", 1)], &[], &[]);
        assert_eq!(plan.uploads.len(), 1);
    }

    #[test]
    fn a_tombstone_turns_into_a_physical_delete() {
        let tombstones = [VaultTombstone {
            record_id: "conn:gone".to_string(),
            version: 5,
        }];
        let plan = plan_upload(&[], &[remote("conn:gone", b"x", 3)], &tombstones);
        assert_eq!(plan.deletes, vec!["conn:gone".to_string()]);
    }

    #[test]
    fn a_newer_remote_record_survives_a_local_tombstone() {
        // 远端那条是在本机删除之后被改过的：那是更新的修改，不该再删。
        let tombstones = [VaultTombstone {
            record_id: "conn:gone".to_string(),
            version: 5,
        }];
        let plan = plan_upload(&[], &[remote("conn:gone", b"x", 9)], &tombstones);
        assert!(plan.deletes.is_empty());
    }

    #[test]
    fn a_tombstone_for_a_missing_remote_record_needs_no_delete() {
        let tombstones = [VaultTombstone {
            record_id: "conn:gone".to_string(),
            version: 5,
        }];
        let plan = plan_upload(&[], &[], &tombstones);
        assert!(plan.deletes.is_empty());
    }

    #[test]
    fn pulling_installs_only_the_newer_side() {
        let local_records = [local("conn:a", b"old", 3), local("conn:b", b"mine", 7)];
        let remote_records = [remote("conn:a", b"new", 5), remote("conn:b", b"theirs", 2)];
        let installs = plan_pull(&local_records, &remote_records, &[]);
        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].record_id, "conn:a");
    }

    #[test]
    fn pulling_never_deletes_a_local_only_record() {
        let local_records = [local("conn:mine", b"mine", 1)];
        let installs = plan_pull(&local_records, &[], &[]);
        assert!(installs.is_empty());
    }

    #[test]
    fn pulling_installs_a_record_missing_locally() {
        let installs = plan_pull(&[], &[remote("conn:a", b"x", 1)], &[]);
        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].record_id, "conn:a");
    }

    #[test]
    fn a_newer_local_tombstone_blocks_the_pull_from_resurrecting_a_record() {
        let tombstones = [VaultTombstone {
            record_id: "conn:a".to_string(),
            version: 9,
        }];
        let installs = plan_pull(&[], &[remote("conn:a", b"x", 3)], &tombstones);
        assert!(installs.is_empty());
    }

    #[test]
    fn a_record_kind_comes_from_the_record_id_prefix() {
        assert_eq!(kind_of("conn:a").unwrap(), VaultRecordKind::Connection);
        assert_eq!(kind_of("totp:a").unwrap(), VaultRecordKind::Totp);
        assert!(kind_of("unknown:a").is_err());
    }
}
