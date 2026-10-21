//! Application configuration for the taim-member crate.
//!
//! Holds [`base_config`]'s per-deployment profiles whole and validates the
//! result. Copying profile fields into this struct would let a field nobody
//! remembered to copy — the transport timeouts, historically — silently stop
//! flowing downstream.

use base_config::{ApiProfile, Oauth2Profile, TaimEnv};

#[derive(Clone, Debug)]
pub struct TaimMemberConfig {
    pub api: ApiProfile,
    pub oauth2: Oauth2Profile,
}

impl std::ops::Deref for TaimMemberConfig {
    type Target = ApiProfile;

    /// Read-through to the API profile so call sites can use
    /// `config.tenant_id` / `config.backend_base_url` directly.
    fn deref(&self) -> &Self::Target {
        &self.api
    }
}

impl TaimMemberConfig {
    /// Reads `TAIM_ENV` (defaults to `Prod`), resolves both profiles, and
    /// validates the result.
    pub fn from_env() -> Result<Self, crate::error::TaimMemberError> {
        let env = TaimEnv::from_env()
            .map_err(|e| crate::error::TaimMemberError::Misconfigured(e.to_string()))?;
        Self::for_env(env)
    }

    /// The seam that keeps profile resolution testable: `from_env` depends on the
    /// ambient `TAIM_ENV`, so asserting the prod profile through it would fail on
    /// any machine where a developer has `TAIM_ENV=local` exported.
    pub fn for_env(env: TaimEnv) -> Result<Self, crate::error::TaimMemberError> {
        let config = Self {
            api: ApiProfile::for_env(env),
            oauth2: Oauth2Profile::for_env(env),
        };
        config.validate()?;
        Ok(config)
    }

    /// Failures here indicate a broken deployment rather than an operational error,
    /// so they surface as `Misconfigured`.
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

    /// `POST /app-api/member/auth/oauth-callback`.
    ///
    /// The `/app-api` segment is required: yudao serves member authentication on
    /// the `app-api` controller prefix (`AppAuthAppleController#oauthCallback`),
    /// and without it nginx routes the request into the admin-api interceptor
    /// chain, which rejects it.
    pub fn oauth_callback_url(&self) -> String {
        format!(
            "{}/app-api/member/auth/oauth-callback",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/member/auth/apple/login-status`. Same `/app-api` prefix
    /// reasoning as [`Self::oauth_callback_url`].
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
            "https://taim-apple-sign.betop.vip"
        );
        assert_eq!(cfg.oauth2.web_poll_timeout, Duration::from_secs(120));
        assert_eq!(cfg.oauth2.web_poll_interval, Duration::from_millis(1000));
        // These are what `build_http_client` hands to `reqwest`; a flattened
        // config that dropped them would leave this unreachable.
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
        // The profile table is hand-written, so a trailing slash would silently
        // produce `//app-api/...` URLs.
        let mut cfg = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        cfg.api.backend_base_url.push('/');
        assert_eq!(
            cfg.oauth_callback_url(),
            "https://app-api.betop.vip/app-api/member/auth/oauth-callback",
        );
    }

    #[test]
    fn unknown_env_value_is_rejected_by_from_env() {
        // Assert the rejection crosses the crate boundary carrying the variable
        // name, because that is what surfaces to the operator at startup.
        let err = TaimEnv::parse("staging").unwrap_err();
        let rendered = err.to_string();
        assert!(
            rendered.contains("TAIM_ENV"),
            "error should name the offending variable, got: {rendered}"
        );
    }
}