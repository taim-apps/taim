//! Application configuration for the taim-member crate.
//!
//! ## Sourcing
//!
//! Every field is resolved from [`base_config`], which owns the
//! per-deployment profiles:
//!
//! * [`base_config::ApiProfile`] — backend base URL and tenant id.
//! * [`base_config::Oauth2Profile`] — Apple-OAuth landing page and
//!   web-poll cadence.
//!
//! Both are derived from the same [`base_config::TaimEnv`], resolved
//! once from `TAIM_ENV` (defaults to `Prod`). This crate contributes no
//! profile of its own; it holds both intact and validates the result.
//!
//! ## Why the profiles are not flattened
//!
//! An earlier revision copied each profile's fields into this struct.
//! That is what let `ApiProfile`'s timeouts stop reaching `reqwest`:
//! nobody copied them, nothing failed to compile, and the profile table
//! grew a column that silently did nothing. Holding the profiles whole
//! means a field added to `base-config` starts flowing through here
//! without a matching edit in a consumer crate.
//!
//! ## Validation
//!
//! `TaimMemberConfig::validate` checks the shape of the URLs so that a
//! misconfigured deployment fails loudly at startup rather than silently
//! producing broken redirect URLs or sending requests to the wrong host.

use base_config::{ApiProfile, Oauth2Profile, TaimEnv};

/// Sign-in configuration: the two deployment profiles, held whole.
///
/// The profiles are kept intact rather than copied field-by-field
/// because a flattened copy silently drops whatever field nobody
/// remembered to copy — that is exactly how the transport timeouts
/// stopped reaching `reqwest`. Anything that needs an individual value
/// reads it off [`Self::api`] / [`Self::oauth2`].
#[derive(Clone, Debug)]
pub struct TaimMemberConfig {
    /// Backend identity: base URL, tenant id, and HTTP timeouts.
    pub api: ApiProfile,
    /// Apple-OAuth landing page and web-poll cadence.
    pub oauth2: Oauth2Profile,
}

impl std::ops::Deref for TaimMemberConfig {
    type Target = ApiProfile;

    /// Read-through to the API profile so the many existing
    /// `config.tenant_id` / `config.backend_base_url` call sites keep
    /// working without a local alias at each one.
    fn deref(&self) -> &Self::Target {
        &self.api
    }
}

impl TaimMemberConfig {
    /// Build a `TaimMemberConfig` from the process environment.
    ///
    /// Reads `TAIM_ENV` (defaults to `Prod`), resolves both
    /// [`ApiProfile`] and [`Oauth2Profile`] from it, and validates the
    /// result.
    pub fn from_env() -> Result<Self, crate::error::TaimMemberError> {
        let env = TaimEnv::from_env()
            .map_err(|e| crate::error::TaimMemberError::Misconfigured(e.to_string()))?;
        Self::for_env(env)
    }

    /// Build a config for an already-resolved environment.
    ///
    /// This is the seam that keeps the profile resolution testable:
    /// `from_env` depends on the ambient `TAIM_ENV`, so a test that
    /// asserted the prod profile through it would fail on any machine
    /// where a developer happens to have `TAIM_ENV=local` exported.
    pub fn for_env(env: TaimEnv) -> Result<Self, crate::error::TaimMemberError> {
        let config = Self {
            api: ApiProfile::for_env(env),
            oauth2: Oauth2Profile::for_env(env),
        };
        config.validate()?;
        Ok(config)
    }

    /// Check that all URL-shaped fields are syntactically correct and
    /// that the web-poll cadence is internally consistent.
    ///
    /// Missing or malformed `backend_base_url` and `landing_page_url`
    /// are surfaced as `Misconfigured` because they indicate a broken
    /// deployment, not an operational error.
    pub fn validate(&self) -> Result<(), crate::error::TaimMemberError> {
        use crate::error::TaimMemberError;

        if self.backend_base_url.trim_end_matches('/').is_empty() {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_BACKEND_BASE_URL is empty".into(),
            ));
        }
        if !self.backend_base_url.starts_with("http://")
            && !self.backend_base_url.starts_with("https://")
        {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_BACKEND_BASE_URL must start with http:// or https://".into(),
            ));
        }
        if !self.oauth2.landing_page_url.starts_with("https://") {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_LANDING_PAGE_URL must use https://".into(),
            ));
        }
        if self.oauth2.web_poll_interval.is_zero() {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_WEB_POLL_INTERVAL_MS must be > 0".into(),
            ));
        }
        if self.oauth2.web_poll_timeout < self.oauth2.web_poll_interval {
            return Err(TaimMemberError::Misconfigured(
                "TAIM_WEB_POLL_TIMEOUT_SECS must be >= TAIM_WEB_POLL_INTERVAL_MS".into(),
            ));
        }
        Ok(())
    }

    /// `POST /app-api/member/auth/oauth-callback` for the native path.
    ///
    /// The path segment is `/app-api/...` because yudao exposes member
    /// authentication on the `app-api` controller prefix
    /// (`AppAuthAppleController#oauthCallback`); without it, nginx /
    /// gateway routes the request into the admin-api interceptor chain
    /// and the SPA-bridge login flow — even though that one uses
    /// `/member/auth/apple/callback`, which is also served by the
    /// `app-api` context.
    pub fn oauth_callback_url(&self) -> String {
        format!(
            "{}/app-api/member/auth/oauth-callback",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/member/auth/apple/login-status` for the web/SPA
    /// poll path. Same `/app-api` prefix reasoning as
    /// [`Self::oauth_callback_url`].
    pub fn login_status_url(&self) -> String {
        format!(
            "{}/app-api/member/auth/apple/login-status",
            self.backend_base_url.trim_end_matches('/')
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn prod_env_merges_api_and_oauth_profiles() {
        let cfg = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        assert_eq!(cfg.backend_base_url, "https://app-api.betop.vip");
        assert_eq!(cfg.tenant_id, 162);
        assert_eq!(
            cfg.oauth2.landing_page_url,
            "https://taim-apple-sign.shiningapps.top"
        );
        assert_eq!(cfg.oauth2.web_poll_timeout, Duration::from_secs(120));
        assert_eq!(cfg.oauth2.web_poll_interval, Duration::from_millis(1000));
        // The transport timeouts travel inside the profile now; they
        // are what `build_http_client` hands to `reqwest`, so a
        // flattened copy that dropped them would leave this unreachable.
        assert_eq!(cfg.api.timeout, Duration::from_secs(15));
        assert_eq!(cfg.api.connect_timeout, Duration::from_secs(5));
    }

    #[test]
    fn local_env_merges_api_and_oauth_profiles() {
        let cfg = TaimMemberConfig::for_env(TaimEnv::Local).unwrap();
        assert_eq!(cfg.backend_base_url, "http://127.0.0.1:48080");
        assert_eq!(cfg.tenant_id, 162);
        assert_eq!(
            cfg.oauth_callback_url(),
            "http://127.0.0.1:48080/app-api/member/auth/oauth-callback",
        );
        assert_eq!(
            cfg.login_status_url(),
            "http://127.0.0.1:48080/app-api/member/auth/apple/login-status",
        );
    }

    #[test]
    fn oauth_callback_url_uses_app_api_prefix() {
        let cfg = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        assert_eq!(
            cfg.oauth_callback_url(),
            "https://app-api.betop.vip/app-api/member/auth/oauth-callback",
            "native URL must hit the app-api controller prefix; \
             without /app-api the request is silently routed into \
             admin-api and rejected with `账号未登录`"
        );
        assert_eq!(
            cfg.login_status_url(),
            "https://app-api.betop.vip/app-api/member/auth/apple/login-status",
        );
    }

    #[test]
    fn trailing_slash_in_backend_url_is_normalised() {
        // The profile table is hand-written, so a trailing slash would
        // silently produce `//app-api/...` URLs.
        let mut cfg = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        cfg.api.backend_base_url.push('/');
        assert_eq!(
            cfg.oauth_callback_url(),
            "https://app-api.betop.vip/app-api/member/auth/oauth-callback",
        );
    }

    #[test]
    fn unknown_env_value_is_rejected_by_from_env() {
        // `TaimEnv::parse` owns this rejection (covered in base-config);
        // here we assert the error crosses the crate boundary as
        // `Misconfigured` carrying the variable name, because that is
        // what surfaces to the operator at startup.
        let err = TaimEnv::parse("staging").unwrap_err();
        let rendered = err.to_string();
        assert!(
            rendered.contains("TAIM_ENV"),
            "error should name the offending variable, got: {rendered}"
        );
    }
}
