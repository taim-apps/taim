//! Runtime configuration for the Taim account sign-in flow.
//!
//! The configuration is intentionally small: everything else (Apple client
//! secrets, OAuth client id, tenant id) lives server-side in
//! `system_social_client`. The Rust client only needs the coordinates of the
//! backend and the public SPA landing page.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Public configuration values. Construct via [`TaimMemberConfig::from_env`]
/// when the GUI is wiring it up at process start; tests can build the struct
/// directly.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaimMemberConfig {
    /// Base URL of the yudao-java backend, e.g. `https://api.taim.app`.
    /// Must not carry a trailing slash. The backend exposes the four Apple
    /// endpoints documented in `鉴权和用户数据加密/Apple 登录与 OAuth2 网页授权实施方案.md`.
    pub backend_base_url: String,

    /// Tenant number passed to `/member/auth/oauth-callback` on the native
    /// path. The header form is not used because the request goes over a
    /// Bearer-less public endpoint, so the tenant is identified inline.
    pub tenant_id: u64,

    /// Full URL of the SPA landing page that orchestrates the Web OAuth
    /// bridge, e.g. `https://auth.taim.app/desktop-login`. Must use HTTPS per
    /// Apple's C3 constraint (which we respect on the client by refusing to
    /// construct a non-HTTPS URL).
    pub landing_page_url: String,

    /// How long [`WebLoginHandle::await_session`] keeps polling before giving
    /// up. The plan documents 120s as the default; tests override to keep
    /// mock servers short.
    pub web_poll_timeout: Duration,

    /// How often to poll `/member/auth/apple/login-status` while waiting for
    /// the bridge. Apple form_post + user think-time is comfortably below 1s
    /// in practice, but we keep the default at 1s to leave headroom.
    pub web_poll_interval: Duration,
}

impl TaimMemberConfig {
    /// Build a config from process-wide environment variables. Missing
    /// variables surface as [`TaimMemberError::Misconfigured`].
    ///
    /// | Variable | Required | Default |
    /// |---|---|---|
    /// | `TAIM_BACKEND_BASE_URL` | yes | — |
    /// | `TAIM_TENANT_ID` | yes | — |
    /// | `TAIM_LANDING_PAGE_URL` | yes | — |
    /// | `TAIM_WEB_POLL_TIMEOUT_SECS` | no | 120 |
    /// | `TAIM_WEB_POLL_INTERVAL_MS` | no | 1000 |
    pub fn from_env() -> Result<Self, crate::error::TaimMemberError> {
        use crate::error::TaimMemberError;

        let backend_base_url = require_env("TAIM_BACKEND_BASE_URL")?;
        let tenant_id = require_env("TAIM_TENANT_ID")?
            .parse::<u64>()
            .map_err(|err| TaimMemberError::Misconfigured(format!("TAIM_TENANT_ID: {err}")))?;
        let landing_page_url = require_env("TAIM_LANDING_PAGE_URL")?;
        let web_poll_timeout = Duration::from_secs(parse_env_or("TAIM_WEB_POLL_TIMEOUT_SECS", 120)?);
        let web_poll_interval = Duration::from_millis(parse_env_or("TAIM_WEB_POLL_INTERVAL_MS", 1000)?);

        let config = Self {
            backend_base_url,
            tenant_id,
            landing_page_url,
            web_poll_timeout,
            web_poll_interval,
        };
        config.validate()?;
        Ok(config)
    }

    /// Reject obviously-broken values before they reach the network layer.
    /// Called by [`from_env`](Self::from_env); callers that build the struct
    /// directly should invoke this explicitly.
    pub fn validate(&self) -> Result<(), crate::error::TaimMemberError> {
        use crate::error::TaimMemberError;

        if self.backend_base_url.trim_end_matches('/').is_empty() {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_BACKEND_BASE_URL is empty".into(),
            ));
        }
        if !self.backend_base_url.starts_with("http://") && !self.backend_base_url.starts_with("https://") {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_BACKEND_BASE_URL must start with http:// or https://".into(),
            ));
        }
        // C3: Apple's `redirect_uri` must be HTTPS, and the SPA landing page
        // sits on the same origin as that `redirect_uri`, so refusing HTTP
        // here also keeps the client from racing the server's HTTPS check.
        if !self.landing_page_url.starts_with("https://") {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_LANDING_PAGE_URL must use https://".into(),
            ));
        }
        if self.web_poll_interval.is_zero() {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_WEB_POLL_INTERVAL_MS must be > 0".into(),
            ));
        }
        if self.web_poll_timeout < self.web_poll_interval {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_WEB_POLL_TIMEOUT_SECS must be >= TAIM_WEB_POLL_INTERVAL_MS".into(),
            ));
        }
        Ok(())
    }

    /// The `/oauth-callback` endpoint on the configured backend.
    pub fn oauth_callback_url(&self) -> String {
        format!("{}/member/auth/oauth-callback", self.backend_base_url.trim_end_matches('/'))
    }

    /// The `/apple/login-status` endpoint on the configured backend.
    pub fn login_status_url(&self) -> String {
        format!("{}/member/auth/apple/login-status", self.backend_base_url.trim_end_matches('/'))
    }
}

fn require_env(name: &str) -> Result<String, crate::error::TaimMemberError> {
    use crate::error::TaimMemberError;
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(TaimMemberError::Misconfigured(format!(
            "{name} is not set"
        ))),
    }
}

fn parse_env_or<T>(name: &str, default: T) -> Result<T, crate::error::TaimMemberError>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    use crate::error::TaimMemberError;
    match std::env::var(name) {
        Ok(raw) => raw
            .parse::<T>()
            .map_err(|err| TaimMemberError::Misconfigured(format!("{name}: {err}"))),
        Err(_) => Ok(default),
    }
}
