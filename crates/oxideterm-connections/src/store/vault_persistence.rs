// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! vault 模式下的持久化编排：领域数据 ↔ vault 记录集 ↔ 落盘。
//!
//! 落盘分成两半：
//!
//! - 四类业务数据（主机、TOTP、托管密钥、提权凭据）逐条进 `vault-records/`。
//! - 其余数据（各类 profile、插件、分组、墓碑）留在整文件 `connections.json`。
//!
//! 分成两半是必要的：整文件里已经存不下的东西只有四类，其余数据没有理由
//! 跟着进密文记录。而且整文件那部分仍然受整文件加密保护。
//!
//! **凭据值随对象走**。vault 模式下业务对象上的 `plaintext_*` 字段带值，
//! 引用字段恒空。因此分区时不需要再去钥匙串取——值就在对象上。

use anyhow::{Result, bail};

use super::vault_codec::entry_to_payload;
use super::vault_partition::{
    ConnectionSecrets, CredentialSources, apply_secrets, merge, partition, privilege_entity_id,
};
use super::vault_record::{VaultRecordEntry, VaultRecordSet};
use super::{ConnectionStoreData, LocalProfileState, LocalProfileStateKind, SavedPrivilegeCredential};

/// 把领域数据拆成 vault 记录集。
///
/// 凭据值从对象自带的 `plaintext_*` 字段取。取不到的值（例如刚读过、
/// 值在受保护存储里的旧对象）走 `sources` 补充。
pub fn partition_with_inline_secrets(data: &ConnectionStoreData) -> Result<VaultRecordSet> {
    let sources = inline_sources(data);
    partition(data, &sources)
}

/// 从对象自带的明文字段收集凭据值。
fn inline_sources(data: &ConnectionStoreData) -> CredentialSources {
    let mut sources = CredentialSources::default();
    for connection in &data.connections {
        let mut secrets = ConnectionSecrets::default();
        secrets.auth = super::vault_codec::extract_inline_auth_secret(&connection.auth);
        secrets.proxy_chain = connection
            .proxy_chain
            .iter()
            .map(|hop| super::vault_codec::extract_inline_auth_secret(&hop.auth))
            .collect();
        if let super::SavedUpstreamProxyPolicy::Custom { proxy } = &connection.upstream_proxy {
            secrets.upstream_proxy = super::vault_codec::extract_inline_proxy_secret(proxy);
        }
        secrets.proxy_command = connection.proxy_command.as_ref().and_then(|command| {
            command
                .plaintext_command
                .as_ref()
                .map(|secret| secret.expose_secret().to_string())
        });
        sources.connection_secrets.insert(connection.id.clone(), secrets);
    }
    for credential in &data.totp_credentials {
        let secret = credential
            .plaintext_secret
            .as_ref()
            .map(|secret| secret.expose_secret().to_string());
        sources.totp_secrets.insert(credential.id.clone(), secret);
    }
    for key in &data.managed_ssh_keys {
        let secret = key
            .plaintext_private_key
            .as_ref()
            .map(|secret| secret.expose_secret().to_string());
        sources
            .managed_key_secrets
            .insert(key.id.clone(), secret);
    }
    for credential in privilege_credentials(data) {
        let entity_id = privilege_entity_id(&credential.connection_id, &credential.id);
        let secret = credential
            .plaintext_secret
            .as_ref()
            .map(|secret| secret.expose_secret().to_string());
        sources.privilege_secrets.insert(entity_id, secret);
    }
    sources
}

/// 收集全部提权凭据。
pub(crate) fn privilege_credentials(data: &ConnectionStoreData) -> Vec<SavedPrivilegeCredential> {
    let mut credentials = Vec::new();
    for connection in &data.connections {
        credentials.extend(connection.privilege_credentials.iter().cloned());
    }
    credentials.extend(data.ssh_common_privilege_credentials.iter().cloned());
    credentials.extend(data.local_privilege_credentials.iter().cloned());
    credentials
}

/// 把 vault 记录集合并回领域数据。
///
/// 合并的基底是**整文件里剩下的那部分数据**：四类实体的旧数据被清空，
/// 由记录集填充。合并后的凭据值放回对象的 `plaintext_*` 字段。
pub fn merge_records(
    records: &VaultRecordSet,
    base: &ConnectionStoreData,
) -> Result<ConnectionStoreData> {
    let (mut data, sources) = merge(records, base)?;
    apply_secrets(&mut data, &sources);
    Ok(data)
}

/// 把整文件里的 vault 托管数据剥掉，只留其余数据。
///
/// 剥掉的是「权威来源已经换到 vault 记录」的那些数据。留着它们等于让
/// 同一份数据有两个权威来源——下次保存会互相覆盖。
///
/// 各类配置整体搬进记录后，它们身上的本机状态字段（前置命令、使用痕迹）
/// 也要跟着搬到整文件的影子表：记录里没有这些字段，而整文件里已经不再有
/// 配置本身。少了这一步，本机的前置命令会在下一次保存时消失。
pub fn strip_vault_kinds(data: &ConnectionStoreData) -> ConnectionStoreData {
    let mut stripped = data.clone();
    stripped.connections.clear();
    stripped.totp_credentials.clear();
    stripped.managed_ssh_keys.clear();
    stripped.local_privilege_credentials.clear();
    stripped.ssh_common_privilege_credentials.clear();
    stripped.local_terminal_profiles.clear();
    stripped.serial_profiles.clear();
    stripped.container_profiles.clear();
    stripped.ble_profiles.clear();
    stripped.telnet_profiles.clear();
    stripped.mosh_profiles.clear();
    stripped.standalone_sftp_profiles.clear();
    stripped.ftp_profiles.clear();
    stripped.remote_desktop_profiles.clear();
    stripped.plugin_profiles.clear();
    stripped.local_profile_states = collect_local_profile_states(data);
    stripped
}

/// 收集各类配置的本机状态。
///
/// 字段组合按类型区分：容器与 FTP 没有前置命令，插件没有前置命令但有
/// 使用痕迹。分别收集——统一的宏会读到并不存在的字段。
fn collect_local_profile_states(data: &ConnectionStoreData) -> Vec<LocalProfileState> {
    let mut states = Vec::new();
    // 有前置命令的类型：本地终端、串口、BLE、Telnet、Mosh、独立 SFTP、远程桌面。
    macro_rules! collect_with_command {
        ($kind:expr, $profiles:expr) => {
            for profile in $profiles {
                states.push(LocalProfileState {
                    id: profile.id.clone(),
                    kind: $kind,
                    pre_connect_command: profile.pre_connect_command.clone(),
                    last_used_at: profile.last_used_at,
                });
            }
        };
    }
    // 没有前置命令的类型：容器、FTP、插件。它们只有使用痕迹。
    macro_rules! collect_without_command {
        ($kind:expr, $profiles:expr) => {
            for profile in $profiles {
                states.push(LocalProfileState {
                    id: profile.id.clone(),
                    kind: $kind,
                    pre_connect_command: None,
                    last_used_at: profile.last_used_at,
                });
            }
        };
    }
    collect_with_command!(
        LocalProfileStateKind::LocalTerminal,
        &data.local_terminal_profiles
    );
    collect_with_command!(LocalProfileStateKind::Serial, &data.serial_profiles);
    collect_without_command!(LocalProfileStateKind::Container, &data.container_profiles);
    collect_with_command!(LocalProfileStateKind::Ble, &data.ble_profiles);
    collect_with_command!(LocalProfileStateKind::Telnet, &data.telnet_profiles);
    collect_with_command!(LocalProfileStateKind::Mosh, &data.mosh_profiles);
    collect_with_command!(
        LocalProfileStateKind::StandaloneSftp,
        &data.standalone_sftp_profiles
    );
    collect_without_command!(LocalProfileStateKind::Ftp, &data.ftp_profiles);
    collect_with_command!(
        LocalProfileStateKind::RemoteDesktop,
        &data.remote_desktop_profiles
    );
    collect_without_command!(LocalProfileStateKind::Plugin, &data.plugin_profiles);
    states
}

/// 明文长度上限。
///
/// 服务端密文列是 4096 字节，`secretbox` 要留 16 字节给认证标签，因此明文
/// 上限是 4080 字节。超限在**加密前**挡住，让用户看到可操作的提示，
/// 而不是让服务端返回长度错误。
pub fn ensure_plaintext_fits(record_id: &str, plaintext: &[u8]) -> Result<()> {
    let limit = e2ee_vault::crypto::MAX_RECORD_PLAINTEXT_LEN;
    if plaintext.len() > limit {
        bail!(
            "vault 记录 {record_id} 的明文长度 {} 字节超过上限 {limit} 字节",
            plaintext.len()
        );
    }
    Ok(())
}

/// 把一条记录编码成待落盘的明文字节。
///
/// 长度检查在这一层做：调用方拿到的是「已经可以加密」的字节，超长会在
/// 这里被挡住，不会带着超限明文走到加密那一步。
pub fn plaintext_of(entry: &VaultRecordEntry) -> Result<Vec<u8>> {
    let payload = entry_to_payload(entry);
    let plaintext = payload.to_plaintext()?;
    ensure_plaintext_fits(&entry.record_id, &plaintext)?;
    Ok(plaintext)
}

