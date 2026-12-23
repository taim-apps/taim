//! Adapter for the two Apple-specific endpoints the desktop client calls:
//! `POST /member/auth/oauth-callback` (native) and
//! `GET /member/auth/apple/login-status` (web poll).

use base64::Engine;
use chrono::{DateTime, Utc};
use handle_api_client::{ApiClient, ApiError};
use serde::Deserialize;
#[cfg(target_os = "macos")]
use serde::Serialize;

#[cfg(target_os = "macos")]
use crate::apple::AppleIdCredential;
use crate::config::TaimMemberConfig;
use crate::error::TaimMemberError;

/// Mirrors [`AppAuthAppleOAuthCallbackReqVO`](java) field-for-field. `tenant_id`
/// is in the body because the native client cannot rely on the `tenant-id`
/// header alone, same as the `form_post` endpoints on the Java side.
///
/// 只在 macOS 存在原生凭据：非 macOS 平台走 Web 桥接，没有可上报的凭据，
/// 因此请求体与上报函数一起按平台条件编译。
#[cfg(target_os = "macos")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthCallbackRequest<'a> {
    pub provider: &'a str,
    pub id_token: &'a str,
    pub nonce: &'a str,
    pub tenant_id: u64,
}

#[cfg(target_os = "macos")]
impl<'a> OAuthCallbackRequest<'a> {
    pub fn from_credential(cred: &'a AppleIdCredential, tenant_id: u64) -> Self {
        Self {
            provider: "apple",
            id_token: &cred.identity_token,
            nonce: &cred.nonce,
            tenant_id,
        }
    }
}

#[derive(Debug, Deserialize)]
struct OAuthCallbackPayload {
    internal_session_token: String,
    /// 本系统签发的刷新令牌。服务端刷新时沿用同一个值，客户端只需保存一次。
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: i64,
    issued_at: i64,
}

/// `status` is one of `"pending" | "issued" | "failed" | "expired"`, mapped onto
/// the GUI's three-state display.
///
/// This mirrors the `data` payload of yudao's `CommonResult<AppleLoginStatusDTO>`
/// envelope, so it is decoded through
/// [`handle_api_client::ApiClient::get_json_with_decode`] rather than parsed off
/// the response body directly. The Java VO spells the multi-word fields with
/// explicit `@JsonProperty` snake_case names, so no naming strategy applies here.
#[derive(Debug, Deserialize)]
pub struct LoginStatusResponse {
    pub status: String,
    #[serde(default)]
    pub internal_session_token: Option<String>,
    /// 本系统签发的刷新令牌。服务端刷新时沿用同一个值，客户端只需保存一次。
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<i64>,
    #[serde(default)]
    pub issued_at: Option<i64>,
    #[serde(default)]
    pub error_code: Option<i32>,
    #[serde(default)]
    pub trace_id: Option<String>,
}

impl LoginStatusResponse {
    pub fn is_pending(&self) -> bool {
        self.status == "pending"
    }

    pub fn is_expired(&self) -> bool {
        self.status == "expired"
    }

    pub fn is_failed(&self) -> bool {
        self.status == "failed"
    }

    pub fn is_issued(&self) -> bool {
        self.status == "issued"
    }
}

pub struct IssuedSession {
    pub token: String,
    /// 本系统签发的刷新令牌。`None` 表示后端没有下发，此时会话只能靠重新登录续期。
    pub refresh_token: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
}

/// 手写 `Debug`：访问令牌与刷新令牌都是凭据，任何 `{:?}` 输出都会把它们带进日志。
impl std::fmt::Debug for IssuedSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedSession")
            .field("token", &"<redacted>")
            .field(
                "refresh_token",
                &if self.refresh_token.is_some() {
                    "<redacted>"
                } else {
                    "none"
                },
            )
            .field("expires_at", &self.expires_at)
            .field("issued_at", &self.issued_at)
            .finish()
    }
}

/// Exchange a native `identityToken` for a session, adapting the decoded body
/// into the domain-level [`IssuedSession`].
#[cfg(target_os = "macos")]
pub async fn post_oauth_callback(
    client: &ApiClient,
    config: &TaimMemberConfig,
    credential: &AppleIdCredential,
) -> Result<IssuedSession, TaimMemberError> {
    let body = OAuthCallbackRequest::from_credential(credential, config.tenant_id);
    let url = config.oauth_callback_url();

    let payload = client
        .post_json_with_decode::<OAuthCallbackPayload>(&url, &body, "post_oauth_callback")
        .await?;

    issued_session_from_payload(payload, &url)
}

fn issued_session_from_payload(
    payload: OAuthCallbackPayload,
    url: &str,
) -> Result<IssuedSession, TaimMemberError> {
    let issued_at = DateTime::<Utc>::from_timestamp(payload.issued_at, 0).ok_or_else(|| {
        TaimMemberError::from(ApiError::Transport {
            context: format!("oauth-callback payload issued_at ({url})"),
            source: anyhow::anyhow!("issued_at out of range"),
        })
    })?;
    let expires_at = DateTime::<Utc>::from_timestamp(payload.issued_at + payload.expires_in, 0)
        .ok_or_else(|| {
            TaimMemberError::from(ApiError::Transport {
                context: format!("oauth-callback payload expires_in ({url})"),
                source: anyhow::anyhow!("expires_in out of range"),
            })
        })?;
    Ok(IssuedSession {
        token: payload.internal_session_token,
        refresh_token: payload.refresh_token,
        expires_at,
        issued_at,
    })
}

/// The three-state decision is left to the caller because the GUI wants to know
/// which terminal-failed sub-variant (`failed` with a code vs. `expired` with no
/// payload) triggered.
///
/// The endpoint answers with the standard `CommonResult<AppleLoginStatusDTO>`
/// envelope, so the `status` field lives under `data`. Decoding the envelope is
/// also what turns a rejected envelope (rate limit, unconfigured tenant) into a
/// typed [`TaimMemberError::BackendRejected`] instead of a parse failure — a
/// non-2xx here still carries a readable business body, so checking the status
/// before parsing would throw away the error code.
pub async fn poll_login_status_once(
    client: &ApiClient,
    config: &TaimMemberConfig,
    login_id: &str,
) -> Result<LoginStatusResponse, TaimMemberError> {
    let url = config.login_status_url();
    Ok(client
        .get_json_with_decode::<LoginStatusResponse>(&url, Some(("login_id", login_id)), "poll_login_status_once")
        .await?)
}

/// URL-safe base64 with no padding, matching what Apple expects for the `nonce`
/// parameter. The provider takes a base64url *of the SHA-256 of* the random bytes;
/// the hashing itself is done by the caller.
pub fn base64url_no_pad(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::TaimMemberError;
    use handle_api_client::{ApiError, decode};
    use serde_json::json;

    /// 回归测试:`/apple/login-status` 曾被当作裸 `{status,...}` 直接反序列化，而
    /// 后端 `AppAuthAppleController#getAppleLoginStatus` 返回的是
    /// `CommonResult<AppleLoginStatusDTO>` —— `status` 在 `data` 里。裸解析会让
    /// **每一次轮询**都走到 parse 失败分支，Web 登录永远拿不到 session。
    /// 这里的样本按后端真实信封构造（`code`/`msg`/`data` 三字段）。
    #[test]
    fn login_status_is_decoded_from_the_common_result_envelope() {
        let body = json!({
            "code": 0,
            "msg": "",
            "data": {
                "status": "issued",
                "internal_session_token": "3c7a1b2d4e5f6a7b8c9d0e1f2a3b4c5d",
                "expires_in": 28800,
                "issued_at": 1762131600i64,
            }
        })
        .to_string();

        let decoded: LoginStatusResponse = decode(200, &body, "poll_login_status_once")
            .expect("envelope with data.status must decode");

        assert_eq!(decoded.status, "issued");
        assert_eq!(
            decoded.internal_session_token.as_deref(),
            Some("3c7a1b2d4e5f6a7b8c9d0e1f2a3b4c5d"),
            "snake_case @JsonProperty names must survive the roundtrip"
        );
        assert_eq!(decoded.expires_in, Some(28800));
        assert_eq!(decoded.issued_at, Some(1762131600));
        assert!(decoded.is_issued(), "issued payload must classify as issued");
    }

    /// 裸 `{status,...}` 形状必须解析失败——这正是回归前的行为，用来证明修复确实
    /// 改变了结果而不是两种形状都能过。
    #[test]
    fn a_bare_status_object_is_not_accepted_as_the_envelope() {
        let bare = json!({ "status": "pending" }).to_string();
        let result: Result<LoginStatusResponse, handle_api_client::ApiError> =
            decode(200, &bare, "poll_login_status_once");
        assert!(
            result.is_err(),
            "bare {{status}} must not decode as the CommonResult envelope"
        );
    }

    /// 轮询的四态都要能分类：`pending` 继续等，其余三个是终态。
    #[test]
    fn every_poll_status_classifies_into_a_poll_outcome() {
        let cases = [
            (json!({"status": "pending"}), "is_pending"),
            (json!({"status": "issued"}), "is_issued"),
            (json!({"status": "failed"}), "is_failed"),
            (json!({"status": "expired"}), "is_expired"),
        ];
        for (data, predicate) in cases {
            let body = json!({"code": 0, "msg": "", "data": data}).to_string();
            let decoded: LoginStatusResponse =
                decode(200, &body, "poll_login_status_once").expect("state decodes");
            assert!(
                match predicate {
                    "is_pending" => decoded.is_pending(),
                    "is_issued" => decoded.is_issued(),
                    "is_failed" => decoded.is_failed(),
                    "is_expired" => decoded.is_expired(),
                    _ => false,
                },
                "status {:?} must satisfy {predicate}",
                decoded.status
            );
        }
    }

    /// `failed` 载荷带错误码与 traceId，客户端据此定位服务端失败原因；缺字段必须
    /// 保持 `None` 而不是解析失败（`pending` / `expired` 就��不带这些字段）。
    #[test]
    fn failed_payload_carries_error_code_and_trace_without_breaking_other_states() {
        let failed = json!({
            "code": 0, "msg": "",
            "data": {"status": "failed", "error_code": 1_004_003_014, "trace_id": "trace-abc"}
        })
        .to_string();
        let decoded: LoginStatusResponse = decode(200, &failed, "poll_login_status_once").unwrap();
        assert_eq!(decoded.error_code, Some(1_004_003_014));
        assert_eq!(decoded.trace_id.as_deref(), Some("trace-abc"));
        assert!(decoded.internal_session_token.is_none());

        // `pending` 不带这些字段，仍必须解析成功——服务端按状态裁剪字段，
        // 客户端不能要求每次都拿到全部键。
        let pending = json!({"code": 0, "msg": "", "data": {"status": "pending"}}).to_string();
        let decoded: LoginStatusResponse = decode(200, &pending, "poll_login_status_once").unwrap();
        assert!(decoded.is_pending());
        assert!(decoded.error_code.is_none());
        assert!(decoded.trace_id.is_none());
    }

    /// 被拒的信封（限速 429 / 租户未配置）必须落成 `BackendRejected` 并保留错误码，
    /// 而不是退化成 parse 失败——后者会让 GUI 显示"解析错误"，丢掉可诊断信息。
    #[test]
    fn rejected_envelope_keeps_the_backend_error_code() {
        let body = json!({"code": 1_004_003_014, "msg": "社交客户端未配置", "data": null}).to_string();
        let err = decode::<LoginStatusResponse>(200, &body, "poll_login_status_once")
            .expect_err("non-zero code must not decode");
        assert!(
            matches!(err, ApiError::BackendRejected { code: 1_004_003_014 }),
            "rate-limit / unconfigured-tenant envelopes must stay typed, got {err:?}"
        );
        let mapped: TaimMemberError = err.into();
        assert!(matches!(mapped, TaimMemberError::BackendRejected(1_004_003_014)));
    }
}
