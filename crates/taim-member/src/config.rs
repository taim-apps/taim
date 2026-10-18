//! Runtime configuration for the Taim account sign-in flow.
//!
//! The configuration is intentionally small: everything else (Apple client
//! secrets, OAuth client id, tenant id) lives server-side in
//! `system_social_client`. The Rust client only needs the coordinates of the
//! backend and the public SPA landing page.
//!
//! Environment variables
//! ---------------------
//!
//! | Variable | Required | Default source | Notes |
//! |---|---|---|---|
//! | `TAIM_ENV` | no | — | `local` or `prod`. Unknown value fails fast. |
//! | `TAIM_BACKEND_BASE_URL` | no (required after fallback chain) | `TAIM_ENV` profile → compile mode (`debug`=local, `release`=prod) | Must start with `http://` or `https://`. |
//! | `TAIM_TENANT_ID` | no (required after fallback chain) | `TAIM_ENV` profile → compile mode | Decimal integer. |
//! | `TAIM_LANDING_PAGE_URL` | yes | — | Must be `https://` (Apple form_post constraint). No profile default: SPA host is a separate decision. |
//! | `TAIM_WEB_POLL_TIMEOUT_SECS` | no | 120 | Must be `>=` poll interval. |
//! | `TAIM_WEB_POLL_INTERVAL_MS` | no | 1000 | Must be `> 0`. |
//!
//! Resolution order
//! ----------------
//!
//! 1. `TAIM_ENV` selects a profile. Unknown values fail fast.
//! 2. Each field is taken from an explicit `TAIM_*` variable if set, otherwise
//!    from the profile's default, otherwise from the compile-mode default.
//!    Explicit values always win.
//! 3. The resolved config is validated.
//!
//! The reason explicit values win over profile defaults: a deployment that
//! needs to point at a staging backend only sets `TAIM_BACKEND_BASE_URL`
//! while keeping `TAIM_ENV=prod` for everything else. The alternative
//! (profile-only) would force operators to set every field per environment,
//! which is the same number of variables as today and offers no new
//! affordance.
//!
//! The reason compile mode is the *last* fallback (not the first): a
//! developer's `cargo run` should land on the local backend, and an App
//! Store build (`cargo build --release`) should land on prod, but a
//! developer who runs `cargo run --release` to smoke-test the release
//! binary can still override with `TAIM_ENV=local`. Putting compile mode
//! first would lock that path out.
//!
//! `landing_page_url` is intentionally *not* baked into the `prod` profile
//! even though we know the backend domain. The Apple form_post target is a
//! SPA endpoint, not the API endpoint, and the SPA host is not derivable
//! from the API host without a separate decision. The dev path keeps the
//! same rule: a local profile gets a local backend, but the landing page
//! still has to be supplied explicitly (typically a ngrok/dev-tunnel URL),
//! because Apple's form_post requires HTTPS regardless of the deployment
//! stage.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Public configuration values. Construct via [`TaimMemberConfig::from_env`]
/// when the GUI is wiring it up at process start; tests can build the struct
/// directly or use [`resolve_with_overrides`](TaimEnv::resolve_with_overrides)
/// to exercise the profile path without touching process-wide state.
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
    /// Build a config from process-wide environment variables. See the
    /// module-level documentation for resolution order and required values.
    pub fn from_env() -> Result<Self, crate::error::TaimMemberError> {
        TaimEnv::resolve_with_overrides(std::env::var("TAIM_ENV").ok().as_deref(), |name| {
            std::env::var(name).ok()
        })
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
        if !self.backend_base_url.starts_with("http://")
            && !self.backend_base_url.starts_with("https://")
        {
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
        format!(
            "{}/member/auth/oauth-callback",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// The `/apple/login-status` endpoint on the configured backend.
    pub fn login_status_url(&self) -> String {
        format!(
            "{}/member/auth/apple/login-status",
            self.backend_base_url.trim_end_matches('/')
        )
    }
}

/// Named deployment profile selected by `TAIM_ENV`. The profile only
/// supplies defaults; every field can still be overridden by an explicit
/// `TAIM_*` variable so operators can point at staging without changing
/// the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaimEnv {
    Local,
    Prod,
}

impl TaimEnv {
    /// Parse the raw value of `TAIM_ENV`. Unknown values fail fast with the
    /// same [`Misconfigured`](crate::error::TaimMemberError::Misconfigured)
    /// variant that other configuration errors use, so the GUI can route
    /// the failure to the same "contact support" path.
    pub fn parse(raw: &str) -> Result<Self, crate::error::TaimMemberError> {
        match raw.trim() {
            "local" => Ok(TaimEnv::Local),
            "prod" => Ok(TaimEnv::Prod),
            other => Err(crate::error::TaimMemberError::Misconfigured(format!(
                "TAIM_ENV must be 'local' or 'prod', got {other:?}"
            ))),
        }
    }

    /// Per-profile defaults. `landing_page_url` is intentionally absent
    /// because the Apple form_post target is a SPA endpoint whose host
    /// cannot be derived from the API host. See the module-level
    /// documentation for the rationale.
    ///
    /// Compile-mode fallback: when `TAIM_ENV` is not set and the caller
    /// has not exported `TAIM_BACKEND_BASE_URL` either, the default
    /// depends on the *build mode* rather than the runtime environment.
    /// `debug` builds default to the local yudao-pro backend so a
    /// developer's `cargo run` lands on the right host without any
    /// configuration; `release` builds default to the prod backend so
    /// the App Store binary does not require the operator to export
    /// `TAIM_ENV=prod`. Either side can still be overridden by an
    /// explicit `TAIM_ENV` or an explicit `TAIM_BACKEND_BASE_URL`.
    fn default_backend_base_url(self) -> &'static str {
        match self {
            TaimEnv::Local => "http://127.0.0.1:48080",
            TaimEnv::Prod => "https://app-api.betop.vip",
        }
    }

    /// Compile-mode fallback for the no-profile path. Returned as an
    /// `(option, value)` so the resolver can prefer the explicit profile
    /// when one is set, otherwise fall back to the build-mode default.
    fn compile_mode_backend_default() -> &'static str {
        if cfg!(debug_assertions) {
            "http://127.0.0.1:48080"
        } else {
            "https://app-api.betop.vip"
        }
    }

    fn compile_mode_tenant_default() -> u64 {
        // Both build modes currently use the same tenant. The branch is
        // here on purpose: a future split (e.g. a separate staging
        // tenant for release builds) should not require touching
        // every call site.
        if cfg!(debug_assertions) { 162 } else { 162 }
    }

    /// Per-profile default for `tenant_id`. Today both environments point
    /// at the same tenant (162). The profile still carries the field so a
    /// future split (e.g. `staging` profile) does not require touching
    /// every call site.
    fn default_tenant_id(self) -> u64 {
        match self {
            TaimEnv::Local | TaimEnv::Prod => 162,
        }
    }

    /// Resolve a config from an optional `TAIM_ENV` value plus an `env`
    /// accessor that returns the raw value of an arbitrary `TAIM_*`
    /// variable. `env` returning `None` means "variable not set".
    ///
    /// Exposed (not inlined into `from_env`) so tests can pass a closure
    /// that reads from a `HashMap` instead of mutating process-wide
    /// environment, which would race other tests in the same process.
    pub fn resolve_with_overrides<F>(
        env_value: Option<&str>,
        env: F,
    ) -> Result<TaimMemberConfig, crate::error::TaimMemberError>
    where
        F: Fn(&str) -> Option<String>,
    {
        use crate::error::TaimMemberError;

        // Profile selection. `None` means "no profile" — every field must
        // then come from an explicit variable, preserving the pre-profile
        // behaviour for callers that have not migrated to `TAIM_ENV` yet.
        let profile = match env_value {
            Some(raw) => Some(Self::parse(raw)?),
            None => None,
        };

        let pick_string =
            |name: &str, default: Option<&'static str>| -> Result<String, TaimMemberError> {
                match env(name) {
                    Some(value) if !value.trim().is_empty() => Ok(value),
                    Some(_) => Err(TaimMemberError::Misconfigured(format!("{name} is empty"))),
                    None => default.map(str::to_owned).ok_or_else(|| {
                        TaimMemberError::Misconfigured(format!("{name} is not set"))
                    }),
                }
            };

        let pick_u64 = |name: &str, default: Option<u64>| -> Result<u64, TaimMemberError> {
            match env(name) {
                Some(value) if !value.trim().is_empty() => value
                    .trim()
                    .parse::<u64>()
                    .map_err(|err| TaimMemberError::Misconfigured(format!("{name}: {err}"))),
                Some(_) => Err(TaimMemberError::Misconfigured(format!("{name} is empty"))),
                None => default
                    .ok_or_else(|| TaimMemberError::Misconfigured(format!("{name} is not set"))),
            }
        };

        let pick_duration_secs = |name: &str, default: u64| -> Result<Duration, TaimMemberError> {
            match env(name) {
                Some(value) if !value.trim().is_empty() => value
                    .trim()
                    .parse::<u64>()
                    .map(Duration::from_secs)
                    .map_err(|err| TaimMemberError::Misconfigured(format!("{name}: {err}"))),
                Some(_) => Err(TaimMemberError::Misconfigured(format!("{name} is empty"))),
                None => Ok(Duration::from_secs(default)),
            }
        };

        let pick_duration_millis =
            |name: &str, default: u64| -> Result<Duration, TaimMemberError> {
                match env(name) {
                    Some(value) if !value.trim().is_empty() => value
                        .trim()
                        .parse::<u64>()
                        .map(Duration::from_millis)
                        .map_err(|err| TaimMemberError::Misconfigured(format!("{name}: {err}"))),
                    Some(_) => Err(TaimMemberError::Misconfigured(format!("{name} is empty"))),
                    None => Ok(Duration::from_millis(default)),
                }
            };

        let backend_base_url = pick_string(
            "TAIM_BACKEND_BASE_URL",
            profile
                .map(TaimEnv::default_backend_base_url)
                .or(Some(Self::compile_mode_backend_default())),
        )?;
        let tenant_id = pick_u64(
            "TAIM_TENANT_ID",
            profile
                .map(TaimEnv::default_tenant_id)
                .or(Some(Self::compile_mode_tenant_default())),
        )?;
        // No profile default for the landing page: see module docs.
        let landing_page_url = pick_string("TAIM_LANDING_PAGE_URL", None)?;
        let web_poll_timeout = pick_duration_secs("TAIM_WEB_POLL_TIMEOUT_SECS", 120)?;
        let web_poll_interval = pick_duration_millis("TAIM_WEB_POLL_INTERVAL_MS", 1000)?;

        let config = TaimMemberConfig {
            backend_base_url,
            tenant_id,
            landing_page_url,
            web_poll_timeout,
            web_poll_interval,
        };
        config.validate()?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Build an `env` accessor backed by a `HashMap`. Tests pass this to
    /// [`TaimEnv::resolve_with_overrides`] instead of mutating
    /// `std::env`, which is `unsafe` under the Rust 2024 edition and
    /// races with other tests in the same process.
    fn env_from<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        move |name: &str| map.get(name).map(|v| v.to_string())
    }

    #[test]
    fn prod_profile_fills_backend_and_tenant_but_not_landing_page() {
        // The prod profile knows the API host and the tenant, but the
        // landing page host is a separate decision and must be supplied
        // explicitly. We do not set `TAIM_LANDING_PAGE_URL` here, so
        // resolution must fail and the error must name the missing
        // field. A regression that quietly defaulted the landing page
        // (or coerced the API host into the landing page) would surface
        // here as a successful resolve with a wrong field.
        let env = env_from(&[("TAIM_ENV", "prod")]);
        let err = TaimEnv::resolve_with_overrides(Some("prod"), env).unwrap_err();
        match err {
            crate::error::TaimMemberError::Misconfigured(msg) => {
                assert!(
                    msg.contains("TAIM_LANDING_PAGE_URL"),
                    "error should name the missing field, got: {msg}"
                );
            }
            other => panic!("expected Misconfigured, got {other:?}"),
        }
    }

    #[test]
    fn local_profile_picks_localhost_backend() {
        // The local profile points at 127.0.0.1:48080 so a developer
        // running the yudao-java backend locally only has to set
        // `TAIM_ENV=local` plus the landing page. A regression that
        // accidentally swapped the local/prod URLs would surface here
        // as a connection to a different host.
        let env = env_from(&[
            ("TAIM_ENV", "local"),
            (
                "TAIM_LANDING_PAGE_URL",
                "https://example.ngrok.app/desktop-login",
            ),
        ]);
        let cfg = TaimEnv::resolve_with_overrides(Some("local"), env).unwrap();
        assert_eq!(cfg.backend_base_url, "http://127.0.0.1:48080");
        assert_eq!(cfg.tenant_id, 162);
        assert_eq!(
            cfg.landing_page_url,
            "https://example.ngrok.app/desktop-login"
        );
    }

    #[test]
    fn explicit_variable_overrides_profile_default() {
        // The resolution contract: explicit variables always win. A
        // staging deployment that wants the prod profile's tenant but a
        // staging backend only needs to set `TAIM_BACKEND_BASE_URL`.
        let env = env_from(&[
            ("TAIM_ENV", "prod"),
            ("TAIM_BACKEND_BASE_URL", "https://staging.example.com"),
            (
                "TAIM_LANDING_PAGE_URL",
                "https://staging.example.com/desktop-login",
            ),
        ]);
        let cfg = TaimEnv::resolve_with_overrides(Some("prod"), env).unwrap();
        assert_eq!(cfg.backend_base_url, "https://staging.example.com");
        assert_eq!(
            cfg.tenant_id, 162,
            "profile default should still apply for tenant"
        );
    }

    #[test]
    fn unknown_env_value_is_rejected() {
        // `TAIM_ENV=staging` is a plausible typo. We fail fast instead
        // of silently falling through, because a silent fallback to
        // "no profile" would let the operator believe they are in
        // staging when they are not.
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
    fn no_profile_keeps_pre_profile_resolution_path() {
        // A caller that has not set `TAIM_ENV` (e.g. an existing build
        // that pre-dates the profile feature) must still get a working
        // config: every field is either explicitly set or filled by the
        // compile-mode fallback. We exercise the explicit-variable path
        // here and pin the compile-mode fallback in a separate test
        // so that a regression in one does not hide a regression in
        // the other.
        let env = env_from(&[
            ("TAIM_BACKEND_BASE_URL", "https://api.taim.app"),
            ("TAIM_TENANT_ID", "162"),
            (
                "TAIM_LANDING_PAGE_URL",
                "https://auth.taim.app/desktop-login",
            ),
        ]);
        let cfg = TaimEnv::resolve_with_overrides(None, env).unwrap();
        assert_eq!(cfg.backend_base_url, "https://api.taim.app");
        assert_eq!(cfg.tenant_id, 162);
        assert_eq!(cfg.landing_page_url, "https://auth.taim.app/desktop-login");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_build_default_when_no_env_and_no_overrides() {
        // With no `TAIM_ENV` and no explicit `TAIM_BACKEND_BASE_URL`,
        // a debug build must fall back to the local yudao-pro host
        // so `cargo run` on a developer machine works out of the
        // box. A regression that hard-coded the prod host here would
        // silently send dev traffic at the live API.
        let env = env_from(&[(
            "TAIM_LANDING_PAGE_URL",
            "https://example.ngrok.app/desktop-login",
        )]);
        let cfg = TaimEnv::resolve_with_overrides(None, env).unwrap();
        assert_eq!(cfg.backend_base_url, "http://127.0.0.1:48080");
        assert_eq!(cfg.tenant_id, 162);
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn release_build_default_when_no_env_and_no_overrides() {
        // Symmetric to the debug case. A release build (the one that
        // ships to the App Store) must default to the prod backend
        // when the operator has not set `TAIM_ENV=prod` explicitly.
        let env = env_from(&[(
            "TAIM_LANDING_PAGE_URL",
            "https://auth.betop.vip/desktop-login",
        )]);
        let cfg = TaimEnv::resolve_with_overrides(None, env).unwrap();
        assert_eq!(cfg.backend_base_url, "https://app-api.betop.vip");
        assert_eq!(cfg.tenant_id, 162);
    }
}
