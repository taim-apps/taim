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

/// 托管错误串是不是「未登录」。
///
/// 未登录的错误码是全局 401（`GlobalErrorCodeConstants.UNAUTHORIZED`）。
/// 后端把它放在 `CommonResult` 信封的 `code` 字段里，HTTP 状态仍是 200。
///
/// 传入的是**托管错误串**（`cloud_gateway:<code>`），不是响应体：调用方拿到的
/// 已经是编码后的错误串，再按信封解析会得到「不是后端错误」的结论，未登录
/// 于是永远进不了续期分支。
///
/// 只认托管错误串：provider 的错误体是 provider 自己的形态，它自带的 401
/// 不代表会话失效——那是 provider 侧的凭据问题，重试没有意义。
pub(crate) fn is_not_logged_in_code(error: &str) -> bool {
    crate::gateway_error::is_not_logged_in(error)
}

/// 托管路径换一次会话令牌。
///
/// 换不了就静默继续：随后的请求会照样被判为未登录，用户看到的是「请登录」，
/// 这比在这里抛一个续期错误更贴近用户能理解的现象。
///
/// 自管路径没有会话（provider 用自己的 API key），因此这里没有续期器可用。
pub(crate) async fn renew_managed_session() {
    let Some(renewer) = process_runtime::session_renewer() else {
        return;
    };
    let _ = renewer.renew().await;
}

/// 托管路径的客户端必须是调用方注入的那一个。
///
/// 托管路径的认证、租户头与续期重放都挂在调用方注入的中间件客户端上
/// （`cloud-ai::build_managed_client`）。少了它，请求会以匿名身份发出去：后端
/// 回未登录，而且不会触发续期——令牌其实已经换好了，界面却一直提示要登录。
///
/// 自管路径没有 `backend_model_id`，它用自己的 provider key，不需要 Taim 会话。
///
/// 这个不变量由 `cloud-ai::select_backend_model` 维持：它是托管配置唯一的收口
/// 点，客户端与 `backend_model_id` 在那里一起写入。断言放在发请求之前，
/// 让漏注入在第一次请求时就被发现，而不是变成「一直提示未登录」。
pub(crate) fn ensure_managed_client(config: &AiChatStreamConfig) -> Result<()> {
    if config.backend_model_id.is_none() {
        return Ok(());
    }
    if config.http_client.is_none() {
        return Err(anyhow::anyhow!(
            "managed path requires the injected client; build it via cloud_ai::build_managed_client"
        ));
    }
    Ok(())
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

    /// 托管路径漏注入客户端必须被拦住。
    ///
    /// 漏注入时请求以匿名身份发出：后端回未登录，而且不会触发续期——令牌其实
    /// 已经换好了，界面却一直提示要登录。这个错误必须出现在第一次请求时，
    /// 而不是变成一个查不出原因的现象。
    #[test]
    fn a_managed_path_without_the_injected_client_is_rejected() {
        let mut config = test_config();
        config.backend_model_id = Some(12);
        config.http_client = None;
        let error = ensure_managed_client(&config)
            .expect_err("托管路径漏注入客户端必须被拦住");
        assert!(
            error.to_string().contains("requires the injected client"),
            "错误必须点明是客户端没注入，而不是笼统的请求失败：{error}"
        );
    }

    /// 判定依据是「托管还是自管」，不是「客户端有没有」。
    ///
    /// 这两个用例只差 `backend_model_id`，结论必须相反：
    ///
    /// - 自管路径（无 `backend_model_id`）：客户端本来就不由调用方注入，按客户端
    ///   判定会把它误拦。
    /// - 托管路径（有 `backend_model_id`）且已注入客户端：正常放行。
    ///
    /// 只断言「没报错」不足以说明边界落在正确的一侧——把它整个反过来，两侧同样
    /// 「没报错」。因此这里断言的是两侧结论的差异本身。
    #[test]
    fn the_client_requirement_follows_the_managed_marker_not_the_client_presence() {
        let mut self_hosted = test_config();
        self_hosted.backend_model_id = None;
        self_hosted.http_client = None;

        let mut managed = test_config();
        managed.backend_model_id = Some(12);
        managed.http_client = Some(reqwest_middleware::ClientWithMiddleware::from(
            reqwest::Client::builder().build().expect("test client builds"),
        ));

        assert!(
            ensure_managed_client(&self_hosted).is_ok()
                && ensure_managed_client(&managed).is_ok(),
            "自管路径与已注入客户端的托管路径都该放行"
        );

        // 把托管路径的客户端拿掉，结论必须翻过来：判定看的是托管标记。
        managed.http_client = None;
        assert!(
            ensure_managed_client(&managed).is_err(),
            "托管标记在且客户端缺失时必须被拦住——判定依据是托管标记，不是客户端的有无"
        );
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
