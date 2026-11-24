// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 领域数据与 vault 记录之间的转换。
//!
//! 领域类型（`SavedConnection` / `TotpCredential` / `ManagedSshKey` /
//! `SavedPrivilegeCredential`）在**落盘形态**下只带钥匙串引用，凭据值在
//! 受保护存储里；在**明文形态**下凭据值直接随对象携带。
//!
//! vault 记录用的是明文形态——密文里带着凭据值本身，因此不需要再引用
//! 外部存储。这一层负责两种形态之间的来回转换：
//!
//! - **领域 → 记录**：凭据值从对象的 `plaintext_*` 字段抽出来，放进记录
//!   的独立秘密字段；引用字段清空。
//! - **记录 → 领域**：凭据值从记录的秘密字段放回对象的 `plaintext_*` 字段。
//!
//! 引用字段清空是必须的：它们指向钥匙串，而 vault 模式下凭据不再存进
//! 钥匙串。留着引用会让读取路径去钥匙串找一条根本不存在的东西。
//!
//! **提权凭据不嵌在连接记录里**。它们是独立的记录种类——同一条提权
//! 凭据的编号只在它的作用域内唯一，而作用域有三种（连接自带、SSH 通用、
//! 本地 shell）。嵌进连接记录会让「SSH 通用作用域」的提权凭据无处安放。

use anyhow::{Context, Result};

use super::vault_payload::{
    ConnectionRecordValue, ManagedKeyRecordValue, PrivilegeCredentialRecordValue,
    TotpRecordValue, encode_payload,
};
use super::vault_record::{
    VaultRecordEntry, VaultRecordKind, VaultRecordPayload, vault_record_id,
};
use super::{
    ManagedSshKey, SavedAuth, SavedConnection, SavedPrivilegeCredential, SavedProxyCommand,
    SavedUpstreamProxyAuth, SavedUpstreamProxyConfig, SavedUpstreamProxyPolicy,
};
use crate::totp::TotpCredential;

/// 主认证凭据的值。
///
/// 密码与私钥口令是同一个槽位的两种取值，用一个结构体承载是为了让
/// 「这个槽位有值」这件事只有一个来源。
#[derive(Clone, Debug, Default)]
struct AuthSecret {
    value: Option<String>,
}

/// 抽出一份 `SavedAuth` 的凭据值，并把引用字段清空。
fn extract_auth_secret(auth: &SavedAuth) -> (SavedAuth, AuthSecret) {    match auth {
        SavedAuth::Password {
            empty_password,
            keychain_id: _,
            plaintext_password,
        } => (
            SavedAuth::Password {
                empty_password: *empty_password,
                keychain_id: None,
                plaintext_password: None,
            },
            AuthSecret {
                value: plaintext_password
                    .as_ref()
                    .map(|secret| secret.expose_secret().to_string()),
            },
        ),
        SavedAuth::Key {
            key_path,
            has_passphrase,
            passphrase_keychain_id: _,
            plaintext_passphrase,
        } => (
            SavedAuth::Key {
                key_path: key_path.clone(),
                has_passphrase: *has_passphrase,
                passphrase_keychain_id: None,
                plaintext_passphrase: None,
            },
            AuthSecret {
                value: plaintext_passphrase
                    .as_ref()
                    .map(|secret| secret.expose_secret().to_string()),
            },
        ),
        SavedAuth::Certificate {
            key_path,
            cert_path,
            has_passphrase,
            passphrase_keychain_id: _,
            plaintext_passphrase,
        } => (
            SavedAuth::Certificate {
                key_path: key_path.clone(),
                cert_path: cert_path.clone(),
                has_passphrase: *has_passphrase,
                passphrase_keychain_id: None,
                plaintext_passphrase: None,
            },
            AuthSecret {
                value: plaintext_passphrase
                    .as_ref()
                    .map(|secret| secret.expose_secret().to_string()),
            },
        ),
        SavedAuth::ManagedKey {
            key_id,
            passphrase_keychain_id: _,
            plaintext_passphrase,
        } => (
            SavedAuth::ManagedKey {
                key_id: key_id.clone(),
                passphrase_keychain_id: None,
                plaintext_passphrase: None,
            },
            AuthSecret {
                value: plaintext_passphrase
                    .as_ref()
                    .map(|secret| secret.expose_secret().to_string()),
            },
        ),
        SavedAuth::KerberosPreferred {
            server_identity,
            delegate_credentials,
            fallback,
        } => {
            let (fallback, secret) = extract_auth_secret(fallback);
            (
                SavedAuth::KerberosPreferred {
                    server_identity: server_identity.clone(),
                    delegate_credentials: *delegate_credentials,
                    fallback: Box::new(fallback),
                },
                secret,
            )
        }
        other => (other.clone(), AuthSecret::default()),
    }
}

/// 把凭据值放回 `SavedAuth`。
fn restore_auth_secret(auth: &SavedAuth, secret: &AuthSecret) -> SavedAuth {
    match auth {
        SavedAuth::Password {
            empty_password,
            keychain_id,
            ..
        } => SavedAuth::Password {
            empty_password: *empty_password,
            keychain_id: keychain_id.clone(),
            plaintext_password: secret.value.clone().map(crate::SecretString::from),
        },
        SavedAuth::Key {
            key_path,
            has_passphrase,
            passphrase_keychain_id,
            ..
        } => SavedAuth::Key {
            key_path: key_path.clone(),
            has_passphrase: *has_passphrase,
            passphrase_keychain_id: passphrase_keychain_id.clone(),
            plaintext_passphrase: secret.value.clone().map(crate::SecretString::from),
        },
        SavedAuth::Certificate {
            key_path,
            cert_path,
            has_passphrase,
            passphrase_keychain_id,
            ..
        } => SavedAuth::Certificate {
            key_path: key_path.clone(),
            cert_path: cert_path.clone(),
            has_passphrase: *has_passphrase,
            passphrase_keychain_id: passphrase_keychain_id.clone(),
            plaintext_passphrase: secret.value.clone().map(crate::SecretString::from),
        },
        SavedAuth::ManagedKey {
            key_id,
            passphrase_keychain_id,
            ..
        } => SavedAuth::ManagedKey {
            key_id: key_id.clone(),
            passphrase_keychain_id: passphrase_keychain_id.clone(),
            plaintext_passphrase: secret.value.clone().map(crate::SecretString::from),
        },
        SavedAuth::KerberosPreferred {
            server_identity,
            delegate_credentials,
            fallback,
        } => SavedAuth::KerberosPreferred {
            server_identity: server_identity.clone(),
            delegate_credentials: *delegate_credentials,
            fallback: Box::new(restore_auth_secret(fallback, secret)),
        },
        other => other.clone(),
    }
}

/// 把凭据值合回 `SavedAuth`。
///
/// 与 [`restore_auth_secret`] 的区别：这里保留对象里已有的引用字段，
/// 只把值放回 `plaintext_*`。合并路径上引用字段本就是空的，两种写法
/// 等价；分开是为了让「从记录还原」与「把值贴回对象」两种意图各自清楚。
pub fn apply_auth_secret(auth: &SavedAuth, secret: Option<&String>) -> SavedAuth {
    restore_auth_secret(auth, &AuthSecret { value: secret.cloned() })
}

/// 取一份 `SavedAuth` 自带的明文凭据值。
///
/// vault 模式下凭据值就在对象上，不需要再去受保护存储取。
pub fn extract_inline_auth_secret(auth: &SavedAuth) -> Option<String> {
    match auth.conventional_fallback() {
        SavedAuth::Password {
            plaintext_password, ..
        } => plaintext_password
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        SavedAuth::Key {
            plaintext_passphrase, ..
        }
        | SavedAuth::Certificate {
            plaintext_passphrase, ..
        }
        | SavedAuth::ManagedKey {
            plaintext_passphrase, ..
        } => plaintext_passphrase
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        _ => None,
    }
}

/// 取上游代理配置自带的明文凭据值。
pub fn extract_inline_proxy_secret(proxy: &SavedUpstreamProxyConfig) -> Option<String> {
    match &proxy.auth {
        SavedUpstreamProxyAuth::Password {
            plaintext_password, ..
        } => plaintext_password
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        SavedUpstreamProxyAuth::None => None,
    }
}

/// 抽上游代理凭据。
fn extract_proxy_secret(
    proxy: &SavedUpstreamProxyConfig,
) -> (SavedUpstreamProxyConfig, Option<String>) {
    match &proxy.auth {
        SavedUpstreamProxyAuth::Password {
            username,
            keychain_id: _,
            plaintext_password,
        } => (
            SavedUpstreamProxyConfig {
                protocol: proxy.protocol,
                host: proxy.host.clone(),
                port: proxy.port,
                auth: SavedUpstreamProxyAuth::Password {
                    username: username.clone(),
                    keychain_id: None,
                    plaintext_password: None,
                },
                remote_dns: proxy.remote_dns,
                no_proxy: proxy.no_proxy.clone(),
            },
            plaintext_password
                .as_ref()
                .map(|secret| secret.expose_secret().to_string()),
        ),
        SavedUpstreamProxyAuth::None => (proxy.clone(), None),
    }
}

/// 把凭据值合回上游代理配置。
pub fn apply_proxy_secret(
    proxy: &SavedUpstreamProxyConfig,
    secret: Option<&String>,
) -> SavedUpstreamProxyConfig {
    match &proxy.auth {
        SavedUpstreamProxyAuth::Password {
            username,
            keychain_id,
            ..
        } => SavedUpstreamProxyConfig {
            protocol: proxy.protocol,
            host: proxy.host.clone(),
            port: proxy.port,
            auth: SavedUpstreamProxyAuth::Password {
                username: username.clone(),
                keychain_id: keychain_id.clone(),
                plaintext_password: secret.cloned().map(crate::SecretString::from),
            },
            remote_dns: proxy.remote_dns,
            no_proxy: proxy.no_proxy.clone(),
        },
        SavedUpstreamProxyAuth::None => proxy.clone(),
    }
}

/// 把一条连接转成 vault 记录。
///
/// 连接自带的提权凭据**不进这条记录**——它们是独立的记录种类。
pub fn connection_to_record(connection: &SavedConnection) -> Result<VaultRecordEntry> {
    let (auth, auth_secret) = extract_auth_secret(&connection.auth);
    let mut proxy_chain = Vec::with_capacity(connection.proxy_chain.len());
    let mut proxy_chain_secrets = Vec::with_capacity(connection.proxy_chain.len());
    for hop in &connection.proxy_chain {
        let (hop_auth, hop_secret) = extract_auth_secret(&hop.auth);
        // 整体复制后再换认证方式：手工逐字段重建会在类型新增字段时静默丢数据。
        let mut hop = hop.clone();
        hop.auth = hop_auth;
        proxy_chain.push(hop);
        proxy_chain_secrets.push(hop_secret.value);
    }
    let (upstream_proxy, upstream_proxy_secret) = match &connection.upstream_proxy {
        SavedUpstreamProxyPolicy::Custom { proxy } => {
            let (proxy, secret) = extract_proxy_secret(proxy);
            (SavedUpstreamProxyPolicy::Custom { proxy }, secret)
        }
        other => (other.clone(), None),
    };
    let proxy_command = connection.proxy_command.as_ref().and_then(|command| {
        command
            .plaintext_command
            .as_ref()
            .map(|secret| secret.expose_secret().to_string())
    });
    let metadata = SavedConnection {
        auth,
        proxy_chain,
        upstream_proxy,
        proxy_command: connection.proxy_command.as_ref().map(|_command| SavedProxyCommand {
            keychain_id: None,
            plaintext_command: None,
        }),
        privilege_credentials: Vec::new(),
        ..connection.clone()
    };
    let value = encode_payload(
        VaultRecordKind::Connection,
        serde_json::to_value(ConnectionRecordValue {
            connection: serde_json::to_value(&metadata)
                .context("failed to serialize connection record metadata")?,
            auth_secret: auth_secret.value,
            proxy_chain_secrets,
            upstream_proxy_secret,
            proxy_command,
        })
        .context("failed to serialize connection record value")?,
    )?;
    let record_id = vault_record_id(VaultRecordKind::Connection, &connection.id)?;
    Ok(VaultRecordEntry {
        record_id,
        kind: VaultRecordKind::Connection,
        entity_id: connection.id.clone(),
        record_version: connection.version,
        value,
    })
}

/// 把一条 vault 记录还原成连接。
pub fn record_to_connection(entry: &VaultRecordEntry) -> Result<SavedConnection> {
    let value: ConnectionRecordValue = serde_json::from_value(entry.value.clone())
        .context("failed to decode connection vault record")?;
    let mut connection: SavedConnection = serde_json::from_value(value.connection)
        .context("failed to decode connection metadata")?;
    connection.auth = restore_auth_secret(
        &connection.auth,
        &AuthSecret {
            value: value.auth_secret.clone(),
        },
    );
    for (hop, secret) in connection.proxy_chain.iter_mut().zip(value.proxy_chain_secrets.iter()) {
        hop.auth = restore_auth_secret(&hop.auth, &AuthSecret { value: secret.clone() });
    }
    if let SavedUpstreamProxyPolicy::Custom { proxy } = &mut connection.upstream_proxy {
        *proxy = apply_proxy_secret(proxy, value.upstream_proxy_secret.as_ref());
    }
    if let Some(command) = value.proxy_command {
        connection.proxy_command = Some(SavedProxyCommand {
            keychain_id: None,
            plaintext_command: Some(crate::SecretString::from(command)),
        });
    }
    Ok(connection)
}

/// 把一条 TOTP 凭据转成 vault 记录。
pub fn totp_to_record(
    credential: &TotpCredential,
    secret: Option<&str>,
) -> Result<VaultRecordEntry> {
    let metadata = TotpCredential {
        secret_reference: String::new(),
        plaintext_secret: None,
        ..credential.clone()
    };
    let value = encode_payload(
        VaultRecordKind::Totp,
        serde_json::to_value(TotpRecordValue {
            credential: serde_json::to_value(&metadata)
                .context("failed to serialize TOTP record metadata")?,
            secret: secret.map(ToOwned::to_owned),
        })
        .context("failed to serialize TOTP record value")?,
    )?;
    let record_id = vault_record_id(VaultRecordKind::Totp, &credential.id)?;
    Ok(VaultRecordEntry {
        record_id,
        kind: VaultRecordKind::Totp,
        entity_id: credential.id.clone(),
        record_version: 1,
        value,
    })
}

/// 把一条 vault 记录还原成 TOTP 凭据。
pub fn record_to_totp(entry: &VaultRecordEntry) -> Result<(TotpCredential, Option<String>)> {
    let value: TotpRecordValue = serde_json::from_value(entry.value.clone())
        .context("failed to decode TOTP vault record")?;
    let credential: TotpCredential = serde_json::from_value(value.credential)
        .context("failed to decode TOTP metadata")?;
    Ok((credential, value.secret))
}

/// 把一条托管 SSH 密钥转成 vault 记录。
pub fn managed_key_to_record(
    metadata: &ManagedSshKey,
    private_key: Option<&str>,
) -> Result<VaultRecordEntry> {
    let metadata = ManagedSshKey {
        secret_id: String::new(),
        plaintext_private_key: None,
        ..metadata.clone()
    };
    let value = encode_payload(
        VaultRecordKind::ManagedKey,
        serde_json::to_value(ManagedKeyRecordValue {
            metadata: serde_json::to_value(&metadata)
                .context("failed to serialize managed key record metadata")?,
            private_key: private_key.map(ToOwned::to_owned),
        })
        .context("failed to serialize managed key record value")?,
    )?;
    let record_id = vault_record_id(VaultRecordKind::ManagedKey, &metadata.id)?;
    Ok(VaultRecordEntry {
        record_id,
        kind: VaultRecordKind::ManagedKey,
        entity_id: metadata.id,
        record_version: 1,
        value,
    })
}

/// 把一条 vault 记录还原成托管 SSH 密钥。
pub fn record_to_managed_key(
    entry: &VaultRecordEntry,
) -> Result<(ManagedSshKey, Option<String>)> {
    let value: ManagedKeyRecordValue = serde_json::from_value(entry.value.clone())
        .context("failed to decode managed SSH key vault record")?;
    let metadata: ManagedSshKey = serde_json::from_value(value.metadata)
        .context("failed to decode managed SSH key metadata")?;
    Ok((metadata, value.private_key))
}

/// 把一条提权凭据转成 vault 记录。
pub fn privilege_credential_to_record(
    credential: &SavedPrivilegeCredential,
    secret: Option<&str>,
) -> Result<VaultRecordEntry> {
    let metadata = SavedPrivilegeCredential {
        keychain_id: None,
        plaintext_secret: None,
        ..credential.clone()
    };
    let value = encode_payload(
        VaultRecordKind::PrivilegeCredential,
        serde_json::to_value(PrivilegeCredentialRecordValue {
            credential: serde_json::to_value(&metadata)
                .context("failed to serialize privilege credential record metadata")?,
            secret: secret.map(ToOwned::to_owned),
        })
        .context("failed to serialize privilege credential record value")?,
    )?;
    // 提权凭据的业务标识是「作用域 + 凭据编号」：同一条凭据在不同作用域
    // 下是不同的对象，作用域参与标识才不会互相覆盖。
    let entity_id = super::vault_partition::privilege_entity_id(
        &credential.connection_id,
        &credential.id,
    );
    let record_id = vault_record_id(VaultRecordKind::PrivilegeCredential, &entity_id)?;
    Ok(VaultRecordEntry {
        record_id,
        kind: VaultRecordKind::PrivilegeCredential,
        entity_id,
        record_version: 1,
        value,
    })
}

/// 把一条 vault 记录还原成提权凭据。
pub fn record_to_privilege_credential(
    entry: &VaultRecordEntry,
) -> Result<(SavedPrivilegeCredential, Option<String>)> {
    let value: PrivilegeCredentialRecordValue = serde_json::from_value(entry.value.clone())
        .context("failed to decode privilege credential vault record")?;
    let credential: SavedPrivilegeCredential = serde_json::from_value(value.credential)
        .context("failed to decode privilege credential metadata")?;
    Ok((credential, value.secret))
}

/// 收集一条记录的载荷，供写入路径复用。
pub fn entry_to_payload(entry: &VaultRecordEntry) -> VaultRecordPayload {
    VaultRecordPayload::new(entry.kind, &entry.entity_id, entry.value.clone())
}
