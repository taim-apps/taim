use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaimMemberConfig {
    pub backend_base_url: String,
    pub tenant_id: u64,
    pub landing_page_url: String,
    pub web_poll_timeout: Duration,
    pub web_poll_interval: Duration,
}

impl TaimMemberConfig {
    pub fn from_env() -> Result<Self, crate::error::TaimMemberError> {
        TaimEnv::resolve_with_overrides(std::env::var("TAIM_ENV").ok().as_deref(), |_| None)
    }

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

    pub fn oauth_callback_url(&self) -> String {
        format!(
            "{}/member/auth/oauth-callback",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    pub fn login_status_url(&self) -> String {
        format!(
            "{}/member/auth/apple/login-status",
            self.backend_base_url.trim_end_matches('/')
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaimEnv {
    Local,
    Prod,
}

struct ProfileDefaults {
    backend_base_url: &'static str,
    tenant_id: u64,
    landing_page_url: &'static str,
}

impl TaimEnv {
    pub fn parse(raw: &str) -> Result<Self, crate::error::TaimMemberError> {
        match raw.trim() {
            "local" => Ok(TaimEnv::Local),
            "prod" => Ok(TaimEnv::Prod),
            other => Err(crate::error::TaimMemberError::Misconfigured(format!(
                "TAIM_ENV must be 'local' or 'prod', got {other:?}"
            ))),
        }
    }

    const PROFILE_DEFAULTS: &[(TaimEnv, ProfileDefaults)] = &[
        (
            TaimEnv::Local,
            ProfileDefaults {
                backend_base_url: "http://127.0.0.1:48080",
                tenant_id: 162,
                landing_page_url: "https://taim-apple-sign.shiningapps.top",
            },
        ),
        (
            TaimEnv::Prod,
            ProfileDefaults {
                backend_base_url: "https://app-api.betop.vip",
                tenant_id: 162,
                landing_page_url: "https://taim-apple-sign.shiningapps.top",
            },
        ),
    ];

    fn profile_defaults(self) -> &'static ProfileDefaults {
        &Self::PROFILE_DEFAULTS
            .iter()
            .find(|(variant, _)| *variant == self)
            .expect("PROFILE_DEFAULTS is missing a row for this TaimEnv variant")
            .1
    }

    fn default_backend_base_url(self) -> &'static str {
        self.profile_defaults().backend_base_url
    }

    fn default_tenant_id(self) -> u64 {
        self.profile_defaults().tenant_id
    }

    fn default_landing_page_url(self) -> &'static str {
        self.profile_defaults().landing_page_url
    }

    pub fn resolve_with_overrides<F>(
        env_value: Option<&str>,
        _env: F,
    ) -> Result<TaimMemberConfig, crate::error::TaimMemberError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let profile = match env_value {
            Some(raw) => Self::parse(raw)?,
            None => TaimEnv::Prod,
        };

        let config = TaimMemberConfig {
            backend_base_url: profile.default_backend_base_url().to_owned(),
            tenant_id: profile.default_tenant_id(),
            landing_page_url: profile.default_landing_page_url().to_owned(),
            web_poll_timeout: Duration::from_secs(120),
            web_poll_interval: Duration::from_millis(1000),
        };
        config.validate()?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_from<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        move |name: &str| map.get(name).map(|v| v.to_string())
    }

    #[test]
    fn prod_profile_fills_all_three_fields() {
        let env = env_from(&[("TAIM_ENV", "prod")]);
        let cfg = TaimEnv::resolve_with_overrides(Some("prod"), env).unwrap();
        assert_eq!(cfg.backend_base_url, "https://app-api.betop.vip");
        assert_eq!(cfg.tenant_id, 162);
        assert_eq!(
            cfg.landing_page_url,
            "https://taim-apple-sign.shiningapps.top"
        );
    }

    #[test]
    fn local_profile_fills_all_three_fields() {
        let env = env_from(&[("TAIM_ENV", "local")]);
        let cfg = TaimEnv::resolve_with_overrides(Some("local"), env).unwrap();
        assert_eq!(cfg.backend_base_url, "http://127.0.0.1:48080");
        assert_eq!(cfg.tenant_id, 162);
        assert_eq!(
            cfg.landing_page_url,
            "https://taim-apple-sign.shiningapps.top"
        );
    }

    #[test]
    fn unknown_env_value_is_rejected() {
        let env = env_from(&[("TAIM_ENV", "staging")]);
        let err = TaimEnv::resolve_with_overrides(Some("staging"), env).unwrap_err();
        match err {
            crate::error::TaimMemberError::Misconfigured(msg) => {
                assert!(
                    msg.contains("TAIM_ENV"),
                    "error should name the offending variable, got: {msg}"
                );
            }
            other => panic!("expected Misconfigured, got {other:?}"),
        }
    }

    #[test]
    fn no_env_defaults_to_prod_profile() {
        let env = env_from(&[]);
        let cfg = TaimEnv::resolve_with_overrides(None, env).unwrap();
        assert_eq!(cfg.backend_base_url, "https://app-api.betop.vip");
        assert_eq!(cfg.tenant_id, 162);
        assert_eq!(
            cfg.landing_page_url,
            "https://taim-apple-sign.shiningapps.top"
        );
    }

    #[test]
    fn profile_defaults_are_unique_per_field() {
        let local_backend = TaimEnv::Local.default_backend_base_url();
        let prod_backend = TaimEnv::Prod.default_backend_base_url();
        assert_ne!(local_backend, prod_backend);
        assert_eq!(
            TaimEnv::Local.default_landing_page_url(),
            TaimEnv::Prod.default_landing_page_url(),
        );
        assert_eq!(
            TaimEnv::Local.default_tenant_id(),
            TaimEnv::Prod.default_tenant_id(),
        );
    }
}
