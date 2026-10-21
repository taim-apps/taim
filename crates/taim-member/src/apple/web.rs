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
        let landing_url = build_landing_url(&config.oauth2.landing_page_url, &login_id)?;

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
                match build_issued_session(token, expires_in, issued_at) {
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

fn build_landing_url(base: &str, login_id: &str) -> TaimMemberResult<String> {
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
    Ok(url.into())
}
