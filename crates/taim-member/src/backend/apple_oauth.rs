//! Adapter for the two Apple-specific endpoints the desktop client calls:
//! `POST /member/auth/oauth-callback` (native) and
//! `GET /member/auth/apple/login-status` (web poll).

use base64::Engine;
use chrono::{DateTime, Utc};
use handle_api_client::{ApiClient, ApiError};
use serde::{Deserialize, Serialize};

use crate::apple::AppleIdCredential;
use crate::config::TaimMemberConfig;
use crate::error::TaimMemberError;

/// Mirrors [`AppAuthAppleOAuthCallbackReqVO`](java) field-for-field. `tenant_id`
/// is in the body because the native client cannot rely on the `tenant-id`
/// header alone, same as the `form_post` endpoints on the Java side.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthCallbackRequest<'a> {
    pub provider: &'a str,
    pub id_token: &'a str,
    pub nonce: &'a str,
    pub tenant_id: u64,
}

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
    expires_in: i64,
    issued_at: i64,
}

/// `status` is one of `"pending" | "issued" | "failed" | "expired"`, mapped onto
/// the GUI's three-state display.
///
/// This endpoint's body is a direct `{status, ...}` payload, not a yudao
/// `CommonResult` envelope, so it is parsed manually instead of going through
/// [`handle_api_client::decode`].
#[derive(Debug, Deserialize)]
pub struct LoginStatusResponse {
    pub status: String,
    #[serde(default)]
    pub internal_session_token: Option<String>,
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

#[derive(Debug)]
pub struct IssuedSession {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
}

/// Exchange a native `identityToken` for a session, adapting the decoded body
/// into the domain-level [`IssuedSession`].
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
    let expires_at =
        DateTime::<Utc>::from_timestamp(payload.issued_at + payload.expires_in, 0).ok_or_else(|| {
            TaimMemberError::from(ApiError::Transport {
                context: format!("oauth-callback payload expires_in ({url})"),
                source: anyhow::anyhow!("expires_in out of range"),
            })
        })?;
    Ok(IssuedSession {
        token: payload.internal_session_token,
        expires_at,
        issued_at,
    })
}

/// The three-state decision is left to the caller because the GUI wants to know
/// which terminal-failed sub-variant (`failed` with a code vs. `expired` with no
/// payload) triggered.
pub async fn poll_login_status_once(
    client: &ApiClient,
    config: &TaimMemberConfig,
    login_id: &str,
) -> Result<LoginStatusResponse, TaimMemberError> {
    let url = config.login_status_url();
    let response = client
        .get_with_query(&url, "login_id", login_id)
        .await?;
    let http_status = response.status();

    let body_text = ApiClient::read_body(response, "poll_login_status_once").await?;

    if !http_status.is_success() {
        return Err(TaimMemberError::from(ApiError::Transport {
            context: format!("GET {url} returned non-2xx"),
            source: anyhow::anyhow!("HTTP {}", http_status.as_u16()),
        }));
    }

    serde_json::from_str::<LoginStatusResponse>(&body_text).map_err(|err| {
        TaimMemberError::from(ApiError::Transport {
            context: format!("parse LoginStatusResponse from {url}"),
            source: anyhow::anyhow!(err),
        })
    })
}

/// URL-safe base64 with no padding, matching what Apple expects for the `nonce`
/// parameter. The provider takes a base64url *of the SHA-256 of* the random bytes;
/// the hashing itself is done by the caller.
pub fn base64url_no_pad(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}