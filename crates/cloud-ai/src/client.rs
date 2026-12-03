use handle_api_client::client::{AuthHeaderMiddleware, TenantHeaderMiddleware};
use handle_api_client::SessionRenewMiddleware;

use crate::catalog::{BackendModelCatalog, CloudAiError};

/// 托管客户端：复用应用级连接池 + 逐请求认证中间件；token 轮转免重建。
/// 认证归调用方组装，传输只选用，不解释中间件内容。
pub fn build_managed_client(
    tenant_id: u64,
) -> anyhow::Result<reqwest_middleware::ClientWithMiddleware> {
    // 复用代理运行时的池化客户端，而不是为托管路径另建一个：`reqwest` 在
    // `build()` 里会同步加载系统原生根证书库，macOS 上单次 0.7–3.5 秒。
    // 托管路径在渲染期被调用，另建客户端会把整个 UI 事件循环卡住。池化客户端
    // 随应用启动装好，代理策略变更时由代理运行时整体替换，因此策略仍然生效。
    //
    // 池化客户端没有客户端级超时，但托管路径的每个请求都自带请求级超时
    // （流式 3600 秒、目录 20 秒、向量 120 秒），请求级超时覆盖客户端级，
    // 长流不会因此被掐断。
    let raw = oxideterm_network_proxy::application_http_client()
        .map_err(|error: oxideterm_network_proxy::ApplicationProxyError| {
            anyhow::anyhow!("failed to acquire managed AI client: {error}")
        })?;
    // 中间件顺序：挂载顺序即由外到内（`reqwest-middleware` 的
    // `ClientBuilder::with` 是 `push`，`Next::run` 取 `split_first` 的头一个，
    // 因此先挂的在最外层）。
    //
    // 托管路径没有 `ApiClient`，因此拿不到那套「收到未授权就续期并重放」的逻辑：
    // 令牌过期时对话与向量透传都会直接把「未登录」抛给用户，而进程期的定时
    // 任务其实已经换好了令牌。这里把续期器挂上，让托管路径与其它后端请求在
    // 令牌失效时的表现一致。
    //
    // 续期中间件必须在**最外层**：它收到 401 后会摘掉已被拒绝的
    // `Authorization` 头再重放，重放走的是它的内层链，不会再经过认证中间件。
    // 只有把它放在最外层，重放才会重新进入认证中间件，由后者按续期后的新
    // 令牌重新附加认证头。若它在最内层，重放就是个匿名请求——后端再拒一次，
    // 续期等于没做，用户看到的仍是「未登录」，而令牌其实已经换好了。
    //
    // 目录端点后端是 `@PermitAll`（免登录），它走不走这条中间件都没有差别。
    let mut builder = reqwest_middleware::ClientBuilder::new(raw);
    if let Some(renewer) = process_runtime::session_renewer() {
        builder = builder.with(SessionRenewMiddleware::new(renewer.clone()));
    }
    let builder = builder
        .with(AuthHeaderMiddleware)
        .with(TenantHeaderMiddleware::new(tenant_id));
    Ok(builder.build())
}

/// 目录拉取超时：目录是普通小响应，不该沿用长流的 3600s。
const CATALOG_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// 目录路径相对透传端点根的上游一层：`.../ai/v1/chat` → `.../ai/v1/models`。
pub(crate) fn catalog_url(gateway_chat_root: &str) -> String {
    let root = gateway_chat_root.trim().trim_end_matches('/');
    match root.strip_suffix("/chat") {
        Some(parent) => format!("{parent}/models"),
        // 端点根不是以 `/chat` 结尾说明调用方传错了根；仍按同级拼，避免拼出两个段
        None => format!("{root}/models"),
    }
}

/// 拉取该租户可用的云模型目录。
///
/// 目录响应是 OpenAI 兼容的 `{"object":"list","data":[...]}`，这里只做解析与建表，
/// 不做任何默认模型回退：拉不到就让调用方展示错误，而不是猜一个模型硬发。
pub async fn fetch_backend_catalog(
    client: &reqwest_middleware::ClientWithMiddleware,
    gateway_chat_root: &str,
) -> Result<BackendModelCatalog, CloudAiError> {
    let url = catalog_url(gateway_chat_root);
    fetch_catalog_at(client, &url).await
}

/// 拉取该租户可用的云端向量模型目录。
///
/// 与对话目录分开端点，路径也分开推导：向量目录是 `.../ai/v1/embedding-models`，
/// 既不是对话目录的兄弟推导规则（`.../ai/v1/models`），也不是向量透传根的
/// 固定替换（`.../ai/v1/embeddings` → `.../ai/v1/models` 会落到对话目录）。
pub async fn fetch_backend_embedding_catalog(
    client: &reqwest_middleware::ClientWithMiddleware,
    gateway_embedding_models_root: &str,
) -> Result<BackendModelCatalog, CloudAiError> {
    let url = gateway_embedding_models_root.trim().trim_end_matches('/');
    fetch_catalog_at(client, url).await
}

/// 按给定 URL 拉取目录并解析。
async fn fetch_catalog_at(
    client: &reqwest_middleware::ClientWithMiddleware,
    url: &str,
) -> Result<BackendModelCatalog, CloudAiError> {
    let response = client
        .get(url)
        .timeout(CATALOG_TIMEOUT)
        .send()
        .await
        .map_err(|error| CloudAiError::CatalogUnavailable(error.to_string()))?;
    if !response.status().is_success() {
        return Err(CloudAiError::CatalogUnavailable(format!(
            "catalog request rejected with {}",
            response.status().as_u16()
        )));
    }
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|error| CloudAiError::CatalogUnavailable(error.to_string()))?;
    // 目录端点要求登录：未登录时后端回 `CommonResult` 信封且 HTTP 状态仍是 200。
    // 不识别这个信封，未登录与服务不可达会落成同一个"目录不可用"，用户既看不到原因
    // 也无从判断是否该去登录。
    if let Some(error) = crate::error::classify_backend_error(&body.to_string()) {
        return Err(error);
    }
    BackendModelCatalog::from_models_response(&body)
}
