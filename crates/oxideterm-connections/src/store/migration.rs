// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 登录时的本地数据迁移：散落格式 → vault 记录。
//!
//! 迁移的**唯一不变量**是「一条不丢」。因此流程固定为四步，顺序不可换：
//!
//! 1. 从整文件与四类钥匙串里读出旧数据；
//! 2. 逐条加密落盘到 `vault-records/`；
//! 3. **逐条回读并解密，验证等于原值**；
//! 4. 全部验证通过后，才把整文件改写成只剩「其余数据」。
//!
//! 第 3 步是第 4 步的前提。少了它，迁移失败会变成静默丢数据——用户
//! 看到的只是「主机列表空了」。
//!
//! 迁移是**单向**的：完成后整文件里不再有四类实体，权威来源换成 vault
//! 记录。重试幂等——已存在的 `record_id` 会被同一条内容覆盖，不会重复处理。

use anyhow::{Context, Result, bail};

use super::backend_vault::VaultBackend;
use super::vault_partition::{ConnectionSecrets, CredentialSources};
use super::vault_record::VaultRecordSet;
use super::{
    ConnectionStore, ConnectionStoreData, SavedAuth, SavedProxyCommand, SavedUpstreamProxyConfig,
    SavedUpstreamProxyPolicy,
};
use crate::SecretString;
/// 迁移的结果。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MigrationOutcome {
    /// 没有可迁移的数据：四类实体都是空的。
    NothingToMigrate,
    /// 已迁移，值是写出的记录条数。
    Migrated {
        /// 写出的记录条数。
        records: usize,
    },
}

/// 把本地散落数据迁移到 vault 记录。
///
/// 步骤见模块文档。迁移失败时旧数据原样保留：整文件的改写是最后一步，
/// 只有全部记录验证通过才会执行。
///
/// `vault` 是**同一个**后端实例：迁移写完要把它交给 store 继续用。换成
/// 新实例会让「记脏」与「清脏」落在两个实例上——本地变更永远推不上云。
pub fn migrate_to_vault(
    store: &mut ConnectionStore,
    vault: &std::sync::Arc<VaultBackend>,
) -> Result<MigrationOutcome> {
    let data = store.snapshot_data();
    let sources = store.snapshot_credential_sources(&data);
    migrate_data_to_vault(store, vault, &data, &sources)
}

/// 用已经读齐的源数据做迁移。
///
/// 与 [`migrate_to_vault`] 分开是为了让「读源」与「写目标」两段各自可测：
/// 迁移失败最常见的原因是读源失败，把它挡在写之前更容易定位。
pub fn migrate_data_to_vault(
    store: &mut ConnectionStore,
    vault: &std::sync::Arc<VaultBackend>,
    data: &ConnectionStoreData,
    sources: &CredentialSources,
) -> Result<MigrationOutcome> {
    if !has_vault_managed_data(data) {
        return Ok(MigrationOutcome::NothingToMigrate);
    }

    // 各类配置的凭据值先从受保护存储取出来，放进对象的明文字段。
    // 分区时凭据值从对象上读——不取这一步，记录会写成没有凭据的样子，
    // 密码从有变成无。
    let data = inline_profile_credentials(store, data);

    let records = super::vault_partition::partition(&data, sources)?;
    if records.is_empty() {
        return Ok(MigrationOutcome::NothingToMigrate);
    }

    // 写入前先拦超长明文：服务端密文列上限 4096 字节，超限的记录到了
    // 云端才失败会让用户以为迁移成功。
    for entry in records.iter() {
        let plaintext = super::vault_persistence::plaintext_of(entry)?;
        super::vault_persistence::ensure_plaintext_fits(&entry.record_id, &plaintext)?;
    }

    // 逐条落盘。写失败的记录让整次迁移失败——半套记录比没有记录更糟。
    for entry in records.iter() {
        let plaintext = super::vault_persistence::plaintext_of(entry)?;
        vault
            .write_record_stable(&entry.record_id, entry.kind, &plaintext)
            .with_context(|| format!("failed to write migrated vault record {}", entry.record_id))?;
    }

    // 逐条回读验证。这一步是「迁完才删旧文件」的前提。
    verify_records_round_trip(vault, &records)?;

    // 全部验证通过后才切到 vault 模式并改写整文件。
    //
    // 内存里的数据换成「从记录集合并回来」的版本：合并把凭据值放回对象的
    // `plaintext_*` 字段，下一次保存时分区才能把它们重新写进记录。用原来
    // 那份仍带钥匙串引用的数据会写出没有凭据值的记录——数据从有变成无。
    let merged = super::vault_persistence::merge_records(&records, &store.snapshot_data())?;
    // 交回**同一个**后端实例：新建一个会让「记脏」与「清脏」落在两个实例上，
    // 本地变更永远推不上云。
    store.adopt_vault_data(merged, vault)?;
    Ok(MigrationOutcome::Migrated {
        records: records.len(),
    })
}

/// 逐条回读并验证内容等于原值。
fn verify_records_round_trip(vault: &VaultBackend, records: &VaultRecordSet) -> Result<()> {
    for entry in records.iter() {
        let read_back = vault
            .read_record(&entry.record_id)
            .with_context(|| format!("failed to read back vault record {}", entry.record_id))?
            .ok_or_else(|| {
                anyhow::anyhow!("迁移后的 vault 记录 {} 读不回来", entry.record_id)
            })?;
        if read_back.kind != entry.kind {
            bail!(
                "迁移后的 vault 记录 {} 的种类变成了 {:?}",
                entry.record_id,
                read_back.kind
            );
        }
        // 比对整条记录的值而不是逐字段：字段级比对要额外维护一份字段
        // 清单，漏一个字段就等于漏一种丢数据。
        if read_back.value != entry.value {
            bail!("迁移后的 vault 记录 {} 内容与原值不一致", entry.record_id);
        }
    }
    Ok(())
}

/// vault 托管的数据里有没有需要迁移的内容。
///
/// 各类配置整体搬进记录后，迁移范围也扩到它们：只要有一份配置存在，
/// 整文件里就留着业务数据，得搬进记录才算迁完。
fn has_vault_managed_data(data: &ConnectionStoreData) -> bool {
    !data.connections.is_empty()
        || !data.totp_credentials.is_empty()
        || !data.managed_ssh_keys.is_empty()
        || !data.local_privilege_credentials.is_empty()
        || !data.ssh_common_privilege_credentials.is_empty()
        || !data.local_terminal_profiles.is_empty()
        || !data.serial_profiles.is_empty()
        || !data.container_profiles.is_empty()
        || !data.ble_profiles.is_empty()
        || !data.telnet_profiles.is_empty()
        || !data.mosh_profiles.is_empty()
        || !data.standalone_sftp_profiles.is_empty()
        || !data.ftp_profiles.is_empty()
        || !data.remote_desktop_profiles.is_empty()
        || !data.plugin_profiles.is_empty()
        || data
            .connections
            .iter()
            .any(|connection| !connection.privilege_credentials.is_empty())
}

/// 收集一台主机的凭据值。
///
/// 凭据值可能来自两处：对象自带的 `plaintext_*` 字段，或钥匙串。两者
/// 都取——对象上有值就用对象上的，没有才去钥匙串找。
pub(crate) fn connection_secrets_of(
    store: &ConnectionStore,
    connection: &super::SavedConnection,
) -> Result<ConnectionSecrets> {
    let mut secrets = ConnectionSecrets::default();
    secrets.auth = super::vault_codec::extract_inline_auth_secret(&connection.auth)
        .or_else(|| read_secret(store.read_auth_secret(&connection.auth)));
    let mut proxy_chain = Vec::with_capacity(connection.proxy_chain.len());
    for hop in &connection.proxy_chain {
        let secret = super::vault_codec::extract_inline_auth_secret(&hop.auth)
            .or_else(|| read_secret(store.read_auth_secret(&hop.auth)));
        proxy_chain.push(secret);
    }
    secrets.proxy_chain = proxy_chain;
    if let super::SavedUpstreamProxyPolicy::Custom { proxy } = &connection.upstream_proxy {
        secrets.upstream_proxy = super::vault_codec::extract_inline_proxy_secret(proxy)
            .or_else(|| read_secret(store.read_upstream_proxy_secret(proxy)));
    }
    secrets.proxy_command = connection.proxy_command.as_ref().and_then(|command| {
        command
            .plaintext_command
            .as_ref()
            .map(|secret| secret.expose_secret().to_string())
    });
    Ok(secrets)
}

/// 把受保护存储里的凭据值取成普通字符串。
///
/// 值只在这一刻以明文形态存在，随后进 vault 记录的明文载荷。读失败时
/// 返回 `None`——「读不出值」与「没有值」在迁移结果里表现相同，但不会
/// 伪造出一个空凭据。
fn read_secret(secret: Result<Option<SecretString>>) -> Option<String> {
    secret
        .ok()
        .flatten()
        .map(|secret| secret.expose_secret().to_string())
}

/// 把各类配置里的凭据值从受保护存储取出来，放进对象的明文字段。
///
/// 迁移前各类配置的凭据都在 OS 钥匙串里，对象上只有引用。分区时凭据值
/// 从对象的明文字段读——不先取出来，记录就会写成没有凭据的样子，密码
/// 从有变成无。
///
/// 取不出来的值保持原样（没有明文字段）：那是「读不出值」而不是「没有
/// 值」，迁移后照样读不出，不会伪造出一个空凭据。
fn inline_profile_credentials(
    store: &ConnectionStore,
    data: &ConnectionStoreData,
) -> ConnectionStoreData {
    let mut data = data.clone();

    for profile in &mut data.mosh_profiles {
        profile.auth = inline_auth(store, &profile.auth);
        for hop in &mut profile.proxy_chain {
            hop.auth = inline_auth(store, &hop.auth);
        }
    }

    for profile in &mut data.standalone_sftp_profiles {
        profile.auth = inline_auth(store, &profile.auth);
        for hop in &mut profile.proxy_chain {
            hop.auth = inline_auth(store, &hop.auth);
        }
        profile.upstream_proxy = inline_policy(store, &profile.upstream_proxy);
        profile.proxy_command = inline_proxy_command(store, profile.proxy_command.as_ref());
        if let Some(endpoint) = &mut profile.secondary_endpoint {
            endpoint.auth = inline_auth(store, &endpoint.auth);
            for hop in &mut endpoint.proxy_chain {
                hop.auth = inline_auth(store, &hop.auth);
            }
            endpoint.upstream_proxy = inline_policy(store, &endpoint.upstream_proxy);
            endpoint.proxy_command = inline_proxy_command(store, endpoint.proxy_command.as_ref());
        }
    }

    for profile in &mut data.telnet_profiles {
        profile.upstream_proxy = inline_policy(store, &profile.upstream_proxy);
    }

    for profile in &mut data.ftp_profiles {
        if profile.plaintext_password.is_none()
            && let Some(reference) = profile.password_keychain_id.as_deref()
        {
            profile.plaintext_password = store
                .keychain
                .get_optional(reference)
                .ok()
                .flatten();
        }
        profile.upstream_proxy = inline_policy(store, &profile.upstream_proxy);
    }

    for profile in &mut data.remote_desktop_profiles {
        if profile.plaintext_password.is_none()
            && let Some(reference) = profile.credential_ref.as_deref()
        {
            profile.plaintext_password = store
                .keychain
                .get_optional(reference)
                .ok()
                .flatten();
        }
        profile.upstream_proxy = inline_policy(store, &profile.upstream_proxy);
    }

    for profile in &mut data.plugin_profiles {
        for (field, reference) in &profile.credential_refs {
            let Some(reference) = reference else {
                continue;
            };
            if profile.plaintext_credentials.contains_key(field) {
                continue;
            }
            // 插件凭据可能带换行，取值时要保留原始形态。
            if let Ok(secret) = store.keychain.get_preserving_multiline(reference) {
                profile
                    .plaintext_credentials
                    .insert(field.clone(), secret);
            }
        }
    }

    data
}

/// 取一份 `SavedAuth` 的凭据值放进明文字段。
fn inline_auth(store: &ConnectionStore, auth: &SavedAuth) -> SavedAuth {
    if super::vault_codec::extract_inline_auth_secret(auth).is_some() {
        return auth.clone();
    }
    let Some(secret) = store.read_auth_secret(auth).ok().flatten() else {
        return auth.clone();
    };
    super::vault_credentials::store_auth_secret(
        super::vault_credentials::CredentialPlacement::Inline,
        auth.clone(),
        Some(&secret),
    )
}

/// 取一份上游代理策略的口令放进明文字段。
fn inline_policy(
    store: &ConnectionStore,
    policy: &SavedUpstreamProxyPolicy,
) -> SavedUpstreamProxyPolicy {
    let SavedUpstreamProxyPolicy::Custom { proxy } = policy else {
        return policy.clone();
    };
    if super::vault_codec::extract_inline_proxy_secret(proxy).is_some() {
        return policy.clone();
    }
    let Some(secret) = store.read_upstream_proxy_secret(proxy).ok().flatten() else {
        return policy.clone();
    };
    SavedUpstreamProxyPolicy::Custom {
        proxy: SavedUpstreamProxyConfig {
            auth: super::vault_credentials::store_upstream_proxy_secret(
                super::vault_credentials::CredentialPlacement::Inline,
                proxy.auth.clone(),
                Some(&secret),
            ),
            ..proxy.clone()
        },
    }
}

/// 取一份 ProxyCommand 的文本放进明文字段。
fn inline_proxy_command(
    store: &ConnectionStore,
    command: Option<&SavedProxyCommand>,
) -> Option<SavedProxyCommand> {
    let command = command?;
    if command.plaintext_command.is_some() {
        return Some(command.clone());
    }
    let Some(reference) = command.keychain_id.as_deref() else {
        return Some(command.clone());
    };
    let Ok(Some(secret)) = store.keychain.get_optional(reference) else {
        return Some(command.clone());
    };
    super::vault_credentials::store_proxy_command_secret(
        super::vault_credentials::CredentialPlacement::Inline,
        Some(command.clone()),
        Some(&secret),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use uuid::Uuid;

    use super::*;
    use crate::store::backend_vault::VaultBackend;

    /// 一个只属于本用例的临时目录。
    ///
    /// vault 记录目录按 `data_dir` 分组，目录复用会让用例之间串数据。
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "taim-vault-migration-{name}-{}",
            Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 造一条只有主机名与口令的连接。
    fn sample_connection(id: &str) -> super::super::SavedConnection {
        super::super::SavedConnection {
            id: id.to_string(),
            version: super::super::CONFIG_VERSION,
            name: format!("Host {id}"),
            group: None,
            notes: None,
            host: "192.168.1.2".to_string(),
            port: 22,
            username: "me".to_string(),
            auth: super::super::SavedAuth::Password {
                empty_password: false,
                keychain_id: None,
                plaintext_password: Some(SecretString::from("primary-secret")),
            },
            proxy_chain: Vec::new(),
            upstream_proxy: super::super::SavedUpstreamProxyPolicy::UseGlobal,
            proxy_command: None,
            options: super::super::ConnectionOptions::default(),
            created_at: chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            last_used_at: None,
            updated_at: None,
            color: None,
            icon_background_color: None,
            icon: None,
            tags: Vec::new(),
            post_connect_command: None,
            privilege_credentials: Vec::new(),
        }
    }

    /// 把一份数据写进整文件，装载成 `ConnectionStore`。
    ///
    /// 走整文件而不是 `upsert` 是为了绕开 OS 钥匙串：本用例要验的是合并
    /// 与迁移的先后顺序，不是凭据落到哪里。
    fn store_with_connections(
        path: &PathBuf,
        connections: Vec<super::super::SavedConnection>,
    ) -> ConnectionStore {
        let mut data = ConnectionStoreData::default();
        data.connections = connections;
        std::fs::write(path, serde_json::to_vec(&data).unwrap()).unwrap();
        ConnectionStore::load(path).unwrap()
    }

    #[test]
    fn attaching_the_vault_backend_keeps_the_local_connections() {
        // 门禁未通过时用户可能已经在本地建好连接。解锁挂上 vault 后端
        // 不能让这些连接消失——合并的结果必须是「vault 记录 + 本地数据」，
        // 而不是「vault 记录」把本地数据顶掉。
        let dir = temp_dir("attach-keeps-local");
        let path = dir.join("connections.json");
        let mut store = store_with_connections(&path, vec![sample_connection("conn-1")]);
        let backend = VaultBackend::new(&dir, zeroize::Zeroizing::new([7u8; 32])).unwrap();

        store.set_vault_backend(Some(std::sync::Arc::new(backend))).unwrap();

        assert_eq!(
            store.connections().len(),
            1,
            "挂上 vault 后端不能丢掉本地已有的连接"
        );
        assert_eq!(store.connections()[0].id, "conn-1");
    }

    #[test]
    fn migrating_after_attaching_the_backend_keeps_the_local_connections() {
        // 解锁的完整流程是「挂后端 → 迁移」。迁移读的是挂载之后的内存
        // 数据，所以挂载时丢掉的东西迁移也救不回来。
        let dir = temp_dir("migrate-keeps-local");
        let path = dir.join("connections.json");
        let mut store = store_with_connections(&path, vec![sample_connection("conn-1")]);
        let backend = std::sync::Arc::new(
            VaultBackend::new(&dir, zeroize::Zeroizing::new([9u8; 32])).unwrap(),
        );

        store.set_vault_backend(Some(backend.clone())).unwrap();
        migrate_to_vault(&mut store, &backend).unwrap();

        assert_eq!(
            store.connections().len(),
            1,
            "迁移后本地已有的连接必须还在"
        );
        assert_eq!(store.connections()[0].id, "conn-1");
    }

    /// 迁移必须复用传入的后端实例。
    ///
    /// 拦截的错误：迁移另起一个后端实例替换掉挂载的那个，「记脏」与
    /// 「清脏」就落在两个实例上——本地变更被记在一边、被清在另一边，
    /// 新增的主机永远推不上云。
    #[test]
    fn migrating_keeps_the_same_backend_instance() {
        let dir = temp_dir("migrate-keeps-instance");
        let path = dir.join("connections.json");
        let mut store = store_with_connections(&path, vec![sample_connection("conn-1")]);
        let backend = std::sync::Arc::new(
            VaultBackend::new(&dir, zeroize::Zeroizing::new([9u8; 32])).unwrap(),
        );

        store.set_vault_backend(Some(backend.clone())).unwrap();
        migrate_to_vault(&mut store, &backend).unwrap();

        let attached = store.vault_backend().expect("迁移后仍挂着 vault 后端");
        assert!(
            std::sync::Arc::ptr_eq(&attached, &backend),
            "迁移必须复用同一个后端实例，否则记脏与清脏会落在两边"
        );
    }
}
