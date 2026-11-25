// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 领域数据与 vault 记录集之间的分区与合并。
//!
//! 「分区」是把一份 `ConnectionStoreData` 拆成若干条 vault 记录，
//! 「合并」是把它还原回来。两者的**信息量必须相等**——丢字段就是丢数据。
//!
//! 分区边界是**一个业务实体一条记录**：
//!
//! | 业务实体 | 记录种类 |
//! |---|---|
//! | 一条主机连接 | `Connection` |
//! | 一条 TOTP 凭据 | `Totp` |
//! | 一把托管 SSH 密钥 | `ManagedKey` |
//! | 一条提权凭据 | `PrivilegeCredential` |
//!
//! 不按种类聚合：一条主机连接的明文含 `ConnectionOptions`（约 50 个
//! 字段）、代理链与上游代理，序列化后轻易超过服务端 4080 字节的密文
//! 上限。按种类聚合意味着一个主机就能撑爆整类记录。

use anyhow::{Context, Result};

use super::vault_codec::{
    apply_auth_secret, apply_proxy_secret, connection_to_record, managed_key_to_record,
    privilege_credential_to_record, record_to_connection, record_to_managed_key,
    record_to_privilege_credential, record_to_totp, totp_to_record,
};
use super::vault_record::{VaultRecordEntry, VaultRecordKind, VaultRecordSet};
use super::{
    ConnectionStoreData, LOCAL_SHELL_PRIVILEGE_CONNECTION_ID, SSH_COMMON_PRIVILEGE_SCOPE_ID,
    SavedPrivilegeCredential,
};

/// 一条主机的全部凭据值。
#[derive(Clone, Debug, Default)]
pub struct ConnectionSecrets {
    /// 主认证凭据。
    pub auth: Option<String>,
    /// 代理链逐跳凭据。
    pub proxy_chain: Vec<Option<String>>,
    /// 上游代理凭据。
    pub upstream_proxy: Option<String>,
    /// ProxyCommand 文本。
    pub proxy_command: Option<String>,
}

/// 凭据值的来源。
///
/// 分区时凭据值可能来自两处：对象的 `plaintext_*` 字段（刚保存，还带着
/// 值），或受保护存储（读回来时值已被取出，对象只剩引用）。这个结构让
/// 分区函数不必知道当前处于哪种状态。
#[derive(Clone, Debug, Default)]
pub struct CredentialSources {
    /// 主机的凭据值，键是连接编号。
    pub connection_secrets: std::collections::HashMap<String, ConnectionSecrets>,
    /// TOTP 种子，键是凭据编号。
    pub totp_secrets: std::collections::HashMap<String, Option<String>>,
    /// 托管 SSH 私钥，键是密钥编号。
    pub managed_key_secrets: std::collections::HashMap<String, Option<String>>,
    /// 提权凭据口令，键是「作用域:凭据编号」。
    pub privilege_secrets: std::collections::HashMap<String, Option<String>>,
}

/// 把提权凭据的作用域与编号拼成业务标识。
pub fn privilege_entity_id(connection_id: &str, credential_id: &str) -> String {
    format!("{connection_id}:{credential_id}")
}

/// 把领域数据拆成 vault 记录。
///
/// 凭据值的来源有两处：对象自带的 `plaintext_*` 字段，或 `sources` 里
/// 显式给出的值。`sources` 里**没有**该实体的条目时保留对象自带的值——
/// 空来源不是「没有凭据」，而是「没有额外来源」。
pub fn partition(data: &ConnectionStoreData, sources: &CredentialSources) -> Result<VaultRecordSet> {
    let mut records = VaultRecordSet::new();

    for connection in &data.connections {
        let entry = connection_to_record(connection)?;
        let entry = match sources.connection_secrets.get(&connection.id) {
            Some(secrets) => merge_connection_secrets(entry, secrets)?,
            None => entry,
        };
        records.upsert(entry);
    }

    for credential in &data.totp_credentials {
        let secret = match sources.totp_secrets.get(&credential.id) {
            Some(secret) => secret.clone(),
            None => inline_secret(&credential.plaintext_secret),
        };
        records.upsert(totp_to_record(credential, secret.as_deref())?);
    }

    for key in &data.managed_ssh_keys {
        let secret = match sources.managed_key_secrets.get(&key.id) {
            Some(secret) => secret.clone(),
            None => inline_secret(&key.plaintext_private_key),
        };
        records.upsert(managed_key_to_record(key, secret.as_deref())?);
    }

    for credential in privilege_credentials(data) {
        let entity_id = privilege_entity_id(&credential.connection_id, &credential.id);
        let secret = match sources.privilege_secrets.get(&entity_id) {
            Some(secret) => secret.clone(),
            None => inline_secret(&credential.plaintext_secret),
        };
        records.upsert(privilege_credential_to_record(&credential, secret.as_deref())?);
    }

    Ok(records)
}

/// 取对象自带的明文凭据值。
fn inline_secret(secret: &Option<crate::SecretString>) -> Option<String> {
    secret
        .as_ref()
        .map(|secret| secret.expose_secret().to_string())
}

/// 把凭据值合进连接记录。
///
/// 只覆盖来源里**有值**的槽位：来源为 `None` 表示「这一路没有额外来源」，
/// 记录里自带的明文值继续有效。全部覆盖会把对象上已有的凭据抹成空。
fn merge_connection_secrets(
    entry: VaultRecordEntry,
    secrets: &ConnectionSecrets,
) -> Result<VaultRecordEntry> {
    let mut record: super::vault_payload::ConnectionRecordValue =
        serde_json::from_value(entry.value.clone()).context("failed to decode connection record")?;
    if secrets.auth.is_some() {
        record.auth_secret = secrets.auth.clone();
    }
    if !secrets.proxy_chain.is_empty() {
        // 逐跳合并：来源里为空的跳不能抹掉记录里已有的值。
        for (slot, secret) in record
            .proxy_chain_secrets
            .iter_mut()
            .zip(secrets.proxy_chain.iter())
        {
            if secret.is_some() {
                *slot = secret.clone();
            }
        }
    }
    if secrets.upstream_proxy.is_some() {
        record.upstream_proxy_secret = secrets.upstream_proxy.clone();
    }
    if secrets.proxy_command.is_some() {
        record.proxy_command = secrets.proxy_command.clone();
    }
    let value = super::vault_payload::encode_payload(
        VaultRecordKind::Connection,
        serde_json::to_value(record).context("failed to encode merged connection record")?,
    )?;
    Ok(VaultRecordEntry {
        value,
        ..entry
    })
}

/// 收集全部提权凭据。
///
/// 提权凭据分散在三处：主机自带的、SSH 通用作用域的、本地 shell 的。
/// 三者共用同一种记录形状，合并时按「作用域:编号」区分。
fn privilege_credentials(data: &ConnectionStoreData) -> Vec<SavedPrivilegeCredential> {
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
/// 返回的是「领域数据 + 每条记录的凭据值」。凭据值单独返回是因为它们
/// 最终要么回到对象的 `plaintext_*` 字段，要么回到受保护存储——由调用方
/// 决定走哪条路。
///
/// 合并规则是「记录集为准，本地独有的实体追加」：
///
/// - 同名实体以记录为准。记录是云端同步来的权威版本，本地同名的那份是
///   迁移未完成的残留。
/// - 本地独有的实体保留。门禁未通过时用户可能已经在本地建好连接，
///   直接丢弃等于让用户白建一次。
pub fn merge(
    records: &VaultRecordSet,
    base: &ConnectionStoreData,
) -> Result<(ConnectionStoreData, CredentialSources)> {
    let mut data = base.clone();
    let mut sources = CredentialSources::default();

    // 这四类实体的权威来源是记录集，合并的结果要从零重建：
    // 记录里的实体按记录恢复，本地独有的追加。直接以 base 为底会留下
    // 重复——base 的实体既在底里，又会被追加一次。
    data.connections.clear();
    data.totp_credentials.clear();
    data.managed_ssh_keys.clear();
    data.local_privilege_credentials.clear();
    data.ssh_common_privilege_credentials.clear();

    // 记录按种类分开归集。凭据记录要挂到它所属的连接上，而记录集合的
    // 遍历顺序不保证连接先到——先归集再挂载，顺序才不会影响结果。
    let mut record_connections = Vec::new();
    let mut record_totps = Vec::new();
    let mut record_managed_keys = Vec::new();
    let mut record_privilege_credentials = Vec::new();
    for entry in records.of_kind(VaultRecordKind::Connection) {
        record_connections.push(entry);
    }
    for entry in records.of_kind(VaultRecordKind::Totp) {
        record_totps.push(entry);
    }
    for entry in records.of_kind(VaultRecordKind::ManagedKey) {
        record_managed_keys.push(entry);
    }
    for entry in records.of_kind(VaultRecordKind::PrivilegeCredential) {
        record_privilege_credentials.push(entry);
    }

    // 记录里出现过的业务标识：同名以记录为准，本地独有的才追加。
    let mut merged_connection_ids = std::collections::HashSet::new();
    for entry in record_connections {
        let connection = record_to_connection(entry)?;
        merged_connection_ids.insert(connection.id.clone());
        sources
            .connection_secrets
            .insert(connection.id.clone(), connection_secrets_of(entry)?);
        data.connections.push(connection);
    }
    for entry in record_totps {
        let (credential, secret) = record_to_totp(entry)?;
        sources.totp_secrets.insert(credential.id.clone(), secret);
        data.totp_credentials.push(credential);
    }
    for entry in record_managed_keys {
        let (key, secret) = record_to_managed_key(entry)?;
        sources.managed_key_secrets.insert(key.id.clone(), secret);
        data.managed_ssh_keys.push(key);
    }

    // 记录集里没有的本地实体追加回去。它们要么是门禁期间新建的，要么是
    // 迁移未完成留下的残留——两种都不该丢。
    for connection in base.connections.iter() {
        if merged_connection_ids.contains(&connection.id) {
            continue;
        }
        data.connections.push(connection.clone());
    }
    for credential in &base.totp_credentials {
        if data
            .totp_credentials
            .iter()
            .any(|merged| merged.id == credential.id)
        {
            continue;
        }
        data.totp_credentials.push(credential.clone());
    }
    for key in &base.managed_ssh_keys {
        if data
            .managed_ssh_keys
            .iter()
            .any(|merged| merged.id == key.id)
        {
            continue;
        }
        data.managed_ssh_keys.push(key.clone());
    }

    // 提权凭据统一在这里挂。连接的权威来源已经定了（同名取记录、独有取
    // 本地），凭据要挂到定下来的那条连接上——沿用本地连接自带的那份可能
    // 挂在一条已被记录顶掉的连接上。
    //
    // 同名的以记录为准：记录是云端同步来的权威版本，本地同名的那份不
    // 重复挂。
    //
    // 挂不上去的（作用域连接两边都没有）直接丢掉：凭据无处可放。
    //
    // 本地来源的凭据必须先收走再挂记录：挂载会写回 data，届时再收就会把
    // 刚挂上的记录来源那份一起收走，随后又因同名被跳过，凭据就丢了。
    let mut local_privilege_credentials = Vec::new();
    for connection in data.connections.iter_mut() {
        local_privilege_credentials.extend(std::mem::take(&mut connection.privilege_credentials));
    }
    local_privilege_credentials.extend(std::mem::take(&mut data.local_privilege_credentials));
    local_privilege_credentials.extend(std::mem::take(&mut data.ssh_common_privilege_credentials));

    let mut merged_privilege_ids = std::collections::HashSet::new();
    for entry in record_privilege_credentials {
        let (credential, secret) = record_to_privilege_credential(entry)?;
        let entity_id = privilege_entity_id(&credential.connection_id, &credential.id);
        merged_privilege_ids.insert(entity_id.clone());
        sources.privilege_secrets.insert(entity_id, secret);
        attach_privilege_credential(&mut data, credential);
    }
    // 本地来源的凭据：记录里已有的同名跳过，本地独有的挂上去。
    for credential in local_privilege_credentials {
        let entity_id = privilege_entity_id(&credential.connection_id, &credential.id);
        if merged_privilege_ids.contains(&entity_id) {
            continue;
        }
        attach_privilege_credential(&mut data, credential);
    }

    Ok((data, sources))
}

/// 从连接记录里取出凭据值。
fn connection_secrets_of(entry: &VaultRecordEntry) -> Result<ConnectionSecrets> {
    let value: super::vault_payload::ConnectionRecordValue =
        serde_json::from_value(entry.value.clone())
            .context("failed to decode connection record secrets")?;
    Ok(ConnectionSecrets {
        auth: value.auth_secret,
        proxy_chain: value.proxy_chain_secrets,
        upstream_proxy: value.upstream_proxy_secret,
        proxy_command: value.proxy_command,
    })
}

/// 把提权凭据放回它所属的作用域。
fn attach_privilege_credential(data: &mut ConnectionStoreData, credential: SavedPrivilegeCredential) {
    let scope = credential.connection_id.clone();
    if scope == LOCAL_SHELL_PRIVILEGE_CONNECTION_ID {
        data.local_privilege_credentials.push(credential);
        return;
    }
    if scope == SSH_COMMON_PRIVILEGE_SCOPE_ID {
        data.ssh_common_privilege_credentials.push(credential);
        return;
    }
    if let Some(connection) = data.connections.iter_mut().find(|c| c.id == scope) {
        connection.privilege_credentials.push(credential);
        return;
    }
    // 作用域对应的连接不在这一批记录里：凭据无处可放，丢掉它比挂在
    // 一个不存在的连接上更诚实。
}

/// 把合并回来的凭据值放回领域对象。
pub fn apply_secrets(data: &mut ConnectionStoreData, sources: &CredentialSources) {
    for connection in data.connections.iter_mut() {
        let Some(secrets) = sources.connection_secrets.get(&connection.id) else {
            continue;
        };
        connection.auth = apply_auth_secret(&connection.auth, secrets.auth.as_ref());
        for (hop, secret) in connection
            .proxy_chain
            .iter_mut()
            .zip(secrets.proxy_chain.iter())
        {
            hop.auth = apply_auth_secret(&hop.auth, secret.as_ref());
        }
        if let super::SavedUpstreamProxyPolicy::Custom { proxy } = &mut connection.upstream_proxy {
            *proxy = apply_proxy_secret(proxy, secrets.upstream_proxy.as_ref());
        }
        if let Some(command) = &mut connection.proxy_command {
            command.plaintext_command = secrets
                .proxy_command
                .clone()
                .map(super::SecretString::from);
        }
    }
    // 提权凭据散在三处：主机自带的、SSH 通用作用域的、本地 shell 的。
    // 三处都要放回明文值——漏掉一处就等于该作用域的提权口令凭空消失。
    for credential in data
        .local_privilege_credentials
        .iter_mut()
        .chain(data.ssh_common_privilege_credentials.iter_mut())
    {
        let entity_id = privilege_entity_id(&credential.connection_id, &credential.id);
        if let Some(Some(secret)) = sources.privilege_secrets.get(&entity_id) {
            credential.plaintext_secret = Some(super::SecretString::from(secret.clone()));
        }
    }
    for connection in data.connections.iter_mut() {
        for credential in connection.privilege_credentials.iter_mut() {
            let entity_id = privilege_entity_id(&credential.connection_id, &credential.id);
            if let Some(Some(secret)) = sources.privilege_secrets.get(&entity_id) {
                credential.plaintext_secret = Some(super::SecretString::from(secret.clone()));
            }
        }
    }
}

/// 便捷函数：把一份领域数据拆成记录集合。
#[cfg(test)]
pub fn partition_data(data: &ConnectionStoreData) -> Result<VaultRecordSet> {
    partition(data, &CredentialSources::default())
}

/// 便捷函数：把记录集合还原成领域数据。
#[cfg(test)]
pub fn merge_records(records: &VaultRecordSet) -> Result<ConnectionStoreData> {
    let (mut data, sources) = merge(records, &ConnectionStoreData::default())?;
    apply_secrets(&mut data, &sources);
    Ok(data)
}
