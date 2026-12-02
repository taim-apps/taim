//! 加密列端点的端到端测试:对着一个最小 mock 后端跑真实的 HTTP 请求。
//!
//! 这些用例锁住的是**跨端契约**:请求路径、`If-Match` 头格式、二进制字段的
//! Base64 编码。这些只要有一端漂移,另一端就解不开,故必须在客户端侧断言。

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use base64::Engine;
use handle_api_client::{ApiClient, ClientConfig};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use e2ee_vault::client::VaultClient;
use e2ee_vault::status::VaultOp;

/// mock 后端收到的一次请求。
#[derive(Debug, Clone)]
struct CapturedRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl CapturedRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// 起一个只处理 `requests` 次请求的 mock 后端。
///
/// 每次请求都把完整信息交给测试,并按 `responses` 队列里的顺序回一个信封。
async fn spawn_mock_backend(
    responses: Vec<String>,
) -> (SocketAddr, Arc<Mutex<Vec<CapturedRequest>>>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind an ephemeral port");
    let addr = listener.local_addr().expect("read the bound address");
    let captured: Arc<Mutex<Vec<CapturedRequest>>> = Arc::new(Mutex::new(Vec::new()));

    let sink = captured.clone();
    tokio::spawn(async move {
        for response in responses {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let request = read_request(&mut stream).await;
            sink.lock().expect("capture sink is not poisoned").push(request);
            let _ = stream
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                        response.len(),
                        response
                    )
                    .as_bytes(),
                )
                .await;
            let _ = stream.flush().await;
            // 显式关闭连接:reqwest 会把连接放回池里复用,而 mock 后端一次只
            // 处理一条连接,复用会让后端阻塞在 accept 上、客户端等不到响应。
            let _ = stream.shutdown().await;
        }
    });

    (addr, captured)
}

/// 读一个 HTTP 请求:请求头到空行为止,请求体按 `Content-Length` 读满。
async fn read_request(stream: &mut tokio::net::TcpStream) -> CapturedRequest {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        let n = stream.read(&mut chunk).await.expect("read request head");
        assert!(n > 0, "connection closed before the request head was complete");
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_double_crlf(&buf) {
            break pos;
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().expect("the first line must be a request line");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().expect("request method").to_string();
    let path = parts.next().expect("request target").to_string();

    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_string();
        let value = value.trim().to_string();
        if name.eq_ignore_ascii_case("content-length") {
            content_length = value.parse().expect("content-length must be a number");
        }
        headers.push((name, value));
    }

    let body_start = header_end + 4;
    let mut body = buf[body_start..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).await.expect("read request body");
        assert!(n > 0, "connection closed before the request body was complete");
        body.extend_from_slice(&chunk[..n]);
    }

    CapturedRequest {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body[..content_length]).to_string(),
    }
}

fn find_double_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

/// 构造一个指向 mock 后端的客户端与配置。
fn vault_client_for(addr: SocketAddr) -> VaultClient {
    let mut profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Local);
    profile.backend_base_url = format!("http://{addr}");
    let http = ApiClient::new(&ClientConfig::from_profile(&profile)).expect("build api client");
    VaultClient::new(http, e2ee_vault::config::VaultConfig::new(profile))
}

fn envelope(data: Value) -> String {
    json!({"code": 0, "data": data, "msg": null, "success": true}).to_string()
}

#[tokio::test]
async fn put_credentials_targets_the_app_api_path_and_omits_if_match_for_initialize() {
    let (addr, captured) = spawn_mock_backend(vec![envelope(json!({"vault_version": 1}))]).await;
    let client = vault_client_for(addr);

    let result = client
        .put_credentials(
            VaultOp::InitializeVault,
            None,
            &[1u8; 16],
            Some(&[2u8; 32]),
            &[3u8; 48],
            &[4u8; 24],
        )
        .await
        .expect("initialize_vault must succeed");
    assert_eq!(result.vault_version, 1);

    let requests = captured.lock().expect("capture sink is not poisoned");
    let request = &requests[0];
    assert_eq!(request.method, "PUT");
    assert_eq!(
        request.path, "/app-api/member/vault/credentials",
        "缺少 /app-api 前缀的请求会被 nginx 路由进 admin-api 并被拒绝"
    );
    assert!(
        request.header("if-match").is_none(),
        "初始化不带 If-Match,实际请求头: {:?}",
        request.headers
    );
}

#[tokio::test]
async fn put_credentials_sends_a_bare_integer_if_match_header() {
    let (addr, captured) = spawn_mock_backend(vec![envelope(json!({"vault_version": 8}))]).await;
    let client = vault_client_for(addr);

    client
        .put_credentials(
            VaultOp::ChangePassword,
            Some(7),
            &[1u8; 16],
            None,
            &[3u8; 48],
            &[4u8; 24],
        )
        .await
        .expect("change_password must succeed");

    let requests = captured.lock().expect("capture sink is not poisoned");
    let request = &requests[0];
    let if_match = request.header("if-match").expect("写端点必须带 If-Match");
    // 裸整数:服务端用 `Integer` 解析,加引号会走类型转换失败变成 400。
    assert_eq!(if_match, "7");
}

#[tokio::test]
async fn put_credentials_encodes_binary_fields_as_standard_base64() {
    let (addr, captured) = spawn_mock_backend(vec![envelope(json!({"vault_version": 1}))]).await;
    let client = vault_client_for(addr);

    client
        .put_credentials(
            VaultOp::InitializeVault,
            None,
            &[1u8; 16],
            Some(&[2u8; 32]),
            &[3u8; 48],
            &[4u8; 24],
        )
        .await
        .expect("initialize_vault must succeed");

    let requests = captured.lock().expect("capture sink is not poisoned");
    let body: Value = serde_json::from_str(&requests[0].body).expect("the body must be JSON");
    let engine = base64::engine::general_purpose::STANDARD;

    // 断言具体字符串:字节数组与 Base64 都能解回同样的字节,只有比对字面量
    // 才能区分实现走的是哪条路。
    assert_eq!(
        body["user_salt"],
        Value::String(engine.encode([1u8; 16]))
    );
    assert_eq!(
        body["public_key"],
        Value::String(engine.encode([2u8; 32]))
    );
    assert_eq!(
        body["encrypted_private_key"],
        Value::String(engine.encode([3u8; 48]))
    );
    assert_eq!(body["nonce"], Value::String(engine.encode([4u8; 24])));
    assert_eq!(body["op"], "initialize_vault");
}

#[tokio::test]
async fn change_password_request_body_carries_no_public_key() {
    let (addr, captured) = spawn_mock_backend(vec![envelope(json!({"vault_version": 2}))]).await;
    let client = vault_client_for(addr);

    client
        .put_credentials(
            VaultOp::ChangePassword,
            Some(1),
            &[1u8; 16],
            None,
            &[3u8; 48],
            &[4u8; 24],
        )
        .await
        .expect("change_password must succeed");

    let requests = captured.lock().expect("capture sink is not poisoned");
    let body: Value = serde_json::from_str(&requests[0].body).expect("the body must be JSON");
    assert!(
        body.get("public_key").is_none(),
        "改密请求体不含 public_key,实际: {body}"
    );
    assert_eq!(body["op"], "change_password");
}

#[tokio::test]
async fn read_endpoints_do_not_send_if_match() {
    let (addr, captured) = spawn_mock_backend(vec![
        envelope(json!({"vault_status": "initialized", "vault_version": 3})),
        envelope(json!({
            "user_salt": base64::engine::general_purpose::STANDARD.encode([1u8; 16]),
            "public_key": base64::engine::general_purpose::STANDARD.encode([2u8; 32]),
            "encrypted_private_key": base64::engine::general_purpose::STANDARD.encode([3u8; 48]),
            "nonce": base64::engine::general_purpose::STANDARD.encode([4u8; 24]),
            "vault_version": 3,
        })),
    ])
    .await;
    let client = vault_client_for(addr);

    let status = client
        .get_vault_status()
        .await
        .expect("vault status must be readable");
    assert_eq!(status.vault_version, 3);

    let credentials = client
        .get_credentials()
        .await
        .expect("credentials must be readable");
    assert_eq!(credentials.user_salt, vec![1u8; 16]);

    let requests = captured.lock().expect("capture sink is not poisoned");
    assert_eq!(requests[0].path, "/app-api/member/auth/vault-status");
    assert_eq!(requests[1].path, "/app-api/member/vault/credentials");
    for request in requests.iter() {
        assert!(
            request.header("if-match").is_none(),
            "读端点不带 If-Match,实际请求头: {:?}",
            request.headers
        );
    }
}

#[tokio::test]
async fn put_record_sends_the_ciphertext_in_base64_with_a_bare_if_match() {
    let (addr, captured) = spawn_mock_backend(vec![envelope(json!({
        "record_id": "rec-1",
        "ciphertext": base64::engine::general_purpose::STANDARD.encode([9u8; 48]),
        "nonce": base64::engine::general_purpose::STANDARD.encode([8u8; 24]),
        "version": 1,
        "vault_version": 4,
    }))])
    .await;
    let client = vault_client_for(addr);

    let record = client
        .put_record("rec-1", 3, &[9u8; 48], &[8u8; 24], 1)
        .await
        .expect("put_record must succeed");
    assert_eq!(record.vault_version, 4);

    let requests = captured.lock().expect("capture sink is not poisoned");
    let request = &requests[0];
    assert_eq!(request.method, "PUT");
    assert_eq!(request.path, "/app-api/member/vault/records/rec-1");
    assert_eq!(request.header("if-match"), Some("3"));

    let body: Value = serde_json::from_str(&request.body).expect("the body must be JSON");
    assert_eq!(
        body["ciphertext"],
        Value::String(base64::engine::general_purpose::STANDARD.encode([9u8; 48]))
    );
    assert_eq!(body["version"], 1);
}

#[tokio::test]
async fn delete_record_issues_a_delete_with_a_bare_if_match() {
    let (addr, captured) = spawn_mock_backend(vec![envelope(json!({"vault_version": 5}))]).await;
    let client = vault_client_for(addr);

    let version = client
        .delete_record("rec-1", 4)
        .await
        .expect("delete_record must succeed");
    assert_eq!(version.vault_version, 5);

    let requests = captured.lock().expect("capture sink is not poisoned");
    let request = &requests[0];
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.path, "/app-api/member/vault/records/rec-1");
    assert_eq!(request.header("if-match"), Some("4"));
}

#[tokio::test]
async fn a_version_conflict_surfaces_as_the_vault_conflict_variant() {
    let (addr, _captured) = spawn_mock_backend(vec![json!({
        "code": 1_004_003_102,
        "data": null,
        "msg": "vault version conflict",
        "success": false,
    })
    .to_string()])
    .await;
    let client = vault_client_for(addr);

    let err = client
        .delete_record("rec-1", 1)
        .await
        .expect_err("版本冲突必须报错");
    assert!(
        matches!(err, e2ee_vault::error::VaultError::VersionConflict(code) if code == 1_004_003_102),
        "版本冲突必须落到 VaultVersionConflict,实际: {err:?}"
    );
}

#[tokio::test]
async fn an_uninitialized_vault_surfaces_as_the_not_initialized_variant() {
    let (addr, _captured) = spawn_mock_backend(vec![json!({
        "code": 1_004_003_100,
        "data": null,
        "msg": "vault not initialized",
        "success": false,
    })
    .to_string()])
    .await;
    let client = vault_client_for(addr);

    let err = client
        .get_credentials()
        .await
        .expect_err("未初始化必须报错");
    assert!(
        matches!(
            err,
            e2ee_vault::error::VaultError::NotInitialized
        ),
        "未初始化必须落到 VaultNotInitialized,实际: {err:?}"
    );
}

#[tokio::test]
async fn delete_credentials_issues_a_delete_with_a_bare_if_match_and_the_phrase() {
    let (addr, captured) = spawn_mock_backend(vec![envelope(json!({"vault_version": 0}))]).await;
    let client = vault_client_for(addr);

    let version = client
        .delete_credentials(6, "delete-all-my-data")
        .await
        .expect("delete_credentials must succeed");
    assert_eq!(version.vault_version, 0);

    let requests = captured.lock().expect("capture sink is not poisoned");
    let request = &requests[0];
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.path, "/app-api/member/vault/credentials");
    // 裸整数:服务端用 `Integer` 解析,加引号会走类型转换失败变成 400。
    assert_eq!(request.header("if-match"), Some("6"));

    // 短语必须原样送达:服务端会自己再校验一次,客户端改写它等于让
    // 服务端的复核校验比对的是另一个字符串。
    let body: Value = serde_json::from_str(&request.body).expect("the body must be JSON");
    assert_eq!(body["confirmation"], Value::String("delete-all-my-data".to_string()));
}

#[tokio::test]
async fn a_reset_phrase_mismatch_surfaces_as_its_own_variant() {
    let (addr, _captured) = spawn_mock_backend(vec![json!({
        "code": 1_004_003_106,
        "data": null,
        "msg": "vault reset confirmation mismatch",
        "success": false,
    })
    .to_string()])
    .await;
    let client = vault_client_for(addr);

    let err = client
        .delete_credentials(1, "delete-all-my-data")
        .await
        .expect_err("短语不一致必须报错");
    assert!(
        matches!(
            err,
            e2ee_vault::error::VaultError::ResetConfirmationMismatch(code)
                if code == 1_004_003_106
        ),
        "短语不一致必须落到 ResetConfirmationMismatch,实际: {err:?}"
    );
}

#[tokio::test]
async fn a_stale_session_on_reset_surfaces_as_the_reauth_variant() {
    let (addr, _captured) = spawn_mock_backend(vec![json!({
        "code": 1_004_003_107,
        "data": null,
        "msg": "vault reset requires fresh authentication",
        "success": false,
    })
    .to_string()])
    .await;
    let client = vault_client_for(addr);

    let err = client
        .delete_credentials(1, "delete-all-my-data")
        .await
        .expect_err("会话不够新必须报错");
    assert!(
        matches!(
            err,
            e2ee_vault::error::VaultError::ResetReauthRequired(code)
                if code == 1_004_003_107
        ),
        "会话不够新必须落到 ResetReauthRequired,实际: {err:?}"
    );
}
