//! 令牌失效时的续期与重放中间件。
//!
//! [`crate::client::ApiClient`] 自带续期能力，但托管路径（云端对话与向量透传）
//! 用的是裸 `reqwest_middleware` 客户端，拿不到那套重放逻辑。裸客户端收到未授权
//! 时只能把错误原样抛给用户，于是「令牌其实已经续好了」与「用户必须重新登录」
//! 在界面上长得一模一样。
//!
//! 这个中间件补上那一段：响应回来时若状态码是 401，就触发续期并重放一次请求。
//!
//! 只认 HTTP 401 状态码这一种形态：安全链拦截回的是它。
//!
//! 另一种形态（HTTP 200 + 信封里的 `code: 401`）由请求侧自己处理：那一形态的
//! 响应体必须被读出来才能认出错误码，而 `reqwest::Response` 的体是流式的、
//! 读走之后就没有了，中间件在这里读体会让调用方拿不到内容。托管路径的请求
//! 函数本来就要解析响应体，把判定放在那里比重造响应体更直接。

use async_trait::async_trait;
use reqwest::{Request, Response};
use reqwest_middleware::{Middleware, Next, Result as MwResult};

use crate::renew::SharedSessionRenewer;

/// 续期后重放请求的中间件。
///
/// 续期器用 `Arc` 持有：它由进程期装配层注入，中间件自身不拥有它的生命周期。
#[derive(Clone)]
pub struct SessionRenewMiddleware {
    renewer: SharedSessionRenewer,
}

impl std::fmt::Debug for SessionRenewMiddleware {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionRenewMiddleware").finish_non_exhaustive()
    }
}

impl SessionRenewMiddleware {
    pub fn new(renewer: SharedSessionRenewer) -> Self {
        Self { renewer }
    }
}

#[async_trait]
impl Middleware for SessionRenewMiddleware {
    async fn handle(
        &self,
        req: Request,
        extensions: &mut http::Extensions,
        next: Next<'_>,
    ) -> MwResult<Response> {
        // 请求要留着重放。`reqwest::Request` 的体是流式的，克隆不了；
        // `try_clone` 同样克隆不了体，但它至少能把方法、行、头复制一份，
        // 而这几个部分正是重放需要的。
        let Some(mut replay) = req.try_clone() else {
            // 克隆不出可重放的请求（体是流式的）：这一次只能把未授权交回调用方。
            return next.run(req, extensions).await;
        };
        let response = next.clone().run(req, extensions).await?;
        if response.status().as_u16() != crate::error::UNAUTHORIZED as u16 {
            return Ok(response);
        }
        // 续期失败就是续期失败：把未授权原样交回调用方，它会走登录引导。
        // 吞掉错误并重放只会让用户多等一次往返后看到同样的结果。
        //
        // 但两级失败的后果相反：不可恢复的（刷新令牌失效）确实要引导登录，
        // 可恢复的（网络抖动、超时、服务端 5xx）引导登录是误打扰——用户被要求
        // 重新登录，重新登录后紧接着的那次请求同样会失败，而真正的原因
        // （网络不通）没有被处理。可恢复的这一级挂上标记，调用方据此分流。
        let mut response = response;
        if let Err(error) = self.renewer.renew().await {
            if error.is_retryable() {
                response.extensions_mut().insert(crate::renew::RenewalRetryable);
            }
            return Ok(response);
        }
        // 重放前必须换掉 Authorization 头：`AuthHeaderMiddleware` 只在请求没带
        // 该头时才附加当前令牌，重放时头还在就会继续用那个已被拒绝的令牌。
        //
        // 这要求本中间件挂成**最外层**：重放走的是内层链，不会再经过认证中间件，
        // 只有在最外层时 `next.run(replay)` 才会重新进入认证中间件，由它按续期后
        // 的新令牌补上认证头。挂在最内层时重放就是个匿名请求，后端再拒一次，
        // 续期等于没做。
        replay.headers_mut().remove(reqwest::header::AUTHORIZATION);
        next.run(replay, extensions).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// 记录续期次数的续期器替身。
    ///
    /// 续期成功后把 `token-store` 里的令牌换掉：重放必须带上新令牌，否则
    /// 服务端会再拒一次——那正是这个中间件要防的失败。
    struct CountingRenewer {
        renewals: AtomicUsize,
        outcome: Result<(), crate::renew::RenewError>,
    }

    impl CountingRenewer {
        fn succeeding() -> Arc<Self> {
            Arc::new(Self {
                renewals: AtomicUsize::new(0),
                outcome: Ok(()),
            })
        }

        fn failing() -> Arc<Self> {
            Arc::new(Self {
                renewals: AtomicUsize::new(0),
                outcome: Err(crate::renew::RenewError::Fatal),
            })
        }

        /// 可重试的续期失败：网络抖动、超时、服务端 5xx。
        fn failing_retryably() -> Arc<Self> {
            Arc::new(Self {
                renewals: AtomicUsize::new(0),
                outcome: Err(crate::renew::RenewError::Retryable),
            })
        }
    }

    #[async_trait]
    impl crate::renew::SessionRenewer for CountingRenewer {
        async fn renew(&self) -> Result<(), crate::renew::RenewError> {
            self.renewals.fetch_add(1, Ordering::SeqCst);
            self.outcome
        }
    }

    /// 续期时把 `token-store` 里的令牌换成新令牌的续期器替身。
    ///
    /// 真实的续期器就是这么做：拿到新访问令牌后写回会话存储。重放必须带上这个
    /// 新令牌，服务端才会放行。
    struct RotatingRenewer {
        renewals: AtomicUsize,
    }

    #[async_trait]
    impl crate::renew::SessionRenewer for RotatingRenewer {
        async fn renew(&self) -> Result<(), crate::renew::RenewError> {
            self.renewals.fetch_add(1, Ordering::SeqCst);
            let fresh = token_store::SessionBlob {
                token: zeroize::Zeroizing::new("fresh-token".into()),
                refresh_token: None,
                expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
                issued_at: chrono::Utc::now(),
                tenant_id: 162,
            };
            token_store::install_session(&fresh).map_err(|_error| {
                crate::renew::RenewError::Fatal
            })
        }
    }

    /// 起一个先回 401、再回 200 的最小 HTTP 服务。
    ///
    /// 返回服务地址与收到的请求头（按顺序）。
    ///
    /// 接受连接带超时：续期失败时只会有一次请求到达，服务若一直等下一个连接
    /// 就会让 `server.await` 永远等下去，测试卡死。
    async fn serve_unauthorized_then_ok() -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let addr = listener.local_addr().expect("read the bound address");
        let handle = tokio::spawn(async move {
            let mut heads = Vec::new();
            for status in ["401 Unauthorized", "200 OK"] {
                let accepted =
                    tokio::time::timeout(Duration::from_secs(5), listener.accept()).await;
                let Ok(Ok((mut stream, _))) = accepted else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let mut head = String::new();
                loop {
                    let n = stream.read(&mut buf).await.expect("read the request head");
                    if n == 0 {
                        break;
                    }
                    head.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if head.contains("\r\n\r\n") {
                        break;
                    }
                }
                heads.push(head.clone());
                let body = "{}";
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.flush().await;
            }
            heads
        });
        (format!("http://{addr}"), handle)
    }

    /// 造一个挂上续期中间件的客户端。
    fn client_with(
        renewer: Arc<CountingRenewer>,
    ) -> reqwest_middleware::ClientWithMiddleware {
        let raw = reqwest::Client::builder()
            .build()
            .expect("the raw client builds");
        reqwest_middleware::ClientBuilder::new(raw)
            .with(SessionRenewMiddleware::new(renewer))
            .build()
    }

    /// 造一个挂上续期中间件与认证中间件的客户端，顺序与托管路径一致。
    ///
    /// 续期中间件挂在外层，认证中间件挂在内层：这是托管路径的正确顺序。续期
    /// 中间件重放时走内层链，重新进入认证中间件，由后者按续期后的新令牌补上
    /// `Authorization`。
    ///
    /// 顺序反了就是缺陷：续期中间件挂在最内层时，重放不会经过认证中间件，
    /// 而它自己又摘掉了旧头，于是重放是个匿名请求，后端再拒一次。
    fn client_with_auth(
        renewer: Arc<RotatingRenewer>,
    ) -> reqwest_middleware::ClientWithMiddleware {
        let raw = reqwest::Client::builder()
            .build()
            .expect("the raw client builds");
        reqwest_middleware::ClientBuilder::new(raw)
            .with(SessionRenewMiddleware::new(renewer))
            .with(crate::client::AuthHeaderMiddleware)
            .build()
    }

    /// 起一个校验 `Authorization` 的服务端。
    ///
    /// 第一次请求无论带不带头都回 401；第二次必须带 `Bearer fresh-token` 才回
    /// 200，否则回 401。这才是后端的真实行为：令牌不对就是拒绝。
    async fn serve_token_checking() -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let addr = listener.local_addr().expect("read the bound address");
        let handle = tokio::spawn(async move {
            let mut heads = Vec::new();
            for round in 0..2 {
                let accepted =
                    tokio::time::timeout(Duration::from_secs(5), listener.accept()).await;
                let Ok(Ok((mut stream, _))) = accepted else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let mut head = String::new();
                loop {
                    let n = stream.read(&mut buf).await.expect("read the request head");
                    if n == 0 {
                        break;
                    }
                    head.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if head.contains("\r\n\r\n") {
                        break;
                    }
                }
                heads.push(head.clone());
                // 第一次请求带的是已被拒绝的旧令牌，必须回 401；第二次必须带
                // 续期后的新令牌才放行，否则同样回 401。
                let authorized = round == 1 && head.contains("Bearer fresh-token");
                let status = if authorized {
                    "200 OK"
                } else {
                    "401 Unauthorized"
                };
                let body = "{}";
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.flush().await;
            }
            heads
        });
        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn the_replayed_request_carries_the_renewed_token() {
        // 拦截的具体错误：重放请求不带 `Authorization`，于是它是个匿名请求，
        // 后端再拒一次——续期做了，结果仍是「未登录」。令牌其实已经换好了。
        //
        // 为什么单挂续期中间件测不出来：认证中间件在外层，重放走内层链，不会
        // 再经过它，所以续期中间件必须自己把新令牌带上。
        //
        // 断言：重放的请求带续期后的令牌，服务端因此放行。
        let (base, server) = serve_token_checking().await;
        let renewer = Arc::new(RotatingRenewer {
            renewals: AtomicUsize::new(0),
        });
        let client = client_with_auth(renewer.clone());

        // 会话里的旧令牌：服务端第一次就会拒它。
        let blob = token_store::SessionBlob {
            token: zeroize::Zeroizing::new("stale-token".into()),
            refresh_token: None,
            expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
            issued_at: chrono::Utc::now(),
            tenant_id: 162,
        };
        let _ = token_store::install_session(&blob);

        let response = client
            .get(format!("{base}/models"))
            .send()
            .await
            .expect("the request completes");

        assert_eq!(
            response.status().as_u16(),
            200,
            "重放必须带上续期后的新令牌，否则后端会再拒一次"
        );

        let heads = server.await.expect("the mock server finishes");
        assert_eq!(heads.len(), 2, "未授权后必须重放一次请求");
        assert!(
            heads[1].contains("Bearer fresh-token"),
            "重放必须带续期后的令牌，实际请求头是: {}",
            heads[1]
        );
    }

    #[tokio::test]
    async fn an_unauthorized_response_is_renewed_and_replayed() {
        // 拦截的具体错误：中间件没续期也没重放，托管路径在令牌失效时直接把
        // 「未登录」抛给用户，而进程期的定时任务其实已经换好了令牌。
        // 断言：续期被调用一次，且服务收到两次请求（第二次才是成功的）。
        let (base, server) = serve_unauthorized_then_ok().await;
        let renewer = CountingRenewer::succeeding();
        let client = client_with(renewer.clone());

        let response = client
            .get(format!("{base}/models"))
            .send()
            .await
            .expect("the request completes");

        assert_eq!(
            response.status().as_u16(),
            200,
            "续期后重放的请求必须拿到成功响应"
        );
        assert_eq!(
            renewer.renewals.load(Ordering::SeqCst),
            1,
            "未授权必须触发一次续期"
        );

        let heads = server.await.expect("the mock server finishes");
        assert_eq!(heads.len(), 2, "未授权后必须重放一次请求");
    }

    #[tokio::test]
    async fn a_fatal_renewal_failure_leaves_the_unauthorized_response_untouched() {
        // 拦截的具体错误：续期失败被吞掉并重放，用户会多等一次往返后看到同样
        // 的「未登录」，而真正的原因（登录不可恢复）被掩盖了。
        // 断言：续期失败时不再重放，服务只收到一次请求。
        let (base, server) = serve_unauthorized_then_ok().await;
        let renewer = CountingRenewer::failing();
        let client = client_with(renewer.clone());

        let response = client
            .get(format!("{base}/models"))
            .send()
            .await
            .expect("the request completes");

        assert_eq!(
            response.status().as_u16(),
            401,
            "续期失败时未授权必须原样交回调用方"
        );
        assert_eq!(
            renewer.renewals.load(Ordering::SeqCst),
            1,
            "未授权必须尝试续期一次"
        );

        let heads = server.await.expect("the mock server finishes");
        assert_eq!(heads.len(), 1, "续期失败时不得重放请求");
    }

    /// 可恢复的续期失败必须被标出来，让调用方能区分「重新登录」与「稍后重试」。
    ///
    /// 拦截的具体错误：裸中间件客户端只有响应可交回，两级续期失败长得一模一样，
    /// 调用方于是把网络抖动也当成「未登录」，把用户拉去重新登录——重新登录后
    /// 紧接着的那次请求同样会失败，而真正的原因（网络不通）没有被处理。
    ///
    /// 断言：可重试的失败在响应上带标记；不可重试的那条（上一条用例）不带。
    #[tokio::test]
    async fn a_retryable_renewal_failure_is_marked_on_the_response() {
        let (base, server) = serve_unauthorized_then_ok().await;
        let renewer = CountingRenewer::failing_retryably();
        let client = client_with(renewer.clone());

        let response = client
            .get(format!("{base}/models"))
            .send()
            .await
            .expect("the request completes");

        assert_eq!(
            response.status().as_u16(),
            401,
            "续期失败时未授权必须原样交回调用方"
        );
        assert!(
            crate::renew::RenewalRetryable::is_marked(&response),
            "可恢复的续期失败必须被标记，调用方据此不得引导登录"
        );

        let heads = server.await.expect("the mock server finishes");
        assert_eq!(heads.len(), 1, "续期失败时不得重放请求");
    }

    /// 不可恢复的续期失败**不得**带可重试标记。
    ///
    /// 拦截的具体错误：标记挂反了，不可恢复的失败被当成「稍后重试」，
    /// 调用方不再引导登录，用户被留在一个永远好不了的会话里反复失败。
    #[tokio::test]
    async fn a_fatal_renewal_failure_is_not_marked_as_retryable() {
        let (base, server) = serve_unauthorized_then_ok().await;
        let renewer = CountingRenewer::failing();
        let client = client_with(renewer.clone());

        let response = client
            .get(format!("{base}/models"))
            .send()
            .await
            .expect("the request completes");

        assert_eq!(
            response.status().as_u16(),
            401,
            "续期失败时未授权必须原样交回调用方"
        );
        assert!(
            !crate::renew::RenewalRetryable::is_marked(&response),
            "刷新令牌失效必须按「未登录」处理，不得被标成可重试"
        );

        let heads = server.await.expect("the mock server finishes");
        assert_eq!(heads.len(), 1, "续期失败时不得重放请求");
    }

    #[tokio::test]
    async fn the_replayed_request_is_the_same_request() {
        // 拦截的具体错误：重放时被改写成了别的东西（路径、查询参数变了），
        // 服务端收到的是一个不同的请求，续期看起来成功但结果不对。
        // 断言：两次请求的请求行完全一致。
        let (base, server) = serve_unauthorized_then_ok().await;
        let renewer = CountingRenewer::succeeding();
        let client = client_with(renewer.clone());

        let _ = client
            .get(format!("{base}/models?tenant=162"))
            .send()
            .await
            .expect("the request completes");

        let heads = server.await.expect("the mock server finishes");
        assert_eq!(heads.len(), 2, "续期后重放，共两次请求");
        assert!(
            heads[0].starts_with("GET /models?tenant=162"),
            "首次请求应保持原样，实际是: {}",
            heads[0].lines().next().unwrap_or_default()
        );
        assert!(
            heads[1].starts_with("GET /models?tenant=162"),
            "重放必须还是同一个请求，实际是: {}",
            heads[1].lines().next().unwrap_or_default()
        );
    }
}
