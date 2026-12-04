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
//! | 一份本地终端 / 串口 / 容器 / BLE 配置 | `LocalTerminal` 等 |
//! | 一份 Telnet / Mosh / 独立 SFTP / FTP 配置 | `Telnet` 等 |
//! | 一份远程桌面配置 | `RemoteDesktop` |
//! | 一份插件连接配置 | `Plugin` |
//!
//! 不按种类聚合：一条主机连接的明文含 `ConnectionOptions`（约 50 个
//! 字段）、代理链与上游代理，序列化后轻易超过服务端 4080 字节的密文
//! 上限。按种类聚合意味着一个主机就能撑爆整类记录。
//!
//! **本机状态留在整文件**。`last_used_at`、`pre_connect_command` 这类字段
//! 因机而异，不进记录；合并时从本地那份取回——与 Cloud Sync 的
//! `apply_*_snapshot` 保留本机字段的做法一致。

use anyhow::{Context, Result};

use super::vault_codec::{
    apply_auth_secret, apply_proxy_secret, ble_to_record, container_to_record,
    connection_to_record, ftp_to_record, local_terminal_to_record, managed_key_to_record,
    mosh_to_record, plugin_to_record, privilege_credential_to_record, record_to_ble,
    record_to_container, record_to_connection, record_to_ftp, record_to_local_terminal,
    record_to_managed_key, record_to_mosh, record_to_plugin, record_to_privilege_credential,
    record_to_remote_desktop, record_to_serial, record_to_standalone_sftp, record_to_telnet,
    record_to_totp, remote_desktop_to_record, serial_to_record, standalone_sftp_to_record,
    telnet_to_record, totp_to_record,
};
use super::vault_record::{VaultRecordEntry, VaultRecordKind, VaultRecordSet};
use super::{
    ConnectionStoreData, LOCAL_SHELL_PRIVILEGE_CONNECTION_ID, LocalProfileStateKind,
    SSH_COMMON_PRIVILEGE_SCOPE_ID, SavedPrivilegeCredential,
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
    /// 插件凭据值，键是插件配置编号。
    pub plugin_credentials: std::collections::HashMap<String, std::collections::BTreeMap<String, String>>,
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
        let secret = source_secret(sources.totp_secrets.get(&credential.id))
            .or_else(|| inline_secret(&credential.plaintext_secret));
        records.upsert(totp_to_record(credential, secret.as_deref())?);
    }

    for key in &data.managed_ssh_keys {
        let secret = source_secret(sources.managed_key_secrets.get(&key.id))
            .or_else(|| inline_secret(&key.plaintext_private_key));
        records.upsert(managed_key_to_record(key, secret.as_deref())?);
    }

    for credential in privilege_credentials(data) {
        let entity_id = privilege_entity_id(&credential.connection_id, &credential.id);
        let secret = source_secret(sources.privilege_secrets.get(&entity_id))
            .or_else(|| inline_secret(&credential.plaintext_secret));
        records.upsert(privilege_credential_to_record(&credential, secret.as_deref())?);
    }

    // 其余各类配置各占一条记录。凭据值随对象走（vault 模式下对象上的
    // `plaintext_*` 字段带值），因此这里不需要 `sources` 补充——来源只在
    // 「值已被取出、对象只剩引用」时才有意义，而那类对象不进 vault 模式。
    for profile in &data.local_terminal_profiles {
        records.upsert(local_terminal_to_record(profile)?);
    }
    for profile in &data.serial_profiles {
        records.upsert(serial_to_record(profile)?);
    }
    for profile in &data.container_profiles {
        records.upsert(container_to_record(profile)?);
    }
    for profile in &data.ble_profiles {
        records.upsert(ble_to_record(profile)?);
    }
    for profile in &data.telnet_profiles {
        records.upsert(telnet_to_record(profile)?);
    }
    for profile in &data.mosh_profiles {
        records.upsert(mosh_to_record(profile)?);
    }
    for profile in &data.standalone_sftp_profiles {
        records.upsert(standalone_sftp_to_record(profile)?);
    }
    for profile in &data.ftp_profiles {
        records.upsert(ftp_to_record(profile)?);
    }
    for profile in &data.remote_desktop_profiles {
        records.upsert(remote_desktop_to_record(profile)?);
    }
    for profile in &data.plugin_profiles {
        let credentials = match sources.plugin_credentials.get(&profile.id) {
            Some(credentials) => credentials.clone(),
            None => plugin_credentials_of(profile),
        };
        records.upsert(plugin_to_record(profile, &credentials)?);
    }

    Ok(records)
}

/// 取一份插件配置自带的明文凭据值。
///
/// 插件凭据没有现成的明文字段可挂，值存在 `plaintext_credentials` 上。
fn plugin_credentials_of(
    profile: &super::PluginConnectionProfile,
) -> std::collections::BTreeMap<String, String> {
    profile
        .plaintext_credentials
        .iter()
        .map(|(field, secret)| (field.clone(), secret.expose_secret().to_string()))
        .collect()
}

/// 取对象自带的明文凭据值。
fn inline_secret(secret: &Option<crate::SecretString>) -> Option<String> {
    secret
        .as_ref()
        .map(|secret| secret.expose_secret().to_string())
}

/// 取来源里的凭据值。
///
/// 来源条目存在但没有值，与没有这个条目是同一件事：这一路没有额外来源。
/// 来源值可能为空而对象自带值不为空（值已随对象取出、来源只是「查过了
/// 没查到」），此时必须以对象上的值为准——把空来源当成「明确无值」会
/// 把已有的凭据抹掉，记录写成没有私钥的样子。
///
/// 这一层与合并侧 `apply_secrets` 的 `Some(Some(..))` 判断同义：两边的
/// `None` 含义一致，分区才不会写出与合并读回不一致的记录。
fn source_secret(source: Option<&Option<String>>) -> Option<String> {
    source.and_then(|secret| secret.clone())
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
    //
    // 各类配置同理：它们也整类搬进了 vault 记录。
    data.connections.clear();
    data.totp_credentials.clear();
    data.managed_ssh_keys.clear();
    data.local_privilege_credentials.clear();
    data.ssh_common_privilege_credentials.clear();
    data.local_terminal_profiles.clear();
    data.serial_profiles.clear();
    data.container_profiles.clear();
    data.ble_profiles.clear();
    data.telnet_profiles.clear();
    data.mosh_profiles.clear();
    data.standalone_sftp_profiles.clear();
    data.ftp_profiles.clear();
    data.remote_desktop_profiles.clear();
    data.plugin_profiles.clear();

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

    // 本机状态从 base 取回：记录里没有这些字段，取回来才有。
    //
    // `last_used_at` 与 `pre_connect_command` 因机而异，不进记录。合并时
    // 用本机那份——与 Cloud Sync 的 `apply_*_snapshot` 保留本机字段一致。
    let local_state = LocalState::of(base);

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

    // 各类配置按记录恢复，本机状态从本地那份取回。
    merge_profiles(&mut data, records, base, &local_state, &mut sources)?;

    Ok((data, sources))
}

/// 把各类配置的记录合并回领域数据。
///
/// 规则与主机一致：同名以记录为准，本地独有的追加。本机状态字段不在记录
/// 里，从本地那份取回。
fn merge_profiles(
    data: &mut ConnectionStoreData,
    records: &VaultRecordSet,
    base: &ConnectionStoreData,
    local_state: &LocalState,
    sources: &mut CredentialSources,
) -> Result<()> {
    // 每类配置一份：记录恢复的在前，本地独有的追加在后。
    macro_rules! merge_kind {
        ($kind:expr, $from_record:expr, $target:expr, $local:expr) => {{
            let mut merged_ids = std::collections::HashSet::new();
            for entry in records.of_kind($kind) {
                let profile = $from_record(entry)?;
                merged_ids.insert(profile.id.clone());
                $target.push(profile);
            }
            for profile in $local {
                if !merged_ids.contains(&profile.id) {
                    $target.push(profile.clone());
                }
            }
        }};
    }

    merge_kind!(
        VaultRecordKind::LocalTerminal,
        record_to_local_terminal,
        data.local_terminal_profiles,
        &base.local_terminal_profiles
    );
    merge_kind!(
        VaultRecordKind::Serial,
        record_to_serial,
        data.serial_profiles,
        &base.serial_profiles
    );
    merge_kind!(
        VaultRecordKind::Container,
        record_to_container,
        data.container_profiles,
        &base.container_profiles
    );
    merge_kind!(
        VaultRecordKind::Ble,
        record_to_ble,
        data.ble_profiles,
        &base.ble_profiles
    );
    merge_kind!(
        VaultRecordKind::Telnet,
        record_to_telnet,
        data.telnet_profiles,
        &base.telnet_profiles
    );
    merge_kind!(
        VaultRecordKind::Mosh,
        record_to_mosh,
        data.mosh_profiles,
        &base.mosh_profiles
    );
    merge_kind!(
        VaultRecordKind::StandaloneSftp,
        record_to_standalone_sftp,
        data.standalone_sftp_profiles,
        &base.standalone_sftp_profiles
    );
    merge_kind!(
        VaultRecordKind::Ftp,
        record_to_ftp,
        data.ftp_profiles,
        &base.ftp_profiles
    );
    merge_kind!(
        VaultRecordKind::RemoteDesktop,
        record_to_remote_desktop,
        data.remote_desktop_profiles,
        &base.remote_desktop_profiles
    );

    // 插件配置的凭据值随记录走，值单独交给调用方。
    let mut merged_plugin_ids = std::collections::HashSet::new();
    for entry in records.of_kind(VaultRecordKind::Plugin) {
        let (profile, credentials) = record_to_plugin(entry)?;
        merged_plugin_ids.insert(profile.id.clone());
        sources
            .plugin_credentials
            .insert(profile.id.clone(), credentials);
        data.plugin_profiles.push(profile);
    }
    for profile in &base.plugin_profiles {
        if !merged_plugin_ids.contains(&profile.id) {
            data.plugin_profiles.push(profile.clone());
        }
    }

    // 本机状态回填：记录里没有这些字段。
    for profile in data.local_terminal_profiles.iter_mut() {
        profile.last_used_at = local_state.last_used_at(LocalProfileStateKind::LocalTerminal, &profile.id);
        profile.pre_connect_command =
            local_state.pre_connect_command(LocalProfileStateKind::LocalTerminal, &profile.id);
    }
    for profile in data.serial_profiles.iter_mut() {
        profile.last_used_at = local_state.last_used_at(LocalProfileStateKind::Serial, &profile.id);
        profile.pre_connect_command =
            local_state.pre_connect_command(LocalProfileStateKind::Serial, &profile.id);
    }
    for profile in data.container_profiles.iter_mut() {
        profile.last_used_at = local_state.last_used_at(LocalProfileStateKind::Container, &profile.id);
    }
    for profile in data.ble_profiles.iter_mut() {
        profile.last_used_at = local_state.last_used_at(LocalProfileStateKind::Ble, &profile.id);
        profile.pre_connect_command =
            local_state.pre_connect_command(LocalProfileStateKind::Ble, &profile.id);
    }
    for profile in data.telnet_profiles.iter_mut() {
        profile.last_used_at = local_state.last_used_at(LocalProfileStateKind::Telnet, &profile.id);
        profile.pre_connect_command =
            local_state.pre_connect_command(LocalProfileStateKind::Telnet, &profile.id);
    }
    for profile in data.mosh_profiles.iter_mut() {
        profile.last_used_at = local_state.last_used_at(LocalProfileStateKind::Mosh, &profile.id);
        profile.pre_connect_command =
            local_state.pre_connect_command(LocalProfileStateKind::Mosh, &profile.id);
    }
    for profile in data.standalone_sftp_profiles.iter_mut() {
        profile.last_used_at =
            local_state.last_used_at(LocalProfileStateKind::StandaloneSftp, &profile.id);
        profile.pre_connect_command =
            local_state.pre_connect_command(LocalProfileStateKind::StandaloneSftp, &profile.id);
    }
    for profile in data.ftp_profiles.iter_mut() {
        profile.last_used_at = local_state.last_used_at(LocalProfileStateKind::Ftp, &profile.id);
    }
    for profile in data.remote_desktop_profiles.iter_mut() {
        profile.last_used_at =
            local_state.last_used_at(LocalProfileStateKind::RemoteDesktop, &profile.id);
        profile.pre_connect_command =
            local_state.pre_connect_command(LocalProfileStateKind::RemoteDesktop, &profile.id);
    }
    for profile in data.plugin_profiles.iter_mut() {
        profile.last_used_at = local_state.last_used_at(LocalProfileStateKind::Plugin, &profile.id);
    }
    Ok(())
}

/// 一类配置的本机状态。
///
/// `last_used_at` 与 `pre_connect_command` 因机而异，不进记录。合并时从
/// 本机那份取回，否则远端同步来的配置会把本机的使用痕迹与前置命令抹掉。
///
/// 本机状态有两处来源：整文件里的影子表（vault 模式下配置整体搬进记录
/// 后，本机状态靠影子表承载），以及配置对象自身（本地模式）。
/// 两者取并集：影子表优先，因为它是被显式摘下来的那一份。
struct LocalState {
    /// 使用痕迹，按「种类 + 配置编号」索引。
    last_used_at: std::collections::HashMap<(LocalProfileStateKind, String), Option<chrono::DateTime<chrono::Utc>>>,
    /// 前置命令，按「种类 + 配置编号」索引。
    pre_connect_command: std::collections::HashMap<(LocalProfileStateKind, String), Option<String>>,
}

impl LocalState {
    /// 从整文件那份数据里收集本机状态。
    fn of(data: &ConnectionStoreData) -> Self {
        let mut last_used_at = std::collections::HashMap::new();
        let mut pre_connect_command = std::collections::HashMap::new();
        // 有前置命令的类型：本地终端、串口、BLE、Telnet、Mosh、独立 SFTP、远程桌面。
        macro_rules! collect_with_command {
            ($kind:expr, $profiles:expr) => {
                for profile in $profiles {
                    let key = ($kind, profile.id.clone());
                    last_used_at.insert(key.clone(), profile.last_used_at);
                    pre_connect_command.insert(key, profile.pre_connect_command.clone());
                }
            };
        }
        // 没有前置命令的类型：容器、FTP、插件。它们只有使用痕迹。
        macro_rules! collect_without_command {
            ($kind:expr, $profiles:expr) => {
                for profile in $profiles {
                    last_used_at.insert(($kind, profile.id.clone()), profile.last_used_at);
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

        // 影子表是被显式摘下来的那一份，优先于配置对象上的残留。
        for state in &data.local_profile_states {
            let key = (state.kind, state.id.clone());
            last_used_at.insert(key.clone(), state.last_used_at);
            pre_connect_command.insert(key, state.pre_connect_command.clone());
        }

        Self {
            last_used_at,
            pre_connect_command,
        }
    }

    /// 某份配置的使用痕迹。
    fn last_used_at(
        &self,
        kind: LocalProfileStateKind,
        id: &str,
    ) -> Option<chrono::DateTime<chrono::Utc>> {
        self.last_used_at.get(&(kind, id.to_string())).copied().flatten()
    }

    /// 某份配置的前置命令。
    fn pre_connect_command(&self, kind: LocalProfileStateKind, id: &str) -> Option<String> {
        self.pre_connect_command
            .get(&(kind, id.to_string()))
            .cloned()
            .flatten()
    }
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
    // 托管 SSH 私钥与 TOTP 种子随 vault 记录走：合并时值已被取出、对象上
    // 只剩引用，不放回明文字段就会在重启后取不到私钥。
    //
    // 来源里没有该实体的条目时保留对象自带的值——空来源不是「没有
    // 凭据」，而是「没有额外来源」。
    for key in data.managed_ssh_keys.iter_mut() {
        if let Some(Some(secret)) = sources.managed_key_secrets.get(&key.id) {
            key.plaintext_private_key = Some(super::SecretString::from(secret.clone()));
        }
    }
    for credential in data.totp_credentials.iter_mut() {
        if let Some(Some(secret)) = sources.totp_secrets.get(&credential.id) {
            credential.plaintext_secret = Some(super::SecretString::from(secret.clone()));
        }
    }
    // 插件凭据没有现成的明文字段可挂，值放回 `plaintext_credentials`，
    // 映射形状（配置项 ↔ 凭据）保持不变。
    for profile in data.plugin_profiles.iter_mut() {
        let Some(credentials) = sources.plugin_credentials.get(&profile.id) else {
            continue;
        };
        profile.plaintext_credentials = credentials
            .iter()
            .map(|(field, secret)| (field.clone(), super::SecretString::from(secret.clone())))
            .collect();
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
