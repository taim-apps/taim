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
