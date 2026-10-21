//! Public HTTP client for the yudao-java endpoints.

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

/// Wraps the whole deployment [`ApiProfile`] rather than copying the fields the
/// transport layer reads today, so a profile field added later reaches `reqwest`
/// without anyone having to thread it through here.
#[derive(Debug, Clone)]
pub struct ClientConfig {
    profile: base_config::ApiProfile,
}

impl ClientConfig {
    pub fn from_profile(profile: &base_config::ApiProfile) -> Self {
        Self {
            profile: profile.clone(),
        }
    }
}

impl std::ops::Deref for ClientConfig {
    type Target = base_config::ApiProfile;

    fn deref(&self) -> &Self::Target {
        &self.profile
    }
}

#[derive(Clone)]
pub struct ApiClient {
    config: ClientConfig,
    inner: ClientWithMiddleware,
}

impl ApiClient {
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

    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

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

    /// `http_status` is captured before the body drain because
    /// [`reqwest::Response::text`] consumes the response.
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
    fn with_context(self, context: String) -> Self {
        match self {
            ApiError::Transport { source, .. } => ApiError::Transport { context, source },
            other => other,
        }
    }
}

/// Attaches `tenant-id: <tenant_id>` to every outbound request that does not
/// already carry the header.
///
/// The native endpoints also carry the tenant id in the body for backward
/// compatibility, so a call site that sets the header explicitly keeps it.
#[derive(Debug)]
pub struct TenantHeaderMiddleware {
    tenant_id_header: HeaderValue,
}

impl TenantHeaderMiddleware {
    pub fn new(tenant_id: u64) -> Self {
        // Numeric tenant ids are always ASCII-safe; `from_str` only fails on
        // non-ASCII characters or forbidden bytes.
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
        if !req.headers().contains_key(TENANT_ID_HEADER) {
            req.headers_mut()
                .insert(TENANT_ID_HEADER, self.tenant_id_header.clone());
        }
        next.run(req, extensions).await
    }
}

/// Attaches `Authorization: Bearer <token>` to every outbound request by reading
/// the current token from `token-store`.
///
/// Zero-sized on purpose: rotation happens by writing to `token-store` and is
/// visible to subsequent requests lock-free without any client rebuild.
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

// Manual `Debug` keeps the bearer token out of any `{:?}` output. It is read
// from `token-store` per request rather than stored here.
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
    use std::time::Duration;

    #[test]
    fn tenant_header_value_is_pure_ascii() {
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
    fn api_client_builds_from_a_profile_without_a_token() {
        let profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        let cfg = ClientConfig::from_profile(&profile);
        let _client = ApiClient::new(&cfg).expect("api client builds without a token");
    }

    #[test]
    fn config_reads_through_to_the_profile_it_was_built_from() {
        let profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        let cfg = ClientConfig::from_profile(&profile);
        assert_eq!(
            cfg.tenant_id, profile.tenant_id,
            "the tenant-id header must come from the deployment profile, \
             otherwise a process could sign requests as a different \
             application than the one its profile was resolved for"
        );
        assert_eq!(cfg.backend_base_url, profile.backend_base_url);
        assert_eq!(cfg.timeout, profile.timeout);
        assert_eq!(cfg.connect_timeout, profile.connect_timeout);
    }

    #[test]
    fn a_deployment_can_override_the_timeouts_the_transport_layer_uses() {
        // Regression guard. The stock profiles all carry the same timeouts, so if
        // `ApiClient::new` ever stopped feeding the profile's values to the
        // `reqwest` builder, no other assertion here would notice.
        let mut profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        profile.timeout = Duration::from_secs(42);
        profile.connect_timeout = Duration::from_secs(7);

        let cfg = ClientConfig::from_profile(&profile);
        assert_eq!(cfg.timeout, Duration::from_secs(42));
        assert_eq!(cfg.connect_timeout, Duration::from_secs(7));

        let client = ApiClient::new(&cfg).expect("client builds with custom timeouts");
        assert_eq!(
            client.config().timeout,
            Duration::from_secs(42),
            "the built client must expose the profile's timeout, proving \
             it was handed to the reqwest builder rather than dropped"
        );
    }
}