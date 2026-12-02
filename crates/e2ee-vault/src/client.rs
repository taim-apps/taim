//! 加密列的 6 个 HTTP 端点。
//!
//! 鉴权头不需要自己拼:`handle_api_client::ApiClient` 已通过
//! `TenantHeaderMiddleware` 附加 `tenant-id`、通过 `AuthHeaderMiddleware`
//! 附加 `Authorization: Bearer <token>`。
//!
//! `If-Match` 头是**裸整数**(如 `If-Match: 7`),不加引号:这是本方案
//! 自定义的简化格式,客户端与服务端必须一致。

use handle_api_client::ApiClient;
// `reqwest` 的 `HeaderMap` 就是 `http::HeaderMap`,直接用 `http` 依赖,
// 免得为一个头类型把完整的 reqwest 拉进本 crate。
use http::header::{HeaderMap, HeaderValue, IF_MATCH};

use crate::config::VaultConfig;
use crate::error::VaultError;
use crate::crypto::{
    ENCRYPTED_PRIVATE_KEY_LEN, NONCE_LEN, PUBLIC_KEY_LEN, USER_SALT_LEN,
};
use crate::status::VaultOp;
use crate::types::{
    VaultCredentials, VaultCredentialsReq, VaultRecord, VaultRecordReq, VaultResetReq,
    VaultStatusResp, VaultVersion,
};

/// 加密列端点客户端。
///
/// 客户端与配置一起持有:URL 从配置派生,配置在进程内是固定的一份部署
/// 配置,故克隆成本可以忽略。
pub struct VaultClient {
    http: ApiClient,
    config: VaultConfig,
}

impl VaultClient {
    pub fn new(http: ApiClient, config: VaultConfig) -> Self {
        Self { http, config }
    }

    /// `GET /app-api/member/auth/vault-status`
    pub async fn get_vault_status(&self) -> Result<VaultStatusResp, VaultError> {
        self.http
            .get_json_with_decode_without_body_logging::<VaultStatusResp>(
                &self.config.vault_status_url(),
                None,
                "get_vault_status",
            )
            .await
            .map_err(Into::into)
    }

    /// `GET /app-api/member/vault/credentials`
    ///
    /// 读端点**不带** `If-Match`:客户端手里的版本本来就可能旧,读操作应当
    /// 能读到最新。
    ///
    /// 响应体含 `user_salt` / `encrypted_private_key`,故走不打印响应体的变体。
    pub async fn get_credentials(&self) -> Result<VaultCredentials, VaultError> {
        self.http
            .get_json_with_decode_without_body_logging::<VaultCredentials>(
                &self.config.vault_credentials_url(),
                None,
                "get_credentials",
            )
            .await
            .map_err(Into::into)
    }

    /// `PUT /app-api/member/vault/credentials`
    ///
    /// `op=initialize_vault` 时 `if_match` 传 `None`;`op=change_password`
    /// 必须带上客户端持有的版本号,否则服务端按版本冲突拒绝。
    #[allow(clippy::too_many_arguments)]
    pub async fn put_credentials(
        &self,
        op: VaultOp,
        if_match: Option<u32>,
        user_salt: &[u8; USER_SALT_LEN],
        public_key: Option<&[u8; PUBLIC_KEY_LEN]>,
        encrypted_private_key: &[u8; ENCRYPTED_PRIVATE_KEY_LEN],
        nonce: &[u8; NONCE_LEN],
    ) -> Result<VaultVersion, VaultError> {
        let body = VaultCredentialsReq {
            op,
            user_salt: user_salt.to_vec(),
            public_key: public_key.map(|key| key.to_vec()),
            encrypted_private_key: encrypted_private_key.to_vec(),
            nonce: nonce.to_vec(),
        };
        let headers = match if_match {
            Some(version) => if_match_headers(version)?,
            None => HeaderMap::new(),
        };
        self.http
            .put_json_with_decode_without_body_logging::<VaultVersion>(
                &self.config.vault_credentials_url(),
                &body,
                &headers,
                "put_credentials",
            )
            .await
            .map_err(Into::into)
    }

    /// `GET /app-api/member/vault/records`
    pub async fn list_records(&self) -> Result<Vec<VaultRecord>, VaultError> {
        self.http
            .get_json_with_decode_without_body_logging::<Vec<VaultRecord>>(
                &self.config.vault_records_url(),
                None,
                "list_records",
            )
            .await
            .map_err(Into::into)
    }

    /// `PUT /app-api/member/vault/records/{record_id}`
    ///
    /// 写端点**必须**带 `If-Match`:新建一条不存在的 record 同样改变了
    /// vault 的内容,别的设备可能正好在删这条 record。
    pub async fn put_record(
        &self,
        record_id: &str,
        if_match: u32,
        ciphertext: &[u8],
        nonce: &[u8; NONCE_LEN],
        version: u32,
    ) -> Result<VaultRecord, VaultError> {
        let body = VaultRecordReq {
            ciphertext: ciphertext.to_vec(),
            nonce: nonce.to_vec(),
            version,
        };
        self.http
            .put_json_with_decode_without_body_logging::<VaultRecord>(
                &self.config.vault_record_url(record_id),
                &body,
                &if_match_headers(if_match)?,
                "put_record",
            )
            .await
            .map_err(Into::into)
    }

    /// `DELETE /app-api/member/vault/records/{record_id}`
    pub async fn delete_record(
        &self,
        record_id: &str,
        if_match: u32,
    ) -> Result<VaultVersion, VaultError> {
        self.http
            .delete_with_decode_without_body_logging::<VaultVersion>(
                &self.config.vault_record_url(record_id),
                &if_match_headers(if_match)?,
                "delete_record",
            )
            .await
            .map_err(Into::into)
    }
    /// `DELETE /app-api/member/vault/credentials`
    ///
    /// 清空保险箱:服务端删掉凭据行与全部记录行,回到未初始化状态。
    /// `if_match` 是客户端持有的版本号,服务端按版本门禁拒绝并发改动的请求。
    ///
    /// `confirmation` 是协议字面量确认短语,服务端会再校验一次:客户端的
    /// 判断不可信。
    pub async fn delete_credentials(
        &self,
        if_match: u32,
        confirmation: &str,
    ) -> Result<VaultVersion, VaultError> {
        let body = VaultResetReq {
            confirmation: confirmation.to_string(),
        };
        self.http
            .delete_json_with_decode_without_body_logging::<VaultVersion>(
                &self.config.vault_credentials_url(),
                &body,
                &if_match_headers(if_match)?,
                "delete_credentials",
            )
            .await
            .map_err(Into::into)
    }
}

/// 构造 `If-Match` 头。
///
/// 头值是裸整数,不加引号。
fn if_match_headers(if_match: u32) -> Result<HeaderMap, VaultError> {
    let mut headers = HeaderMap::new();
    let value = HeaderValue::from_str(&if_match.to_string()).map_err(|_| {
        VaultError::Transport(anyhow::anyhow!("vault 版本号无法编码成 If-Match 头"))
    })?;
    headers.insert(IF_MATCH, value);
    Ok(headers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn if_match_header_carries_a_bare_integer() {
        let headers = if_match_headers(7).unwrap();
        let value = headers.get(IF_MATCH).unwrap();
        // 裸整数:不加引号。RFC 7232 允许 `W/"7"` / `"7"`,但本方案自定义为
        // 裸整数,客户端与服务端必须一致。
        assert_eq!(value.to_str().unwrap(), "7");
    }

    #[test]
    fn if_match_header_rejects_nothing_for_valid_versions() {
        // 版本号是 u32,转字符串必然是合法头值;这条断言把"版本号能进头"这件事
        // 固定下来,免得以后改成 i32 时静默产生负数头。
        for version in [0u32, 1, 42, u32::MAX] {
            let headers = if_match_headers(version).unwrap();
            assert_eq!(
                headers.get(IF_MATCH).unwrap().to_str().unwrap(),
                version.to_string()
            );
        }
    }
}
