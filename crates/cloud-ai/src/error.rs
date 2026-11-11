use crate::catalog::{CloudAiError, backend_error_label};

/// 托管路径把后端自身错误编码成 `cloud_gateway:<code>` 形式的错误串。
///
/// 编码由 `oxideterm-ai` 的托管传输层产出（它才知道响应体形态），本 crate 只负责把码
/// 翻译成固定文案键——两者分工的原因是 `oxideterm-ai` 不能依赖本 crate。
pub use oxideterm_ai::MANAGED_ERROR_PREFIX as GATEWAY_ERROR_PREFIX;

/// 后端自身错误的兜底文案键：错误码可解析但不在已知映射表内。
///
/// 只要错误串带了这个前缀就说明后端回了 `CommonResult` 信封，因此给固定文案是安全的，
/// 不会把 provider 的错误原文当成后端错误。
pub const GATEWAY_ERROR_FALLBACK_LABEL: &str = "settings_view.ai.cloud_gateway_error";

/// 把托管错误串翻译成文案键；非托管错误返回 `None`，交回既有的 `stream_error_label`。
///
/// 只认错误码，不认后端 `msg`：`msg` 可能含内部信息，且客户端只暴露固定文案。
pub fn gateway_error_label(error: &str) -> Option<&'static str> {
    let code = gateway_error_code(error)?;
    Some(backend_error_label(code).unwrap_or(GATEWAY_ERROR_FALLBACK_LABEL))
}

/// 从托管错误串里取回后端错误码。
///
/// 文案键不足以驱动引导动作：余额不足要弹付费墙、模型不存在要提示换模型，
/// 两者需要的是错误码而不是同一句文案。解析口径与 `gateway_error_label` 一致，
/// 避免同一个错误串在两处得到不同的判定。
pub fn gateway_error_code(error: &str) -> Option<i64> {
    error
        .strip_prefix(GATEWAY_ERROR_PREFIX)?
        .trim()
        .parse::<i64>()
        .ok()
}

/// 错误串是否是可识别的托管网关错误。
///
/// 投递层只放行「已知类别」的错误串，其余一律换成通用失败标记，避免 provider 原文
/// 进入界面与持久化。托管网关错误必须在这里被认出来：它只由错误码组成，既不含
/// provider 的响应体，也不含凭据，放行它不会泄露任何敏感内容；而一旦被替换成通用
/// 标记，`cloud_gateway:401` 就再也到不了界面，未登录的登录引导也就永远不会触发。
pub fn is_gateway_error(error: &str) -> bool {
    gateway_error_code(error).is_some()
}

/// 托管错误是否是「余额不足」。
///
/// 后端把「从没发放过余额」与「余额已用尽」都归到这个码：两者的可用余额口径
/// 都是 0，客户端无法从错误码区分，而引导动作（充值）对两者一致，因此不需要区分。
pub fn is_balance_insufficient(error: &str) -> bool {
    gateway_error_code(error) == Some(crate::catalog::backend_error_code::BALANCE_INSUFFICIENT)
}

/// 托管错误是否是「未登录」。
///
/// 后端的未登录是全局 401（`GlobalErrorCodeConstants.UNAUTHORIZED`），HTTP 状态仍是 200。
/// 它必须与余额不足分开：余额不足引导充值，未登录引导登录——混为一谈会让未登录用户
/// 看到充值入口，而那笔交易根本没有归属的账号。
pub fn is_not_logged_in(error: &str) -> bool {
    gateway_error_code(error) == Some(crate::catalog::backend_error_code::UNAUTHORIZED)
}

/// 后端自身错误的完整判定；供目录拉取等非流式路径复用同一套码识别。
pub fn classify_backend_error(body: &str) -> Option<CloudAiError> {
    let code = backend_error_code_from_body(body)?;
    Some(CloudAiError::Backend { code })
}

/// 从 `CommonResult` 信封里取错误码；不是信封形态则返回 `None`。
///
/// 必须同时具备整数 `code` 与字符串 `msg`：provider 的错误体是 `{"error":{...}}`，
/// 只有后端自己的响应才是这个形状，据此区分透传错误与网关错误。
pub fn backend_error_code_from_body(body: &str) -> Option<i64> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    if json.get("msg").and_then(serde_json::Value::as_str).is_none() {
        return None;
    }
    json.get("code").and_then(serde_json::Value::as_i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_error_token_maps_to_its_fixed_label() {
        let error = format!("{GATEWAY_ERROR_PREFIX}1040012002");
        assert_eq!(
            gateway_error_label(&error),
            Some("settings_view.ai.cloud_upstream_error")
        );
    }

    #[test]
    fn unknown_gateway_code_falls_back_without_exposing_backend_text() {
        // 码可解析但不在表内时给兜底键，绝不能把后端 `msg` 当文案。
        let error = format!("{GATEWAY_ERROR_PREFIX}1040099999");
        assert_eq!(
            gateway_error_label(&error),
            Some(GATEWAY_ERROR_FALLBACK_LABEL)
        );
    }

    #[test]
    fn provider_error_text_is_not_claimed_by_the_gateway() {
        // 自管 provider 与透传 provider 的原始错误必须继续走 `stream_error_label`。
        assert_eq!(gateway_error_label("rate limit exceeded"), None);
        assert_eq!(gateway_error_label("ai_stream_interrupted"), None);
    }

    #[test]
    fn malformed_token_is_not_a_gateway_error() {
        assert_eq!(gateway_error_label(&format!("{GATEWAY_ERROR_PREFIX}abc")), None);
        assert_eq!(gateway_error_label(GATEWAY_ERROR_PREFIX), None);
    }

    #[test]
    fn envelope_requires_both_integer_code_and_message() {
        let body = r#"{"code":1040001000,"msg":"模型不存在!"}"#;
        assert_eq!(backend_error_code_from_body(body), Some(1_040_001_000));
        // provider 错误体没有 `msg`，不能被当成后端信封。
        assert_eq!(
            backend_error_code_from_body(r#"{"error":{"message":"bad"}}"#),
            None
        );
        assert_eq!(backend_error_code_from_body(r#"{"code":"E100","message":"x"}"#), None);
        assert_eq!(backend_error_code_from_body("not json"), None);
    }

    #[test]
    fn envelope_code_carries_its_own_label() {
        let error = classify_backend_error(r#"{"code":1040001000,"msg":"模型不存在!"}"#)
            .expect("信封应被识别为后端错误");
        assert_eq!(
            error.label(),
            Some("settings_view.ai.cloud_model_not_found")
        );
    }

    #[test]
    fn a_gateway_token_is_a_recognized_category_but_provider_text_is_not() {
        // 投递层据此放行托管网关错误：它只由错误码组成，不含 provider 原文。
        let error = format!("{GATEWAY_ERROR_PREFIX}401");
        assert!(is_gateway_error(&error));
        // 码不可解析时不是网关错误，否则 provider 原文会被当成错误码放行。
        assert!(!is_gateway_error(&format!("{GATEWAY_ERROR_PREFIX}abc")));
        assert!(!is_gateway_error("rate limit exceeded"));
        assert!(!is_gateway_error("ai_stream_interrupted"));
    }

    #[test]
    fn balance_insufficient_is_recognized_from_the_managed_token() {
        // 后端「余额不足」码：既要走固定文案，也要触发充值引导。
        let error = format!("{GATEWAY_ERROR_PREFIX}1040016003");
        assert_eq!(
            gateway_error_code(&error),
            Some(crate::catalog::backend_error_code::BALANCE_INSUFFICIENT)
        );
        assert!(is_balance_insufficient(&error));
    }

    #[test]
    fn other_backend_codes_are_not_balance_insufficient() {
        // 模型不存在同属后端信封，但引导动作不同：不能被余额判定吞掉。
        let error = format!("{GATEWAY_ERROR_PREFIX}1040001000");
        assert!(!is_balance_insufficient(&error));
        // provider 原始错误与流中断都不是后端信封。
        assert!(!is_balance_insufficient("rate limit exceeded"));
        assert!(!is_balance_insufficient("ai_stream_interrupted"));
        assert!(!is_balance_insufficient(&format!("{GATEWAY_ERROR_PREFIX}abc")));
    }

    #[test]
    fn a_not_logged_in_error_is_recognized_and_is_not_a_balance_problem() {
        // 未登录是全局 401：必须引导登录，不能引导充值——没有账号就没有交易归属。
        let error = format!("{GATEWAY_ERROR_PREFIX}401");
        assert!(is_not_logged_in(&error));
        assert!(
            !is_balance_insufficient(&error),
            "未登录不能被余额判定吞掉：那会让用户看到充值入口"
        );
        // 余额不足仍然不是未登录。
        assert!(!is_not_logged_in(&format!("{GATEWAY_ERROR_PREFIX}1040016003")));
        // provider 原始错误与流中断都不是后端信封。
        assert!(!is_not_logged_in("rate limit exceeded"));
        assert!(!is_not_logged_in("ai_stream_interrupted"));
    }
}
