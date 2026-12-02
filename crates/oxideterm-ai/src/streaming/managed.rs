use anyhow::{Context, Result};

use crate::AiChatStreamConfig;

/// 托管路径把后端自身错误编码成此前缀 + `code`，由应用侧的 `cloud-ai` 翻译成文案键。
///
/// 编码只能在这里产出：`taim-ai` 拥有响应体形态（`CommonResult` 信封），而
/// `cloud-ai` 拥有错误码含义；两者不能互相依赖，因此约定一个纯文本 token 交接。
pub const MANAGED_ERROR_PREFIX: &str = "cloud_gateway:";

/// 托管路径选用调用方注入的中间件客户端；自管路径回落应用级连接池。
/// 组装与认证归调用方，传输只做选用，不解释中间件内容。
pub(crate) fn managed_http_client(
    config: &AiChatStreamConfig,
    context: &str,
) -> Result<reqwest_middleware::ClientWithMiddleware> {
    if let Some(client) = &config.http_client {
        return Ok(client.clone());
    }
    // 自管路径保持原有连接池行为；包一层无中间件客户端以统一请求写法。
    let client = oxideterm_network_proxy::application_http_client()
        .with_context(|| format!("failed to acquire {context}"))?;
    Ok(reqwest_middleware::ClientWithMiddleware::from(client))
}

/// 托管路径的附加头（如 tenant-id）逐个追加；自管路径 `extra_headers` 为空，无影响。
pub(crate) fn apply_extra_headers(
    mut request: reqwest_middleware::RequestBuilder,
    config: &AiChatStreamConfig,
) -> reqwest_middleware::RequestBuilder {
    for (name, value) in &config.extra_headers {
        request = request.header(name.as_str(), value.as_str());
    }
    request
}

/// 失败响应体的错误文本：托管路径优先识别后端自身错误，其余保持各协议族原有解析。
///
/// 后端自身错误以 `CommonResult` 信封到达（`{"code":…,"msg":…}`），与 provider 的原始
/// 错误体形状不同，因此不会把 provider 错误误判成网关错误。
pub(crate) fn managed_error_text(
    config: &AiChatStreamConfig,
    error_body: &str,
    provider_text: String,
) -> String {
    if config.backend_model_id.is_none() {
        return provider_text;
    }
    match gateway_error_code(error_body) {
        Some(code) => format!("{MANAGED_ERROR_PREFIX}{code}"),
        None => provider_text,
    }
}

/// 后端自身错误在**成功状态码**下的识别结果。
///
/// yudao 的业务异常由 `GlobalExceptionHandler` 转成 `CommonResult` 信封，HTTP 状态仍是 200；
/// 网关在写出流式响应体之前抛出的错误（模型不存在、密钥被禁用、上游不可达）因此都走这条路。
/// 状态码检查在前会把这些错误误判成"provider 返回了空响应"，用户看到的是解析失败而不是
/// 固定文案，因此成功分支也必须先问一次信封。
pub(crate) fn managed_envelope_error(
    config: &AiChatStreamConfig,
    body: &str,
) -> Option<String> {
    if config.backend_model_id.is_none() {
        return None;
    }
    gateway_error_code(body).map(|code| format!("{MANAGED_ERROR_PREFIX}{code}"))
}

/// 托管路径的请求级超时：推理模型跑很久，请求级超时会把流掐断。
///
/// reqwest 的请求级 timeout 覆盖客户端级、且管到响应体读完为止，因此托管路径必须用
/// 这里的长超时，不能沿用自管路径的 `CHAT_STREAM_TIMEOUT`（120s）。
pub(crate) const MANAGED_CHAT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3600);

/// 按执行路径选请求级超时：托管路径用长超时，自管路径沿用既有取值。
///
/// 自管路径的 xAI 特例（3600s）保留原样，托管路径统一走 `MANAGED_CHAT_TIMEOUT`。
pub(crate) fn chat_stream_timeout(config: &AiChatStreamConfig) -> std::time::Duration {
    if config.backend_model_id.is_some() {
        return MANAGED_CHAT_TIMEOUT;
    }
    if config.provider_type == "xai" {
        // xAI documents hour-long request timeouts for its reasoning models.
        return MANAGED_CHAT_TIMEOUT;
    }
    super::CHAT_STREAM_TIMEOUT
}

/// 从信封里取网关错误码；只有 `code` 与 `msg` 同时成立才算后端自身错误。
pub(crate) fn gateway_error_code(body: &str) -> Option<i64> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    json.get("msg").and_then(serde_json::Value::as_str)?;
    json.get("code").and_then(serde_json::Value::as_i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_envelope_becomes_a_gateway_error_token() {
        let body = r#"{"code":1040012002,"msg":"模型服务暂时不可用，请稍后重试"}"#;
        assert_eq!(
            gateway_error_code(body),
            Some(1_040_012_002),
            "后端自身错误应从信封里取出错误码"
        );
    }

    #[test]
    fn provider_error_body_is_not_a_backend_envelope() {
        // provider 的原始错误体没有 `msg` 字段，不能当后端信封处理。
        assert_eq!(
            gateway_error_code(r#"{"error":{"message":"rate limit exceeded"}}"#),
            None
        );
        assert_eq!(gateway_error_code("plain provider text"), None);
    }

    #[test]
    fn a_success_status_envelope_is_still_a_backend_error() {
        // yudao 的业务异常走 `GlobalExceptionHandler`，HTTP 状态仍是 200；
        // 不识别这个信封，后端错误就会被当成"provider 返回了空响应"。
        let mut config = test_config();
        config.backend_model_id = Some(12);
        let body = r#"{"code":1040010000,"msg":"模型不存在!"}"#;

        assert_eq!(
            managed_envelope_error(&config, body),
            Some(format!("{MANAGED_ERROR_PREFIX}1040010000"))
        );
    }

    #[test]
    fn a_self_hosted_success_body_is_never_claimed_as_a_backend_error() {
        // 自管路径直连 provider：provider 的成功响应体不能被当成后端信封，
        // 否则正常回复会被误判成错误。
        let config = test_config();
        let body = r#"{"code":0,"msg":"","data":{"ok":true}}"#;

        assert_eq!(managed_envelope_error(&config, body), None);
    }

    #[test]
    fn managed_path_uses_a_long_request_timeout() {
        // 请求级 timeout 管到响应体读完为止；120s 会把跑得久的推理模型掐断。
        let mut config = test_config();
        config.backend_model_id = Some(12);
        assert_eq!(
            chat_stream_timeout(&config),
            MANAGED_CHAT_TIMEOUT,
            "托管路径必须用长超时，否则云端推理模型会被主动断流"
        );
        assert!(chat_stream_timeout(&config) > super::super::CHAT_STREAM_TIMEOUT);
    }

    #[test]
    fn self_hosted_path_keeps_the_existing_timeout() {
        // 自管路径的行为不变：普通 provider 仍是 120s，xAI 特例仍是 3600s。
        let mut config = test_config();
        config.provider_type = "openai".to_string();
        assert_eq!(
            chat_stream_timeout(&config),
            super::super::CHAT_STREAM_TIMEOUT,
            "自管路径的请求级超时不应被托管分支改动"
        );
        config.provider_type = "xai".to_string();
        assert_eq!(chat_stream_timeout(&config), MANAGED_CHAT_TIMEOUT);
    }

    fn test_config() -> AiChatStreamConfig {
        AiChatStreamConfig {
            image_input: Default::default(),
            omit_history_images: false,
            api_protocol: crate::AiApiProtocol::default(),
            execution_backend: crate::AiExecutionBackend::Provider,
            provider_id: None,
            acp_agent_id: None,
            acp_session_id: None,
            acp_config_selection: None,
            provider_type: "openai".to_string(),
            protocol_type: None,
            context_window_provider: None,
            context_window: None,
            base_url: "https://api.example.test".to_string(),
            model: "gpt-4o".to_string(),
            api_key: None,
            max_response_tokens: None,
            reasoning_effort: None,
            safety_mode: crate::AiPolicySafetyMode::Default,
            profile_id: None,
            memory_context: None,
            memory_entry_ids: Vec::new(),
            prompt_cache_key: None,
            input_usage: Default::default(),
            tool_policy: crate::AiToolUsePolicy::default(),
            tools: Vec::new(),
            tool_choice: crate::AiToolChoice::Auto,
            http_client: None,
            extra_headers: Vec::new(),
            backend_model_ids: std::collections::HashMap::new(),
            backend_model_id: None,
        }
    }
}
