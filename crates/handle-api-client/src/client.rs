//! Public HTTP client for the yudao-java endpoints.
//!
//! Two things this module standardizes across the codebase:
//!
//! * Per-request header injection via the middleware stack:
//!   - [`TenantHeaderMiddleware`] attaches `tenant-id` from the
//!     immutable parts of [`ClientConfig`]. Tenant id is fixed for the
//!     lifetime of the client.
//!   - [`AuthHeaderMiddleware`] attaches `Authorization: Bearer <token>`
//!     when a session token has been installed (see [`ApiClient::with_token`]).
//!     Token presence rotates when the user signs in or out.
//! * Tracing instrumentation through `reqwest-tracing` so every outbound
//!   request shows up in the operator-side log with its URL, method,
//!   status, and elapsed time.
//!
//! `Redirect` following is disabled: this client talks to a JSON API and
//! a redirect here would be a server bug, not something we want to
//! silently follow.
//!
//! ## Token rotation
//!
//! OAuth tokens live at the session layer. We deliberately do **not**
//! share the token across all in-flight clients via an `ArcSwap`:
//!
//! * User sign-in / sign-out is a coarse-grained event (seconds, not
//!   microseconds), so cloning the entire middleware stack to install
//!   the new token is cheap.
//! * Cloning keeps the zeroized token inside the new client alone, so
//!   drop on the previous client is the moment the old token is wiped.
//! * This matches the pattern used by `oauth2-rs`, `tower-http`'s
//!   auth layers, and `reqwest-middleware`'s own examples.
//!
//! Callers either build a client once with [`ApiClient::with_token`] or
//! rotate via the helper methods.

use std::time::Duration;

use async_trait::async_trait;
use reqwest::{
    header::{HeaderName, HeaderValue, AUTHORIZATION},
    Client as InnerClient, Request, Response as InnerResponse,
};
use reqwest_middleware::{
    ClientBuilder, ClientWithMiddleware, Middleware, Next, Result as MwResult,
};
use reqwest_tracing::TracingMiddleware;
use serde::de::DeserializeOwned;
use zeroize::Zeroizing;

use crate::error::{ApiError, ApiResult};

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
}

/// Public-facing typed client wrapper.
///
/// We deliberately keep the inner handle generic so the rest of the
/// codebase can decide whether to share a single client per process or
/// spin one up per call. The tracing + header layers remain in place
/// either way.
///
/// The struct holds:
///
/// * an immutable [`ClientConfig`] half (tenant id, timeouts), and
/// * an optional bearer token wrapped in `Zeroizing<String>`.
///
/// Callers that need to rotate the token should re-build the client via
/// [`ApiClient::with_token`] / [`ApiClient::clear_token`] instead of
/// mutating the inner handle. That keeps every drop of the previous
/// client the explicit wipe point for the previous token.
#[derive(Clone)]
pub struct ApiClient {
    config: ClientConfig,
    inner: ClientWithMiddleware,
}

impl ApiClient {
    /// Build an [`ApiClient`] for the given config and an optional bearer
    /// token. If `token` is `Some`, every outbound request will carry an
    /// `Authorization: Bearer <token>` header (see
    /// [`AuthHeaderMiddleware`]).
    pub fn new(config: &ClientConfig, token: Option<Zeroizing<String>>) -> Result<Self, ApiError> {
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
            .with(AuthHeaderMiddleware::new(token))
            .build();

        Ok(Self {
            config: config.clone(),
            inner,
        })
    }

    /// Rebuild the client with a fresh bearer token. The previous
    /// [`ApiClient`] (and its middleware chain, if any) is dropped by the
    /// caller — at that point the zeroized token inside that previous
    /// client is wiped.
    ///
    /// The clone is intentional: cloning keeps ownership at the call
    /// site, so the caller can choose how to scope the lifetime of the
    /// old client.
    pub fn with_token(&self, token: Zeroizing<String>) -> Result<Self, ApiError> {
        ApiClient::new(&self.config, Some(token))
    }

    /// Rebuild the client with the bearer token cleared. Useful when the
    /// user signs out or the session is otherwise invalidated.
    pub fn without_token(&self) -> Result<Self, ApiError> {
        ApiClient::new(&self.config, None)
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
/// when a session token has been installed on the [`ApiClient`].
///
/// Tokens are wrapped in `Zeroizing<String>` and live only inside this
/// middleware. They never appear in logs, error messages, or debugging
/// structures — see the Oxidation secret-zeroize rules.
///
/// We do not refresh or rotate tokens here: rotation belongs to the
/// session layer (`taim-member::backend::session`), which calls
/// [`ApiClient::with_token`] / [`ApiClient::without_token`] to rebuild
/// the client. Trying to hot-swap tokens inside this middleware would
/// require an `ArcSwap` and concurrent interior mutability, which both
/// complicate ownership without buying anything — sign-in / sign-out
/// happens at human timescales, not request timescales.
#[derive(Clone)]
pub struct AuthHeaderMiddleware {
    token: Option<Zeroizing<String>>,
}

impl std::fmt::Debug for AuthHeaderMiddleware {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthHeaderMiddleware")
            .field("token", &"<redacted>")
            .finish()
    }
}

impl AuthHeaderMiddleware {
    pub fn new(token: Option<Zeroizing<String>>) -> Self {
        Self { token }
    }

    /// Borrow the token for inspection without leaking it. The returned
    /// reference is owned by the middleware; clone only inside controlled
    /// code paths.
    pub fn token(&self) -> Option<&Zeroizing<String>> {
        self.token.as_ref()
    }
}

// Manual `Debug` keeps the bearer token out of any `{:?}` output, which
// matches the lifetime rules in the OxideTerm secret-zeroize guidance.
impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient")
            .field("config", &self.config)
            .field("token", &"<redacted>")
            .field("inner", &"<reqwest-middleware client>")
            .finish()
    }
}

#[async_trait]
impl Middleware for AuthHeaderMiddleware {
    async fn handle(
        &self,
        mut req: Request,
        extensions: &mut http::Extensions,
        next: Next<'_>,
    ) -> MwResult<reqwest::Response> {
        if let Some(token) = self.token.as_ref() {
            // Header-value validation rejects non-visible-ASCII bytes.
            // Bearer tokens from the backend are confirmed-ASCII hex /
            // base64 shapes; if that ever changes we should propagate
            // the error rather than silently drop the header.
            let value = HeaderValue::from_str(&format!("Bearer {}", &**token)).map_err(|_| {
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
    fn auth_middleware_holds_token_until_drop() {
        let token = Zeroizing::new("redacted-token".to_string());
        let mw = AuthHeaderMiddleware::new(Some(token));
        assert_eq!(mw.token().map(|t| t.as_str()), Some("redacted-token"));
        drop(mw);
        // Nothing to assert on after drop without unsafe poking into the
        // allocator, but the `Drop` impl prevents double-use.
    }

    #[test]
    fn auth_middleware_without_token_is_inert() {
        let mw = AuthHeaderMiddleware::new(None);
        assert!(mw.token().is_none());
    }

    #[test]
    fn api_client_without_token_constructs() {
        let cfg = ClientConfig::for_tenant(7);
        let _client = ApiClient::new(&cfg, None).expect("api client builds");
    }

    #[test]
    fn api_client_with_token_round_trips_through_with_token() {
        let cfg = ClientConfig::for_tenant(11);
        let initial = ApiClient::new(
            &cfg,
            Some(Zeroizing::new("session-token".to_string())),
        )
        .expect("api client builds");
        // `with_token` must produce a fresh client. The deep claim
        // ("header is absent on real requests") needs a network
        // integration test, not a unit test.
        let rotated = initial
            .with_token(Zeroizing::new("rotated-token".to_string()))
            .expect("with_token rebuild works");
        let _ = rotated;
    }

    #[test]
    fn api_client_without_token_round_trips_through_clear_token() {
        let cfg = ClientConfig::for_tenant(11);
        let initial = ApiClient::new(
            &cfg,
            Some(Zeroizing::new("session-token".to_string())),
        )
        .expect("api client builds");
        // The rebuild must not carry the old token. We can only assert
        // that the builder accepted the new shape; the deeper claim
        // ("header is absent on real requests") needs a network
        // integration test, not a unit test.
        let cleared = initial.without_token().expect("clear-token rebuild works");
        let _ = cleared;
    }
}
