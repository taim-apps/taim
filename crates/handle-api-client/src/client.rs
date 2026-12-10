//! Public HTTP client for the yudao-java endpoints.

use crate::error::{ApiError, ApiResult};
use crate::renew::SharedSessionRenewer;
use async_trait::async_trait;
use reqwest::{
    Client as InnerClient, Request, Response as InnerResponse,
    header::{AUTHORIZATION, HeaderMap, HeaderName, HeaderValue},
};
use reqwest_middleware::{
    ClientBuilder, ClientWithMiddleware, Middleware, Next, Result as MwResult,
};
use reqwest_tracing::TracingMiddleware;
use serde::de::DeserializeOwned;
use token_store;

use std::sync::{Arc, RwLock};

const TENANT_ID_HEADER: HeaderName = HeaderName::from_static("tenant-id");

/// 客户端应用版本的头名。
///
/// 服务端把它落到访问日志的 `app_version` 列，用于按版本圈定问题影响面。
const APP_VERSION_HEADER: HeaderName = HeaderName::from_static("x-app-version");

/// 客户端应用版本号。
///
/// 取本 crate 的包版本：它继承自 workspace 的 `version`，与对外发布的应用
/// 版本同源，另有一份来源会让两处版本号各自漂移。
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 读响应体的 future。
///
/// 读体策略因端点而异（有的落日志，有的不落），把它抽象成一个装箱的
/// future，调用方就能按端点挑策略而不必让泛型签名多带一个类型参数。
///
/// `Send` 是必需的：这些 future 要跨 `await` 存活，而调用方把它们跑在
/// 进程期 Tokio 上。
type BodyRead<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = ApiResult<String>> + Send + 'a>>;

/// 标记「这个请求不要带 `Authorization` 头」。
///
/// 刷新令牌端点靠刷新令牌自身的校验，不靠访问令牌——带上一个已经过期的
/// 访问令牌会让服务端先校验它，把一次本该成功的续期变成 401。
///
/// 它做成请求扩展而不是独立客户端：中间件链在同一次请求里共享同一个
/// `Extensions`，`AuthHeaderMiddleware` 读得到这个标记就会跳过附加令牌。
#[derive(Debug, Clone, Copy)]
pub struct OmitAuthorization;

/// Wraps the whole deployment [`ApiProfile`] rather than copying the fields the
/// transport layer reads today, so a profile field added later reaches `reqwest`
/// without anyone having to thread it through here.
#[derive(Debug, Clone)]
pub struct ClientConfig {
    profile: base_config::ApiProfile,
}

impl ClientConfig {
    pub fn from_profile(profile: &base_config::ApiProfile) -> Self {
        Self {
            profile: profile.clone(),
        }
    }
}

impl std::ops::Deref for ClientConfig {
    type Target = base_config::ApiProfile;

    fn deref(&self) -> &Self::Target {
        &self.profile
    }
}

#[derive(Clone)]
pub struct ApiClient {
    config: ClientConfig,
    inner: ClientWithMiddleware,
    /// 令牌失效时的续期钩子。
    ///
    /// 放在锁里而不是构造参数里：续期器自己也要发 HTTP 请求，它反过来持有
    /// 这个客户端。构造时注入会成环，装配后再挂上就不会。
    renewer: Arc<RwLock<Option<SharedSessionRenewer>>>,
}

impl ApiClient {
    pub fn new(config: &ClientConfig) -> Result<Self, ApiError> {
        let raw = InnerClient::builder()
            .timeout(config.timeout)
            .connect_timeout(config.connect_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| ApiError::Transport {
                context: "build inner reqwest::Client".into(),
                source: anyhow::anyhow!(e),
            })?;

        let inner = ClientBuilder::new(raw)
            .with(TracingMiddleware::default())
            .with(TenantHeaderMiddleware::new(config.tenant_id))
            .with(AppVersionHeaderMiddleware)
            .with(AuthHeaderMiddleware)
            .build();

        Ok(Self {
            config: config.clone(),
            inner,
            renewer: Arc::new(RwLock::new(None)),
        })
    }

    /// 挂上续期钩子。
    ///
    /// 装配层在客户端建好之后调用：续期器要反过来用这个客户端发刷新请求，
    /// 所以它只能在客户端建好之后才存在。
    pub fn set_session_renewer(&self, renewer: SharedSessionRenewer) {
        *self.renewer.write().expect("the renewer lock is not poisoned") = Some(renewer);
    }

    /// 当前的续期钩子；没有挂上时是 `None`。
    fn session_renewer(&self) -> Option<SharedSessionRenewer> {
        self.renewer
            .read()
            .expect("the renewer lock is not poisoned")
            .clone()
    }

    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

    pub async fn post_json<T: serde::Serialize + ?Sized>(
        &self,
        url: &str,
        body: &T,
    ) -> Result<reqwest::Response, ApiError> {
        // 临时诊断：完整打印请求体。仅 debug 构建生效。
        // TODO(http-debug):web login 端到端排查结束后删除本段。
        // oauth-callback 的请求体含 `id_token` / `nonce`，因此只能留在
        // debug 构建。
        #[cfg(debug_assertions)]
        eprintln!(
            "[http] POST {url} payload={}",
            match serde_json::to_string(body) {
                Ok(text) => text,
                Err(err) => format!("<serialize error: {err}>"),
            }
        );
        self.inner
            .post(url)
            .json(body)
            .send()
            .await
            .map_err(|e| ApiError::Transport {
                context: format!("POST {url}"),
                source: anyhow::anyhow!(e),
            })
    }

    /// `query` 为 `None` 表示该接口不带任何查询参数。
    ///
    /// 不能用空串占位:`reqwest` 会把 `[("", "")]` 规范化地序列化成 `?=`,
    /// 而 `?=`(空参数名)会被后端在进入认证之前整体拒绝,表现为 HTTP 400
    /// 携带 `{"code":401}` 业务体,与"token 无效"无法区分。
    pub async fn get_with_query(
        &self,
        url: &str,
        query: Option<(&str, &str)>,
    ) -> Result<InnerResponse, ApiError> {
        // 临时诊断：GET 没有请求体，用完整 URL + query 代替 payload。
        // TODO(http-debug):web login 端到端排查结束后删除本段。
        // login-status 的 `login_id` 是换取会话的唯一凭据，故这段只能留在
        // debug 构建。
        #[cfg(debug_assertions)]
        eprintln!(
            "[http] GET {url} query={}",
            query.map_or_else(|| "<none>".to_string(), |(k, v)| format!("{k}={v}"))
        );
        let builder = self.inner.get(url);
        let builder = match query {
            Some((key, value)) => builder.query(&[(key, value)]),
            None => builder,
        };
        builder
            .send()
            .await
            .map_err(|e| ApiError::Transport {
                context: format!("GET {url}"),
                source: anyhow::anyhow!(e),
            })
    }

    pub async fn read_body(
        response: InnerResponse,
        context: impl Into<String>,
    ) -> Result<String, ApiError> {
        Self::read_body_inner(response, context, true).await
    }

    /// `POST` 带查询参数，且**不**附加 `Authorization` 头。
    ///
    /// 刷新令牌端点走这条路：它靠刷新令牌自身校验，请求不能带访问令牌。
    ///
    /// 查询参数值会被 `reqwest` 百分号编码，所以刷新令牌里出现 `&` 或 `=`
    /// 也不会截断参数。
    pub async fn post_with_query_without_authorization(
        &self,
        url: &str,
        query: (&str, &str),
    ) -> Result<InnerResponse, ApiError> {
        let builder = self
            .inner
            .post(url)
            .query(&[query])
            .with_extension(OmitAuthorization);
        builder
            .send()
            .await
            .map_err(|e| ApiError::Transport {
                context: format!("POST {url}"),
                source: anyhow::anyhow!(e),
            })
    }

    /// 读取响应体但**不**打印响应体。
    ///
    /// 加密列端点的响应体含 `user_salt` / `encrypted_private_key` /
    /// `ciphertext` / `nonce`,这些是密文材料,落到 stderr 等于泄密。
    /// 加密列的调用方必须走这里,而不是 [`Self::read_body`]。
    pub async fn read_body_without_body_logging(
        response: InnerResponse,
        context: impl Into<String>,
    ) -> Result<String, ApiError> {
        Self::read_body_inner(response, context, false).await
    }

    async fn read_body_inner(
        response: InnerResponse,
        context: impl Into<String>,
        // 只在 debug 构建的日志分支里使用；release 下整个分支被裁掉，
        // 参数没法像局部绑定那样裁掉，只能按构建条件放行未使用警告。
        #[cfg_attr(not(debug_assertions), allow(unused_variables))] log_body: bool,
    ) -> Result<String, ApiError> {
        let url = response.url().to_string();
        // `text()` 消费 response，状态码只能在 drain 之前取；诊断只在 debug
        // 构建存在，release 下这个绑定同样必须去掉，否则成为未使用变量。
        #[cfg(debug_assertions)]
        let http_status = response.status().as_u16();
        let body_text = response.text().await.map_err(|e| {
            let context = context.into();
            ApiError::Transport {
                context: format!("{context}: read body of {url}"),
                source: anyhow::anyhow!(e),
            }
        })?;
        // 临时诊断：完整打印响应体。仅 debug 构建生效。
        // TODO(http-debug):web login 端到端排查结束后删除本段。
        // 该响应体在 oauth-callback / login-status 的 `issued` 分支里含
        // `internal_session_token`，因此这段只能留在 debug 构建。
        //
        // `log_body == false` 时只打 URL 与状态码：加密列的响应体是密文材料,
        // 不能落日志。加密列的调用方一律走 `read_body_without_body_logging`。
        #[cfg(debug_assertions)]
        if log_body {
            eprintln!("[http] {http_status} {url} response={body_text}");
        }
        #[cfg(debug_assertions)]
        if !log_body {
            eprintln!("[http] {http_status} {url} response=<not logged>");
        }
        Ok(body_text)
    }

    /// `PUT` with a JSON body.
    ///
    /// The vault endpoints need a request header (`If-Match`) alongside the body,
    /// so this variant takes the headers explicitly. Header values are applied
    /// before the middleware runs, which means the tenant / bearer headers the
    /// middleware installs are still added for headers the caller did not set.
    ///
    /// Unlike [`Self::post_json`] this does not print the request body in debug
    /// builds: the vault payloads are ciphertext, salt and nonce, and the
    /// encrypted-column contract forbids them from reaching any log.
    pub async fn put_json<T: serde::Serialize + ?Sized>(
        &self,
        url: &str,
        body: &T,
        headers: &HeaderMap,
    ) -> Result<reqwest::Response, ApiError> {
        let mut builder = self.inner.put(url);
        if !headers.is_empty() {
            builder = builder.headers(headers.clone());
        }
        builder
            .json(body)
            .send()
            .await
            .map_err(|e| ApiError::Transport {
                context: format!("PUT {url}"),
                source: anyhow::anyhow!(e),
            })
    }

    /// `DELETE` with optional headers and no body.
    pub async fn delete(
        &self,
        url: &str,
        headers: &HeaderMap,
    ) -> Result<reqwest::Response, ApiError> {
        let mut builder = self.inner.delete(url);
        if !headers.is_empty() {
            builder = builder.headers(headers.clone());
        }
        builder
            .send()
            .await
            .map_err(|e| ApiError::Transport {
                context: format!("DELETE {url}"),
                source: anyhow::anyhow!(e),
            })
    }

    /// `DELETE` with a JSON body.
    ///
    /// 既有 `delete` 变体不带 body,而清空保险箱端点的请求体带确认短语,
    /// 故另开一个带 body 的变体。请求体不打印:加密列域约定密文材料与
    /// 确认材料都不落日志,确认短语按同一条约定处理。
    pub async fn delete_json<T: serde::Serialize + ?Sized>(
        &self,
        url: &str,
        body: &T,
        headers: &HeaderMap,
    ) -> Result<reqwest::Response, ApiError> {
        let mut builder = self.inner.delete(url);
        if !headers.is_empty() {
            builder = builder.headers(headers.clone());
        }
        builder
            .json(body)
            .send()
            .await
            .map_err(|e| ApiError::Transport {
                context: format!("DELETE {url}"),
                source: anyhow::anyhow!(e),
            })
    }

    /// `http_status` is captured before the body drain because
    /// [`reqwest::Response::text`] consumes the response.
    pub async fn post_json_with_decode<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        body: &(impl serde::Serialize + ?Sized),
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        self.decode_with_renewal(
            || self.post_json(url, body),
            || format!("{context}: POST {url}"),
            &context,
            |response, context| Box::pin(Self::read_body(response, context)),
            true,
        )
        .await
    }

    pub async fn get_json_with_decode<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        query: Option<(&str, &str)>,
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        self.decode_with_renewal(
            || self.get_with_query(url, query),
            || format!("{context}: GET {url}"),
            &context,
            |response, context| Box::pin(Self::read_body(response, context)),
            true,
        )
        .await
    }

    /// `POST` 带查询参数、不带 `Authorization` 头，解码信封。
    ///
    /// 与 [`Self::post_with_query_without_authorization`] 配套，供刷新令牌
    /// 端点使用。
    pub async fn post_with_query_without_authorization_with_decode<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        query: (&str, &str),
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        // 刷新端点自己就是续期路径：它收到未授权说明刷新令牌也失效了，
        // 再续期一次是同义反复。
        self.decode_with_renewal(
            || self.post_with_query_without_authorization(url, query),
            || format!("{context}: POST {url}"),
            &context,
            |response, context| Box::pin(Self::read_body(response, context)),
            false,
        )
        .await
    }

    /// `PUT` with a JSON body, **without** logging the response body.
    ///
    /// 加密列端点的响应体含 `user_salt` / `encrypted_private_key` /
    /// `ciphertext`,是密文材料,不能落日志。故读体走
    /// [`Self::read_body_without_body_logging`],只打 URL 与状态码。
    pub async fn put_json_with_decode_without_body_logging<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        body: &(impl serde::Serialize + ?Sized),
        headers: &HeaderMap,
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        self.decode_with_renewal(
            || self.put_json(url, body, headers),
            || format!("{context}: PUT {url}"),
            &context,
            |response, context| Box::pin(Self::read_body_without_body_logging(response, context)),
            true,
        )
        .await
    }

    /// `DELETE` with headers and no body, **without** logging the response body.
    ///
    /// 与 [`Self::put_json_with_decode_without_body_logging`] 同理:加密列的
    /// 响应体是密文材料。
    pub async fn delete_with_decode_without_body_logging<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        headers: &HeaderMap,
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        self.decode_with_renewal(
            || self.delete(url, headers),
            || format!("{context}: DELETE {url}"),
            &context,
            |response, context| Box::pin(Self::read_body_without_body_logging(response, context)),
            true,
        )
        .await
    }

    /// `DELETE` with a JSON body, decoding the envelope, **without** logging
    /// the response body.
    ///
    /// 清空保险箱端点用这个变体:请求体带确认短语、响应体是版本号,两者都
    /// 按加密列域的约定不落日志。
    pub async fn delete_json_with_decode_without_body_logging<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        body: &(impl serde::Serialize + ?Sized),
        headers: &HeaderMap,
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        self.decode_with_renewal(
            || self.delete_json(url, body, headers),
            || format!("{context}: DELETE {url}"),
            &context,
            |response, context| Box::pin(Self::read_body_without_body_logging(response, context)),
            true,
        )
        .await
    }

    /// `GET` decoding the envelope, **without** logging the response body.
    ///
    /// 加密列的 `GET /member/vault/credentials` 与 `GET /member/vault/records`
    /// 返回密文材料,必须走这个变体。
    pub async fn get_json_with_decode_without_body_logging<T: DeserializeOwned + Send>(
        &self,
        url: &str,
        query: Option<(&str, &str)>,
        context: impl Into<String>,
    ) -> ApiResult<T> {
        let context = context.into();
        self.decode_with_renewal(
            || self.get_with_query(url, query),
            || format!("{context}: GET {url}"),
            &context,
            |response, context| Box::pin(Self::read_body_without_body_logging(response, context)),
            true,
        )
        .await
    }

    /// 发送、解码；令牌失效时续期并重放一次。
    ///
    /// `send` 返回响应，`read` 把响应读成文本。两者分开是因为读体策略
    /// 因端点而异：加密列端点的响应体是密文材料，不能落日志。
    async fn decode_with_renewal<'a, T, F, Fut>(
        &'a self,
        send: F,
        error_context: impl Fn() -> String,
        context: &'a str,
        read: impl Fn(InnerResponse, &'a str) -> BodyRead<'a>,
        allow_renewal: bool,
    ) -> ApiResult<T>
    where
        T: DeserializeOwned,
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<InnerResponse, ApiError>>,
    {
        let response = send()
            .await
            .map_err(|err| err.with_context(error_context()))?;
        let http_status = response.status().as_u16();
        let body_text = read(response, context).await?;
        let decoded = crate::error::decode::<T>(http_status, &body_text, context);
        let Err(error) = decoded else {
            return decoded;
        };
        if !allow_renewal || !self.should_renew(&error, http_status) {
            return Err(error);
        }
        self.renew_and_replay(send, error_context, context, read).await
    }

    /// 续期后重放一次请求。
    ///
    /// 只重放一次：重放后仍是未授权说明续期没能解决令牌失效，再放行只会把
    /// 同一个错误反复放大。
    ///
    /// 续期失败按两级分流：不可恢复的（刷新令牌失效）产出 `SessionExpired`，
    /// 调用方据此清会话走登录引导；可恢复的（网络抖动、超时、服务端 5xx）产出
    /// `RenewalRetryable`，调用方按可重试处理，不得引导登录——网络不通时
    /// 重新登录依然失败，而真正的原因没有被处理。
    async fn renew_and_replay<'a, T, F, Fut>(
        &'a self,
        send: F,
        error_context: impl Fn() -> String,
        context: &'a str,
        read: impl Fn(InnerResponse, &'a str) -> BodyRead<'a>,
    ) -> ApiResult<T>
    where
        T: DeserializeOwned,
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<InnerResponse, ApiError>>,
    {
        let Some(renewer) = self.session_renewer() else {
            return Err(ApiError::SessionExpired {
                code: crate::error::UNAUTHORIZED,
            });
        };
        if let Err(error) = renewer.renew().await {
            return Err(match error {
                crate::renew::RenewError::Retryable => ApiError::RenewalRetryable {
                    source: anyhow::anyhow!("session renewal failed: {error:?}"),
                },
                crate::renew::RenewError::Fatal => ApiError::SessionExpired {
                    code: crate::error::UNAUTHORIZED,
                },
            });
        }
        let response = send()
            .await
            .map_err(|err| err.with_context(error_context()))?;
        let http_status = response.status().as_u16();
        let body_text = read(response, context).await?;
        crate::error::decode::<T>(http_status, &body_text, context)
    }

    /// 这个错误是否意味着令牌失效、值得先续期再重试。
    ///
    /// 两种形态都要认：安全链拦截回的是 HTTP 401，业务异常回的是 HTTP 200
    /// 携带业务码 401。只认后者会漏掉前者，只认后者会漏掉前者。
    fn should_renew(&self, error: &ApiError, http_status: u16) -> bool {
        if self.session_renewer().is_none() {
            return false;
        }
        if http_status == crate::error::UNAUTHORIZED as u16 {
            return true;
        }
        matches!(
            error,
            ApiError::SessionExpired { .. }
        )
    }
}

impl ApiError {
    fn with_context(self, context: String) -> Self {
        match self {
            ApiError::Transport { source, .. } => ApiError::Transport { context, source },
            ApiError::RenewalRetryable { source } => ApiError::RenewalRetryable { source },
            other => other,
        }
    }
}

/// Attaches `tenant-id: <tenant_id>` to every outbound request that does not
/// already carry the header.
///
/// The native endpoints also carry the tenant id in the body for backward
/// compatibility, so a call site that sets the header explicitly keeps it.
#[derive(Debug)]
pub struct TenantHeaderMiddleware {
    tenant_id_header: HeaderValue,
}

impl TenantHeaderMiddleware {
    pub fn new(tenant_id: u64) -> Self {
        // Numeric tenant ids are always ASCII-safe; `from_str` only fails on
        // non-ASCII characters or forbidden bytes.
        let header = HeaderValue::from_str(&tenant_id.to_string())
            .expect("numeric tenant_id must be a valid header value");
        Self {
            tenant_id_header: header,
        }
    }
}

#[async_trait]
impl Middleware for TenantHeaderMiddleware {
    async fn handle(
        &self,
        mut req: Request,
        extensions: &mut http::Extensions,
        next: Next<'_>,
    ) -> MwResult<reqwest::Response> {
        if !req.headers().contains_key(TENANT_ID_HEADER) {
            req.headers_mut()
                .insert(TENANT_ID_HEADER, self.tenant_id_header.clone());
        }
        next.run(req, extensions).await
    }
}

/// Attaches `X-App-Version: <app version>` to every outbound request that does
/// not already carry the header.
///
/// The server records the header in the API access log, which is what makes it
/// possible to scope a defect to the versions that shipped it: the native
/// client sends a custom User-Agent, so the version cannot be recovered from
/// it afterwards.
///
/// Zero-sized on purpose: the version is fixed at compile time, so there is
/// nothing to keep in sync with a running process.
#[derive(Debug, Default, Clone, Copy)]
pub struct AppVersionHeaderMiddleware;

#[async_trait]
impl Middleware for AppVersionHeaderMiddleware {
    async fn handle(
        &self,
        mut req: Request,
        extensions: &mut http::Extensions,
        next: Next<'_>,
    ) -> MwResult<reqwest::Response> {
        if !req.headers().contains_key(APP_VERSION_HEADER) {
            req.headers_mut()
                .insert(APP_VERSION_HEADER, HeaderValue::from_static(APP_VERSION));
        }
        next.run(req, extensions).await
    }
}

/// Attaches `Authorization: Bearer <token>` to every outbound request by reading
/// the current token from `token-store`.
///
/// Zero-sized on purpose: rotation happens by writing to `token-store` and is
/// visible to subsequent requests lock-free without any client rebuild.
#[derive(Debug, Default, Clone, Copy)]
pub struct AuthHeaderMiddleware;

#[async_trait]
impl Middleware for AuthHeaderMiddleware {
    async fn handle(
        &self,
        mut req: Request,
        extensions: &mut http::Extensions,
        next: Next<'_>,
    ) -> MwResult<reqwest::Response> {
        // 刷新令牌端点自带凭据（查询参数里的 refreshToken），带上访问令牌
        // 反而会被服务端先校验那个可能已过期的令牌。
        if extensions.get::<OmitAuthorization>().is_some() {
            return next.run(req, extensions).await;
        }
        if let Some(token) = token_store::current_token() {
            let value = HeaderValue::from_str(&format!("Bearer {}", &*token)).map_err(|_| {
                reqwest_middleware::Error::Middleware(anyhow::anyhow!(
                    "session token is not a valid Authorization header value"
                ))
            })?;
            if !req.headers().contains_key(AUTHORIZATION) {
                req.headers_mut().insert(AUTHORIZATION, value);
            }
        }
        next.run(req, extensions).await
    }
}

// Manual `Debug` keeps the bearer token out of any `{:?}` output. It is read
// from `token-store` per request rather than stored here.
impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient")
            .field("config", &self.config)
            .field("inner", &"<reqwest-middleware client>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renew::{RenewError, SessionRenewer};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn tenant_header_value_is_pure_ascii() {
        let expected = u64::MAX.to_string();
        let mw = TenantHeaderMiddleware::new(u64::MAX);
        assert_eq!(
            mw.tenant_id_header,
            HeaderValue::from_str(&expected).expect("ascii digits must parse")
        );
    }

    #[test]
    fn tenant_header_value_matches_decimal_form() {
        let mw = TenantHeaderMiddleware::new(42);
        assert_eq!(mw.tenant_id_header, HeaderValue::from_static("42"));
    }

    #[test]
    fn api_client_builds_from_a_profile_without_a_token() {
        let profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        let cfg = ClientConfig::from_profile(&profile);
        let _client = ApiClient::new(&cfg).expect("api client builds without a token");
    }

    #[test]
    fn config_reads_through_to_the_profile_it_was_built_from() {
        let profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        let cfg = ClientConfig::from_profile(&profile);
        assert_eq!(
            cfg.tenant_id, profile.tenant_id,
            "the tenant-id header must come from the deployment profile, \
             otherwise a process could sign requests as a different \
             application than the one its profile was resolved for"
        );
        assert_eq!(cfg.backend_base_url, profile.backend_base_url);
        assert_eq!(cfg.timeout, profile.timeout);
        assert_eq!(cfg.connect_timeout, profile.connect_timeout);
    }

    #[test]
    fn a_deployment_can_override_the_timeouts_the_transport_layer_uses() {
        // Regression guard. The stock profiles all carry the same timeouts, so if
        // `ApiClient::new` ever stopped feeding the profile's values to the
        // `reqwest` builder, no other assertion here would notice.
        let mut profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        profile.timeout = Duration::from_secs(42);
        profile.connect_timeout = Duration::from_secs(7);

        let cfg = ClientConfig::from_profile(&profile);
        assert_eq!(cfg.timeout, Duration::from_secs(42));
        assert_eq!(cfg.connect_timeout, Duration::from_secs(7));

        let client = ApiClient::new(&cfg).expect("client builds with custom timeouts");
        assert_eq!(
            client.config().timeout,
            Duration::from_secs(42),
            "the built client must expose the profile's timeout, proving \
             it was handed to the reqwest builder rather than dropped"
        );
    }

    /// 起一个最小 HTTP 服务,读完整请求头后应答,返回基地址与收到的请求头。
    ///
    /// 读**请求头**而不是请求行:断言「有没有带 `Authorization` 头」需要看到
    /// 头,请求行里没有它。
    async fn serve_one_request_head() -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let addr = listener.local_addr().expect("read the bound address");
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept one request");
            let mut buf = [0u8; 4096];
            let mut head = String::new();
            // 头是分块到达的:读到空行（请求头结束）为止。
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
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .await;
            let _ = stream.flush().await;
            head
        });
        (format!("http://{addr}"), handle)
    }

    /// 会话存储的串行锁。
    ///
    /// `token-store` 的当前会话是**进程级**的全局量：两个用例各自装上会话再
    /// 清理，并行跑时一个用例的清理会把另一个用例刚装上的会话抹掉。
    /// 锁只串行化这两个用例，不影响用例之间的并行度。
    ///
    /// 用 `tokio::sync::Mutex` 而不是 `std::sync::Mutex`：用例是异步的，
    /// `std` 的锁守卫跨 `await` 会被 clippy 判为隐患。
    fn session_lock() -> &'static tokio::sync::Mutex<()> {
        static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
    }

    /// 起一个只读一行请求行就应答的最小 HTTP 服务,返回基地址与收到的请求行。
    ///
    /// 观察真实请求行是必须的:`reqwest` 把 `[("", "")]` 规范地序列化成一个
    /// 空参数名 query,这件事从 Rust 类型签名上看不出来。
    async fn serve_one_request_line() -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let addr = listener.local_addr().expect("read the bound address");
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept one request");
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).await.expect("read the request head");
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .await;
            let _ = stream.flush().await;
            head
        });
        (format!("http://{addr}"), handle)
    }

    fn request_target(head: &str) -> &str {
        head.lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .expect("the first line must be a request line with a target")
    }

    #[tokio::test]
    async fn every_request_carries_the_app_version_header() {
        // 版本头是排查线上问题的唯一依据：服务端把它落到访问日志的
        // `app_version` 列，才能按版本圈定缺陷的影响面。原生客户端发的是自研
        // User-Agent，从 UA 里读不出版本号。
        //
        // 断言的是**头的确切取值**而不是「头存在」：只断言存在无法区分发对了
        // 版本号与发了一个占位值。
        let (base, server) = serve_one_request_head().await;
        let client = test_client();

        let _ = client
            .get_with_query(&format!("{base}/member/user/get"), None)
            .await
            .expect("the request must reach the server");
        let head = server.await.expect("server task must finish");

        assert!(
            head.to_ascii_lowercase()
                .contains(&format!("x-app-version: {}", APP_VERSION.to_ascii_lowercase())),
            "请求必须带上 X-App-Version: {APP_VERSION},实际请求头: {head}"
        );
    }

    /// 调用方自带 `X-App-Version` 时，中间件不得覆盖它。
    ///
    /// 拦截的具体错误：中间件无条件覆盖后，调用方按场景标注的版本（例如灰度
    /// 渠道）会丢失，日志里记的版本与实际发版不一致。
    #[tokio::test]
    async fn a_caller_supplied_app_version_header_is_not_overwritten() {
        let (base, server) = serve_one_request_head().await;
        let client = test_client();
        let mut headers = HeaderMap::new();
        headers.insert(
            APP_VERSION_HEADER,
            HeaderValue::from_static("9.9.9-caller-supplied"),
        );

        let _ = client
            .put_json(&format!("{base}/member/vault/records"), &serde_json::json!({}), &headers)
            .await
            .expect("the request must reach the server");
        let head = server.await.expect("server task must finish");

        assert!(
            head.to_ascii_lowercase().contains("x-app-version: 9.9.9-caller-supplied"),
            "调用方指定的版本头必须保留,实际请求头: {head}"
        );
        assert!(
            !head.to_ascii_lowercase().contains(&format!("x-app-version: {}", APP_VERSION)),
            "中间件不得覆盖调用方已指定的版本头,实际请求头: {head}"
        );
    }

    #[tokio::test]
    async fn get_without_query_sends_a_bare_path() {
        // 回归测试:`GET /member/user/get` 曾被拼成 `?=`(空参数名)。后端在进入
        // 认证之前就拒绝这种 query,并回一个 HTTP 400 + `{"code":401}` 的业务体,
        // 与"token 无效"在日志上无法区分,导致 Account 页一直显示 `—`。
        let (base, server) = serve_one_request_line().await;
        let client = test_client();

        let _ = client
            .get_with_query(&format!("{base}/member/user/get"), None)
            .await
            .expect("the request must reach the server");
        let head = server.await.expect("server task must finish");

        assert_eq!(
            request_target(&head),
            "/member/user/get",
            "无查询参数的接口不得在 URL 上追加任何 query,实际请求行: {head}"
        );
    }

    #[tokio::test]
    async fn get_with_query_still_appends_the_pair() {
        // 反向用例:确认改成 Option 之后真的带参数的调用没有被一起短路。
        // 只断言"不为空"无法区分 `?login_id=x` 与 `?=`,故比对完整 target。
        let (base, server) = serve_one_request_line().await;
        let client = test_client();

        let _ = client
            .get_with_query(&format!("{base}/member/auth/login-status"), Some(("login_id", "abc")))
            .await
            .expect("the request must reach the server");
        let head = server.await.expect("server task must finish");

        assert_eq!(
            request_target(&head),
            "/member/auth/login-status?login_id=abc",
            "带参数的接口必须仍然把 key/value 写进 query,实际请求行: {head}"
        );
    }

    /// 刷新令牌端点**不能**带访问令牌：服务端会先校验它，带上一个已过期的
    /// 令牌会把一次本该成功的续期变成 401。
    ///
    /// 用例先在 `token-store` 里装一个会话，让 `AuthHeaderMiddleware` 真的
    /// 会附加令牌——否则「没有 Authorization 头」是因为本来就没有令牌可加，
    /// 证明不了标记生效。
    #[tokio::test]
    async fn the_refresh_request_carries_no_authorization_header() {
        // 会话存储是进程级的全局量：两个用例都改它，必须串行，否则一个用例
        // 的 `clear` 会把另一个用例刚装上的会话抹掉。
        let _guard = session_lock().lock().await;
        let blob = token_store::SessionBlob {
            token: zeroize::Zeroizing::new("stale-access-token".into()),
            refresh_token: Some(zeroize::Zeroizing::new("refresh-token".into())),
            expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
            issued_at: chrono::Utc::now(),
            tenant_id: 162,
        };
        // 写不进钥匙串也不影响本用例：内存里的会话才是中间件读的那份。
        let _ = token_store::install_session(&blob);

        let (base, server) = serve_one_request_head().await;
        let client = test_client();

        let _ = client
            .post_with_query_without_authorization(
                &format!("{base}/member/auth/refresh-token"),
                ("refreshToken", "refresh-token"),
            )
            .await
            .expect("the request must reach the server");
        let head = server.await.expect("server task must finish");

        assert!(
            !head.to_ascii_lowercase().contains("authorization"),
            "刷新请求不得带 Authorization 头,实际请求头: {head}"
        );
        assert!(
            head.to_ascii_lowercase().contains("tenant-id:"),
            "租户头仍然要带上,它与鉴权无关,实际请求头: {head}"
        );

        // 复位:测试之间共享进程级会话存储。
        let _ = token_store::clear();
    }

    /// 反向用例：普通请求仍然要带 `Authorization` 头。
    ///
    /// 少了这一条，上一条可能在「标记把整个中间件短路了」的情况下也通过。
    #[tokio::test]
    async fn an_ordinary_request_still_carries_the_authorization_header() {
        let _guard = session_lock().lock().await;
        let blob = token_store::SessionBlob {
            token: zeroize::Zeroizing::new("live-access-token".into()),
            refresh_token: None,
            expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
            issued_at: chrono::Utc::now(),
            tenant_id: 162,
        };
        let _ = token_store::install_session(&blob);

        let (base, server) = serve_one_request_head().await;
        let client = test_client();

        let _ = client
            .get_with_query(&format!("{base}/member/user/get"), None)
            .await
            .expect("the request must reach the server");
        let head = server.await.expect("server task must finish");

        assert!(
            head.to_ascii_lowercase().contains("authorization: bearer live-access-token"),
            "普通请求必须带 Bearer 头,实际请求头: {head}"
        );

        let _ = token_store::clear();
    }

    /// 起一个依次应答若干个请求的最小 HTTP 服务,返回基地址与收到的请求头列表。
    ///
    /// 续期重放要发两次请求(原请求 + 重放),所以这里按顺序应答多轮。
    /// 每轮读完请求头就回一个预置的应答。
    ///
    /// `Content-Length` 由响应体算出:手工写死的数字算错时,客户端会在读体
    /// 阶段报「end of file before message length reached」,把一个响应体问题
    /// 伪装成续期问题。
    async fn serve_responses(bodies: Vec<String>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let addr = listener.local_addr().expect("read the bound address");
        let handle = tokio::spawn(async move {
            let mut heads = Vec::new();
            for body in bodies {
                let Ok((mut stream, _)) = listener.accept().await else {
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
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.flush().await;
            }
            heads
        });
        (format!("http://{addr}"), handle)
    }

    /// 一个只记录调用次数的续期器。
    ///
    /// 「续期有没有被调用」是这个用例要证明的事实,所以续期器只做计数,
    /// 不去真的换令牌——换令牌是会员域的事,在 HTTP 客户端这层证明不了。
    struct CountingRenewer {
        calls: Arc<AtomicUsize>,
        outcome: RenewOutcome,
    }

    enum RenewOutcome {
        Ok,
        Err(RenewError),
    }

    #[async_trait]
    impl SessionRenewer for CountingRenewer {
        async fn renew(&self) -> Result<(), RenewError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            match self.outcome {
                RenewOutcome::Ok => Ok(()),
                RenewOutcome::Err(error) => Err(error),
            }
        }
    }

    #[tokio::test]
    async fn an_unauthorized_request_is_renewed_and_replayed_once() {
        // 业务码 401 是「令牌失效」的主要形态:后端的安全链在认证之前就
        // 拦截,回的是 HTTP 200 + 业务体里的 401。客户端必须在续期后重放
        // 一次,否则用户看到的就是一次凭空失败的请求。
        let (base, server) = serve_responses(vec![
            r#"{"code":401,"msg":"expired"}"#.to_string(),
            r#"{"code":0,"data":42}"#.to_string(),
        ])
        .await;
        let client = test_client();
        let calls = Arc::new(AtomicUsize::new(0));
        client.set_session_renewer(Arc::new(CountingRenewer {
            calls: calls.clone(),
            outcome: RenewOutcome::Ok,
        }));

        let decoded: serde_json::Value = client
            .get_json_with_decode(&format!("{base}/member/user/get"), None, "fetch")
            .await
            .expect("the replayed request must succeed");

        assert_eq!(
            decoded.as_i64(),
            Some(42),
            "重放后的响应才是调用方看到的响应,实际: {decoded}"
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "未授权只应触发一次续期"
        );
        let heads = server.await.expect("server task must finish");
        assert_eq!(
            heads.len(),
            2,
            "续期后必须重放原请求一次,实际请求数: {}",
            heads.len()
        );
    }

    #[tokio::test]
    async fn a_failed_renewal_does_not_replay_the_request() {
        // 续期失败时重放只会再拿一次 401,把同一个错误放大两次。
        let (base, server) = serve_responses(vec![r#"{"code":401,"msg":"expired"}"#.to_string()])
            .await;
        let client = test_client();
        let calls = Arc::new(AtomicUsize::new(0));
        client.set_session_renewer(Arc::new(CountingRenewer {
            calls: calls.clone(),
            outcome: RenewOutcome::Err(RenewError::Fatal),
        }));

        let result = client
            .get_json_with_decode::<serde_json::Value>(&format!("{base}/member/user/get"), None, "fetch")
            .await;

        assert!(
            result.is_err(),
            "续期失败必须把错误交给调用方,不能吞掉"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1, "续期只应尝试一次");
        let heads = server.await.expect("server task must finish");
        assert_eq!(
            heads.len(),
            1,
            "续期失败不得重放请求,实际请求数: {}",
            heads.len()
        );
    }

    /// 可恢复的续期失败（网络抖动、超时、服务端 5xx）不得被报成会话失效。
    ///
    /// 拦截的具体错误：续期失败一律产出 `SessionExpired`，工作区据此清会话并
    /// 弹登录引导。网络不通时重新登录依然失败，而真正的原因没有被处理——
    /// 用户被拉去重新登录却解决不了问题。
    ///
    /// 断言落在**错误类别**上：产出「未登录」的那一类与下面那条用例产出的是
    /// 不同变体，两条用例的输入不同（可重试 / 不可重试），结论必须相反。
    #[tokio::test]
    async fn a_retryable_renewal_failure_is_not_reported_as_a_session_expiry() {
        let (base, server) = serve_responses(vec![r#"{"code":401,"msg":"expired"}"#.to_string()])
            .await;
        let client = test_client();
        let calls = Arc::new(AtomicUsize::new(0));
        client.set_session_renewer(Arc::new(CountingRenewer {
            calls: calls.clone(),
            outcome: RenewOutcome::Err(RenewError::Retryable),
        }));

        let result = client
            .get_json_with_decode::<serde_json::Value>(&format!("{base}/member/user/get"), None, "fetch")
            .await;

        let error = result.expect_err("可重试的续期失败必须把错误交给调用方");
        assert!(
            matches!(error, ApiError::RenewalRetryable { .. }),
            "可恢复的续期失败必须落在可重试类别,不能报成会话失效,实际: {error}"
        );
        assert!(
            !matches!(error, ApiError::SessionExpired { .. }),
            "可恢复的续期失败不得产出「未登录」,实际: {error}"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1, "续期只应尝试一次");
        let heads = server.await.expect("server task must finish");
        assert_eq!(
            heads.len(),
            1,
            "续期失败不得重放请求,实际请求数: {}",
            heads.len()
        );
    }

    /// 不可恢复的续期失败（刷新令牌失效、没有刷新令牌）必须产出「未登录」。
    ///
    /// 拦截的具体错误：续期失败被当成可重试，调用方不再引导登录，用户被留在
    /// 一个永远好不了的会话里反复失败。
    ///
    /// 这条用例与上面那条的输入不同、结论必须相反：两者不能由同一个输入同时满足。
    #[tokio::test]
    async fn a_fatal_renewal_failure_is_reported_as_a_session_expiry() {
        let (base, server) = serve_responses(vec![r#"{"code":401,"msg":"expired"}"#.to_string()])
            .await;
        let client = test_client();
        let calls = Arc::new(AtomicUsize::new(0));
        client.set_session_renewer(Arc::new(CountingRenewer {
            calls: calls.clone(),
            outcome: RenewOutcome::Err(RenewError::Fatal),
        }));

        let result = client
            .get_json_with_decode::<serde_json::Value>(&format!("{base}/member/user/get"), None, "fetch")
            .await;

        let error = result.expect_err("不可重试的续期失败必须把错误交给调用方");
        assert!(
            matches!(error, ApiError::SessionExpired { .. }),
            "刷新令牌失效必须产出「未登录」,实际: {error}"
        );
        assert!(
            !matches!(error, ApiError::RenewalRetryable { .. }),
            "不可重试的续期失败不得落在可重试类别,实际: {error}"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1, "续期只应尝试一次");
        let heads = server.await.expect("server task must finish");
        assert_eq!(
            heads.len(),
            1,
            "续期失败不得重放请求,实际请求数: {}",
            heads.len()
        );
    }

    #[tokio::test]
    async fn a_replay_that_stays_unauthorized_is_not_retried_again() {
        // 重放一次仍被拒说明续期没能解决令牌失效:再放行只会把同一个错误
        // 反复放大。
        let (base, server) = serve_responses(vec![
            r#"{"code":401,"msg":"expired"}"#.to_string(),
            r#"{"code":401,"msg":"expired"}"#.to_string(),
        ])
        .await;
        let client = test_client();
        let calls = Arc::new(AtomicUsize::new(0));
        client.set_session_renewer(Arc::new(CountingRenewer {
            calls: calls.clone(),
            outcome: RenewOutcome::Ok,
        }));

        let result = client
            .get_json_with_decode::<serde_json::Value>(&format!("{base}/member/user/get"), None, "fetch")
            .await;

        assert!(result.is_err(), "重放后仍被拒必须报错");
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "重放仍被拒不触发第二次续期"
        );
        let heads = server.await.expect("server task must finish");
        assert_eq!(
            heads.len(),
            2,
            "最多重放一次,实际请求数: {}",
            heads.len()
        );
    }

    #[tokio::test]
    async fn an_unauthorized_request_without_a_renewer_fails_without_replaying() {
        // 没有续期器时不该重放:重放拿到的还是同一个 401。
        let (base, server) = serve_responses(vec![r#"{"code":401,"msg":"expired"}"#.to_string()])
            .await;
        let client = test_client();

        let result = client
            .get_json_with_decode::<serde_json::Value>(&format!("{base}/member/user/get"), None, "fetch")
            .await;

        assert!(result.is_err(), "没有续期器时未授权必须直接报错");
        let heads = server.await.expect("server task must finish");
        assert_eq!(
            heads.len(),
            1,
            "没有续期器时不得重放,实际请求数: {}",
            heads.len()
        );
    }

    fn test_client() -> ApiClient {
        let profile = base_config::ApiProfile::for_env(base_config::TaimEnv::Prod);
        ApiClient::new(&ClientConfig::from_profile(&profile)).expect("api client builds")
    }
}
