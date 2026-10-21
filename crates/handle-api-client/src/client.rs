//! Public HTTP client for the yudao-java endpoints.
//!
//! Two things this module standardizes across the codebase:
//!
//! * Per-request header injection via the middleware stack:
//!   - [`TenantHeaderMiddleware`] attaches `tenant-id` from the
//!     immutable parts of [`ClientConfig`]. Tenant id is fixed for the
//!     lifetime of the client.
//!   - [`AuthHeaderMiddleware`] attaches `Authorization: Bearer <token>`
//!     by reading the current bearer token from `token-store` (see
//!     [`token_store::current_token`]) on every outgoing request. The
//!     middleware holds no token state of its own, so rotation happens
//!     by writing to `token-store` — never by rebuilding the client.
//! * Tracing instrumentation through `reqwest-tracing` so every outbound
//!     request shows up in the operator-side log with its URL, method,
//!     status, and elapsed time.
//!
//! `Redirect` following is disabled: this client talks to a JSON API and
//! a redirect here would be a server bug, not something we want to
//! silently follow.
//!
//! ## Token rotation
//!
//! Sign-in / sign-out writes the new token to `token-store`. The HTTP
//! client picks it up on the next request from `current_token()`. There
//! is no `with_token` / `clear_token` / rebuild path on the client —
//! rotating the session never requires rebuilding the `ApiClient`. This
//! matches the pattern used by `kube-rs` (`Arc<ArcSwap<String>>` +
//! per-request load) and Azure SDK for Rust
//! (`BearerTokenAuthorizationPolicy` reading the credential on
//! `send()`).

use std::time::Duration;

use crate::error::{ApiError, ApiResult};
use async_trait::async_trait;
use reqwest::{
    Client as InnerClient, Request, Response as InnerResponse,
    header::{AUTHORIZATION, HeaderName, HeaderValue},
};
use reqwest_middleware::{
    ClientBuilder, ClientWithMiddleware, Middleware, Next, Result as MwResult,
};
use reqwest_tracing::TracingMiddleware;
use serde::de::DeserializeOwned;
use token_store;

const TENANT_ID_HEADER: HeaderName = HeaderName::from_static("tenant-id");

/// Per-tenant connection configuration. Passed into the [`ApiClient`]
/// builder; the tenant id flows into every outgoing request through
/// [`TenantHeaderMiddleware`].
#[derive(Debug, Clone)]
pub struct ClientConfig {
    /// Tenant identifier. Routed into both the request body (when the
    /// endpoint expects it) and the `tenant-id` header.
    pub tenant_id: u64,
    /// Total request timeout. Defaults to 15s.
    pub timeout: Duration,
    /// Connect-only timeout. Defaults to 5s.
    pub connect_timeout: Duration,
}

impl ClientConfig {
    /// Build a config with safe defaults; callers override individual
    /// fields.
    pub fn for_tenant(tenant_id: u64) -> Self {
        Self {
            tenant_id,
            timeout: Duration::from_secs(15),
            connect_timeout: Duration::from_secs(5),
        }
    }

    /// Build a config from the deployment profile so the process-wide
    /// backend identity and the per-connection timeouts come from one
    /// source instead of two that can drift.
    ///
    /// [`ApiProfile`](base_config::ApiProfile) carries the tenant id
    /// *and* the timeout defaults; without this bridge the timeouts
    /// pinned on the profile would be dead configuration and callers
    /// would silently keep using the literal 15s / 5s values above.
    pub fn from_profile(profile: &base_config::ApiProfile) -> Self {
        Self {
            tenant_id: profile.tenant_id,
            timeout: profile.timeout,
            connect_timeout: profile.connect_timeout,
        }
    }
}

/// Public-facing typed client wrapper.
///
/// We deliberately keep the inner handle generic so the rest of the
/// codebase can decide whether to share a single client per process or
/// spin one up per call. The tracing + header layers remain in place
/// either way.
///
/// After the `token-store` rewrite the struct holds no secret material.
/// The bearer token is read by `AuthHeaderMiddleware` straight from the
/// process-wide `token-store::current_token()` slot at every request —
/// rotation never requires rebuilding this client.
#[derive(Clone)]
pub struct ApiClient {
    config: ClientConfig,
    inner: ClientWithMiddleware,
}

impl ApiClient {
    /// Build an [`ApiClient`] for the given config. No bearer token is
    /// carried inside the client: every outbound request reads the
    /// current token from `token-store` through
    /// [`AuthHeaderMiddleware`].
    pub fn new(config: &ClientConfig) -> Result<Self, ApiError> {
        let raw = InnerClient::builder()
            .timeout(config.timeout)
            .connect_timeout(config.connect_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| ApiError::Transport {
                context: "build inner reqwest::Client".into(),
                source: anyhow::anyhow!(e),
            })?;

        let inner = ClientBuilder::new(raw)
            .with(TracingMiddleware::default())
            .with(TenantHeaderMiddleware::new(config.tenant_id))
            .with(AuthHeaderMiddleware)
            .build();

        Ok(Self {
            config: config.clone(),
            inner,
        })
    }

    /// Access the immutable configuration this client was built with.
    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

    /// Convenience wrapper to issue a POST with a JSON body.
    pub async fn post_json<T: serde::Serialize + ?Sized>(
        &self,
        url: &str,
        body: &T,
    ) -> Result<reqwest::Response, ApiError> {
        self.inner
            .post(url)
            .json(body)
            .send()
            .await
            .map_err(|e| ApiError::Transport {
                context: format!("POST {url}"),
                source: anyhow::anyhow!(e),
            })
    }

    /// Convenience wrapper to issue a GET with a single query parameter.
    pub async fn get_with_query(
        &self,
        url: &str,
        key: &str,
        value: &str,
    ) -> Result<InnerResponse, ApiError> {
        self.inner
            .get(url)
            .query(&[(key, value)])
            .send()
            .await
            .map_err(|e| ApiError::Transport {
                context: format!("GET {url}"),
                source: anyhow::anyhow!(e),
            })
    }

    /// Drain the response body into a `String` and report transport-class
    /// errors against `context`. This is the only place that builds the
    /// (boring) "could not read body" wrapper.
    ///
    /// Callers almost never need this directly — [`post_json_with_decode`]
    /// and [`get_json_with_decode`] both handle the body drain for the
    /// success path. Kept public so callers that need the raw body (e.g.
    /// for an endpoint whose body is not a yudao envelope) do not have to
    /// rebuild the wrapper.
    pub async fn read_body(
        response: InnerResponse,
        context: impl Into<String>,
    ) -> Result<String, ApiError> {
        let url = response.url().to_string();
        response.text().await.map_err(|e| {
            let context = context.into();
            ApiError::Transport {
                context: format!("{context}: read body of {url}"),
                source: anyhow::anyhow!(e),
            }
        })
    }

    /// Issue a POST with a JSON body, parse the yudao envelope, and return
    /// the inner `data` typed as `T`.
    ///
    /// The full chain does:
    ///
    /// 1. `POST url` with the JSON body (transport-error wrapped with
    ///    `context`).
    /// 2. Read the body as a `String` (transport-error wrapped).
    /// 3. Run [`crate::error::decode`] so the `(HTTP status, envelope.code)`
    ///    mapping stays in one place.
    ///
    /// `decode` is responsible for the `(HTTP status, envelope.code)`
    /// classification. `http_status` is captured before the body drain
    /// because [`reqwest::Response::text`] consumes the response.
    pub async fn post_json_with_decode<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        body: &(impl serde::Serialize + ?Sized),
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        let response = self
            .post_json(url, body)
            .await
            .map_err(|err| err.with_context(format!("{context}: POST {url}")))?;
        let http_status = response.status().as_u16();
        let body_text = Self::read_body(response, &context).await?;
        crate::error::decode::<T>(http_status, &body_text, &context)
    }

    /// Same as [`post_json_with_decode`] but for a GET with a single
    /// `(key, value)` query parameter.
    pub async fn get_json_with_decode<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        query_key: &str,
        query_value: &str,
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        let response = self
            .get_with_query(url, query_key, query_value)
            .await
            .map_err(|err| err.with_context(format!("{context}: GET {url}")))?;
        let http_status = response.status().as_u16();
        let body_text = Self::read_body(response, &context).await?;
        crate::error::decode::<T>(http_status, &body_text, &context)
    }
}

impl ApiError {
    /// Backfill context onto a transport-class error. Used by the high-level
    /// helpers above so callers can attach an endpoint name once and have
    /// it survive the conversion into `ApiError`.
    fn with_context(self, context: String) -> Self {
        match self {
            ApiError::Transport { source, .. } => ApiError::Transport { context, source },
            other => other,
        }
    }
}

/// Attaches `tenant-id: <tenant_id>` to every outbound request that
/// does not already carry the header.
///
/// The native endpoints carry the tenant id in the body for backward
/// compatibility (see `taim-doc/...` §3.3.1 step 6b); the header is what
/// `TenantContextWebFilter` reads to populate `TenantContextHolder`. We
/// attach it unconditionally so a future call site does not have to
/// re-derive the convention.
#[derive(Debug)]
pub struct TenantHeaderMiddleware {
    tenant_id_header: HeaderValue,
}

impl TenantHeaderMiddleware {
    pub fn new(tenant_id: u64) -> Self {
        // Numeric tenant ids are always ASCII-safe; `from_str` only
        // fails on non-ASCII characters or forbidden bytes.
        let header = HeaderValue::from_str(&tenant_id.to_string())
            .expect("numeric tenant_id must be a valid header value");
        Self {
            tenant_id_header: header,
        }
    }
}

#[async_trait]
impl Middleware for TenantHeaderMiddleware {
    async fn handle(
        &self,
        mut req: Request,
        extensions: &mut http::Extensions,
        next: Next<'_>,
    ) -> MwResult<reqwest::Response> {
        // If the call site already attached a `tenant-id`, the header
        // there wins (it is usually the more specific value).
        if !req.headers().contains_key(TENANT_ID_HEADER) {
            req.headers_mut()
                .insert(TENANT_ID_HEADER, self.tenant_id_header.clone());
        }
        next.run(req, extensions).await
    }
}

/// Attaches `Authorization: Bearer <token>` to every outbound request
/// by reading the current token from `token-store`.
///
/// Tokens are wrapped in `Zeroizing<String>` inside `token-store` and
/// never appear in logs, error messages, or debugging structures — see
/// the OxideTerm secret-zeroize rules.
///
/// The middleware holds **no** token state of its own: every request
/// re-reads `token_store::current_token()`. Rotation happens by writing
/// to `token-store` (via `token_store::install_session`) and is visible
/// to subsequent requests lock-free without any client rebuild.
///
/// This is a zero-sized type: it owns no state at all, so there is no
/// constructor. Use the unit value (`AuthHeaderMiddleware`) directly.
#[derive(Debug, Default, Clone, Copy)]
pub struct AuthHeaderMiddleware;

#[async_trait]
impl Middleware for AuthHeaderMiddleware {
    async fn handle(
        &self,
        mut req: Request,
        extensions: &mut http::Extensions,
        next: Next<'_>,
    ) -> MwResult<reqwest::Response> {
        if let Some(token) = token_store::current_token() {
            // Header-value validation rejects non-visible-ASCII bytes.
            // Bearer tokens from the backend are confirmed-ASCII hex
            // / base64 shapes; if that ever changes we should
            // propagate the error rather than silently drop the
            // header.
            let value = HeaderValue::from_str(&format!("Bearer {}", &*token)).map_err(|_| {
                reqwest_middleware::Error::Middleware(anyhow::anyhow!(
                    "session token is not a valid Authorization header value"
                ))
            })?;
            if !req.headers().contains_key(AUTHORIZATION) {
                req.headers_mut().insert(AUTHORIZATION, value);
            }
        }
        next.run(req, extensions).await
    }
}

// Manual `Debug` keeps the bearer token (which is read from
// `token-store`, not stored on the client) out of any `{:?}` output,
// matching the lifetime rules in the OxideTerm secret-zeroize
// guidance.
impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient")
            .field("config", &self.config)
            .field("inner", &"<reqwest-middleware client>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_are_sane() {
        let cfg = ClientConfig::for_tenant(7);
        assert_eq!(cfg.tenant_id, 7);
        assert_eq!(cfg.timeout, Duration::from_secs(15));
        assert_eq!(cfg.connect_timeout, Duration::from_secs(5));
    }

    #[test]
    fn tenant_header_value_is_pure_ascii() {
        // u64::MAX is 20 digits of ASCII — the worst case still parses.
        let expected = u64::MAX.to_string();
        let mw = TenantHeaderMiddleware::new(u64::MAX);
        assert_eq!(
            mw.tenant_id_header,
            HeaderValue::from_str(&expected).expect("ascii digits must parse")
        );
    }

    #[test]
    fn tenant_header_value_matches_decimal_form() {
        let mw = TenantHeaderMiddleware::new(42);
        assert_eq!(mw.tenant_id_header, HeaderValue::from_static("42"));
    }

    #[test]
    fn api_client_no_longer_takes_a_token_parameter() {
        let cfg = ClientConfig::for_tenant(11);
        let _client = ApiClient::new(&cfg).expect("api client builds without a token");
    }

    #[test]
    fn from_profile_carries_tenant_and_timeouts_across() {
        let profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        let cfg = ClientConfig::from_profile(&profile);
        assert_eq!(
            cfg.tenant_id, profile.tenant_id,
            "the tenant-id header must come from the deployment profile, \
             otherwise a process could sign requests as a different \
             application than the one its profile was resolved for"
        );
        assert_eq!(cfg.timeout, profile.timeout);
        assert_eq!(cfg.connect_timeout, profile.connect_timeout);
    }

    #[test]
    fn from_profile_timeouts_are_not_silently_reset_to_defaults() {
        // Regression guard: `for_tenant` hardcodes 15s / 5s. If a
        // deployment ever needs different timeouts, `from_profile`
        // must carry them; a copy-paste that called `for_tenant` and
        // then overwrote only the tenant id would pass the previous
        // test while silently ignoring the profile's timeouts.
        let mut profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        profile.timeout = Duration::from_secs(42);
        profile.connect_timeout = Duration::from_secs(7);
        let cfg = ClientConfig::from_profile(&profile);
        assert_eq!(cfg.timeout, Duration::from_secs(42));
        assert_eq!(cfg.connect_timeout, Duration::from_secs(7));
    }
}
