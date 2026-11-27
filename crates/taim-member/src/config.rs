//! Application configuration for the taim-member crate.
//!
//! Holds [`base_config`]'s per-deployment API profile whole and validates the
//! result. Copying profile fields into this struct would let a field nobody
//! remembered to copy — the transport timeouts, historically — silently stop
//! flowing downstream.
//!
//! [`Oauth2Profile`] lives here rather than in `base_config` because every one
//! of its fields is read by a single module, `crate::apple::web`; nothing
//! outside this crate signs in through the SPA bridge. It still keys off
//! [`TaimEnv`] so the two profiles cannot drift apart when a new environment is
//! added.

use base_config::{ApiProfile, TaimEnv};
use std::time::Duration;

/// Apple-OAuth profile: landing page host and web-poll cadence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Oauth2Profile {
    /// Always `https://` — the login id rides on the query string.
    pub landing_page_url: String,
    pub web_poll_timeout: Duration,
    pub web_poll_interval: Duration,
}

struct Oauth2ProfileDefaults {
    landing_page_url: &'static str,
    web_poll_timeout_secs: u64,
    web_poll_interval_ms: u64,
}

const PROFILE_DEFAULTS: &[(TaimEnv, Oauth2ProfileDefaults)] = &[
    (
        TaimEnv::Local,
        Oauth2ProfileDefaults {
            landing_page_url: "https://taim-apple-sign.betop.vip",
            web_poll_timeout_secs: 120,
            web_poll_interval_ms: 1000,
        },
    ),
    (
        TaimEnv::Prod,
        Oauth2ProfileDefaults {
            landing_page_url: "https://taim-apple-sign.betop.vip",
            web_poll_timeout_secs: 120,
            web_poll_interval_ms: 1000,
        },
    ),
];

impl Oauth2Profile {
    pub fn for_env(env: TaimEnv) -> Self {
        let defaults = PROFILE_DEFAULTS
            .iter()
            .find(|(variant, _)| *variant == env)
            .map(|(_, defaults)| defaults)
            .expect("PROFILE_DEFAULTS is missing a row for this TaimEnv variant");
        Self {
            landing_page_url: defaults.landing_page_url.to_owned(),
            web_poll_timeout: Duration::from_secs(defaults.web_poll_timeout_secs),
            web_poll_interval: Duration::from_millis(defaults.web_poll_interval_ms),
        }
    }
}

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

    /// `POST /app-api/member/auth/refresh-token`.
    ///
    /// 刷新令牌通过查询参数 `refreshToken` 传递，请求**不带**访问令牌。
    /// 同一个 `/app-api` 前缀理由。
    pub fn refresh_token_url(&self) -> String {
        format!(
            "{}/app-api/member/auth/refresh-token",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/member/auth/vault-status`：读回当前 `vault_version`。
    ///
    /// 探测兜底与写端点的 CAS 都要用这个版本号，通知通道收到变更时也是拿它
    /// 与本地基线比对。
    pub fn vault_status_url(&self) -> String {
        format!(
            "{}/app-api/member/auth/vault-status",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `wss://.../infra/ws`：云端变更通知通道。
    ///
    /// 地址与 HTTP 地址同源，协议部分按 scheme 替换（`https` → `wss`，
    /// `http` → `ws`）。路径与服务端的 `yudao.websocket.path` 一致。
    pub fn notification_websocket_url(&self) -> String {
        let base = self.backend_base_url.trim_end_matches('/');
        let websocket_base = if let Some(rest) = base.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = base.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            base.to_string()
        };
        format!("{websocket_base}/infra/ws")
    }

    /// `GET /app-api/member/user/get`. Used by the v1.1 Account page to read the
    /// signed-in member's email and platform id.
    ///
    /// Same `/app-api` prefix reasoning as [`Self::oauth_callback_url`]: the
    /// member user controller is mounted on the `app-api` prefix and without
    /// it nginx routes the request into admin-api, where it is rejected.
    pub fn account_url(&self) -> String {
        format!(
            "{}/app-api/member/user/get",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/ai/balance`：我的余额（按币种）。
    ///
    /// 余额属于 AI 域(`/ai/balance/**`)而不是会员域(`/member/**`)：
    /// 它是 AI 额度的账本，归属 AI 模块。URL 前缀同样是 `app-api`，
    /// 理由与 [`Self::account_url`] 相同。
    pub fn balance_url(&self) -> String {
        format!(
            "{}/app-api/ai/balance",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/ai/balance/grants`：余额明细（发放批次）。
    pub fn balance_grants_url(&self) -> String {
        format!(
            "{}/app-api/ai/balance/grants",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/ai/balance/transactions`：余额流水（分页）。
    pub fn balance_transactions_url(&self) -> String {
        format!(
            "{}/app-api/ai/balance/transactions",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/member/subscription/status`：会员订阅状态。
    ///
    /// 订阅状态决定 Pro 权益，额度状态决定云端 AI 可用性，客户端要分别呈现，
    /// 因此这个端点与 AI 域的余额端点分开。
    pub fn subscription_status_url(&self) -> String {
        format!(
            "{}/app-api/member/subscription/status",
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
        assert_eq!(cfg.backend_base_url, "https://app-api.betop.vip");
        assert_eq!(cfg.tenant_id, 162);
        assert_eq!(
            cfg.oauth_callback_url(),
            "https://app-api.betop.vip/app-api/member/auth/oauth-callback",
        );
        assert_eq!(
            cfg.login_status_url(),
            "https://app-api.betop.vip/app-api/member/auth/apple/login-status",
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
    fn the_refresh_token_url_uses_the_app_api_prefix() {
        let cfg = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        assert_eq!(
            cfg.refresh_token_url(),
            "https://app-api.betop.vip/app-api/member/auth/refresh-token",
            "刷新端点必须命中 app-api 前缀,否则会被路由进 admin-api 并拒绝"
        );
    }

    #[test]
    fn the_notification_url_swaps_the_scheme_and_keeps_the_ws_path() {
        // 通知地址与 HTTP 地址同源:协议按 scheme 替换,路径固定为服务端的
        // `yudao.websocket.path`。
        let cfg = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        assert_eq!(
            cfg.notification_websocket_url(),
            "wss://app-api.betop.vip/infra/ws"
        );
    }

    #[test]
    fn the_notification_url_downgrades_a_plaintext_backend_to_ws() {
        // 本地档位若走明文后端,协议也要跟着降级,否则 TLS 握手会失败。
        let mut cfg = TaimMemberConfig::for_env(TaimEnv::Local).unwrap();
        cfg.api.backend_base_url = "http://127.0.0.1:8080/".to_string();
        assert_eq!(cfg.notification_websocket_url(), "ws://127.0.0.1:8080/infra/ws");
    }

    #[test]
    fn balance_urls_use_app_api_prefix() {        let cfg = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        assert_eq!(
            cfg.balance_url(),
            "https://app-api.betop.vip/app-api/ai/balance",
            "balance endpoint must hit the app-api controller prefix; \
             without /app-api the request is routed into admin-api and rejected"
        );
        assert_eq!(
            cfg.balance_grants_url(),
            "https://app-api.betop.vip/app-api/ai/balance/grants",
        );
        assert_eq!(
            cfg.balance_transactions_url(),
            "https://app-api.betop.vip/app-api/ai/balance/transactions",
        );
    }

    #[test]
    fn subscription_status_url_uses_app_api_prefix() {
        let cfg = TaimMemberConfig::for_env(TaimEnv::Prod).unwrap();
        assert_eq!(
            cfg.subscription_status_url(),
            "https://app-api.betop.vip/app-api/member/subscription/status",
            "subscription status must hit the app-api controller prefix; \
             without /app-api the request is routed into admin-api and rejected"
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

    #[test]
    fn prod_profile_uses_https_landing_page_and_one_second_polls() {
        let profile = Oauth2Profile::for_env(TaimEnv::Prod);
        assert_eq!(
            profile.landing_page_url,
            "https://taim-apple-sign.betop.vip"
        );
        assert_eq!(profile.web_poll_interval, Duration::from_millis(1000));
        assert_eq!(profile.web_poll_timeout, Duration::from_secs(120));
    }

    #[test]
    fn local_profile_pins_the_same_landing_page() {
        // Only the backend the page hands the login id back to differs, and that
        // lives in `ApiProfile`. This is the assertion to change if a per-env
        // landing page is ever introduced.
        assert_eq!(
            Oauth2Profile::for_env(TaimEnv::Local).landing_page_url,
            Oauth2Profile::for_env(TaimEnv::Prod).landing_page_url,
        );
    }

    #[test]
    fn landing_page_always_uses_https() {
        // The login id is carried on the query string of this URL, so a plaintext
        // scheme would leak it to the network.
        for env in [TaimEnv::Local, TaimEnv::Prod] {
            assert!(
                Oauth2Profile::for_env(env)
                    .landing_page_url
                    .starts_with("https://"),
                "{env:?} landing page must use https",
            );
        }
    }

    #[test]
    fn poll_timeout_exceeds_a_single_poll_interval() {
        // A timeout at or below the interval would reject the very first poll
        // without ever issuing a request.
        for env in [TaimEnv::Local, TaimEnv::Prod] {
            let profile = Oauth2Profile::for_env(env);
            assert!(
                profile.web_poll_timeout > profile.web_poll_interval,
                "{env:?} timeout {:?} must exceed interval {:?}",
                profile.web_poll_timeout,
                profile.web_poll_interval,
            );
        }
    }
}
