//! HTTP adapters for the four Apple-specific endpoints on the yudao-java
//! backend.
//!
//! Only the two endpoints the *client* actually calls live here:
//! `POST /member/auth/oauth-callback` (native) and
//! `GET  /member/auth/apple/login-status` (web). The other two are between
//! the SPA / Apple and the backend; the desktop client never speaks to
//! them directly.

use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::apple::AppleIdCredential;
use crate::config::TaimMemberConfig;
use crate::error::{TaimMemberError, TaimMemberResult};

/// POST body for `/member/auth/oauth-callback`.
///
/// Mirrors [`AppAuthAppleOAuthCallbackReqVO`](java) field-for-field. The
/// `tenant_id` is part of the request body because the native client does
/// not carry a `tenant-id` header (the form_post endpoint cannot rely on
/// one either, see plan §3.3.1 step 6b).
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

/// Successful response from `/member/auth/oauth-callback`.
///
/// The Java side returns this inside `CommonResult.data`. We deserialize
/// directly into the inner shape because the success wrapper's `code` is
/// always `0` for this endpoint; failures take the `Error` arm of
/// [`BackendResponse::deserialize`].
#[derive(Debug, Deserialize)]
struct OAuthCallbackEnvelope {
    code: i32,
    #[serde(default)]
    data: Option<OAuthCallbackPayload>,
    #[serde(default)]
    msg: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OAuthCallbackPayload {
    internal_session_token: String,
    expires_in: i64,
    issued_at: i64,
}

/// Response for `/member/auth/apple/login-status`.
///
/// The endpoint returns `status: "pending" | "issued" | "failed" | "expired"`.
/// We mirror the four states so the caller can map the response directly
/// into the GUI's three-state display (pending / issued / failed-or-expired).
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

/// Outcome of a successful sign-in. Returned by both [`post_oauth_callback`]
/// and [`poll_login_status_once`] when the backend reports a session.
#[derive(Debug)]
pub struct IssuedSession {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
}

/// Build a `reqwest::Client` configured for the Taim sign-in flow.
///
/// The default `reqwest::Client` would do, but we want a few things
/// standardized:
///
/// * a single connection pool per `TaimMemberConfig` so we do not pay
///   TLS handshakes on every poll;
/// * a sane total request timeout so a misbehaving server cannot hang the
///   GUI forever (the bridge TTL already enforces an upper bound, but
///   applying it to a single request too avoids burning the budget on a
///   stuck connection);
/// * no automatic redirect following: this code is talking to a JSON API
///   and a 302 here would be a server bug, not something we want to
///   silently swallow.
///
/// `config` is reserved for a future call site that wants to attach
/// per-tenant headers (e.g. a future `tenant-id` header alongside the
/// inline `tenant_id` body field). Today the body field is enough and
/// the argument is unused; the parameter is kept so the public surface
/// stays stable.
pub fn build_http_client(
    #[allow(unused_variables)] config: &TaimMemberConfig,
) -> TaimMemberResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .connect_timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|err| TaimMemberError::Other(anyhow::anyhow!(err)))
}

/// Exchange a native `identityToken` for a session.
///
/// Translates the Java `CommonResult` envelope into our `TaimMemberError`
/// variants so the GUI can render a meaningful message. The mapping is:
///
/// * HTTP 4xx with `code != 0` → [`TaimMemberError::IdentityTokenRejected`]
///   for codes 10010/10011/10012 (signature / claims / email_verified),
///   [`TaimMemberError::BackendRejected`] otherwise;
/// * HTTP 429 → rate limited, surfaced as `BackendRejected(10020)`;
/// * HTTP 5xx → `Other(anyhow)` so the stack trace survives;
/// * network error → `Other(anyhow)`.
pub async fn post_oauth_callback(
    client: &reqwest::Client,
    config: &TaimMemberConfig,
    credential: &AppleIdCredential,
) -> TaimMemberResult<IssuedSession> {
    let body = OAuthCallbackRequest::from_credential(credential, config.tenant_id);

    let response = client
        .post(config.oauth_callback_url())
        // The native client does carry a `tenant-id` header now. The
        // header is what `TenantContextWebFilter` reads to populate
        // `TenantContextHolder`; the body field remains for backward
        // compatibility with older backend deployments that read
        // `tenant_id` off the request body.
        .header("tenant-id", config.tenant_id.to_string())
        .json(&body)
        .send()
        .await
        .map_err(|err| TaimMemberError::Other(anyhow::anyhow!(err)))?;

    let status = response.status();
    let envelope: OAuthCallbackEnvelope = response
        .json()
        .await
        .map_err(|err| TaimMemberError::Other(anyhow::anyhow!(err)))?;

    if status.is_success() && envelope.code == 0 {
        let payload = envelope.data.ok_or_else(|| {
            TaimMemberError::Other(anyhow::anyhow!(
                "backend returned success envelope without payload"
            ))
        })?;
        return issued_session_from_payload(payload);
    }

    Err(map_backend_error(status.as_u16(), envelope.code, envelope.msg))
}

fn issued_session_from_payload(payload: OAuthCallbackPayload) -> TaimMemberResult<IssuedSession> {
    let issued_at = DateTime::<Utc>::from_timestamp(payload.issued_at, 0)
        .ok_or_else(|| TaimMemberError::Other(anyhow::anyhow!("issued_at out of range")))?;
    let expires_at = DateTime::<Utc>::from_timestamp(payload.issued_at + payload.expires_in, 0)
        .ok_or_else(|| TaimMemberError::Other(anyhow::anyhow!("expires_in out of range")))?;
    Ok(IssuedSession {
        token: payload.internal_session_token,
        expires_at,
        issued_at,
    })
}

fn map_backend_error(http_status: u16, code: i32, msg: Option<String>) -> TaimMemberError {
    let msg = msg.unwrap_or_default();
    // The plan §3.4.4 documents these codes; anything else we surface as a
    // generic backend rejection so the GUI can fall back to "show the
    // server message verbatim" without parsing it.
    match (http_status, code) {
        (401, 10010) | (401, 10011) | (401, 10012) => TaimMemberError::IdentityTokenRejected(code),
        (429, _) => TaimMemberError::BackendRejected(code),
        _ if (400..500).contains(&http_status) || http_status == 200 => {
            // 200 + non-zero code is how yudao-java reports business errors.
            TaimMemberError::BackendRejected(code)
        }
        _ => TaimMemberError::Other(anyhow::anyhow!(
            "oauth-callback failed: http={} code={} msg={}",
            http_status,
            code,
            msg
        )),
    }
}

/// One-shot poll of `/member/auth/apple/login-status`. The three-state
/// decision (pending / issued / terminal-failed) is left to the caller
/// because the GUI wants to know which "terminal-failed" sub-variant
/// (`failed` with code vs. `expired` with no payload) triggered.
pub async fn poll_login_status_once(
    client: &reqwest::Client,
    config: &TaimMemberConfig,
    login_id: &str,
) -> TaimMemberResult<LoginStatusResponse> {
    let url = config.login_status_url();
    let response = client
        .get(&url)
        .header("tenant-id", config.tenant_id.to_string())
        .query(&[("login_id", login_id)])
        .send()
        .await
        .map_err(|err| TaimMemberError::Other(anyhow::anyhow!(err)))?;

    let status = response.status();
    let body: LoginStatusResponse = response
        .json()
        .await
        .map_err(|err| TaimMemberError::Other(anyhow::anyhow!(err)))?;

    if !status.is_success() {
        return Err(TaimMemberError::Other(anyhow::anyhow!(
            "login-status failed: http={}",
            status.as_u16()
        )));
    }
    Ok(body)
}

/// Encode a string as URL-safe base64 with no padding, matching what
/// Apple expects for the `nonce` parameter on the
/// `ASAuthorizationAppleIDProvider` request.
///
/// The provider takes a base64url *of the SHA-256 of* the random bytes; the
/// hashing itself is done by the caller (the platform API rejects the
/// un-hashed nonce). This helper exists so the caller has a single source
/// of truth for the alphabet.
pub fn base64url_no_pad(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}
