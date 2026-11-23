//! 初始化 vault → 解锁 vault → 读写 record 的端到端测试。
//!
//! 对着 mock 后端跑真实的 HTTP 请求,验证跨端契约:
//! 上传的 `user_salt` / `public_key` / `encrypted_private_key` / `nonce`
//! 长度分别为 16 / 32 / 48 / 24;解锁后用 `encryption_key` 加解密一条 record
//! 能字节级 round-trip。

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use base64::Engine;
use handle_api_client::{ApiClient, ClientConfig};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use e2ee_vault::client::VaultClient;
use e2ee_vault::crypto::{decrypt_record, encrypt_record};
use e2ee_vault::types::VaultCredentials;
use e2ee_vault::{initialize_vault, unlock_vault};

/// mock 后端保存的加密列状态。
#[derive(Default)]
struct VaultBackendState {
    credentials: Option<Value>,
    vault_version: u32,
}

/// 起一个保存加密列状态的 mock 后端。
///
/// 状态保存在 `Arc<Mutex<..>>` 里,测试与后端任务共享同一份;请求按顺序处理,
/// 每次请求都把完整信息记录下来供断言。
async fn spawn_vault_backend() -> (SocketAddr, Arc<Mutex<Vec<Value>>>, Arc<Mutex<VaultBackendState>>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind an ephemeral port");
    let addr = listener.local_addr().expect("read the bound address");
    let state = Arc::new(Mutex::new(VaultBackendState::default()));
    let bodies = Arc::new(Mutex::new(Vec::new()));

    let sink = state.clone();
    let body_sink = bodies.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let (method, path, body) = read_request(&mut stream).await;
            body_sink.lock().expect("body sink is not poisoned").push(
                json!({"method": method, "path": path, "body": body}),
            );

            let response = {
                let mut guard = sink.lock().expect("state is not poisoned");
                if path == "/app-api/member/auth/vault-status" {
                    let status = if guard.credentials.is_some() {
                        "initialized"
                    } else {
                        "not_initialized"
                    };
                    envelope(json!({
                        "vault_status": status,
                        "vault_version": guard.vault_version,
                    }))
                } else if path == "/app-api/member/vault/credentials"
                    && method == "GET"
                {
                    match &guard.credentials {
                        Some(credentials) => {
                            let mut payload = credentials.clone();
                            payload["vault_version"] = json!(guard.vault_version);
                            envelope(payload)
                        }
                        None => envelope(Value::Null),
                    }
                } else if path == "/app-api/member/vault/credentials"
                    && method == "PUT"
                {
                    // 请求体与响应体形状不同:请求体带 `op`,响应体带
                    // `vault_version`。改密请求还不带 `public_key`(服务端沿用
                    // 旧值),故这里按字段合并而不是整体覆盖。
                    let mut merged = guard.credentials.take().unwrap_or(json!({}));
                    for field in ["user_salt", "public_key", "encrypted_private_key", "nonce"] {
                        if let Some(value) = body.get(field) {
                            merged[field] = value.clone();
                        }
                    }
                    guard.credentials = Some(merged);
                    guard.vault_version += 1;
                    envelope(json!({"vault_version": guard.vault_version}))
                } else {
                    envelope(json!({"vault_version": guard.vault_version}))
                }
            };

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
            // 显式关闭连接:mock 后端一次只处理一个连接,reqwest 的连接池会
            // 复用上一条连接,导致后端阻塞在 accept 上而客户端等不到响应。
            let _ = stream.shutdown().await;
        }
    });

    (addr, bodies, state)
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> (String, String, Value) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        let n = stream.read(&mut chunk).await.expect("read request head");
        assert!(n > 0, "connection closed before the request head was complete");
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
            break pos;
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().expect("the first line must be a request line");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().expect("request method").to_string();
    let path = parts.next().expect("request target").to_string();

    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().expect("content-length must be a number");
            }
        }
    }

    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).await.expect("read request body");
        assert!(n > 0, "connection closed before the request body was complete");
        body.extend_from_slice(&chunk[..n]);
    }

    let body = if content_length == 0 {
        Value::Null
    } else {
        serde_json::from_slice(&body[..content_length]).expect("the body must be JSON")
    };
    (method, path, body)
}

fn envelope(data: Value) -> String {
    json!({"code": 0, "data": data, "msg": null, "success": true}).to_string()
}

fn vault_client_for(addr: SocketAddr) -> VaultClient {
    let mut profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Local);
    profile.backend_base_url = format!("http://{addr}");
    let http = ApiClient::new(&ClientConfig::from_profile(&profile)).expect("build api client");
    VaultClient::new(http, e2ee_vault::config::VaultConfig::new(profile))
}

#[tokio::test]
async fn initialize_then_unlock_yields_a_working_encryption_key() {
    let (addr, bodies, state) = spawn_vault_backend().await;
    let client = vault_client_for(addr);

    // 初始化:mock 后端返回 not_initialized,故解锁前必须先初始化。
    initialize_vault(&client, "correct horse battery staple")
        .await
        .expect("initialize_vault must succeed");

    // 上传的四个二进制字段长度必须是 16 / 32 / 48 / 24。
    //
    // 锁的作用域必须收在 await 之前:`MutexGuard` 跨 await 会阻塞 mock 后端
    // 任务去取同一把锁,deadlock。故先取出需要的字段再放锁。
    let put_body = {
        let requests = bodies.lock().expect("body sink is not poisoned");
        let put = requests
            .iter()
            .find(|entry| entry["method"] == "PUT")
            .expect("初始化必须发出一次 PUT");
        put["body"].clone()
    };
    let engine = base64::engine::general_purpose::STANDARD;
    assert_eq!(engine.decode(put_body["user_salt"].as_str().unwrap()).unwrap().len(), 16);
    assert_eq!(engine.decode(put_body["public_key"].as_str().unwrap()).unwrap().len(), 32);
    assert_eq!(
        engine
            .decode(put_body["encrypted_private_key"].as_str().unwrap())
            .unwrap()
            .len(),
        48
    );
    assert_eq!(engine.decode(put_body["nonce"].as_str().unwrap()).unwrap().len(), 24);

    // 解锁:用同一个密码换出 encryption_key。
    let unlocked = unlock_vault(&client, "correct horse battery staple")
        .await
        .expect("unlock_vault must succeed");
    let encryption_key = unlocked.encryption_key;

    // 服务端存的凭据必须能被客户端解回私钥并派生出同一个 encryption_key。
    let stored_payload = {
        let stored = state.lock().expect("state is not poisoned");
        let mut stored_payload = stored
            .credentials
            .clone()
            .expect("the vault row must exist");
        stored_payload["vault_version"] = json!(stored.vault_version);
        stored_payload
    };
    let credentials: VaultCredentials =
        serde_json::from_value(stored_payload).expect("the stored credentials must decode");

    use e2ee_vault::crypto::{
        derive_encryption_key, derive_pwd_key, decrypt_private_key,
    };
    let salt: [u8; 16] = credentials.user_salt.try_into().expect("salt is 16 bytes");
    let epk: [u8; 48] = credentials
        .encrypted_private_key
        .try_into()
        .expect("epk is 48 bytes");
    let nonce: [u8; 24] = credentials.nonce.try_into().expect("nonce is 24 bytes");
    let pwd_key = derive_pwd_key("correct horse battery staple", &salt).expect("derive pwd_key");
    let private_key = decrypt_private_key(&epk, &nonce, &pwd_key).expect("decrypt private key");
    let rederived = derive_encryption_key(&private_key).expect("derive encryption key");
    assert_eq!(*rederived, *encryption_key);

    // 解锁结果必须带回本机缓存要写的三项:数据密钥、根密钥密文、密文 nonce。
    // 缺 nonce 的话,缓存的密文解不开。
    assert_eq!(unlocked.encrypted_private_key, epk.to_vec());
    assert_eq!(unlocked.nonce, nonce.to_vec());

    // record 加解密字节级 round-trip。
    let plaintext = b"host=example.com\nuser=root\nport=22\n";
    let (ciphertext, record_nonce) =
        encrypt_record(plaintext, &encryption_key).expect("encrypt the record");
    let decrypted = decrypt_record(&ciphertext, &record_nonce, &encryption_key)
        .expect("decrypt the record");
    assert_eq!(*decrypted, plaintext);
}

#[tokio::test]
async fn unlock_with_the_wrong_password_fails() {
    let (addr, _bodies, _state) = spawn_vault_backend().await;
    let client = vault_client_for(addr);

    initialize_vault(&client, "correct horse battery staple")
        .await
        .expect("initialize_vault must succeed");

    let err = unlock_vault(&client, "wrong horse")
        .await
        .expect_err("错误的密码必须解锁失败");
    let rendered = format!("{err:?}");
    assert!(
        rendered.contains("解密 private_key 失败"),
        "错误密码必须表现为解密失败,实际: {rendered}"
    );
}

#[tokio::test]
async fn unlocking_an_uninitialized_vault_is_rejected_before_any_credential_read() {
    let (addr, bodies, _state) = spawn_vault_backend().await;
    let client = vault_client_for(addr);

    let err = unlock_vault(&client, "correct horse battery staple")
        .await
        .expect_err("未初始化必须解锁失败");
    assert!(
        matches!(
            err,
            e2ee_vault::error::VaultError::NotInitialized
        ),
        "未初始化必须落到 VaultNotInitialized,实际: {err:?}"
    );

    let requests = bodies.lock().expect("body sink is not poisoned");
    assert!(
        !requests
            .iter()
            .any(|entry| entry["path"] == "/app-api/member/vault/credentials"
                && entry["method"] == "GET"),
        "状态检查失败后不应再去读凭据,实际请求: {requests:?}"
    );
}
