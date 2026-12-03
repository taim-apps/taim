//! Typed error mapping for the yudao-java API surface.

use serde::de::DeserializeOwned;
use thiserror::Error;
use tracing::warn;

use crate::envelope::{Envelope, EnvelopeError};

pub type ApiResult<T> = Result<T, ApiError>;

/// yudao 的 `ErrorCode` 用十位十进制编码（`1_004_003_010` 写作 `1004003010`），
/// 后端按 `ex.getCode()` 原样写入响应体的 `code` 字段，不做截断。
///
/// 这里列出的是 member 模块 Apple 登录链路上的"身份令牌被拒"三类码，
/// 与 `cn.iocoder.yudao.module.member.enums.ErrorCodeConstants` 一一对应。
/// 码值无法从 Rust 侧推导，只能显式声明；后端改码时这里必须同步。
const APPLE_ID_TOKEN_INVALID: i32 = 1_004_003_010;
const APPLE_ID_TOKEN_CLAIMS_INVALID: i32 = 1_004_003_011;
const APPLE_EMAIL_NOT_VERIFIED: i32 = 1_004_003_012;

/// 全局未登录码，与 `yudao-framework/yudao-common` 的
/// `GlobalErrorCodeConstants.UNAUTHORIZED` 对齐。
/// 后端两种形态（安全链拦截、业务异常抛 401）的响应体完全相同，
/// 客户端只认信封里的 `code`，不认 HTTP 状态。
pub const UNAUTHORIZED: i32 = 401;

/// 全局参数错误码，与 `GlobalErrorCodeConstants.BAD_REQUEST` 对齐。
///
/// 刷新令牌无效时后端抛的就是这个码（`OAuth2TokenServiceImpl#refreshAccessToken`
/// 的「无效的刷新令牌」）。它与 `UNAUTHORIZED` 一样是**不可重试**的：
/// 刷新令牌不存在，重试一万次也是同一结果。
pub const BAD_REQUEST: i32 = 400;

/// E2EE 加密列的错误码,与
/// `cn.iocoder.yudao.module.member.enums.ErrorCodeConstants` 一一对应。
///
/// 公开出来是为了让上层 crate 把码值翻译成自己的业务变体——码值本身在 Rust 侧
/// 无法推导,只能显式声明并与后端保持一致。
pub const VAULT_NOT_INITIALIZED: i32 = 1_004_003_100;
pub const VAULT_ALREADY_INITIALIZED: i32 = 1_004_003_101;
pub const VAULT_VERSION_CONFLICT: i32 = 1_004_003_102;
pub const VAULT_OP_UNSUPPORTED: i32 = 1_004_003_103;
pub const VAULT_CREDENTIALS_INVALID: i32 = 1_004_003_104;
/// 无订阅资格时写云端加密记录被拒。
///
/// 与同段的另外五个码分开：它不是加密列自身的问题，而是「这个账号没有
/// 云端写入资格」。调用方的处置是引导订阅，不是重新同步。
pub const VAULT_SUBSCRIPTION_REQUIRED: i32 = 1_004_003_105;
/// 重置保险箱时确认短语不匹配。
///
/// 与同段的另外几个码分开：它的处置是"改短语重新提交"，不是"重新同步"，
/// 也不是"重新登录"。合并会让调用方走错分支。
pub const VAULT_RESET_CONFIRMATION_MISMATCH: i32 = 1_004_003_106;
/// 重置保险箱时身份层复核未通过：当前会话不是刚重新登录出来的。
///
/// 处置是"重新走一次登录"，与短语不匹配完全不同，两者必须分开。
pub const VAULT_RESET_REAUTH_REQUIRED: i32 = 1_004_003_107;

/// Apple-side validation codes. Enumerated rather than a range so a future
/// fourth code does not silently flip onto the identity-token path.
fn is_identity_token_rejected(code: i32) -> bool {
    matches!(
        code,
        APPLE_ID_TOKEN_INVALID | APPLE_ID_TOKEN_CLAIMS_INVALID | APPLE_EMAIL_NOT_VERIFIED
    )
}

/// E2EE 加密列错误码。逐个枚举而不是用区间判断,
/// 避免将来新增一个码时静默落进同一条处置路径。
fn is_vault_error(code: i32) -> bool {
    matches!(
        code,
        VAULT_NOT_INITIALIZED
            | VAULT_ALREADY_INITIALIZED
            | VAULT_VERSION_CONFLICT
            | VAULT_OP_UNSUPPORTED
            | VAULT_CREDENTIALS_INVALID
            | VAULT_SUBSCRIPTION_REQUIRED
            | VAULT_RESET_CONFIRMATION_MISMATCH
            | VAULT_RESET_REAUTH_REQUIRED
    )
}

/// Variants are split by *what the caller can decide* rather than by *which
/// endpoint raised them*.
#[derive(Debug, Error)]
pub enum ApiError {
    /// Retry with the same token will keep failing; the caller must re-authorize.
    #[error("Apple identityToken rejected by backend (code {code})")]
    IdentityTokenRejected { code: i32 },

    /// 后端以 `CommonResult` 信封回了全局 401（`GlobalErrorCodeConstants.UNAUTHORIZED`），
    /// HTTP 状态可能是 200 也可能是 401，两者的响应体完全相同。
    /// 调用方拿到它后不得降级成传输失败或业务失败，应交由工作区的统一认证入口处理。
    #[error("Session expired or missing (code {code})")]
    SessionExpired { code: i32 },

    #[error("Backend rejected the request (code {code})")]
    BackendRejected { code: i32 },

    /// 续期失败，但失败是**可恢复**的：网络抖动、超时、服务端 5xx。
    ///
    /// 它与 [`ApiError::SessionExpired`] 必须分开：后者意味着刷新令牌本身失效，
    /// 调用方要清会话走登录引导；前者重试即可，引导登录是误打扰——用户被要求
    /// 重新登录，重新登录后紧接着的那次请求同样会失败，而真正的原因（网络不通）
    /// 没有被处理。
    #[error("Session renewal failed but is retryable: {source}")]
    RenewalRetryable {
        #[source]
        source: anyhow::Error,
    },

    /// E2EE 加密列端点拒绝了请求。码值保留在变体里,由调用方决定是"重新同步"
    /// 还是"提示用户"——同一个码在不同上下文里的处置并不相同。
    #[error("Vault request rejected (code {code})")]
    VaultError { code: i32 },

    #[error("Transport failed at {context}: {source}")]
    Transport {
        context: String,
        #[source]
        source: anyhow::Error,
    },

    #[error("Envelope parse failed at {context}")]
    EnvelopeParse {
        context: String,
        #[source]
        source: serde_json::Error,
    },
}

/// HTTP status code → transport classification for responses that did not carry a
/// parseable envelope.
pub fn map_http_status(status: u16, context: impl Into<String>) -> ApiError {
    let context = context.into();
    ApiError::Transport {
        context: context.clone(),
        source: anyhow::anyhow!("HTTP {}: {}", status, context),
    }
}

/// The `msg` is sent through `tracing::warn!` for operator-side debugging and
/// deliberately NOT stored on [`ApiError`]: sensitive data may travel in it and
/// the GUI must never render it verbatim.
pub fn map_envelope(http_status: u16, code: i32, msg: Option<&str>, context: &str) -> ApiError {
    if code == UNAUTHORIZED {
        return ApiError::SessionExpired { code };
    }

    if is_identity_token_rejected(code) {
        return ApiError::IdentityTokenRejected { code };
    }

    if is_vault_error(code) {
        return ApiError::VaultError { code };
    }

    if code == 0 {
        warn!(
            http_status,
            code, context, "map_envelope called with code == 0; expected non-zero"
        );
    }

    if let Some(msg) = msg {
        warn!(
            http_status,
            code,
            msg = %msg,
            context,
            "Backend returned a rejected envelope"
        );
    } else {
        warn!(
            http_status,
            code,
            context,
            "Backend returned a rejected envelope (no message)"
        );
    }

    ApiError::BackendRejected { code }
}

/// The single integration point every yudao call site should funnel through, so
/// the (`HTTP status`, `envelope.code`) mapping stays consistent.
pub fn decode<T: DeserializeOwned>(
    http_status: u16,
    body: &str,
    context: impl Into<String>,
) -> ApiResult<T> {
    let context = context.into();
    let envelope: Envelope<T> = match Envelope::from_json_str(body, &context) {
        Ok(env) => env,
        Err(EnvelopeError::InvalidShape { source, .. })
        | Err(EnvelopeError::MalformedJson { source, .. }) => {
            return Err(ApiError::EnvelopeParse { context, source });
        }
    };

    if envelope.code != 0 {
        return Err(map_envelope(
            http_status,
            envelope.code,
            envelope.msg.as_deref(),
            &context,
        ));
    }

    envelope
        .data
        .ok_or_else(|| ApiError::EnvelopeParse {
            context: context.clone(),
            source: serde_json::from_str::<()>("\"missing data\"").unwrap_err(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_token_codes_map_to_rejected_variant() {
        for code in [
            APPLE_ID_TOKEN_INVALID,
            APPLE_ID_TOKEN_CLAIMS_INVALID,
            APPLE_EMAIL_NOT_VERIFIED,
        ] {
            let err = map_envelope(401, code, Some("bad token"), "post_oauth_callback");
            assert!(matches!(err, ApiError::IdentityTokenRejected { code: c } if c == code));
        }
    }

    #[test]
    fn legacy_five_digit_codes_do_not_map_to_identity_token_rejected() {
        // 后端码值是十位编码；五位形式属于历史误写，若被误当成身份令牌错误，
        // 真正的原因（码段不匹配）会被掩盖成"令牌被拒"，把用户引向错误的方向。
        for code in [10_010, 10_011, 10_012] {
            let err = map_envelope(401, code, Some("bad token"), "post_oauth_callback");
            assert!(matches!(
                err,
                ApiError::BackendRejected { code: c } if c == code
            ));
        }
    }

    #[test]
    fn unknown_code_with_200_maps_to_backend_rejected() {
        let err = map_envelope(200, 9_999, Some("user not found"), "post_oauth_callback");
        assert!(matches!(
            err,
            ApiError::BackendRejected { code: 9_999 }
        ));
    }

    #[test]
    fn unauthorized_code_maps_to_session_expired_regardless_of_http_status() {
        // 后端两种形态（安全链拦截、业务异常抛 401）的响应体完全相同，
        // 判定只认信封里的 `code`，不认 HTTP 状态。
        for status in [200, 401] {
            let err = map_envelope(status, 401, Some("unauthorized"), "get_balance");
            assert!(
                matches!(err, ApiError::SessionExpired { code: 401 }),
                "status {status} 下 401 必须产出会话失效"
            );
            let err: ApiResult<serde_json::Value> =
                decode(status, r#"{"code":401,"data":null,"msg":"unauthorized"}"#, "get_balance");
            assert!(
                matches!(err.unwrap_err(), ApiError::SessionExpired { code: 401 }),
                "status {status} 下解码必须产出会话失效"
            );
        }
    }

    #[test]
    fn http_5xx_maps_to_transport() {
        let err = map_http_status(503, "post_oauth_callback");
        assert!(matches!(err, ApiError::Transport { .. }));
    }

    #[test]
    fn decode_surfaces_business_code() {
        let raw = r#"{"code":1004003010,"data":null,"msg":"invalid signature"}"#;
        let err: ApiResult<serde_json::Value> = decode(401, raw, "post_oauth_callback");
        assert!(matches!(
            err.unwrap_err(),
            ApiError::IdentityTokenRejected { code: 1_004_003_010 }
        ));
    }

    #[test]
    fn decode_returns_data_on_success() {
        let raw = r#"{"code":0,"data":{"ok":true},"msg":null,"success":true}"#;
        let v: serde_json::Value = decode(200, raw, "test").unwrap();
        assert_eq!(v, serde_json::json!({"ok": true}));
    }

    #[test]
    fn decode_returns_envelope_parse_on_zero_code_no_data() {
        let raw = r#"{"code":0,"data":null,"msg":null,"success":true}"#;
        let err: ApiResult<serde_json::Value> = decode(200, raw, "test");
        assert!(matches!(err.unwrap_err(), ApiError::EnvelopeParse { .. }));
    }

    #[test]
    fn vault_codes_map_to_vault_error_variant() {
        for code in [
            VAULT_NOT_INITIALIZED,
            VAULT_ALREADY_INITIALIZED,
            VAULT_VERSION_CONFLICT,
            VAULT_OP_UNSUPPORTED,
            VAULT_CREDENTIALS_INVALID,
            VAULT_SUBSCRIPTION_REQUIRED,
            VAULT_RESET_CONFIRMATION_MISMATCH,
            VAULT_RESET_REAUTH_REQUIRED,
        ] {
            let err = map_envelope(200, code, Some("vault"), "put_credentials");
            assert!(
                matches!(err, ApiError::VaultError { code: c } if c == code),
                "code {code} must map to VaultError"
            );
        }
    }

    #[test]
    fn legacy_five_digit_codes_do_not_map_to_vault_error() {
        // 与 `legacy_five_digit_codes_do_not_map_to_identity_token_rejected`
        // 同一思路:码段写错一位(少写一位)时不能落进加密列的处置分支。
        for code in [10_100, 10_101, 10_102, 10_103, 10_104] {
            let err = map_envelope(200, code, Some("vault"), "put_credentials");
            assert!(
                matches!(err, ApiError::BackendRejected { code: c } if c == code),
                "code {code} must not map to VaultError"
            );
        }
    }

    #[test]
    fn vault_codes_do_not_leak_into_identity_token_rejected() {
        // 两条分支的码段相邻(010~012 与 100~104),必须互不串味。
        for code in [VAULT_NOT_INITIALIZED, VAULT_VERSION_CONFLICT] {
            let err = map_envelope(401, code, Some("vault"), "put_credentials");
            assert!(
                matches!(err, ApiError::VaultError { code: c } if c == code),
                "code {code} must map to VaultError, not IdentityTokenRejected"
            );
        }
    }

    #[test]
    fn vault_code_range_boundaries_are_not_swept_in() {
        // 区间两端的相邻码不属于加密列,必须落回通用分支。
        // 上界随新增码上移:`VAULT_RESET_REAUTH_REQUIRED` 占了 `107`,
        // 因此紧邻它的 `108` 才是区间外的码。
        for code in [1_004_003_099, 1_004_003_108] {
            let err = map_envelope(200, code, Some("other"), "put_credentials");
            assert!(
                matches!(err, ApiError::BackendRejected { code: c } if c == code),
                "code {code} must not map to VaultError"
            );
        }
    }
}