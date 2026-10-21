//! Adapter for the two Apple-specific endpoints on the yudao-java
//! backend that the desktop client actually calls:
//!
//! * `POST /member/auth/oauth-callback` (native path), and
//! * `GET  /member/auth/apple/login-status` (web/SPA poll path).
//!
//! This module owns only the **Apple OAuth domain**:
//!
//! * request / response shapes,
//! * the four-state `LoginStatusResponse`, and
//! * the typed `IssuedSession` it produces.
//!
//! The transport plumbing — connection pooling, header injection,
//! tracing, response draining, and the `(HTTP status, envelope.code)`
//! → typed error classification — lives in [`handle_api_client`]. This
//! file's only HTTP work is the small amount of glue that turns a
//! `LoginStatusResponse` (whose body is not a yudao envelope) into a
//! typed `TaimMemberError`.

use base64::Engine;
use chrono::{DateTime, Utc};
use handle_api_client::{ApiClient, ApiError, ClientConfig};
use serde::{Deserialize, Serialize};

use crate::apple::AppleIdCredential;
use crate::config::TaimMemberConfig;
use crate::error::TaimMemberError;

/// POST body for `/member/auth/oauth-callback`.
///
/// Mirrors [`AppAuthAppleOAuthCallbackReqVO`](java) field-for-field. The
/// `tenant_id` is part of the request body because the native client does
/// not rely on the `tenant-id` header alone (form_post endpoints cannot
/// depend on one either; see plan §3.3.1 step 6b).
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
/// onto the GUI's three-state display (pending / issued / failed-or-expired).
///
/// This endpoint's body is not a yudao `CommonResult` envelope — it is a
/// direct `{status, ...}` payload — so the [`parse_login_status_payload`]
/// helper parses it manually instead of routing through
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

/// Outcome of a successful sign-in. Returned by [`post_oauth_callback`] and
/// by `WebLoginHandle::await_session` when the backend reports a session.
#[derive(Debug)]
pub struct IssuedSession {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
}

/// Build an [`ApiClient`] configured for the Taim sign-in flow.
///
/// Sign-in itself is an unauthenticated flow (Apple's identity token is
/// the credential, not a session token), so the client starts in the
/// pre-session state. After a successful sign-in callers hand the
/// returned [`IssuedSession`] to [`taim_member::AccountSession::from_issued`]
/// and then call `token_store::install_session(&blob)` — the next
/// request through this `ApiClient` will pick up the bearer
/// automatically because `AuthHeaderMiddleware` reads it from
/// `token-store` on every request.
///
/// The underlying client disables redirect following, takes both its
/// timeouts from the deployment [`ApiProfile`](base_config::ApiProfile),
/// attaches tracing, and routes `tenant-id` into every request through
/// `handle-api-client`'s `TenantHeaderMiddleware`.
pub fn build_http_client(config: &TaimMemberConfig) -> Result<ApiClient, TaimMemberError> {
    let client_config = ClientConfig::from_profile(&config.api);
    ApiClient::new(&client_config).map_err(TaimMemberError::from)
}

/// Exchange a native `identityToken` for a session.
///
/// The whole envelope round-trip goes through `handle-api-client`. This
/// function only adapts the body's `T` into the domain-level
/// [`IssuedSession`].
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

/// One-shot poll of `/member/auth/apple/login-status`. The three-state
/// decision (pending / issued / terminal-failed) is left to the caller
/// because the GUI wants to know which "terminal-failed" sub-variant
/// (`failed` with code vs. `expired` with no payload) triggered.
///
/// This endpoint's body is not a yudao envelope, so we parse it
/// separately. The transport plumbing (request, body drain, transport
/// classification) is still provided by [`handle_api_client`].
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

    // `login-status` is documented to return a body on every response,
    // success or failure. Both the failure path and the JSON parse path
    // sit inside `handle-api-client`'s `read_body` shim so the wrapper
    // logic stays in one place.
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

#[cfg(test)]
mod tests {
    use super::*;
    use base_config::TaimEnv;
    use std::time::Duration;

    #[test]
    fn http_client_takes_its_timeouts_from_the_deployment_profile() {
        // Regression guard for a real defect: `build_http_client` used
        // to rebuild a `ClientConfig` from `config.tenant_id` alone via
        // `ClientConfig::for_tenant`, which hardcoded 15s / 5s. Every
        // `ApiProfile` timeout was therefore dead configuration and
        // `ClientConfig::from_profile` had no caller at all. Reverting
        // this function to a field-by-field rebuild still compiles and
        // still passes any test that only checks the tenant id, so the
        // assertions below deliberately pin a profile whose timeouts
        // differ from the historical literals.
        let mut config = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        config.api.timeout = Duration::from_secs(42);
        config.api.connect_timeout = Duration::from_secs(7);

        let client = build_http_client(&config).expect("client builds");
        assert_eq!(
            client.config().timeout,
            Duration::from_secs(42),
            "the reqwest client must carry the profile's timeout, not a \
             hardcoded default"
        );
        assert_eq!(client.config().connect_timeout, Duration::from_secs(7));
    }

    #[test]
    fn http_client_routes_the_profile_tenant_into_the_header_middleware() {
        // Same defect class, other field: a rebuild that carried the
        // timeouts but lost the tenant would sign requests as a
        // different application than the profile was resolved for.
        let mut config = TaimMemberConfig::for_env(TaimEnv::Local).unwrap();
        config.api.tenant_id = 9999;
        let client = build_http_client(&config).expect("client builds");
        assert_eq!(client.config().tenant_id, 9999);
    }
}
