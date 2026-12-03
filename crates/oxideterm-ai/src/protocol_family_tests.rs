//! 托管路径的协议族覆盖：信封 401 时的续期与重发。
//!
//! 四个协议族（OpenAI 兼容、Responses、Anthropic、Gemini）必须对同一次会话失效
//! 给出同样的处置：换一次令牌再重发一次。前两个协议族早就有这条分支，
//! Anthropic 与 Gemini 漏掉时，同一次会话失效在这两个协议族上直接产出「未登录」。

use std::cell::Cell;
use std::sync::Arc;

use handle_api_client::{RenewError, SessionRenewer};
use serde_json::json;

use super::*;

thread_local! {
    /// 本次运行里续期被调用的次数。
    ///
    /// 续期桩是进程级的（`process_runtime::install_session_renewer` 是 `OnceLock`），
    /// 计数器也必须按用例隔离，否则并行执行的用例会把彼此的计数算进来。
    /// 续期在请求的那条任务里就地 `await`，线程局部正好按用例隔离。
    static RENEWALS: Cell<usize> = const { Cell::new(0) };
}

/// 续期桩：只记录被调用了几次，续期本身总是成功。
///
/// 真实续期的成败由 `taim-member` 负责，那一层已有自己的分级用例；这里要证明的
/// 是「协议族在收到信封 401 时确实去续期并重发」。
struct CountingRenewer;

#[async_trait::async_trait]
impl SessionRenewer for CountingRenewer {
    async fn renew(&self) -> Result<(), RenewError> {
        RENEWALS.with(|renewals| renewals.set(renewals.get() + 1));
        Ok(())
    }
}

/// 本次运行里续期被调用的次数。
fn renewal_count() -> usize {
    RENEWALS.with(|renewals| renewals.get())
}

/// 续期桩在进程里只装一次：第二次安装被 `OnceLock` 忽略，行为一致。
fn install_renewer() {
    RENEWALS.with(|renewals| renewals.set(0));
    let renewer: handle_api_client::SharedSessionRenewer = Arc::new(CountingRenewer);
    process_runtime::install_session_renewer(renewer);
}

/// 起一个按请求次序返回不同响应的服务端，并数收到的请求数。
///
/// 用例要证明的是「服务端被访问了两次」——第一次拿到信封 401，续期后重发拿到
/// 正常流。因此服务端必须能按次序给不同响应，并把自己的请求数报出来。
async fn serve_sequence(
    responses: Vec<(String, &'static str)>,
) -> (String, tokio::task::JoinHandle<usize>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind an ephemeral port");
    let url = format!(
        "http://{}",
        listener.local_addr().expect("read the bound address")
    );
    let handle = tokio::spawn(async move {
        let mut count = 0usize;
        let mut responses = responses.into_iter();
        loop {
            let accepted =
                match tokio::time::timeout(std::time::Duration::from_millis(500), listener.accept())
                    .await
                {
                    Ok(Ok((stream, _))) => stream,
                    Ok(Err(_)) => break,
                    Err(_) => break,
                };
            let mut stream = accepted;
            count += 1;
            // 读掉请求头与请求体，避免客户端因未消费完而报错。
            let mut buffer = vec![0u8; 4096];
            let _ = stream.read(&mut buffer).await;
            let Some((body, content_type)) = responses.next() else {
                // 响应用完了还收到请求：这是可观察的事实，由用例断言。
                let _ = stream
                    .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n")
                    .await;
                break;
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
        }
        count
    });
    (url, handle)
}

/// 后端的未登录信封：HTTP 200 + `CommonResult` 信封里的 401。
fn not_logged_in_envelope() -> String {
    json!({"code": 401, "msg": "未登录", "data": null}).to_string()
}

/// 托管路径的请求配置：协议族决定走哪个流式实现。
fn protocol_config(base_url: String, protocol_type: &str) -> AiChatStreamConfig {
    let mut config = test_stream_config("openai");
    config.execution_backend = AiExecutionBackend::Backend;
    config.provider_id = None;
    config.protocol_type = Some(protocol_type.to_string());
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
///
/// 走公开入口 `stream_chat_completion`：协议族的分派与错误事件的投递都在那里，
/// 绕开它就测不到「错误有没有变成错误事件」这一段。
async fn collect_events(config: AiChatStreamConfig) -> Vec<AiStreamEvent> {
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

/// 从事件里取出唯一一条错误文本。
fn only_error(events: &[AiStreamEvent]) -> String {
    events
        .iter()
        .find_map(|event| match event {
            AiStreamEvent::Error(error) => Some(error.clone()),
            _ => None,
        })
        .expect("必须有一条错误事件")
}

/// Anthropic 的正常流：以 `message_stop` 收尾，流的结束由它标出。
fn anthropic_success_stream() -> String {
    concat!(
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    )
    .to_string()
}

/// Gemini 的正常流：以 `finishReason: STOP` 收尾，流的结束由它标出。
fn gemini_success_stream() -> String {
    concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"hi\"}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[]},\"finishReason\":\"STOP\"}]}\n\n",
    )
    .to_string()
}

/// Anthropic 协议族：信封 401 时必须续期并重发一次。
///
/// 拦截的具体错误：Anthropic 缺少续期重发分支，同一次会话失效直接产出
/// 「未登录」，而同样场景在 OpenAI 兼容协议族上能换令牌救回来——用户被迫重新
/// 登录，实际只是令牌过期了一瞬。
///
/// 断言：服务端被访问两次（第一次拿信封 401，重发拿到正常流），且流里有内容。
#[tokio::test]
async fn an_anthropic_envelope_401_is_renewed_and_resent_once() {
    install_renewer();
    let (url, server) = serve_sequence(vec![
        (not_logged_in_envelope(), "application/json"),
        (anthropic_success_stream(), "text/event-stream"),
    ])
    .await;

    let config = protocol_config(url, "anthropic");
    let events = collect_events(config).await;

    let requests = server.await.expect("the mock server finishes");
    assert_eq!(
        requests, 2,
        "信封 401 后必须续期重发一次,服务端实际收到 {requests} 次请求"
    );
    assert_eq!(
        renewal_count(),
        1,
        "收到信封 401 必须去续期一次"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, AiStreamEvent::Content(content) if content == "hi")),
        "重发后必须正常出字：{events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, AiStreamEvent::Error(_))),
        "续期重发成功后不得再产出错误：{events:?}"
    );
}

/// Anthropic 协议族：provider 的原始错误体不得触发续期。
///
/// 拦截的具体错误：provider 错误体被误判成后端信封，于是「续期并重发」，
/// 而 provider 侧的凭据问题重试没有意义——白等一次往返，还把真实原因盖掉。
///
/// 断言：服务端只被访问一次（没有重发），错误串不是托管信封前缀。
#[tokio::test]
async fn an_anthropic_provider_error_body_does_not_trigger_a_renewal() {
    install_renewer();
    let body = json!({"error": {"message": "invalid api key"}}).to_string();
    let (url, server) = serve_sequence(vec![(body, "application/json")]).await;

    let config = protocol_config(url, "anthropic");
    let events = collect_events(config).await;

    let requests = server.await.expect("the mock server finishes");
    assert_eq!(
        requests, 1,
        "provider 错误不得触发续期重发,服务端实际收到 {requests} 次请求"
    );
    assert_eq!(
        renewal_count(),
        0,
        "provider 错误不得触发续期"
    );
    let error = only_error(&events);
    assert!(
        !error.starts_with(crate::MANAGED_ERROR_PREFIX),
        "provider 错误不能被误判成后端信封：{error}"
    );
}

/// Gemini 协议族：信封 401 时必须续期并重发一次。
///
/// 断言与服务端被访问次数同 Anthropic 那条：覆盖 Gemini 这一支分派，
/// 避免协议族之间再次走样。
#[tokio::test]
async fn a_gemini_envelope_401_is_renewed_and_resent_once() {
    install_renewer();
    let (url, server) = serve_sequence(vec![
        (not_logged_in_envelope(), "application/json"),
        (gemini_success_stream(), "text/event-stream"),
    ])
    .await;

    let config = protocol_config(url, "gemini");
    let events = collect_events(config).await;

    let requests = server.await.expect("the mock server finishes");
    assert_eq!(
        requests, 2,
        "信封 401 后必须续期重发一次,服务端实际收到 {requests} 次请求"
    );
    assert_eq!(
        renewal_count(),
        1,
        "收到信封 401 必须去续期一次"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, AiStreamEvent::Content(content) if content == "hi")),
        "重发后必须正常出字：{events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, AiStreamEvent::Error(_))),
        "续期重发成功后不得再产出错误：{events:?}"
    );
}

/// Gemini 协议族：provider 的原始错误体不得触发续期。
///
/// 断言：服务端只被访问一次，错误串不是托管信封前缀。
#[tokio::test]
async fn a_gemini_provider_error_body_does_not_trigger_a_renewal() {
    install_renewer();
    let body = json!({"error": {"message": "quota exceeded"}}).to_string();
    let (url, server) = serve_sequence(vec![(body, "application/json")]).await;

    let config = protocol_config(url, "gemini");
    let events = collect_events(config).await;

    let requests = server.await.expect("the mock server finishes");
    assert_eq!(
        requests, 1,
        "provider 错误不得触发续期重发,服务端实际收到 {requests} 次请求"
    );
    assert_eq!(
        renewal_count(),
        0,
        "provider 错误不得触发续期"
    );
    let error = only_error(&events);
    assert!(
        !error.starts_with(crate::MANAGED_ERROR_PREFIX),
        "provider 错误不能被误判成后端信封：{error}"
    );
}
