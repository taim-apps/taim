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
    let code = error
        .strip_prefix(GATEWAY_ERROR_PREFIX)?
        .trim()
        .parse::<i64>()
        .ok()?;
    Some(backend_error_label(code).unwrap_or(GATEWAY_ERROR_FALLBACK_LABEL))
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
}
