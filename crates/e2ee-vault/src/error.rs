//! 加密列的错误类型。
//!
//! 业务码的**唯一映射点**仍在 `handle-api-client`——那里声明了码值常量。
//! 本模块只把码值翻译成调用方能据以行动的变体,不重复声明码值。

use thiserror::Error;

/// 加密列操作的失败原因。
///
/// 变体按**调用方能做什么**拆分,而不是按"哪个端点失败":同一种失败在不同
/// 上下文里的处置不同(版本冲突要重新同步,"未初始化"要提示设置加密口令),
/// 合并会让调用方无法区分。
#[derive(Debug, Error)]
pub enum VaultError {
    /// 加密列尚未初始化。调用方应先走 [`crate::initialize_vault`]。
    #[error("Vault is not initialized yet")]
    NotInitialized,

    /// 加密列已初始化,不能重复初始化。
    #[error("Vault is already initialized")]
    AlreadyInitialized,

    /// 版本冲突,需重新拉取状态后重试。
    #[error("Vault version conflict (code {0})")]
    VersionConflict(i32),

    /// 服务端不支持该 op(如 rekey_vault 尚未交付)。
    #[error("Unsupported vault operation (code {0})")]
    OpUnsupported(i32),

    /// 请求体字段不完整(如 initialize_vault 缺 public_key)。
    #[error("Vault credentials are incomplete (code {0})")]
    CredentialsInvalid(i32),

    /// 该账号没有云端写入资格。
    ///
    /// 调用方的处置是引导订阅,不是重新同步:重新同步不会让资格出现。
    /// 读端点不受影响——订阅失效后用户仍要能取回自己的云端数据。
    #[error("Vault write requires an active subscription (code {0})")]
    SubscriptionRequired(i32),

    /// 后端以全局 401 回了会话失效。调用方不得降级成普通拒绝,应交由
    /// 工作区的统一认证入口处理。
    #[error("Session expired or missing (code {0})")]
    SessionExpired(i32),

    /// 清空保险箱的确认短语与服务端约定不一致。
    ///
    /// 服务端不信任客户端的校验结果,故短语在服务端被再校验一次;不一致
    /// 说明请求体被改动过,不是用户输错。
    #[error("Vault reset confirmation phrase mismatch (code {0})")]
    ResetConfirmationMismatch(i32),

    /// 本次请求的会话令牌签发时间不够新,未通过身份层复核。
    ///
    /// 处置是重新走一次登录拿新令牌,不是重试同一个令牌。
    #[error("Vault reset requires fresh authentication (code {0})")]
    ResetReauthRequired(i32),

    /// 后端拒绝了请求,且业务码不属于加密列的五个已知码。
    #[error("Backend rejected the vault request (code {0})")]
    BackendRejected(i32),

    /// 传输层失败:网络、连接、超时、响应体解析。
    #[error("Vault request failed: {0:#}")]
    Transport(#[source] anyhow::Error),
}

impl From<anyhow::Error> for VaultError {
    fn from(err: anyhow::Error) -> Self {
        Self::Transport(err)
    }
}

/// 把后端的 API 错误翻译成加密列变体。
///
/// 码值取自 `handle-api-client` 的声明——那里是业务码的唯一映射点,码值
/// 只应存在一处。未识别的码落进 [`VaultError::BackendRejected`],不静默
/// 变成传输失败。
impl From<handle_api_client::ApiError> for VaultError {
    fn from(err: handle_api_client::ApiError) -> Self {
        use handle_api_client::ApiError as External;
        match err {
            External::IdentityTokenRejected { code }
            | External::SessionExpired { code }
            | External::BackendRejected { code }
            | External::VaultError { code } => map_vault_code(code),
            // 续期的可恢复失败不是会话失效：降级成 `SessionExpired` 会让工作区
            // 清会话并弹登录引导，而网络抖动时重新登录依然失败。
            External::RenewalRetryable { source } => {
                VaultError::Transport(anyhow::anyhow!("session renewal failed: {source:#}"))
            }
            External::Transport { context, source } => {
                // 上游的 `source` 已是 `anyhow::Error`,重新包一层让上下文链读起来干净。
                VaultError::Transport(anyhow::anyhow!("{context}: {source:#}"))
            }
            External::EnvelopeParse { context, source } => {
                VaultError::Transport(anyhow::anyhow!("envelope parse at {context}: {source}"))
            }
        }
    }
}

/// 把后端加密列业务码翻译成调用方能据以行动的变体。
///
/// 版本冲突与"未初始化"的处置完全不同(前者重新同步,后者提示设置加密口令),
/// 所以不留在通用的 `BackendRejected` 里。
fn map_vault_code(code: i32) -> VaultError {
    use handle_api_client::error::{
        VAULT_ALREADY_INITIALIZED, VAULT_CREDENTIALS_INVALID, VAULT_NOT_INITIALIZED,
        VAULT_OP_UNSUPPORTED, VAULT_RESET_CONFIRMATION_MISMATCH, VAULT_RESET_REAUTH_REQUIRED,
        VAULT_SUBSCRIPTION_REQUIRED, VAULT_VERSION_CONFLICT,
    };
    match code {
        VAULT_NOT_INITIALIZED => VaultError::NotInitialized,
        VAULT_ALREADY_INITIALIZED => VaultError::AlreadyInitialized,
        VAULT_VERSION_CONFLICT => VaultError::VersionConflict(code),
        VAULT_OP_UNSUPPORTED => VaultError::OpUnsupported(code),
        VAULT_CREDENTIALS_INVALID => VaultError::CredentialsInvalid(code),
        VAULT_SUBSCRIPTION_REQUIRED => VaultError::SubscriptionRequired(code),
        VAULT_RESET_CONFIRMATION_MISMATCH => VaultError::ResetConfirmationMismatch(code),
        VAULT_RESET_REAUTH_REQUIRED => VaultError::ResetReauthRequired(code),
        // 401 走会话失效分支:调用方要重新登录,不是重试加密列操作。
        handle_api_client::error::UNAUTHORIZED => VaultError::SessionExpired(code),
        _ => VaultError::BackendRejected(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_codes_map_to_their_own_variants() {
        use handle_api_client::error::{
            VAULT_ALREADY_INITIALIZED, VAULT_CREDENTIALS_INVALID, VAULT_NOT_INITIALIZED,
            VAULT_OP_UNSUPPORTED, VAULT_SUBSCRIPTION_REQUIRED, VAULT_VERSION_CONFLICT,
        };
        assert!(matches!(
            map_vault_code(VAULT_NOT_INITIALIZED),
            VaultError::NotInitialized
        ));
        assert!(matches!(
            map_vault_code(VAULT_ALREADY_INITIALIZED),
            VaultError::AlreadyInitialized
        ));
        assert!(matches!(
            map_vault_code(VAULT_VERSION_CONFLICT),
            VaultError::VersionConflict(_)
        ));
        assert!(matches!(
            map_vault_code(VAULT_OP_UNSUPPORTED),
            VaultError::OpUnsupported(_)
        ));
        assert!(matches!(
            map_vault_code(VAULT_CREDENTIALS_INVALID),
            VaultError::CredentialsInvalid(_)
        ));
        // 无资格要单独成变体：处置是引导订阅,与"重新同步"不是同一件事
        assert!(matches!(
            map_vault_code(VAULT_SUBSCRIPTION_REQUIRED),
            VaultError::SubscriptionRequired(_)
        ));
    }

    #[test]
    fn reset_codes_map_to_their_own_variants() {
        use handle_api_client::error::{
            VAULT_RESET_CONFIRMATION_MISMATCH, VAULT_RESET_REAUTH_REQUIRED,
        };
        // 确认短语错与版本冲突必须可区分：前者是请求体被改，后者是并发改动。
        assert!(matches!(
            map_vault_code(VAULT_RESET_CONFIRMATION_MISMATCH),
            VaultError::ResetConfirmationMismatch(_)
        ));
        assert!(matches!(
            map_vault_code(VAULT_RESET_REAUTH_REQUIRED),
            VaultError::ResetReauthRequired(_)
        ));
    }

    #[test]
    fn an_unknown_code_falls_back_to_a_generic_rejection() {
        // 未识别的码必须落进可重试的通用分支,不能被当成某个具体变体——
        // 误判会让调用方走错处置路径。
        assert!(matches!(
            map_vault_code(1_004_003_999),
            VaultError::BackendRejected(_)
        ));
    }

    #[test]
    fn unauthorized_is_reported_as_session_expiry() {
        // 401 是会话层的事实,不是加密列的业务拒绝:调用方要重新登录。
        assert!(matches!(
            map_vault_code(handle_api_client::error::UNAUTHORIZED),
            VaultError::SessionExpired(_)
        ));
    }

    #[test]
    fn transport_failures_keep_their_context() {
        let err = VaultError::from(handle_api_client::ApiError::Transport {
            context: "get_vault_status".to_string(),
            source: anyhow::anyhow!("connection reset"),
        });
        let rendered = err.to_string();
        assert!(
            rendered.contains("get_vault_status"),
            "上下文必须出现在错误文本里,实际: {rendered}"
        );
    }
}
