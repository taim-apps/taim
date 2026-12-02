//! 加密列的值对象与请求体。
//!
//! 二进制字段一律用 `Vec<u8>` + 显式 Base64 适配,不用 `[u8; N]`:
//! serde 对定长数组的默认编解码是**字节数组**(`[1,2,3]`),而 Java 侧
//! `byte[]` 由 Jackson 序列化成**标准 Base64 字符串**(带填充)。两端格式
//! 不同,必须显式适配。

use base64::Engine;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::status::{VaultOp, VaultStatus};

/// Java 侧 Jackson 对 `byte[]` 的默认序列化是标准 Base64(带 `+` `/` `=`
/// 填充),不是 base64url。Jackson 不产 base64url,两端都用 base64url 会直接
/// 解不开。
fn b64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn b64_decode(text: &str) -> Result<Vec<u8>, base64::DecodeError> {
    base64::engine::general_purpose::STANDARD.decode(text)
}

/// 反序列化方向:Base64 字符串 → 字节。
fn de_b64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
    let text = String::deserialize(deserializer)?;
    b64_decode(&text).map_err(serde::de::Error::custom)
}

/// `Option` 字段的反序列化方向。
///
/// `deserialize_with` 会**接管整个字段**的解析,包括 `Option` 本身:字段缺失时
/// serde 仍然会调用这个函数,此时传入的是 `None`。故这里必须自己处理 `None`,
/// 不能直接复用 `de_b64`。
fn de_b64_opt<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<u8>>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?;
    match text {
        Some(text) => b64_decode(&text)
            .map(Some)
            .map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

/// 序列化方向:字节 → Base64 字符串。
///
/// 请求体与响应体必须同一套编解码:请求侧若用 serde 默认会把 `Vec<u8>`
/// 序列化成字节数组,后端按 Base64 字符串解析必然失败。
fn ser_b64<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&b64_encode(bytes))
}

/// `Option` 字段的序列化方向。
fn ser_b64_opt<S: Serializer>(
    bytes: &Option<Vec<u8>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match bytes {
        Some(bytes) => serializer.serialize_str(&b64_encode(bytes)),
        None => serializer.serialize_none(),
    }
}

/// 请求体:`PUT /app-api/member/vault/credentials`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultCredentialsReq {
    pub op: VaultOp,
    /// 16B,派生 `pwd_key` 用的盐。
    #[serde(serialize_with = "ser_b64", deserialize_with = "de_b64")]
    pub user_salt: Vec<u8>,
    /// 32B X25519 公钥。仅 `initialize_vault` 传。
    #[serde(
        serialize_with = "ser_b64_opt",
        deserialize_with = "de_b64_opt",
        skip_serializing_if = "Option::is_none"
    )]
    pub public_key: Option<Vec<u8>>,
    /// 48B,libsodium secretbox 原始输出 `mac(16) || ct(32)`。
    #[serde(serialize_with = "ser_b64", deserialize_with = "de_b64")]
    pub encrypted_private_key: Vec<u8>,
    /// 24B,与 `encrypted_private_key` 成对。
    #[serde(serialize_with = "ser_b64", deserialize_with = "de_b64")]
    pub nonce: Vec<u8>,
}

/// 响应体:`GET /app-api/member/vault/credentials`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultCredentials {
    #[serde(deserialize_with = "de_b64")]
    pub user_salt: Vec<u8>,
    #[serde(deserialize_with = "de_b64")]
    pub public_key: Vec<u8>,
    #[serde(deserialize_with = "de_b64")]
    pub encrypted_private_key: Vec<u8>,
    #[serde(deserialize_with = "de_b64")]
    pub nonce: Vec<u8>,
    pub vault_version: u32,
}

/// 请求体:`PUT /app-api/member/vault/records/{record_id}`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultRecordReq {
    /// AEAD 密文,`mac(16) || ct`,上限 4096B。
    #[serde(serialize_with = "ser_b64", deserialize_with = "de_b64")]
    pub ciphertext: Vec<u8>,
    /// 24B,与 `ciphertext` 成对。
    #[serde(serialize_with = "ser_b64", deserialize_with = "de_b64")]
    pub nonce: Vec<u8>,
    /// 记录内置版本,由客户端自管;后端只存不校验。
    pub version: u32,
}

/// 响应体:单条加密记录。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultRecord {
    pub record_id: String,
    #[serde(deserialize_with = "de_b64")]
    pub ciphertext: Vec<u8>,
    #[serde(deserialize_with = "de_b64")]
    pub nonce: Vec<u8>,
    pub version: u32,
    /// 写完后的 vault 版本号,客户端据此构造下一次写请求的 `If-Match`。
    pub vault_version: u32,
}

/// 响应体:只带版本号的写结果。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VaultVersion {
    pub vault_version: u32,
}

/// 请求体:`DELETE /app-api/member/vault/credentials`。
///
/// 只带确认短语：重置不传任何密钥材料——服务端要删的就是那些材料。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultResetReq {
    /// 用户手打的确认短语。协议字面量，不随界面语言变化。
    pub confirmation: String,
}

/// 响应体:`GET /app-api/member/auth/vault-status`。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VaultStatusResp {
    pub vault_status: VaultStatus,
    pub vault_version: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_request_encodes_binary_fields_as_standard_base64() {
        let req = VaultCredentialsReq {
            op: VaultOp::InitializeVault,
            user_salt: vec![0u8; 16],
            public_key: Some(vec![1u8; 32]),
            encrypted_private_key: vec![2u8; 48],
            nonce: vec![3u8; 24],
        };
        let value = serde_json::to_value(&req).unwrap();

        // 断言具体字符串,不能只断言"能解出来":字节数组与 Base64 都能解回
        // 同样的字节,只有比对字面量才能区分实现走的是哪条路。
        assert_eq!(
            value["user_salt"],
            serde_json::Value::String(b64_encode(&[0u8; 16]))
        );
        assert_eq!(
            value["encrypted_private_key"],
            serde_json::Value::String(b64_encode(&[2u8; 48]))
        );
        assert_eq!(
            value["nonce"],
            serde_json::Value::String(b64_encode(&[3u8; 24]))
        );
        // 32B 的 0x01 字节的标准 Base64 一定含 `+` / `/` / `=`。
        let encoded = value["public_key"].as_str().unwrap();
        assert!(encoded.ends_with('='), "带填充的标准 Base64,实际: {encoded}");
        assert!(!encoded.contains('-') && !encoded.contains('_'));
    }

    #[test]
    fn change_password_request_omits_public_key() {
        let req = VaultCredentialsReq {
            op: VaultOp::ChangePassword,
            user_salt: vec![0u8; 16],
            public_key: None,
            encrypted_private_key: vec![2u8; 48],
            nonce: vec![3u8; 24],
        };
        let value = serde_json::to_value(&req).unwrap();
        assert!(
            value.get("public_key").is_none(),
            "改密请求体不含 public_key,实际: {value}"
        );
    }

    #[test]
    fn credentials_response_decodes_base64_into_bytes() {
        let raw = serde_json::json!({
            "user_salt": b64_encode(&[7u8; 16]),
            "public_key": b64_encode(&[8u8; 32]),
            "encrypted_private_key": b64_encode(&[9u8; 48]),
            "nonce": b64_encode(&[10u8; 24]),
            "vault_version": 3,
        });
        let parsed: VaultCredentials = serde_json::from_value(raw).unwrap();
        assert_eq!(parsed.user_salt, vec![7u8; 16]);
        assert_eq!(parsed.public_key, vec![8u8; 32]);
        assert_eq!(parsed.encrypted_private_key, vec![9u8; 48]);
        assert_eq!(parsed.nonce, vec![10u8; 24]);
        assert_eq!(parsed.vault_version, 3);
    }

    #[test]
    fn record_response_decodes_ciphertext_and_carries_vault_version() {
        let raw = serde_json::json!({
            "record_id": "r1",
            "ciphertext": b64_encode(&[1u8; 32]),
            "nonce": b64_encode(&[2u8; 24]),
            "version": 5,
            "vault_version": 9,
        });
        let parsed: VaultRecord = serde_json::from_value(raw).unwrap();
        assert_eq!(parsed.record_id, "r1");
        assert_eq!(parsed.ciphertext, vec![1u8; 32]);
        assert_eq!(parsed.nonce, vec![2u8; 24]);
        assert_eq!(parsed.version, 5);
        assert_eq!(parsed.vault_version, 9);
    }

    /// 记录列表的响应里每条记录都必须带整数形态的 vault 版本号。
    ///
    /// <p>服务端把该字段声明成可空的 `Integer`，漏填时序列化成
    /// `"vault_version": null`。这里把它声明成非空整数，整个列表会因此
    /// 反序列化失败——一次同步都发不出去，本地新增的记录永远传不上云。
    ///
    /// <p>因此这里断言的是"缺了或为 null 时必须解析失败"：把字段改成
    /// `Option` 看起来更宽容，实际会让服务端的漏填静默通过，客户端拿着
    /// 版本号 0 去写，云端每次都判版本冲突。
    #[test]
    fn a_record_list_with_a_missing_vault_version_fails_to_parse() {
        let raw = serde_json::json!([{
            "record_id": "r1",
            "ciphertext": b64_encode(&[1u8; 32]),
            "nonce": b64_encode(&[2u8; 24]),
            "version": 5,
            "vault_version": null,
        }]);

        let parsed = serde_json::from_value::<Vec<VaultRecord>>(raw);
        assert!(
            parsed.is_err(),
            "vault_version 为 null 时必须解析失败,不能让列表带着空版本号进入同步"
        );
    }

    #[test]
    fn status_response_reads_the_snake_case_status_literal() {
        let raw = serde_json::json!({"vault_status": "not_initialized", "vault_version": 0});
        let parsed: VaultStatusResp = serde_json::from_value(raw).unwrap();
        assert_eq!(parsed.vault_status, VaultStatus::NotInitialized);
        assert_eq!(parsed.vault_version, 0);
    }

    #[test]
    fn invalid_base64_is_rejected_rather_than_silently_accepted() {
        let raw = serde_json::json!({
            "user_salt": "not base64!!",
            "public_key": b64_encode(&[8u8; 32]),
            "encrypted_private_key": b64_encode(&[9u8; 48]),
            "nonce": b64_encode(&[10u8; 24]),
            "vault_version": 1,
        });
        let parsed = serde_json::from_value::<VaultCredentials>(raw);
        assert!(parsed.is_err(), "非法 Base64 必须报错,不能静默取到空字节");
    }
}
