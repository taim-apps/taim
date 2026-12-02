// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! vault 记录明文与领域类型之间的编解码。
//!
//! 每种业务对象在 vault 记录里有自己的明文形状：主机记录带密码与代理链
//! 凭据，TOTP 记录带种子，SSH 密钥记录带私钥，提权凭据记录带口令。
//! 这一层负责两种转换：
//!
//! - **落盘形态 → 领域类型**：从钥匙串引用形态还原成带明文凭据的形态。
//! - **领域类型 → 落盘形态**：把明文凭据收回，引用字段置空。
//!
//! 两种形态的差别只有凭据的存放位置：落盘形态里凭据值在受保护存储中，
//! 领域形态里凭据值直接随对象携带。vault 明文对应**领域形态**——
//! 密文里带着凭据值本身，不需要再引用外部存储。
//!
//! 覆盖范围对齐 Cloud Sync 的既有覆盖面：原先留在整文件的各类 profile
//! 各自成一条记录，逐类型的划分见
//! `taim-doc/鉴权和用户数据加密/端到端加密/detail/解锁与记录粒度.md §4`。

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::vault_record::VaultRecordKind;

/// 主机记录在 vault 里的明文形状。
///
/// 它是 `SavedConnection` 加上凭据值：落盘形态的 `SavedConnection` 只有
/// 钥匙串引用，明文形态要把引用换成值。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectionRecordValue {
    /// 连接元数据。凭据引用字段已被清空。
    pub connection: serde_json::Value,
    /// 主认证凭据。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_secret: Option<String>,
    /// 代理链逐跳凭据，与 `connection.proxy_chain` 一一对应。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proxy_chain_secrets: Vec<Option<String>>,
    /// 上游代理凭据。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_proxy_secret: Option<String>,
    /// ProxyCommand 文本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_command: Option<String>,
}

/// TOTP 记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TotpRecordValue {
    /// 凭据元数据。
    pub credential: serde_json::Value,
    /// TOTP 种子。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

/// 托管 SSH 密钥记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManagedKeyRecordValue {
    /// 密钥元数据。
    pub metadata: serde_json::Value,
    /// 私钥材料。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_key: Option<String>,
}

/// 提权凭据记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrivilegeCredentialRecordValue {
    /// 凭据元数据。
    pub credential: serde_json::Value,
    /// 提权口令。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

/// 本地终端配置记录在 vault 里的明文形状。
///
/// 本机状态（`last_used_at`、`pre_connect_command`）留在整文件，不进记录。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocalTerminalRecordValue {
    /// 配置元数据。本机状态字段已被清空。
    pub profile: serde_json::Value,
}

/// 串口配置记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SerialRecordValue {
    /// 配置元数据。本机状态字段已被清空。
    pub profile: serde_json::Value,
}

/// 容器配置记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContainerRecordValue {
    /// 配置元数据。本机状态字段已被清空。
    pub profile: serde_json::Value,
}

/// BLE 配置记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BleRecordValue {
    /// 配置元数据。本机状态字段已被清空。
    pub profile: serde_json::Value,
}

/// Telnet 配置记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TelnetRecordValue {
    /// 配置元数据。本机状态字段已被清空。
    pub profile: serde_json::Value,
    /// 上游代理口令。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_proxy_secret: Option<String>,
}

/// Mosh 配置记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MoshRecordValue {
    /// 配置元数据。凭据引用字段已被清空。
    pub profile: serde_json::Value,
    /// 主认证凭据。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_secret: Option<String>,
    /// 代理链逐跳凭据，与 `profile.proxy_chain` 一一对应。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proxy_chain_secrets: Vec<Option<String>>,
}

/// 独立 SFTP 端点的凭据。
///
/// 端点自带认证、代理链、上游代理与 ProxyCommand，四处凭据各占一个槽位。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StandaloneSftpEndpointSecrets {
    /// 主认证凭据。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
    /// 代理链逐跳凭据。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proxy_chain: Vec<Option<String>>,
    /// 上游代理口令。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_proxy: Option<String>,
    /// ProxyCommand 文本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_command: Option<String>,
}

/// 独立 SFTP 配置记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StandaloneSftpRecordValue {
    /// 配置元数据。凭据引用字段已被清空。
    pub profile: serde_json::Value,
    /// 主端点的凭据。
    #[serde(default, skip_serializing_if = "StandaloneSftpEndpointSecrets::is_empty")]
    pub secrets: StandaloneSftpEndpointSecrets,
    /// 次端点的凭据，次端点不存在时为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_secrets: Option<StandaloneSftpEndpointSecrets>,
}

impl StandaloneSftpEndpointSecrets {
    /// 这组凭据是否一个都没有。
    fn is_empty(&self) -> bool {
        self.auth.is_none()
            && self.proxy_chain.iter().all(Option::is_none)
            && self.upstream_proxy.is_none()
            && self.proxy_command.is_none()
    }
}

/// FTP 配置记录在 vault 里的明文形状。
///
/// FTP 的口令在 vault 模式下随记录走，与主机密码同一套落点：记录里带值，
/// `password_keychain_id` 引用清空。引用指向本机受保护存储，搬过去没有意义。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FtpRecordValue {
    /// 配置元数据。凭据引用字段已被清空。
    pub profile: serde_json::Value,
    /// FTP 口令。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
    /// 上游代理口令。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_proxy_secret: Option<String>,
}

/// 远程桌面配置记录在 vault 里的明文形状。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RemoteDesktopRecordValue {
    /// 配置元数据。凭据引用字段已被清空。
    pub profile: serde_json::Value,
    /// 桌面口令。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
    /// 上游代理口令。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_proxy_secret: Option<String>,
}

/// 插件连接配置记录在 vault 里的明文形状。
///
/// 插件凭据是「配置项 ↔ 凭据」的一一映射，映射形状与
/// `PluginConnectionProfile::credential_refs` 一致，只是值从钥匙串换到
/// 记录明文。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PluginRecordValue {
    /// 配置元数据。凭据引用字段已被清空。
    pub profile: serde_json::Value,
    /// 凭据值，键是配置项名。
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub credentials: std::collections::BTreeMap<String, String>,
}

/// 把明文形状编码成载荷值。
pub fn encode_payload(
    kind: VaultRecordKind,
    value: serde_json::Value,
) -> Result<serde_json::Value> {
    match kind {
        VaultRecordKind::Connection => {
            serde_json::from_value::<ConnectionRecordValue>(value.clone())
                .context("failed to encode connection vault record")?;
        }
        VaultRecordKind::Totp => {
            serde_json::from_value::<TotpRecordValue>(value.clone())
                .context("failed to encode TOTP vault record")?;
        }
        VaultRecordKind::ManagedKey => {
            serde_json::from_value::<ManagedKeyRecordValue>(value.clone())
                .context("failed to encode managed SSH key vault record")?;
        }
        VaultRecordKind::PrivilegeCredential => {
            serde_json::from_value::<PrivilegeCredentialRecordValue>(value.clone())
                .context("failed to encode privilege credential vault record")?;
        }
        VaultRecordKind::LocalTerminal => {
            serde_json::from_value::<LocalTerminalRecordValue>(value.clone())
                .context("failed to encode local terminal vault record")?;
        }
        VaultRecordKind::Serial => {
            serde_json::from_value::<SerialRecordValue>(value.clone())
                .context("failed to encode serial vault record")?;
        }
        VaultRecordKind::Container => {
            serde_json::from_value::<ContainerRecordValue>(value.clone())
                .context("failed to encode container vault record")?;
        }
        VaultRecordKind::Ble => {
            serde_json::from_value::<BleRecordValue>(value.clone())
                .context("failed to encode BLE vault record")?;
        }
        VaultRecordKind::Telnet => {
            serde_json::from_value::<TelnetRecordValue>(value.clone())
                .context("failed to encode telnet vault record")?;
        }
        VaultRecordKind::Mosh => {
            serde_json::from_value::<MoshRecordValue>(value.clone())
                .context("failed to encode Mosh vault record")?;
        }
        VaultRecordKind::StandaloneSftp => {
            serde_json::from_value::<StandaloneSftpRecordValue>(value.clone())
                .context("failed to encode standalone SFTP vault record")?;
        }
        VaultRecordKind::Ftp => {
            serde_json::from_value::<FtpRecordValue>(value.clone())
                .context("failed to encode FTP vault record")?;
        }
        VaultRecordKind::RemoteDesktop => {
            serde_json::from_value::<RemoteDesktopRecordValue>(value.clone())
                .context("failed to encode remote desktop vault record")?;
        }
        VaultRecordKind::Plugin => {
            serde_json::from_value::<PluginRecordValue>(value.clone())
                .context("failed to encode plugin connection vault record")?;
        }
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_payload_round_trips() {
        let value = serde_json::json!({
            "connection": {"id": "c1", "name": "prod"},
            "auth_secret": "hunter2",
            "proxy_chain_secrets": [null, "hop-secret"],
            "upstream_proxy_secret": "proxy-secret",
            "proxy_command": "ssh -W %h:%p jump",
        });
        let encoded = encode_payload(VaultRecordKind::Connection, value).unwrap();
        assert_eq!(encoded["auth_secret"], serde_json::json!("hunter2"));
        let decoded: ConnectionRecordValue =
            serde_json::from_value(encoded).expect("connection payload decodes back");
        assert_eq!(
            decoded.proxy_chain_secrets[1],
            Some("hop-secret".to_string())
        );
    }

    #[test]
    fn a_payload_of_the_wrong_shape_is_rejected() {
        // 形状不匹配必须报错：静默接受会让错乱的记录被当成有效数据读入。
        let value = serde_json::json!({"unexpected": true});
        assert!(encode_payload(VaultRecordKind::Connection, value).is_err());
    }

    #[test]
    fn a_totp_payload_keeps_its_seed() {
        let value = serde_json::json!({
            "credential": {"id": "t1"},
            "secret": "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
        });
        let encoded = encode_payload(VaultRecordKind::Totp, value).unwrap();
        assert_eq!(
            encoded["secret"],
            serde_json::json!("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")
        );
    }

    #[test]
    fn an_absent_secret_stays_absent() {
        // 没有凭据是合法状态：主机可以不保存密码。
        let value = serde_json::json!({"credential": {"id": "t1"}});
        let encoded = encode_payload(VaultRecordKind::Totp, value).unwrap();
        assert!(encoded.get("secret").is_none());
    }
}
