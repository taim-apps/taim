//! 托管路径的后端自身错误：后端以 HTTP 200 + `CommonResult` 信封回错时的客户端行为。

use super::*;
use serde_json::json;

/// 起一个只回一次响应的本地服务端；响应体与状态码由调用方给定。
///
/// 后端的业务异常由 `GlobalExceptionHandler` 转成 `CommonResult` 信封，HTTP 状态仍是 200，
/// 因此这里必须能复现"成功状态 + JSON 错误体"这一形态。
async fn mock_json_response(
    body: String,
    content_type: &'static str,
) -> (String, tokio::task::JoinHandle<()>) {
    mock_response_with_status(body, content_type, "200 OK").await
}

/// 同上，但状态码可给定；provider 的错误由后端原样透传，因此是 4xx 而不是 200。
async fn mock_response_with_status(
    body: String,
    content_type: &'static str,
    status: &'static str,
) -> (String, tokio::task::JoinHandle<()>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        // 读掉请求头与请求体，避免客户端先因未消费完而报错。
        let mut buffer = vec![0u8; 4096];
        let _ = stream.read(&mut buffer).await;
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
    });
    (url, task)
}

/// 托管路径的请求配置：协议族与平台维度都要对上，否则分派不到 OpenAI 兼容分支。
///
/// 托管路径必须带注入的客户端（`backend_model_id` 在时断言会检查它）：真实调用
/// 里那是 `cloud_ai::build_managed_client` 造的带认证中间件的客户端。这里给一个
/// 裸客户端即可——本组用例只关心后端错误信封的识别，认证中间件不参与。
fn managed_config(base_url: String) -> AiChatStreamConfig {
    let mut config = test_stream_config("openai");
    config.execution_backend = AiExecutionBackend::Backend;
    config.provider_id = None;
    config.protocol_type = Some("openai_compatible".to_string());
    config.context_window_provider = Some("taim-cloud:OpenAI".to_string());
    config.base_url = base_url;
    config.model = "gpt-4o".to_string();
    config.backend_model_id = Some(12);
    config.http_client = Some(reqwest_middleware::ClientWithMiddleware::from(
        reqwest::Client::builder().build().expect("test client builds"),
    ));
    config
}

/// 跑到流结束，收集所有事件。
async fn collect_events(
    config: AiChatStreamConfig,
) -> Vec<AiStreamEvent> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    crate::streaming::stream_chat_completion(
        config,
        vec![chat_message("u", AiChatRole::User, "hello")],
        tx,
    )
    .await;
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

/// 托管路径漏注入客户端时，请求不能发出去。
///
/// 这条断言接在 `stream_once` 的分派之前：漏注入时请求会以匿名身份发出，后端回
/// 未登录，而且不会触发续期——令牌其实已经换好了，界面却一直提示要登录。
/// 断言必须落在真正发请求的位置，否则它只是一段没人调用的检查。
///
/// 断言看的是「服务端有没有被访问过」这个可观察事实，而不是错误文案：错误文案
/// 会被 `safe_chat_error` 掩码成固定文案（那是防止 provider 响应体外泄的边界，
/// 不该为了一条诊断信息开口子）。
#[tokio::test]
async fn a_managed_stream_without_the_injected_client_never_reaches_the_network() {
    // 服务端接受一个连接后立刻回一个正常信封：只要它被访问过，就说明请求发出去了。
    let (url, server) = mock_json_response(json!({"code": 0}).to_string(), "application/json").await;

    let mut config = managed_config(url);
    config.http_client = None;

    let events = collect_events(config).await;

    assert!(
        events
            .iter()
            .any(|event| matches!(event, AiStreamEvent::Error(_))),
        "漏注入客户端必须变成一条错误事件，而不是静默成功"
    );

    // 服务端任务若收到过连接，它会正常结束；这里超时返回说明没有任何连接到达。
    let reached = tokio::time::timeout(std::time::Duration::from_secs(2), server)
        .await
        .is_ok();
    assert!(
        !reached,
        "漏注入客户端时请求绝不能发出去：它会以匿名身份发出并得到误导性的未登录"
    );
}

#[tokio::test]
async fn a_backend_error_envelope_on_a_successful_status_becomes_a_gateway_error() {
    // 后端在写出流式响应体之前抛出的业务异常：HTTP 200，但体是 `CommonResult` 信封。
    // 不识别这个信封，客户端只会得到"provider 返回了空响应"，用户看不到真正的原因。
    let body = json!({"code": 1_040_001_000u64, "msg": "模型不存在!", "data": null}).to_string();
    let (url, server) = mock_json_response(body, "application/json").await;

    let events = collect_events(managed_config(url)).await;
    server.await.unwrap();

    let error = events
        .iter()
        .find_map(|event| match event {
            AiStreamEvent::Error(error) => Some(error.clone()),
            _ => None,
        })
        .expect("后端信封必须变成一条错误事件");

    assert_eq!(
        error,
        format!("{MANAGED_ERROR_PREFIX}1040001000"),
        "后端错误必须编码成网关 token，交给应用侧翻译成固定文案"
    );
    // 不能出现"空响应"这类把真正原因掩盖掉的措辞。
    assert!(
        !error.contains("empty successful response"),
        "后端错误不能被当成空响应处理：{error}"
    );
}

#[tokio::test]
async fn a_provider_error_body_is_not_claimed_by_the_gateway() {
    // provider 的原始错误由后端原样透传（状态码与响应体都不改），因此是 4xx。
    // 它不是 `CommonResult` 信封，不能被误判成后端错误，否则 provider 的真实原因会被
    // 固定文案盖掉，用户与运维都失去诊断线索。
    // 用 403：既不在可重试状态码里，也不在协议族的候选端点回退条件里，因此只发一次请求。
    let body = json!({"error": {"message": "rate limit exceeded"}}).to_string();
    let (url, server) =
        mock_response_with_status(body, "application/json", "403 Forbidden").await;

    let events = collect_events(managed_config(url)).await;
    server.await.unwrap();

    let error = events
        .iter()
        .find_map(|event| match event {
            AiStreamEvent::Error(error) => Some(error.clone()),
            _ => None,
        })
        .expect("provider 错误必须变成一条错误事件");

    assert!(
        !error.starts_with(MANAGED_ERROR_PREFIX),
        "provider 错误不能被误判成后端信封：{error}"
    );
    // provider 原文可能含响应体与凭据，不得进入投递层与界面；分类标记保留
    // 「哪一类失败」这一诊断信息，原始原文由投递层统一换成固定标记。
    assert_eq!(
        error, "chat_auth:403",
        "provider 错误只能以分类标记外发，不得携带原文：{error}"
    );
    assert!(
        !error.contains("rate limit exceeded"),
        "provider 原文不得外泄到错误串：{error}"
    );
}

#[tokio::test]
async fn a_successful_managed_stream_is_not_claimed_by_the_gateway() {
    // 托管路径的正常回复：provider 的 SSE 帧不能被当成后端信封。
    let (url, server) = mock_json_response(
        "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n".to_string(),
        "text/event-stream",
    )
    .await;

    let events = collect_events(managed_config(url)).await;
    server.await.unwrap();

    assert!(
        events
            .iter()
            .any(|event| matches!(event, AiStreamEvent::Content(content) if content == "hi")),
        "正常回复必须照常出字：{events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, AiStreamEvent::Error(_))),
        "正常回复不应产生错误事件：{events:?}"
    );
}

#[tokio::test]
async fn a_managed_stream_accumulates_tool_calls_to_complete() {
    // 托管与自管共用 `stream_openai_completion` 解析路径；这里固定托管分支，
    // 否则托管装配改了分派却没人发现，工具调用会被吞掉。
    let (url, server) = mock_json_response(
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call-1\",\"type\":\"function\",\"function\":{\"name\":\"run_\",\"arguments\":\"{\\\"command\\\"\"}}]},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"command\",\"arguments\":\":\\\"pwd\\\"\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\ndata: [DONE]\n\n"
            .to_string(),
        "text/event-stream",
    )
    .await;

    let events = collect_events(managed_config(url)).await;
    server.await.unwrap();

    assert!(
        events.iter().any(|event| matches!(
            event,
            AiStreamEvent::ToolCallComplete { id, name, arguments }
                if id == "call-1" && name == "run_command" && arguments == "{\"command\":\"pwd\""
        )),
        "托管路径的 tool call 分片必须累积成 ToolCallComplete：{events:?}"
    );
}
