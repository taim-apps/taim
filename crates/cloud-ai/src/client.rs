use handle_api_client::client::{AuthHeaderMiddleware, TenantHeaderMiddleware};

use crate::catalog::{BackendModelCatalog, CloudAiError};

/// 托管客户端：代理连接池 + 逐请求认证中间件；token 轮转免重建。
/// 认证归调用方组装，传输只选用，不解释中间件内容。
pub fn build_managed_client(
    tenant_id: u64,
) -> anyhow::Result<reqwest_middleware::ClientWithMiddleware> {
    let raw = oxideterm_network_proxy::application_http_client_builder()
        // 长流不能用 15s 客户端级超时；请求级仍可覆盖。
        .map(|builder| builder.timeout(std::time::Duration::from_secs(3600)))
        .and_then(|builder| builder.build().map_err(Into::into))
        .map_err(|error: oxideterm_network_proxy::ApplicationProxyError| {
            anyhow::anyhow!("failed to acquire managed AI client: {error}")
        })?;
    Ok(reqwest_middleware::ClientBuilder::new(raw)
        .with(AuthHeaderMiddleware)
        .with(TenantHeaderMiddleware::new(tenant_id))
        .build())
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
