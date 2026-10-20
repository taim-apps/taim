//! Errors surfaced by the Taim account sign-in flow.
//!
//! The variants are split by *what the caller can do* rather than by *which
//! internal step failed*. That keeps `start_taim_sign_in`'s public contract
//! simple: the GUI cares about "user can retry" vs. "user must re-authorize
//! from scratch" vs. "configuration is broken", not about which Rust module
//! raised the error.

use std::time::Duration;
use thiserror::Error;

/// All failure modes the sign-in flow can return to its caller.
#[derive(Debug, Error)]
pub enum TaimMemberError {
    /// The user cancelled the platform sign-in sheet (macOS native path) or
    /// closed the browser before the bridge key was populated (Web path).
    #[error("Apple sign-in was cancelled by the user")]
    Cancelled,

    /// The platform sign-in framework reported a failure that is not specific
    /// to a single token (network, internal state, etc.). Safe to retry.
    #[error("Apple sign-in failed: {0}")]
    Platform(String),

    /// The native `identityToken` was structurally invalid or its claims did
    /// not match the configured audience / nonce. The caller must re-authorize
    /// to obtain a fresh token; retrying with the same one will keep failing.
    #[error("Apple identityToken rejected by backend (code {0})")]
    IdentityTokenRejected(i32),

    /// Backend returned a structured error from `/oauth-callback` /
    /// `/apple/login-status` whose code does not map onto a more specific
    /// variant. The error code is preserved so the GUI can render it.
    #[error("Backend rejected the sign-in (code {0})")]
    BackendRejected(i32),

    /// The bridge key (`login_id`) lifetime ended before the Web path could
    /// pick up the issued session. Distinct from a generic timeout so the GUI
    /// can prompt the user to retry without waiting out the full budget.
    #[error("Login bridge expired before session was delivered")]
    BridgeExpired,

    /// Polling `/apple/login-status` did not receive a session within the
    /// configured budget. The bridge key may still resolve on a future
    /// attempt; the GUI should let the user retry.
    #[error("Polling for Apple login result timed out after {0:?}")]
    Timeout(Duration),

    /// The deployment is misconfigured: a value required to talk to the
    /// backend is missing. Surfacing this distinctly lets the GUI route it to
    /// "contact support" instead of "retry".
    #[error("Account configuration invalid: {0}")]
    Misconfigured(String),

    /// Any other I/O / serialization / network error.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// Bridge from `handle_api_client::ApiError` into [`TaimMemberError`].
///
/// This is the single point where business-level envelope outcomes travel
/// into the GUI-facing enum. We translate, do not wrap, the variants that
/// have a clear meaning in this crate; everything else stays as
/// [`TaimMemberError::Other`] so the rest of the crate gets a typed
/// `thiserror` chain without leaking the underlying enum into the public
/// API.
impl From<handle_api_client::ApiError> for TaimMemberError {
    fn from(err: handle_api_client::ApiError) -> Self {
        use handle_api_client::ApiError as External;
        match err {
            External::IdentityTokenRejected { code } => TaimMemberError::IdentityTokenRejected(code),
            External::BackendRejected { code } => TaimMemberError::BackendRejected(code),
            External::Transport { context, source } => {
                // The upstream `source` is already an `anyhow::Error`;
                // rebuild a fresh one so the layered context reads
                // cleanly down the chain.
                TaimMemberError::Other(anyhow::anyhow!("{context}: {source:#}"))
            }
            External::EnvelopeParse { context, source } => TaimMemberError::Other(anyhow::anyhow!(
                "envelope parse at {context}: {source}"
            )),
        }
    }
}

/// Convenience alias used throughout the crate.
pub type TaimMemberResult<T> = Result<T, TaimMemberError>;
