use anyhow::{Result, bail};
use eventsource_stream::{EventStreamError, Eventsource};
use futures_util::StreamExt;

use super::{
    responses_error, responses_parse::ResponsesStream, responses_payload::responses_body,
};
use crate::{AiChatMessage, AiChatStreamConfig, AiStreamEvent};

pub(super) async fn stream_responses(
    config: AiChatStreamConfig,
    messages: Vec<AiChatMessage>,
    events: tokio::sync::mpsc::UnboundedSender<AiStreamEvent>,
) -> Result<()> {
    // 托管路径的认证由 `http_client` 中间件注入，自管路径走应用级连接池。
    let client = super::managed::managed_http_client(&config, "responses_network")?;
    // The serialized request is scoped to this cancellable future and cleared on drop.
    let body = bytes::Bytes::from_owner(zeroize::Zeroizing::new(serde_json::to_vec(
        &responses_body(&config, &messages),
    )?));
    let urls = crate::providers::openai_compatible_candidates(&config.base_url, "/responses");
    let scope = config.response_state_key();
    for (index, url) in urls.iter().enumerate() {
        let mut request = super::managed::apply_extra_headers(
            client
                .post(url)
                // 托管路径用长超时（推理模型可能跑很久）；自管路径沿用既有取值。
                .timeout(super::managed::chat_stream_timeout(&config))
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .header(reqwest::header::ACCEPT, "text/event-stream")
                .body(body.clone()),
            &config,
        );
        if let Some(key) = config.api_key.as_ref().filter(|key| !key.is_empty()) {
            request = request.bearer_auth(key.as_str());
        }
        let response = request
            .send()
            .await
            .map_err(|error| anyhow::Error::new(error.without_url()))?;
        if !response.status().is_success() {
            super::retry::check_transient_response(&response)?;
            let status = response.status();
            if matches!(status.as_u16(), 404 | 405) && index + 1 < urls.len() {
                continue;
            }
            bail!("{}", responses_error::rejected_request(response).await);
        }
        let mut parser = ResponsesStream::default();
        if response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("application/json"))
        {
            let mut response: serde_json::Value = response.json().await.map_err(|error| {
                if error.is_decode() {
                    anyhow::anyhow!("responses_invalid_stream")
                } else {
                    anyhow::Error::new(error.without_url())
                }
            })?;
            // 托管路径的后端自身错误以 HTTP 200 + `CommonResult` 信封到达，
            // 必须先问一次信封，否则会被当成 provider 的正常 JSON 响应。
            //
            // 未登录时换一次令牌再试一次：请求体是 `Bytes`，重放没有障碍。
            // 重试仍失败就按未登录返回，让用户去登录。
            if let Some(error) = super::managed::managed_envelope_error(&config, &response.to_string())
            {
                if !super::managed::is_not_logged_in_code(&error) {
                    bail!("{error}");
                }
                super::managed::renew_managed_session().await;
                let mut retried = super::managed::apply_extra_headers(
                    client
                        .post(url)
                        .timeout(super::managed::chat_stream_timeout(&config))
                        .header(reqwest::header::CONTENT_TYPE, "application/json")
                        .header(reqwest::header::ACCEPT, "text/event-stream")
                        .body(body.clone()),
                    &config,
                );
                if let Some(key) = config.api_key.as_ref().filter(|key| !key.is_empty()) {
                    retried = retried.bearer_auth(key.as_str());
                }
                let retried = retried
                    .send()
                    .await
                    .map_err(|error| anyhow::Error::new(error.without_url()))?;
                let retried: serde_json::Value = retried
                    .json()
                    .await
                    .map_err(|error| anyhow::Error::new(error.without_url()))?;
                // 重试后仍是后端错误：按该错误返回（未登录时就是未登录）。
                if let Some(error) =
                    super::managed::managed_envelope_error(&config, &retried.to_string())
                {
                    bail!("{error}");
                }
                response = retried;
            }
            let kind = match response["status"].as_str() {
                Some("completed") => "response.completed",
                Some("incomplete") => "response.incomplete",
                _ => "response.failed",
            };
            for event in
                parser.event(serde_json::json!({"type":kind,"response":response}), &scope)?
            {
                if events.send(event).is_err() {
                    return Ok(());
                }
            }
            return Ok(());
        }
        let source = response.bytes_stream().eventsource();
        futures_util::pin_mut!(source);
        while let Some(frame) = source.next().await {
            let frame = frame.map_err(|error| match error {
                EventStreamError::Transport(error) if error.is_timeout() => {
                    anyhow::anyhow!("responses_timeout")
                }
                EventStreamError::Transport(_) => anyhow::anyhow!("responses_disconnected"),
                _ => anyhow::anyhow!("responses_invalid_stream"),
            })?;
            let value = serde_json::from_str(&frame.data)
                .map_err(|_| anyhow::anyhow!("responses_invalid_stream"))?;
            for event in parser.event(value, &scope)? {
                let done = matches!(event, AiStreamEvent::Done | AiStreamEvent::Error(_));
                if events.send(event).is_err() || done {
                    return Ok(());
                }
            }
        }
        bail!("responses_disconnected");
    }
    bail!("responses_endpoint")
}
