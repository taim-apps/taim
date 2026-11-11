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

    /// 加密列尚未初始化。客户端应先走 `initialize_vault`。
    #[error("Vault is not initialized yet")]
    VaultNotInitialized,

    /// 加密列已初始化,不能重复初始化。
    #[error("Vault is already initialized")]
    VaultAlreadyInitialized,

    /// 版本冲突,需重新同步后重试。
    #[error("Vault version conflict (code {0})")]
    VaultVersionConflict(i32),

    /// 服务端不支持该 op(如 rekey_vault 尚未交付)。
    #[error("Unsupported vault operation (code {0})")]
    VaultOpUnsupported(i32),

    /// 请求体字段不完整(如 initialize_vault 缺 public_key)。
    #[error("Vault credentials are incomplete (code {0})")]
    VaultCredentialsInvalid(i32),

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
            External::BackendRejected { code } => TaimMemberError::BackendRejected(code),
            External::VaultError { code } => map_vault_error(code),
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

/// 把后端加密列业务码翻译成调用方能据以行动的变体。
///
/// 版本冲突与"未初始化"的处置完全不同(前者重新同步,后者提示设置加密密码),
/// 所以不留在通用的 `BackendRejected` 里。码值取自 `handle-api-client` 的
/// 声明——那里是后端业务码的唯一映射点,码值只应存在一处。
fn map_vault_error(code: i32) -> TaimMemberError {
    use handle_api_client::error::{
        VAULT_ALREADY_INITIALIZED, VAULT_CREDENTIALS_INVALID, VAULT_NOT_INITIALIZED,
        VAULT_OP_UNSUPPORTED, VAULT_VERSION_CONFLICT,
    };
    match code {
        VAULT_NOT_INITIALIZED => TaimMemberError::VaultNotInitialized,
        VAULT_ALREADY_INITIALIZED => TaimMemberError::VaultAlreadyInitialized,
        VAULT_VERSION_CONFLICT => TaimMemberError::VaultVersionConflict(code),
        VAULT_OP_UNSUPPORTED => TaimMemberError::VaultOpUnsupported(code),
        VAULT_CREDENTIALS_INVALID => TaimMemberError::VaultCredentialsInvalid(code),
        other => TaimMemberError::BackendRejected(other),
    }
}
