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

    /// 后端以 `CommonResult` 信封回了全局 401：会话已失效。
    /// 调用方不得把它降级成 `BackendRejected`，应交由工作区的统一认证入口处理。
    #[error("Session expired or missing (code {0})")]
    SessionExpired(i32),

    /// 续期失败，但失败是**可恢复**的：网络抖动、超时、服务端 5xx。
    ///
    /// 它与 [`TaimMemberError::SessionExpired`] 必须分开：后者意味着刷新令牌
    /// 本身失效，调用方要清会话走登录引导；前者重试即可，引导登录是误打扰。
    #[error("Session renewal failed but is retryable: {0:#}")]
    RenewalRetryable(#[source] anyhow::Error),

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
            External::SessionExpired { code } => TaimMemberError::SessionExpired(code),
            // 续期的可恢复失败不是会话失效：降级成 `SessionExpired` 会让工作区
            // 清会话并弹登录引导，而网络抖动时重新登录依然失败。
            External::RenewalRetryable { source } => {
                TaimMemberError::RenewalRetryable(anyhow::anyhow!("{source:#}"))
            }
            External::BackendRejected { code } => TaimMemberError::BackendRejected(code),
            // 加密列的错误码由 `e2ee-vault` 自己的错误类型承接。会员登录链路
            // 不会调加密列端点,这里的码值只是"后端拒绝"的一种,不需要细分。
            External::VaultError { code } => TaimMemberError::BackendRejected(code),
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
