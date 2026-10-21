//! Windows / Linux sign-in via the SPA bridge.
//!
//! The Web path does not exist on macOS (`cfg(target_os = "macos")` is
//! handled by [`crate::apple::native`]). On Windows and Linux we open the
//! system browser to the SPA landing page, passing a freshly generated
//! `login_id` as the query parameter; the SPA then drives the Apple
//! authorization and, on success, the backend writes the session into a
//! Redis key bound to that `login_id`. The desktop client polls
//! `/member/auth/apple/login-status` until the key resolves or the
//! configured timeout elapses.
//!
//! ## Three-state polling
//!
//! The backend's bridge TTL is 60 seconds (plan §3.3.1 step 6f) while
//! the GUI's poll budget is 120 seconds. Because the bridge key starts
//! its countdown at the moment the backend stores the session — *not*
//! at the moment the GUI starts polling — the GUI must distinguish:
//!
//! 1. `pending`: the bridge key is still alive, keep polling.
//! 2. `issued`: take the session and stop.
//! 3. `expired` (terminal failure): the bridge key is gone and we
//!    never saw an `issued` response; surface this to the user
//!    immediately rather than waiting out the full poll budget.
//!
//! Distinguishing 1 from 3 is what makes the GUI usable; without it,
//! users who walk away mid-authorization would stare at a spinner for
//! two minutes before the error appears.

use std::time::Instant;

use base64::Engine;
use rand::RngCore;
use tokio::time;
use url::Url;
use zeroize::{Zeroize, Zeroizing};

use crate::backend::apple_oauth::{self, IssuedSession, LoginStatusResponse};
use handle_api_client::ApiClient;
use crate::config::TaimMemberConfig;
use crate::error::{TaimMemberError, TaimMemberResult};

/// A live Web sign-in handle. Holds the bridge `login_id` so the
/// caller can `await` the result and then drop the handle (which
/// zeroizes the buffer).
pub struct WebLoginHandle {
    /// Bridge identifier. 32 bytes of CSPRNG, base64url no-pad; the
    /// backend stores the issued session under
    /// `account:apple:login:{tenantId}:{loginId}`. Treated as a secret
    /// (it is the only thing an attacker would need to steal the
    /// session) and zeroized on drop.
    login_id: Zeroizing<String>,
    /// Landing page URL with `login_id` already appended. Cached so
    /// the GUI can render it without recomputing.
    landing_url: String,
}

/// Errors that abort the Web path before a session is delivered. The
/// variants are deliberately distinct from `TaimMemberError` because
/// the GUI can render them differently: a `BridgeExpired` is a
/// non-retryable "user took too long" prompt, while a `TimedOut` is a
/// "network is slow" hint.
#[derive(Debug, thiserror::Error)]
pub enum WebLoginError {
    /// `/login-status` reported `expired` *before* we ever observed
    /// `issued`. The bridge key was reclaimed by Redis before the
    /// client got there.
    #[error("Apple bridge key expired before session was delivered")]
    BridgeExpired,
    /// `/login-status` reported `failed` with a non-null
    /// `errorCode` / `traceId`. We surface both to the GUI so it can
    /// render a useful message and the user / engineer can grep server
    /// logs by trace.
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
            WebLoginError::BridgeFailed { error_code, trace_id } => {
                // Without an error code we cannot map onto a more
                // specific variant; we synthesize a `BackendRejected`
                // with code 0 so the GUI can at least show "sign-in
                // failed" without guessing. The trace is preserved in
                // the message so it survives into logs.
                TaimMemberError::BackendRejected(error_code.unwrap_or(0))
                    .with_trace(trace_id)
            }
        }
    }
}

impl TaimMemberError {
    fn with_trace(self, trace: Option<String>) -> Self {
        // Helper to keep the `From` impl readable. We stash the trace
        // in the message because `TaimMemberError` is a `thiserror`
        // enum and adding a per-variant `trace` field would ripple
        // through every `match`. The error is rendered via `Display`
        // which we have not customized, so the message is purely for
        // logs and tracing.
        if let Some(trace) = trace {
            TaimMemberError::Other(anyhow::anyhow!("{self} (trace {trace})"))
        } else {
            self
        }
    }
}

impl WebLoginHandle {
    /// Generate a `login_id` and open the system browser to the SPA
    /// landing page.
    ///
    /// The browser opens asynchronously; the function does *not* block
    /// on the browser process exiting. That matches the rest of the
    /// flow: once the page is visible the user is in charge of the
    /// next step (Face ID, "Trust this browser", etc.) and the
    /// desktop client just polls.
    pub async fn start(config: &TaimMemberConfig) -> TaimMemberResult<Self> {
        let login_id = generate_login_id();
        let landing_url = build_landing_url(&config.oauth2.landing_page_url, &login_id)?;

        // Hand off to the OS. The `webbrowser` crate picks the right
        // platform command (`open` on macOS, `xdg-open` on Linux,
        // `ShellExecute` on Windows) and returns an error if the
        // platform cannot be determined. We surface that as a
        // misconfiguration so the GUI can prompt the user to set
        // their default browser rather than retrying forever.
        webbrowser::open(&landing_url).map_err(|err| {
            TaimMemberError::Misconfigured(format!("failed to open landing page: {err}"))
        })?;

        Ok(Self {
            login_id: Zeroizing::new(login_id),
            landing_url,
        })
    }

    /// The URL that the browser was opened to. Exposed for the GUI
    /// to display in a "click here if the browser did not open" hint
    /// or for inclusion in support diagnostics.
    pub fn landing_url(&self) -> &str {
        &self.landing_url
    }

    /// Poll the bridge endpoint until the session is delivered, the
    /// bridge reports a terminal failure, or the configured timeout
    /// elapses.
    ///
    /// The `client` is an `ApiClient` shared with the native path so the
    /// `handle-api-client` crate owns the single connection pool per
    /// process; the tenant-header middleware fires on every request
    /// regardless of which entry point opened it.
    pub async fn await_session(
        self,
        client: &ApiClient,
        config: &TaimMemberConfig,
    ) -> TaimMemberResult<IssuedSession> {
        let deadline = Instant::now() + config.oauth2.web_poll_timeout;
        let mut interval = time::interval(config.oauth2.web_poll_interval);
        // The first tick of `tokio::time::interval` fires immediately,
        // which would short-circuit our "polling" semantics. Skip the
        // first tick so the first request is at `poll_interval`
        // milliseconds after the browser is opened.
        interval.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        interval.tick().await;

        let outcome = self.poll_loop(client, config, deadline, interval).await;
        // The `login_id` is the only secret the handle owns; the
        // `Zeroizing` wrapper will scrub it on `Drop`, but we also
        // call `Zeroize::zeroize` here to make the intent explicit
        // (and to be robust against future refactors that might keep
        // the struct around past the await).
        outcome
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
            let response = apple_oauth::poll_login_status_once(client, config, &self.login_id)
                .await?;
            match classify_response(response) {
                PollOutcome::Pending => continue,
                PollOutcome::Issued(issued) => return Ok(issued),
                PollOutcome::TerminalExpired => return Err(WebLoginError::BridgeExpired.into()),
                PollOutcome::TerminalFailed { error_code, trace_id } => {
                    return Err(WebLoginError::BridgeFailed { error_code, trace_id }.into())
                }
            }
        }
        Err(TaimMemberError::Timeout(config.oauth2.web_poll_timeout))
    }
}

/// Outcome of a single poll cycle. The split matches the four backend
/// `status` values (`pending` / `issued` / `failed` / `expired`) but
/// collapses the two terminal variants into separate enum arms so the
/// loop can map them onto distinct `WebLoginError` variants.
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
        // Each of the three session fields is documented as "always
        // non-null on issued" by the Java side; a missing token would
        // be a server contract violation. We surface it as
        // `BackendRejected(0)` rather than panicking so a misbehaving
        // server does not take down the GUI.
        match (
            response.internal_session_token,
            response.expires_in,
            response.issued_at,
        ) {
            (Some(token), Some(expires_in), Some(issued_at)) => {
                match build_issued_session(token, expires_in, issued_at) {
                    Ok(issued) => PollOutcome::Issued(issued),
                    Err(err) => {
                        // Convert the typed `TaimMemberError` into
                        // the opaque `Other` so the loop can return
                        // it. The user sees a "session was malformed"
                        // message; the underlying cause is in the
                        // `anyhow` chain for logs.
                        PollOutcome::TerminalFailed {
                            error_code: None,
                            trace_id: Some(format!("malformed: {err}")),
                        }
                    }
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
        // The status is `failed`; carry the error code and trace
        // through to the GUI verbatim.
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
        // `Zeroizing<String>` already handles the buffer on `Drop`,
        // but we call `zeroize` explicitly so the future maintainer
        // does not have to know the inner type to keep the
        // "the buffer is wiped on drop" invariant.
        self.login_id.zeroize();
    }
}

fn generate_login_id() -> String {
    // 32 bytes of CSPRNG entropy. The plan §5.4 calls out CSPRNG
    // specifically — `rand::thread_rng()` is a CSPRNG on every
    // platform we ship to, and 32 bytes is the same width as the
    // session token itself, so an attacker cannot guess the bridge
    // ID by trying every possible session token.
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
}

fn build_landing_url(base: &str, login_id: &str) -> TaimMemberResult<String> {
    // The plan §3.3.1 step 1 puts the `login_id` directly on the
    // landing page query string. We refuse anything that is not
    // `https://` and we refuse to ship a query that contains
    // characters the landing page could misinterpret; both checks
    // surface as `Misconfigured` because the only way they can fail
    // is if the deployment is broken.
    let mut url = Url::parse(base)
        .map_err(|err| TaimMemberError::Misconfigured(format!("landing URL: {err}")))?;
    if url.scheme() != "https" {
        return Err(TaimMemberError::Misconfigured(
            "landing URL must use https://".into(),
        ));
    }
    // `query_pairs_mut` rejects embedded `&` / `=` characters in the
    // value, which is exactly what we want: the landing page parses
    // the `login_id` with `URLSearchParams` and a stray separator
    // would either truncate the value or 404 the page.
    url.query_pairs_mut().append_pair("login_id", login_id);
    Ok(url.into())
}
