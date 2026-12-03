use anyhow::{Result, anyhow};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::providers::{looks_like_html_response, openai_compatible_candidates};
use crate::{AiChatMessage, AiChatStreamConfig, AiStreamEvent};

use super::common::{
    ErrorEnvelope, ProviderError, StreamParseResult, read_provider_error_body, stream_sse_response,
};
use super::managed::{apply_extra_headers, managed_http_client};
use super::openai_parse::{
    OpenAiToolAccumulator, chat_provider_error, parse_ollama_error,
    parse_openai_data_line_with_accumulator, parse_openai_json_events,
};
use super::openai_payload::openai_chat_body;

pub(crate) async fn stream_openai_completion(
    config: AiChatStreamConfig,
    messages: Vec<AiChatMessage>,
    events: tokio::sync::mpsc::UnboundedSender<AiStreamEvent>,
) -> Result<()> {
    // Reuse the application pool across tool rounds; provider keys remain request-scoped below.
    // 托管路径的认证由 `http_client` 中间件注入，自管路径回落应用级连接池。
    let client = managed_http_client(&config, "application AI chat client")?;
    let body = openai_chat_body(&config, &messages);
    let urls = openai_compatible_candidates(&config.base_url, "/chat/completions");

    for (index, url) in urls.iter().enumerate() {
        let has_fallback = index + 1 < urls.len();
        let mut response = match openai_stream_request(&client, url, &config, &body).await {
            Ok(response) => response,
            Err(_) if has_fallback => continue,
            Err(error) => return Err(error),
        };

        if !response.status().is_success() {
            super::retry::check_transient_response(&response)?;
            let mut active_body = body.clone();
            let mut rejection = chat_rejection(
                &config,
                &mut response,
                active_body.get("tool_choice").is_some(),
                active_body.get("stream_options").is_some(),
            )
            .await;
            if rejection.unsupported_stream_options || rejection.unsupported_tool_choice {
                if rejection.unsupported_stream_options {
                    active_body = body_without_field(&active_body, "stream_options");
                }
                if rejection.unsupported_tool_choice {
                    active_body = body_without_tool_choice(&active_body);
                }
                response = match openai_stream_request(&client, url, &config, &active_body).await {
                    Ok(response) => response,
                    Err(_) if has_fallback => continue,
                    Err(error) => return Err(error),
                };
                super::retry::check_transient_response(&response)?;
                if !response.status().is_success() {
                    rejection = chat_rejection(&config, &mut response, false, false).await;
                }
            }
            if !response.status().is_success() {
                if has_fallback && rejection.try_alternative_endpoint {
                    continue;
                }
                return Err(anyhow!(rejection.reason));
            }
        }

        // 令牌失效时换一次令牌再试。
        //
        // 托管路径的未登录有两种形态：HTTP 401（安全链拦截）与 HTTP 200 +
        // `CommonResult` 信封里的 `code: 401`（后端业务异常）。前者由中间件在
        // 不读响应体的情况下重放，这里只管后者。
        //
        // 信封形态的判定在下面 `StreamParseResult::Empty` 分支里做：那个分支
        // 已经把响应体读成了 `raw`，不必在这里再读一次——响应体是流式的，读
        // 一次就没了，这里读了会让正常回复的 SSE 内容丢失。
        //
        // 只重试一次：重试后仍未登录说明续期没能解决令牌失效，再放行只会把同一
        // 个错误反复放大。
        match stream_openai_response(response, &events).await? {
            StreamParseResult::Done | StreamParseResult::SawEvent => {
                let _ = events.send(AiStreamEvent::Done);
                return Ok(());
            }
            StreamParseResult::Empty { raw } => {
                if has_fallback && (raw.trim().is_empty() || looks_like_html_response(&raw)) {
                    continue;
                }
                // 托管路径的后端自身错误以 HTTP 200 + `CommonResult` 信封到达，
                // 必须先问一次信封，否则会被当成"provider 返回了空响应"。
                if let Some(error) = super::managed::managed_envelope_error(&config, &raw) {
                    // 未登录：换一次令牌再试一次。
                    if super::managed::is_not_logged_in_code(&error) {
                        super::managed::renew_managed_session().await;
                        let retried = match openai_stream_request(&client, url, &config, &body).await
                        {
                            Ok(response) => response,
                            Err(_) if has_fallback => continue,
                            Err(error) => return Err(error),
                        };
                        match stream_openai_response(retried, &events).await? {
                            StreamParseResult::Done | StreamParseResult::SawEvent => {
                                let _ = events.send(AiStreamEvent::Done);
                                return Ok(());
                            }
                            StreamParseResult::Empty { raw } => {
                                // 重试后仍未登录：按未登录返回，让用户去登录。
                                if let Some(error) =
                                    super::managed::managed_envelope_error(&config, &raw)
                                {
                                    return Err(anyhow!(error));
                                }
                                return Err(anyhow!("chat_invalid_stream"));
                            }
                        }
                    }
                    return Err(anyhow!(error));
                }
                if raw.trim().is_empty() {
                    return Err(anyhow!("chat_invalid_stream"));
                }
                if looks_like_html_response(&raw) {
                    return Err(anyhow!("chat_endpoint"));
                }
                let parsed = parse_openai_json_events(&raw, "OpenAI chat response")
                    .map_err(|_| anyhow!("chat_invalid_stream"))?;
                if parsed.is_empty() {
                    return Err(anyhow!("chat_invalid_stream"));
                }
                for event in parsed {
                    let _ = events.send(event);
                }
                let _ = events.send(AiStreamEvent::Done);
                return Ok(());
            }
        }
    }

    Err(anyhow!("stream_failed"))
}

struct ChatRejection {
    reason: String,
    try_alternative_endpoint: bool,
    unsupported_tool_choice: bool,
    unsupported_stream_options: bool,
}

async fn chat_rejection(
    config: &AiChatStreamConfig,
    response: &mut reqwest::Response,
    has_tool_choice: bool,
    has_stream_options: bool,
) -> ChatRejection {
    let status = response.status().as_u16();
    let body = read_provider_error_body(response).await;
    let raw = std::str::from_utf8(&body).unwrap_or_default();
    // 托管路径的后端自身错误以 `CommonResult` 信封到达，即使 HTTP 状态非 200 也
    // 可能带后端错误码；这类错误必须保留错误码，否则未登录与余额不足都识别不出来。
    if let Some(error) = super::managed::managed_envelope_error(config, raw) {
        return ChatRejection {
            reason: error,
            try_alternative_endpoint: false,
            unsupported_tool_choice: false,
            unsupported_stream_options: false,
        };
    }
    let details = serde_json::from_slice::<ErrorEnvelope<'_>>(&body)
        .ok()
        .and_then(|envelope| envelope.error)
        .or_else(|| serde_json::from_slice::<ProviderError<'_>>(&body).ok());
    let message = details
        .as_ref()
        .and_then(|details| details.message.as_deref());
    let code = details.as_ref().and_then(|details| details.code.as_deref());
    let classified = chat_provider_error(code, message);
    let is_html = looks_like_html_response(raw) || message.is_some_and(looks_like_html_response);
    let category = classified.unwrap_or_else(|| {
        if is_html && status == 400 {
            "chat_endpoint"
        } else {
            chat_http_category(status)
        }
    });
    ChatRejection {
        reason: format!("{category}:{status}"),
        // A known semantic rejection will not be fixed by trying a different path.
        try_alternative_endpoint: classified.is_none()
            && (matches!(status, 400 | 404 | 405) || is_html),
        unsupported_tool_choice: has_tool_choice
            && is_tool_choice_unsupported_error(message.unwrap_or(raw)),
        unsupported_stream_options: has_stream_options
            && is_stream_options_unsupported_error(message.unwrap_or(raw)),
    }
}

fn chat_http_category(status: u16) -> &'static str {
    match status {
        401 | 403 => "chat_auth",
        402 => "chat_balance",
        404 | 405 => "chat_endpoint",
        408 | 504 => "chat_timeout",
        429 => "chat_rate_limit",
        500..=599 => "chat_unavailable",
        _ => "chat_rejected",
    }
}

pub(super) fn safe_chat_error(error: &anyhow::Error) -> String {
    if let Some(failure) = error.downcast_ref::<super::retry::TransientFailure>() {
        return format!("{}:{}", chat_http_category(failure.status), failure.status);
    }
    if let Some(error) = error.downcast_ref::<reqwest::Error>() {
        return if error.is_timeout() {
            "chat_timeout"
        } else if error.is_body() {
            "ai_stream_interrupted"
        } else {
            "chat_network"
        }
        .into();
    }
    let code = error.to_string();
    // 托管网关 token 形如 `cloud_gateway:<code>`，只含错误码，不含 provider 响应体。
    // 它必须原样放行：投递层与失败分类层都靠这个前缀识别「未登录 / 余额不足」，
    // 一旦被换成 `stream_failed`，登录引导与充值动作就再也触发不了。
    if crate::gateway_error::is_gateway_error(&code) {
        return code;
    }
    if super::stream_error_label(&code).is_some() {
        code
    } else {
        "stream_failed".into()
    }
}

pub(crate) async fn stream_ollama_completion(
    mut config: AiChatStreamConfig,
    messages: Vec<AiChatMessage>,
    events: tokio::sync::mpsc::UnboundedSender<AiStreamEvent>,
) -> Result<()> {
    config.base_url = config.base_url.trim_end_matches('/').to_string();
    let url = format!("{}/v1/chat/completions", config.base_url);
    // Reuse the same application pool for every model round in this conversation.
    let client = managed_http_client(&config, "application Ollama chat client")?;
    let body = openai_chat_body(&config, &messages);
    let mut response = openai_stream_request(&client, &url, &config, &body)
        .await
        .map_err(|_| {
            anyhow!("Cannot connect to Ollama. Make sure Ollama is running (ollama serve).")
        })?;
    if !response.status().is_success() {
        super::retry::check_transient_response(&response)?;
        let status = response.status().as_u16();
        let error_text = response.text().await.unwrap_or_default();
        let parsed = parse_ollama_error(status, &error_text);
        if body.get("tool_choice").is_some() && is_tool_choice_unsupported_error(&parsed) {
            let fallback_body = body_without_tool_choice(&body);
            response = openai_stream_request(&client, &url, &config, &fallback_body)
                .await
                .map_err(|_| {
                    anyhow!("Cannot connect to Ollama. Make sure Ollama is running (ollama serve).")
                })?;
            if !response.status().is_success() {
                super::retry::check_transient_response(&response)?;
                let retry_status = response.status().as_u16();
                let retry_error_text = response.text().await.unwrap_or_default();
                return Err(anyhow!(parse_ollama_error(retry_status, &retry_error_text)));
            }
        } else {
            return Err(anyhow!(parsed));
        }
    }
    let _ = stream_openai_response(response, &events).await?;
    let _ = events.send(AiStreamEvent::Done);
    Ok(())
}

async fn openai_stream_request(
    client: &reqwest_middleware::ClientWithMiddleware,
    url: &str,
    config: &AiChatStreamConfig,
    body: &Value,
) -> Result<reqwest::Response> {
    let mut request = apply_extra_headers(
        client
            .post(url)
            // 托管路径用长超时（推理模型可能跑很久）；自管路径沿用既有取值。
            .timeout(super::managed::chat_stream_timeout(config))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .json(body),
        config,
    );
    if let Some(api_key) = config.api_key.as_ref().filter(|key| !key.is_empty()) {
        request = request.bearer_auth(api_key.as_str());
    }
    request
        .send()
        .await
        .map_err(|error| anyhow::Error::new(error.without_url()))
}

async fn stream_openai_response(
    response: reqwest::Response,
    events: &tokio::sync::mpsc::UnboundedSender<AiStreamEvent>,
) -> Result<StreamParseResult> {
    let mut accumulator = OpenAiToolAccumulator::default();
    let result = stream_sse_response(response, events, |line| {
        parse_openai_data_line_with_accumulator(line, &mut accumulator)
    })
    .await?;
    if matches!(result, StreamParseResult::SawEvent) && !accumulator.finished {
        return Err(anyhow!("ai_stream_interrupted"));
    }
    Ok(result)
}

fn body_without_field(body: &Value, key: &str) -> Value {
    let mut fallback_body = body.clone();
    if let Some(object) = fallback_body.as_object_mut() {
        object.remove(key);
    }
    fallback_body
}

fn body_without_tool_choice(body: &Value) -> Value {
    body_without_field(body, "tool_choice")
}

fn is_stream_options_unsupported_error(message: &str) -> bool {
    let lower = Zeroizing::new(message.to_ascii_lowercase());
    lower.contains("stream_options") || lower.contains("include_usage")
}

fn is_tool_choice_unsupported_error(message: &str) -> bool {
    let lower = Zeroizing::new(message.to_ascii_lowercase());
    lower.contains("tool_choice")
        || lower.contains("tool-choice")
        || (lower.contains("unsupported") && lower.contains("tool"))
        || (lower.contains("unknown") && lower.contains("tool"))
        || (lower.contains("unrecognized") && lower.contains("tool"))
        || (lower.contains("invalid") && lower.contains("tool_choice"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::body_without_tool_choice;

    #[test]
    fn tool_choice_fallback_removes_only_tool_choice() {
        let body = json!({
            "model": "model",
            "stream": true,
            "tool_choice": "required",
            "tools": [{ "type": "function" }],
        });

        let fallback = body_without_tool_choice(&body);

        assert!(fallback.get("tool_choice").is_none());
        assert_eq!(fallback.get("tools"), body.get("tools"));
        assert_eq!(
            body.get("tool_choice").and_then(|value| value.as_str()),
            Some("required")
        );
    }
}
