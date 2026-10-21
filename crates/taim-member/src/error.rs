//! Errors surfaced by the Taim account sign-in flow.
//!
//! Variants are split by *what the caller can do* rather than by *which internal
//! step failed*.

use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TaimMemberError {
    #[error("Apple sign-in was cancelled by the user")]
    Cancelled,

    #[error("Apple sign-in failed: {0}")]
    Platform(String),

    #[error("Apple identityToken rejected by backend (code {0})")]
    IdentityTokenRejected(i32),

    #[error("Backend rejected the sign-in (code {0})")]
    BackendRejected(i32),

    #[error("Login bridge expired before session was delivered")]
    BridgeExpired,

    #[error("Polling for Apple login result timed out after {0:?}")]
    Timeout(Duration),

    #[error("Account configuration invalid: {0}")]
    Misconfigured(String),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// The single point where business-level envelope outcomes travel into the
/// GUI-facing enum: translate the variants with a clear meaning here, collapse
/// the rest into [`TaimMemberError::Other`] so the upstream enum does not leak
/// into the public API.
impl From<handle_api_client::ApiError> for TaimMemberError {
    fn from(err: handle_api_client::ApiError) -> Self {
        use handle_api_client::ApiError as External;
        match err {
            External::IdentityTokenRejected { code } => TaimMemberError::IdentityTokenRejected(code),
            External::BackendRejected { code } => TaimMemberError::BackendRejected(code),
            External::Transport { context, source } => {
                // The upstream `source` is already an `anyhow::Error`; rebuild a
                // fresh one so the layered context reads cleanly down the chain.
                TaimMemberError::Other(anyhow::anyhow!("{context}: {source:#}"))
            }
            External::EnvelopeParse { context, source } => TaimMemberError::Other(anyhow::anyhow!(
                "envelope parse at {context}: {source}"
            )),
        }
    }
}

pub type TaimMemberResult<T> = Result<T, TaimMemberError>;