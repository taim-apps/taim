//! Windows / Linux sign-in via the SPA bridge.
//!
//! Opens the system browser to the SPA landing page with a freshly generated
//! `login_id`; the SPA drives the Apple authorization and the backend stores the
//! session under a Redis key bound to that id, which we poll until it resolves.

use std::time::Instant;

use base64::Engine;
use rand::RngCore;
use tokio::time;
use url::Url;
use zeroize::{Zeroize, Zeroizing};

use crate::backend::apple_oauth::{self, IssuedSession, LoginStatusResponse};
use crate::config::TaimMemberConfig;
use crate::error::{TaimMemberError, TaimMemberResult};
use handle_api_client::ApiClient;

/// A live Web sign-in handle. Holds the bridge `login_id` so the caller can
/// `await` the result and then drop the handle (which zeroizes the buffer).
pub struct WebLoginHandle {
    /// Treated as a secret — it is the only thing an attacker would need to steal
    /// the session — and zeroized on drop.
    login_id: Zeroizing<String>,
    /// Landing page URL with `login_id` already appended.
    landing_url: String,
}

/// Errors that abort the Web path before a session is delivered. Distinct from
/// `TaimMemberError` because the GUI renders them differently: `BridgeExpired` is
/// a non-retryable "user took too long" prompt, `BridgeFailed` carries server
/// diagnostics.
#[derive(Debug, thiserror::Error)]
pub enum WebLoginError {
    #[error("Apple bridge key expired before session was delivered")]
    BridgeExpired,
    #[error("Apple bridge returned failure (code {error_code:?}, trace {trace_id:?})")]
    BridgeFailed {
        error_code: Option<i32>,
        trace_id: Option<String>,
    },
}

impl From<WebLoginError> for TaimMemberError {
    fn from(err: WebLoginError) -> Self {
        match err {
            WebLoginError::BridgeExpired => TaimMemberError::BridgeExpired,
            WebLoginError::BridgeFailed {
                error_code,
                trace_id,
            } => {
                // Without an error code there is no more specific variant, so
                // code 0 lets the GUI show a generic "sign-in failed". The trace
                // is preserved in the message so it survives into logs.
                TaimMemberError::BackendRejected(error_code.unwrap_or(0)).with_trace(trace_id)
            }
        }
    }
}

impl TaimMemberError {
    fn with_trace(self, trace: Option<String>) -> Self {
        // Stashing the trace in the message avoids a per-variant `trace` field
        // that would ripple through every `match`.
        if let Some(trace) = trace {
            TaimMemberError::Other(anyhow::anyhow!("{self} (trace {trace})"))
        } else {
            self
        }
    }
}

impl WebLoginHandle {
    /// Generate a `login_id` and open the system browser to the SPA landing page.
    ///
    /// The browser opens asynchronously; this does *not* block on the browser
    /// process exiting, because once the page is visible the user owns the next
    /// step and the desktop client just polls.
    pub async fn start(config: &TaimMemberConfig) -> TaimMemberResult<Self> {
        let login_id = generate_login_id();
        let landing_url = build_landing_url(&config.oauth2.landing_page_url, &login_id, config.tenant_id)?;

        // `webbrowser` picks the right platform command; an unknown platform is a
        // misconfiguration, not a transient failure to retry.
        webbrowser::open(&landing_url).map_err(|err| {
            TaimMemberError::Misconfigured(format!("failed to open landing page: {err}"))
        })?;

        Ok(Self {
            login_id: Zeroizing::new(login_id),
            landing_url,
        })
    }

    pub fn landing_url(&self) -> &str {
        &self.landing_url
    }

    pub async fn await_session(
        self,
        client: &ApiClient,
        config: &TaimMemberConfig,
    ) -> TaimMemberResult<IssuedSession> {
        let deadline = Instant::now() + config.oauth2.web_poll_timeout;
        let mut interval = time::interval(config.oauth2.web_poll_interval);
        // The first tick of `tokio::time::interval` fires immediately, which would
        // short-circuit our "polling" semantics.
        interval.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        interval.tick().await;

        self.poll_loop(client, config, deadline, interval).await
    }

    async fn poll_loop(
        &self,
        client: &ApiClient,
        config: &TaimMemberConfig,
        deadline: Instant,
        mut interval: time::Interval,
    ) -> TaimMemberResult<IssuedSession> {
        while Instant::now() < deadline {
            interval.tick().await;
            let response =
                apple_oauth::poll_login_status_once(client, config, &self.login_id).await?;
            match classify_response(response) {
                PollOutcome::Pending => continue,
                PollOutcome::Issued(issued) => return Ok(issued),
                PollOutcome::TerminalExpired => return Err(WebLoginError::BridgeExpired.into()),
                PollOutcome::TerminalFailed {
                    error_code,
                    trace_id,
                } => {
                    return Err(WebLoginError::BridgeFailed {
                        error_code,
                        trace_id,
                    }
                    .into());
                }
            }
        }
        Err(TaimMemberError::Timeout(config.oauth2.web_poll_timeout))
    }
}

enum PollOutcome {
    Pending,
    Issued(IssuedSession),
    TerminalExpired,
    TerminalFailed {
        error_code: Option<i32>,
        trace_id: Option<String>,
    },
}

fn classify_response(response: LoginStatusResponse) -> PollOutcome {
    if response.is_pending() {
        return PollOutcome::Pending;
    }
    if response.is_issued() {
        // All three fields are documented as non-null on `issued`; a missing one
        // is a server contract violation surfaced as a terminal failure so a
        // misbehaving server does not take down the GUI.
        match (
            response.internal_session_token,
            response.expires_in,
            response.issued_at,
        ) {
            (Some(token), Some(expires_in), Some(issued_at)) => {
                match build_issued_session(
                    token,
                    response.refresh_token,
                    expires_in,
                    issued_at,
                ) {
                    Ok(issued) => PollOutcome::Issued(issued),
                    Err(err) => PollOutcome::TerminalFailed {
                        error_code: None,
                        trace_id: Some(format!("malformed: {err}")),
                    },
                }
            }
            _ => PollOutcome::TerminalFailed {
                error_code: None,
                trace_id: Some("issued response missing token fields".into()),
            },
        }
    } else if response.is_expired() {
        PollOutcome::TerminalExpired
    } else {
        PollOutcome::TerminalFailed {
            error_code: response.error_code,
            trace_id: response.trace_id,
        }
    }
}

fn build_issued_session(
    token: String,
    refresh_token: Option<String>,
    expires_in: i64,
    issued_at: i64,
) -> TaimMemberResult<IssuedSession> {
    use chrono::{DateTime, Utc};
    let issued_at_ts = DateTime::<Utc>::from_timestamp(issued_at, 0)
        .ok_or_else(|| TaimMemberError::Other(anyhow::anyhow!("issued_at out of range")))?;
    let expires_at_ts = DateTime::<Utc>::from_timestamp(issued_at + expires_in, 0)
        .ok_or_else(|| TaimMemberError::Other(anyhow::anyhow!("expires_in out of range")))?;
    Ok(IssuedSession {
        token,
        refresh_token,
        expires_at: expires_at_ts,
        issued_at: issued_at_ts,
    })
}

impl Drop for WebLoginHandle {
    fn drop(&mut self) {
        // `Zeroizing<String>` already handles the buffer on `Drop`; the explicit
        // call keeps the invariant independent of the inner type.
        self.login_id.zeroize();
    }
}

fn generate_login_id() -> String {
    // 32 bytes of CSPRNG, the same width as the session token itself, so the
    // bridge id cannot be guessed by trying session tokens.
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
}

fn build_landing_url(base: &str, login_id: &str, tenant_id: u64) -> TaimMemberResult<String> {
    // Both checks can only fail on a broken deployment, hence `Misconfigured`.
    let mut url = Url::parse(base)
        .map_err(|err| TaimMemberError::Misconfigured(format!("landing URL: {err}")))?;
    if url.scheme() != "https" {
        return Err(TaimMemberError::Misconfigured(
            "landing URL must use https://".into(),
        ));
    }
    // `query_pairs_mut` percent-encodes the value, so a stray `&` or `=` cannot
    // truncate what the landing page parses out of the query string.
    url.query_pairs_mut().append_pair("login_id", login_id);
    // 租户号随落地页 URL 交给 SPA：它发起的 `/apple/authorize-url` 是浏览器请求，
    // 不会带 `tenant-id` 头（yudao 只从 header 解析租户），而该端点要在正确租户下
    // 查 `system_social_client`。与原生路径把 `tenant_id` 放进 POST body 是同一个决定。
    url.query_pairs_mut()
        .append_pair("tenant_id", &tenant_id.to_string());
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TaimMemberConfig;
    use url::Url;

    fn landing_query(base: &str, login_id: &str, tenant_id: u64) -> Vec<(String, String)> {
        let url = build_landing_url(base, login_id, tenant_id).expect("landing URL builds");
        let parsed = Url::parse(&url).expect("built URL parses");
        parsed
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    /// 回归测试:落地页 URL 曾只带 `login_id`,而 SPA 发起的 `/apple/authorize-url`
    /// 是浏览器请求、不带 `tenant-id` 头。后端于是没有任何租户上下文可查
    /// `system_social_client`,Web 登录在生成授权地址这一步就失败。
    /// 断言 `tenant_id` 出现在 query 且值与配置一致——只断言"非空"无法区分
    /// 写成了别的租户号。
    #[test]
    fn landing_url_carries_the_tenant_id_from_the_profile() {
        let config = TaimMemberConfig::for_env(base_config::TaimEnv::Prod).unwrap();
        let query = landing_query(&config.oauth2.landing_page_url, "abc", config.tenant_id);

        let tenant = query
            .iter()
            .find(|(k, _)| k == "tenant_id")
            .map(|(_, v)| v.as_str());
        assert_eq!(
            tenant,
            Some(config.tenant_id.to_string().as_str()),
            "SPA 依赖该参数向 authorize-url 传租户号,必须与配置一致,实际 query: {query:?}"
        );
    }

    /// 两个参数必须都在，且 `login_id` 未被覆盖。
    #[test]
    fn landing_url_keeps_login_id_and_tenant_id_side_by_side() {
        let query = landing_query("https://taim-apple-sign.betop.vip", "login-xyz", 162);
        assert_eq!(
            query,
            vec![
                ("login_id".to_string(), "login-xyz".to_string()),
                ("tenant_id".to_string(), "162".to_string()),
            ],
            "落地页 query 的键与顺序都固定,SPA 按名字取值"
        );
    }

    /// 租户号随 URL 传递时必须仍走 https —— 否则 login_id 与 tenant_id 一起
    /// 明文过网。
    #[test]
    fn landing_url_still_requires_https_with_the_tenant_param() {
        let err = build_landing_url("http://taim-apple-sign.betop.vip", "abc", 162)
            .expect_err("plaintext landing URL must be rejected");
        assert!(
            matches!(err, TaimMemberError::Misconfigured(_)),
            "got {err:?}"
        );
    }
}
