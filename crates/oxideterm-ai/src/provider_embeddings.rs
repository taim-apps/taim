use std::fmt;
#[cfg(not(target_family = "wasm"))]
use std::time::Duration;

#[cfg(not(target_family = "wasm"))]
use crate::sanitize_for_ai;
use crate::{AiProviderView, SharedAiProviderKey, provider_view};
#[cfg(not(target_family = "wasm"))]
use anyhow::{Context, Result, anyhow};
#[cfg(not(target_family = "wasm"))]
use serde::Deserialize;
#[cfg(not(target_family = "wasm"))]
use zeroize::Zeroize;

#[cfg(not(target_family = "wasm"))]
const EMBEDDING_TIMEOUT: Duration = Duration::from_secs(3);
const OPENAI_DEFAULT_EMBEDDING_MODEL: &str = "text-embedding-3-small";

/// 托管向量请求的超时：与自管路径的 3s 不同。
///
/// 托管路径的请求要出网到后端再由后端出网到 provider，是两跳往返；3s 在后端排队或
/// provider 冷启动时会把正常的向量计算判成失败，检索随之退化成纯关键词检索。
const MANAGED_EMBEDDING_TIMEOUT: Duration = Duration::from_secs(120);

/// 托管向量透传的伪 provider id。
///
/// 托管向量不是自管 provider：没有本地 API key、没有 base_url，模型由后端目录给定。
/// 用独立 id 与自管 provider id 区分，配置里选中它即表示「向量计算走云端」。
pub const MANAGED_BACKEND_PROVIDER_ID: &str = "taim-backend";

/// 托管路径的 provider 维度前缀。
///
/// 托管模型在选择器里按平台分组，选中后写回 `active_provider_id`。这个前缀
/// 保证托管维度与自管 provider id（形如 `custom-openai-1756…`）不可能撞键：
/// 撞键会让用户选一次云端模型就把自管 provider 的选中态覆盖掉。
pub const MANAGED_PROVIDER_PREFIX: &str = "taim-cloud:";

/// provider id 是否是托管路径的平台维度键。
pub fn is_managed_cloud_provider_id(provider_id: &str) -> bool {
    provider_id.starts_with(MANAGED_PROVIDER_PREFIX)
}

/// 托管向量请求的目标：后端透传端点 + 后端模型编号 + provider 模型标识。
///
/// `model` 是给 provider 的模型标识，由后端按 `taim_model_id` 查表改写；这里仍按后端
/// 目录给出的标识填，保证后端改写前后的请求体语义一致。
#[derive(Clone, Debug)]
pub struct ManagedEmbeddingTarget {
    /// 托管向量透传端点根（`.../app-api/ai/v1/embeddings`）。
    pub endpoint: String,
    /// 后端 `ai_model.id`；写入请求体的 `taim_model_id`，后端据此定位模型。
    pub backend_model_id: u64,
    /// provider 侧模型标识。
    pub model: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AiEmbeddingMode {
    Configured,
    Auto,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AiEmbeddingProviderReason {
    Ready,
    NoProvider,
    UnsupportedProvider,
    MissingModel,
    MissingApiKey,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedAiEmbeddingProvider {
    pub provider: Option<AiProviderView>,
    pub model: String,
    pub mode: AiEmbeddingMode,
    pub reason: AiEmbeddingProviderReason,
}

#[derive(Clone)]
pub enum AiChatEmbeddingApiKeyDecision<'a> {
    UseKey(&'a SharedAiProviderKey),
    NoKey,
    LoadProviderKey(String),
    Skip,
}

impl fmt::Debug for AiChatEmbeddingApiKeyDecision<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Embedding key decisions are useful in tests/logs, but the loaded key
        // branch must never expose the provider secret.
        match self {
            Self::UseKey(_) => formatter
                .debug_tuple("UseKey")
                .field(&"<redacted>")
                .finish(),
            Self::NoKey => formatter.write_str("NoKey"),
            Self::LoadProviderKey(provider_id) => formatter
                .debug_tuple("LoadProviderKey")
                .field(provider_id)
                .finish(),
            Self::Skip => formatter.write_str("Skip"),
        }
    }
}

pub fn ai_provider_supports_embeddings(provider: &AiProviderView) -> bool {
    provider.enabled
        && matches!(
            provider.provider_type.as_str(),
            "openai" | "openai_compatible" | "ollama"
        )
}

/// 向量空间标识的分隔符。
///
/// 用单元分隔符而不是可见字符：provider id 与模型标识都可能含有常见分隔符，
/// 可见分隔符会让两对取值拼出同一串标识，把不同空间的向量误判成同一空间。
const EMBEDDING_SPACE_SEPARATOR: char = '\u{1f}';

/// 向量空间的标识。
///
/// 向量只在同一模型产出的同一空间内可比：维度相同不代表空间相同，跨空间算出的
/// 余弦相似度没有语义。标识因此必须同时绑定 provider 与模型——只记模型名时，
/// 换到另一个 provider 但模型同名会被误判成同一空间，检索结果会静默失真。
pub fn embedding_space_identity(provider_id: &str, model: &str) -> String {
    format!("{provider_id}{EMBEDDING_SPACE_SEPARATOR}{model}")
}

/// 托管向量的空间标识。
///
/// 托管路径没有本地 provider：模型由后端目录给定，同一目录标识始终对应后端同一条
/// 向量模型记录，因此用伪 provider id 加模型标识即可。
pub fn managed_embedding_space_identity(model: &str) -> String {
    embedding_space_identity(MANAGED_BACKEND_PROVIDER_ID, model)
}

/// 托管向量计算所需的运行时依赖。
///
/// 后端模型编号优先取配置里持久化的值：目录是懒加载的，应用重启后目录尚未到手，
/// 只靠目录就查不到编号，向量检索会静默退化成关键词检索。目录在手时用目录的值
/// 覆盖，避免配置里的编号与后端目录不一致。
#[cfg(not(target_family = "wasm"))]
#[derive(Clone)]
pub struct ManagedEmbeddingRuntime {
    /// 后端透传客户端：认证中间件由调用方挂好。
    pub client: reqwest_middleware::ClientWithMiddleware,
    /// 托管向量透传端点根。
    pub endpoint: String,
    /// 后端向量模型目录；未到手时为空。
    ///
    /// 目录在这里是「模型标识到后端模型编号」的映射，不含后端目录里的其它字段：
    /// 向量路径只关心编号，不需要展示名与协议族。
    pub catalog: Option<std::collections::HashMap<String, u64>>,
}

impl ManagedEmbeddingRuntime {
    /// 按配置里的模型标识装配托管向量目标。
    ///
    /// 查不到模型即返回 `None`：后端按不存在的模型拒绝只会给出「模型不存在」，
    /// 而客户端在这里失败能直接说明「选的模型不在可用目录里」。
    #[cfg(not(target_family = "wasm"))]
    pub fn target_for(
        &self,
        model: &str,
        persisted: Option<(String, u64)>,
    ) -> Option<ManagedEmbeddingTarget> {
        let backend_model_id = self
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.get(model).copied())
            .or_else(|| {
                persisted
                    .filter(|(persisted_model, _)| persisted_model == model)
                    .map(|(_, backend_model_id)| backend_model_id)
            })?;
        Some(ManagedEmbeddingTarget {
            endpoint: self.endpoint.clone(),
            backend_model_id,
            model: model.to_string(),
        })
    }
}

/// 配置是否把向量计算指向云端托管路径。
///
/// 托管向量没有本地 API key，也没有 base_url：模型由后端目录给定，凭据由后端承担。
/// 判定只看 providerId 是不是托管伪 id，不看模型名，避免同名模型在两条路径间被混淆。
pub fn is_managed_embedding_config(embedding_config: Option<&serde_json::Value>) -> bool {
    embedding_config
        .and_then(|config| config.get("providerId"))
        .and_then(serde_json::Value::as_str)
        .map(|provider_id| provider_id.trim() == MANAGED_BACKEND_PROVIDER_ID)
        .unwrap_or(false)
}

/// 托管路径的配置里取出的后端模型标识。
///
/// 该值是后端目录里的模型标识（与对话目录同构），后端按它查表拿到 `ai_model.id`。
pub fn managed_embedding_model(embedding_config: Option<&serde_json::Value>) -> String {
    embedding_config
        .and_then(|config| config.get("model"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_string()
}

/// 配置里持久化的托管向量后端模型编号。
///
/// 选中模型时后端目录在手，因此编号可以一并记下：目录是懒加载的，应用重启后
/// 目录尚未到手，若只记模型标识，检索时就无法定位后端模型，向量检索会静默退化成
/// 关键词检索。记下编号让重启后的检索仍能走通。
///
/// 返回值带模型标识：编号只在它所属的模型上有效，模型换了编号就必须重新选。
pub fn managed_embedding_backend_model_id(
    embedding_config: Option<&serde_json::Value>,
) -> Option<(String, u64)> {
    let config = embedding_config?;
    let model = config.get("model")?.as_str()?.trim();
    if model.is_empty() {
        return None;
    }
    let backend_model_id = config.get("backendModelId")?.as_u64()?;
    Some((model.to_string(), backend_model_id))
}

pub fn ai_embedding_requires_api_key(provider: &AiProviderView) -> bool {
    !matches!(
        provider.provider_type.as_str(),
        "ollama" | "openai_compatible"
    )
}

pub fn resolve_ai_embedding_provider(
    providers: &[serde_json::Value],
    active_provider_id: Option<&str>,
    embedding_config: Option<&serde_json::Value>,
    has_api_key: Option<bool>,
) -> ResolvedAiEmbeddingProvider {
    let provider_views = providers
        .iter()
        .filter_map(provider_view)
        .collect::<Vec<_>>();
    let configured_provider_id = embedding_config
        .and_then(|config| config.get("providerId"))
        .and_then(serde_json::Value::as_str)
        .filter(|id| !id.trim().is_empty());
    let configured_model = embedding_config
        .and_then(|config| config.get("model"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();

    if let Some(provider_id) = configured_provider_id {
        let configured = provider_views
            .iter()
            .find(|provider| provider.id == provider_id)
            .cloned();
        let Some(provider) = configured else {
            return ResolvedAiEmbeddingProvider {
                provider: None,
                model: configured_model.to_string(),
                mode: AiEmbeddingMode::Configured,
                reason: AiEmbeddingProviderReason::UnsupportedProvider,
            };
        };
        if !ai_provider_supports_embeddings(&provider) {
            return ResolvedAiEmbeddingProvider {
                provider: Some(provider),
                model: configured_model.to_string(),
                mode: AiEmbeddingMode::Configured,
                reason: AiEmbeddingProviderReason::UnsupportedProvider,
            };
        }
        let model = ai_embedding_model(embedding_config, &provider);
        let reason = ai_embedding_reason(embedding_config, &provider, has_api_key);
        return ResolvedAiEmbeddingProvider {
            provider: Some(provider),
            model,
            mode: AiEmbeddingMode::Configured,
            reason,
        };
    }

    let active_provider = active_provider_id.and_then(|active_id| {
        provider_views
            .iter()
            .find(|provider| provider.id == active_id)
    });
    let mut candidates = Vec::new();
    if let Some(provider) =
        active_provider.filter(|provider| ai_provider_supports_embeddings(provider))
    {
        candidates.push(provider.clone());
    }
    candidates.extend(
        provider_views
            .iter()
            .filter(|provider| Some(provider.id.as_str()) != active_provider_id)
            .filter(|provider| ai_provider_supports_embeddings(provider))
            .cloned(),
    );

    let auto_provider = candidates
        .iter()
        .find(|provider| !ai_embedding_model(embedding_config, provider).is_empty())
        .cloned()
        .or_else(|| candidates.first().cloned());
    let Some(provider) = auto_provider else {
        return ResolvedAiEmbeddingProvider {
            provider: None,
            model: configured_model.to_string(),
            mode: AiEmbeddingMode::Auto,
            reason: AiEmbeddingProviderReason::NoProvider,
        };
    };
    let model = ai_embedding_model(embedding_config, &provider);
    let reason = ai_embedding_reason(embedding_config, &provider, has_api_key);
    ResolvedAiEmbeddingProvider {
        provider: Some(provider),
        model,
        mode: AiEmbeddingMode::Auto,
        reason,
    }
}

pub fn resolve_chat_embedding_api_key<'a>(
    embedding_provider_id: &str,
    active_provider_id: Option<&str>,
    // Keep the returned active key tied to the caller-owned stream config.
    active_provider_api_key: Option<&'a SharedAiProviderKey>,
    embedding_requires_api_key: bool,
    embedding_mode: AiEmbeddingMode,
) -> AiChatEmbeddingApiKeyDecision<'a> {
    if !embedding_requires_api_key {
        return AiChatEmbeddingApiKeyDecision::NoKey;
    }

    if Some(embedding_provider_id) == active_provider_id {
        return active_provider_api_key
            .filter(|key| !key.as_str().trim().is_empty())
            .map(AiChatEmbeddingApiKeyDecision::UseKey)
            .unwrap_or(AiChatEmbeddingApiKeyDecision::Skip);
    }

    if embedding_mode == AiEmbeddingMode::Configured {
        return AiChatEmbeddingApiKeyDecision::LoadProviderKey(embedding_provider_id.to_string());
    }

    AiChatEmbeddingApiKeyDecision::Skip
}

#[cfg(not(target_family = "wasm"))]
pub async fn embed_texts(
    provider: &AiProviderView,
    api_key: Option<&SharedAiProviderKey>,
    model: &str,
    texts: Vec<String>,
) -> Result<Vec<Vec<f32>>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    // This is the single outbound boundary for document chunks and search
    // queries. Consume and clear each raw allocation before provider dispatch.
    let texts = sanitize_embedding_texts(texts);
    dispatch_sanitized_embeddings(provider, api_key, model, texts).await
}

#[cfg(not(target_family = "wasm"))]
pub async fn embed_query_text(
    provider: &AiProviderView,
    api_key: Option<&SharedAiProviderKey>,
    model: &str,
    query: &str,
) -> Result<Vec<Vec<f32>>> {
    // A query remains borrowed by the local keyword search, so sanitize it
    // directly at this boundary without first cloning the raw query.
    let texts = sanitize_embedding_query(query);
    dispatch_sanitized_embeddings(provider, api_key, model, texts).await
}

#[cfg(not(target_family = "wasm"))]
async fn dispatch_sanitized_embeddings(
    provider: &AiProviderView,
    api_key: Option<&SharedAiProviderKey>,
    model: &str,
    texts: Vec<String>,
) -> Result<Vec<Vec<f32>>> {
    match provider.provider_type.as_str() {
        "openai" | "openai_compatible" => {
            embed_openai_compatible(&provider.base_url, api_key, model, texts).await
        }
        "ollama" => embed_ollama(&provider.base_url, api_key, model, texts).await,
        provider_type => Err(anyhow!(
            "unsupported embedding provider type: {provider_type}"
        )),
    }
}

/// 用云端后端计算文档块的向量。
///
/// 知识库本体仍在本地：这里只把文本送去后端换向量，向量与索引都写回本地存储。
/// 文本在送出前统一脱敏，与自管路径共用同一个净化边界，避免凭据随文档外流。
pub async fn embed_texts_managed(
    client: &reqwest_middleware::ClientWithMiddleware,
    target: &ManagedEmbeddingTarget,
    texts: Vec<String>,
) -> Result<Vec<Vec<f32>>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    // 与自管路径同一边界：出网前净化，出网后不再保留原始文本。
    let texts = sanitize_embedding_texts(texts);
    dispatch_managed_embeddings(client, target, texts).await
}
#[cfg(not(target_family = "wasm"))]
/// 用云端后端计算检索查询的向量。
///
/// 必须与文档块的向量出自同一模型与同一后端：HNSW 索引按余弦相似度比较，模型或
/// 维度不一致会让相似度失真甚至检索不到结果。
pub async fn embed_query_text_managed(
    client: &reqwest_middleware::ClientWithMiddleware,
    target: &ManagedEmbeddingTarget,
    query: &str,
) -> Result<Vec<Vec<f32>>> {
    // 查询文本仍被本地关键词检索借用，因此就地净化，不额外克隆原始字符串。
    let texts = sanitize_embedding_query(query);
    dispatch_managed_embeddings(client, target, texts).await
}

/// 向后端透传向量请求并解析响应。
async fn dispatch_managed_embeddings(
    client: &reqwest_middleware::ClientWithMiddleware,
    target: &ManagedEmbeddingTarget,
    texts: Vec<String>,
) -> Result<Vec<Vec<f32>>> {
    let request = client
        .post(&target.endpoint)
        .timeout(MANAGED_EMBEDDING_TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&serde_json::json!({
            "model": target.model,
            "input": texts,
            "taim_model_id": target.backend_model_id,
        }));
    let response = request.send().await.map_err(|error| {
        anyhow!(
            "failed to connect to the managed embedding endpoint: {}",
            error.without_url()
        )
    })?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "managed embedding request failed with status {}",
            status.as_u16()
        ));
    }
    // 后端自身错误走 `CommonResult` 信封且 HTTP 状态仍是 200；不识别这个信封，
    // 用户看到的就是"响应无法解析"而不是后端的真实原因。
    // 错误串带上托管前缀，与对话路径共用同一套文案键映射。
    if let Some(code) = crate::streaming::managed::gateway_error_code(&body) {
        return Err(anyhow!(
            "{}{}",
            crate::streaming::managed::MANAGED_ERROR_PREFIX,
            code
        ));
    }
    let parsed: OpenAiEmbeddingResponse =
        serde_json::from_str(&body).context("Invalid managed embedding response")?;
    let mut data = parsed.data;
    data.sort_by_key(|item| item.index);
    Ok(data.into_iter().map(|item| item.embedding).collect())
}

fn sanitize_embedding_texts(texts: Vec<String>) -> Vec<String> {
    texts
        .into_iter()
        .map(|mut raw_text| {
            let sanitized_text = sanitize_for_ai(&raw_text);
            raw_text.zeroize();
            sanitized_text
        })
        .collect()
}

#[cfg(not(target_family = "wasm"))]
fn sanitize_embedding_query(query: &str) -> Vec<String> {
    vec![sanitize_for_ai(query)]
}

fn ai_embedding_model(
    embedding_config: Option<&serde_json::Value>,
    provider: &AiProviderView,
) -> String {
    let configured = embedding_config
        .and_then(|config| config.get("model"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|model| !model.is_empty());
    if let Some(model) = configured {
        return model.to_string();
    }
    if provider.provider_type == "openai" {
        return OPENAI_DEFAULT_EMBEDDING_MODEL.to_string();
    }
    String::new()
}

fn ai_embedding_reason(
    embedding_config: Option<&serde_json::Value>,
    provider: &AiProviderView,
    has_api_key: Option<bool>,
) -> AiEmbeddingProviderReason {
    if ai_embedding_model(embedding_config, provider).is_empty() {
        return AiEmbeddingProviderReason::MissingModel;
    }
    if ai_embedding_requires_api_key(provider) && has_api_key == Some(false) {
        return AiEmbeddingProviderReason::MissingApiKey;
    }
    AiEmbeddingProviderReason::Ready
}

#[cfg(not(target_family = "wasm"))]
async fn embed_openai_compatible(
    base_url: &str,
    api_key: Option<&SharedAiProviderKey>,
    model: &str,
    texts: Vec<String>,
) -> Result<Vec<Vec<f32>>> {
    let client = embedding_client()?;
    let url = format!("{}/embeddings", base_url.trim_end_matches('/'));
    let mut request = client
        .post(&url)
        .timeout(EMBEDDING_TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&serde_json::json!({ "model": model, "input": texts }));
    if let Some(api_key) = api_key.as_ref().filter(|key| !key.is_empty()) {
        request = request.bearer_auth(api_key.as_str());
    }
    let response = request.send().await.map_err(|error| {
        anyhow!(
            "failed to connect to embedding provider: {}",
            error.without_url()
        )
    })?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("Embedding request failed: {}", status.as_u16()));
    }
    let parsed: OpenAiEmbeddingResponse =
        serde_json::from_str(&body).context("Invalid embedding response")?;
    let mut data = parsed.data;
    data.sort_by_key(|item| item.index);
    Ok(data.into_iter().map(|item| item.embedding).collect())
}

#[cfg(not(target_family = "wasm"))]
async fn embed_ollama(
    base_url: &str,
    api_key: Option<&SharedAiProviderKey>,
    model: &str,
    texts: Vec<String>,
) -> Result<Vec<Vec<f32>>> {
    let client = embedding_client()?;
    let url = format!("{}/api/embed", base_url.trim_end_matches('/'));
    let mut request = client
        .post(&url)
        .timeout(EMBEDDING_TIMEOUT)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&serde_json::json!({ "model": model, "input": texts }));
    if let Some(api_key) = api_key.as_ref().filter(|key| !key.is_empty()) {
        request = request.bearer_auth(api_key.as_str());
    }
    let response = request.send().await.map_err(|error| {
        anyhow!(
            "failed to connect to Ollama embedding endpoint: {}",
            error.without_url()
        )
    })?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "Ollama embedding request failed: {}",
            status.as_u16()
        ));
    }
    let parsed: OllamaEmbeddingResponse =
        serde_json::from_str(&body).context("Invalid Ollama embedding response")?;
    Ok(parsed.embeddings)
}

#[cfg(not(target_family = "wasm"))]
fn embedding_client() -> Result<reqwest::Client> {
    // Embeddings share transport state, but their API keys remain scoped to each request.
    oxideterm_network_proxy::application_http_client()
        .context("failed to acquire application embedding client")
}

#[cfg(not(target_family = "wasm"))]
#[derive(Deserialize)]
struct OpenAiEmbeddingResponse {
    data: Vec<OpenAiEmbeddingItem>,
}

#[cfg(not(target_family = "wasm"))]
#[derive(Deserialize)]
struct OpenAiEmbeddingItem {
    index: usize,
    embedding: Vec<f32>,
}

#[cfg(not(target_family = "wasm"))]
#[derive(Deserialize)]
struct OllamaEmbeddingResponse {
    embeddings: Vec<Vec<f32>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// 起一个只回一次固定响应的本地服务端，返回它的地址。
    async fn mock_embedding_server(
        status: u16,
        body: String,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/embeddings", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let response = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.unwrap();
            request
        });
        (url, task)
    }

    fn managed_client() -> reqwest_middleware::ClientWithMiddleware {
        reqwest_middleware::ClientWithMiddleware::from(
            reqwest::Client::builder()
                .build()
                .expect("test client builds"),
        )
    }

    #[tokio::test]
    async fn managed_embedding_request_carries_the_routing_id_and_returns_ordered_vectors() {
        let body = serde_json::json!({
            "data": [
                { "index": 1, "embedding": [0.3, 0.4] },
                { "index": 0, "embedding": [0.1, 0.2] }
            ]
        })
        .to_string();
        let (url, server) = mock_embedding_server(200, body).await;
        let target = ManagedEmbeddingTarget {
            endpoint: url,
            backend_model_id: 42,
            model: "text-embedding-3-small".to_string(),
        };

        let vectors = embed_texts_managed(
            &managed_client(),
            &target,
            vec!["first".to_string(), "second".to_string()],
        )
        .await
        .expect("managed embedding should succeed");

        // 响应必须按 index 排序还原顺序，否则向量会与文档块错位。
        assert_eq!(
            vectors,
            vec![vec![0.1, 0.2], vec![0.3, 0.4]],
            "托管向量的响应必须按 index 还原成输入顺序"
        );

        let request = server.await.unwrap();
        // 后端按 `taim_model_id` 路由：缺这个字段后端只能回"模型不存在"。
        assert!(
            request.contains("\"taim_model_id\":42"),
            "托管向量请求必须带 taim_model_id，实际请求：{request}"
        );
        assert!(
            request.contains("\"model\":\"text-embedding-3-small\""),
            "托管向量请求必须带 provider 模型标识，实际请求：{request}"
        );
        assert!(
            request.contains("first") && request.contains("second"),
            "托管向量请求必须带上待计算文本，实际请求：{request}"
        );
    }

    #[tokio::test]
    async fn managed_embedding_sanitizes_text_before_leaving_the_device() {
        let raw_secret = "sk-proj-abcdefghijklmnopqrstuvwxyz123456";
        let body = serde_json::json!({
            "data": [{ "index": 0, "embedding": [0.1, 0.2] }]
        })
        .to_string();
        let (url, server) = mock_embedding_server(200, body).await;
        let target = ManagedEmbeddingTarget {
            endpoint: url,
            backend_model_id: 7,
            model: "text-embedding-3-small".to_string(),
        };

        embed_texts_managed(
            &managed_client(),
            &target,
            vec![format!("Document API_KEY={raw_secret}")],
        )
        .await
        .expect("managed embedding should succeed");

        let request = server.await.unwrap();
        // 凭据类内容不得随文档块外流到云端。
        assert!(
            !request.contains(raw_secret),
            "托管向量请求不得携带未脱敏的凭据文本，实际请求：{request}"
        );
        assert!(
            request.contains("[REDACTED]"),
            "托管向量请求应带脱敏占位符，实际请求：{request}"
        );
    }

    #[tokio::test]
    async fn managed_embedding_reports_the_backend_error_code_from_a_success_envelope() {
        // 后端的业务异常走 `CommonResult` 信封且 HTTP 状态仍是 200；
        // 不识别这个信封，用户看到的就是"响应无法解析"。
        let body = r#"{"code":1040010000,"msg":"模型不存在!"}"#.to_string();
        let (url, _server) = mock_embedding_server(200, body).await;
        let target = ManagedEmbeddingTarget {
            endpoint: url,
            backend_model_id: 7,
            model: "missing-model".to_string(),
        };

        let error = embed_query_text_managed(&managed_client(), &target, "query")
            .await
            .expect_err("the backend envelope must surface as an error");

        assert!(
            error.to_string().contains("1040010000"),
            "托管向量错误必须带后端错误码，实际错误：{error}"
        );
        // 错误文本不得含后端 `msg` 原文：它可能带内部信息。
        assert!(
            !error.to_string().contains("模型不存在"),
            "托管向量错误不得暴露后端 msg 原文，实际错误：{error}"
        );
    }

    #[tokio::test]
    async fn managed_embedding_treats_an_empty_input_as_a_no_op() {
        let target = ManagedEmbeddingTarget {
            endpoint: "http://127.0.0.1:1/unused".to_string(),
            backend_model_id: 7,
            model: "text-embedding-3-small".to_string(),
        };

        let vectors = embed_texts_managed(&managed_client(), &target, Vec::new())
            .await
            .expect("an empty input must not reach the network");

        assert!(vectors.is_empty());
    }

    #[test]
    fn embedding_space_identity_binds_both_provider_and_model() {
        // 同名模型在不同 provider 下是不同的向量空间：维度可能相同，
        // 但向量不可比。
        assert_ne!(
            embedding_space_identity("provider-a", "text-embedding-3-small"),
            embedding_space_identity("provider-b", "text-embedding-3-small")
        );

        // 同一 provider 的不同模型也是不同空间。
        assert_ne!(
            embedding_space_identity("provider-a", "text-embedding-3-small"),
            embedding_space_identity("provider-a", "text-embedding-3-large")
        );

        // 同一 provider 与模型必须稳定得到同一标识：入库与检索各自算一次，
        // 标识不一致会让整批向量在检索时落空。
        assert_eq!(
            embedding_space_identity("provider-a", "text-embedding-3-small"),
            embedding_space_identity("provider-a", "text-embedding-3-small")
        );

        // 托管路径与同名自管 provider 不得算成同一空间。
        assert_ne!(
            managed_embedding_space_identity("text-embedding-3-small"),
            embedding_space_identity("provider-a", "text-embedding-3-small")
        );
    }

    #[test]
    fn embedding_space_identity_separates_values_that_share_a_visible_separator() {
        // 分隔符必须让拼接不可逆：否则 (a, "b|c") 与 ("a|b", "c") 会撞成同一标识。
        assert_ne!(
            embedding_space_identity("a", "b|c"),
            embedding_space_identity("a|b", "c")
        );
    }

    #[test]
    fn managed_embedding_config_is_recognized_only_by_the_managed_provider_id() {
        // 只看 providerId：模型名可能与自管 provider 重名，按模型名判定会串路径。
        let managed = serde_json::json!({
            "providerId": MANAGED_BACKEND_PROVIDER_ID,
            "model": "text-embedding-3-small"
        });
        assert!(is_managed_embedding_config(Some(&managed)));

        let self_hosted = serde_json::json!({
            "providerId": "custom-openai-1",
            "model": "text-embedding-3-small"
        });
        assert!(!is_managed_embedding_config(Some(&self_hosted)));

        // 没配置 providerId 时走自动选择，不算托管路径。
        assert!(!is_managed_embedding_config(None));
        assert!(!is_managed_embedding_config(Some(&serde_json::json!({
            "providerId": null,
            "model": "text-embedding-3-small"
        }))));
    }

    #[test]
    fn managed_embedding_model_is_read_from_the_config() {
        let config = serde_json::json!({
            "providerId": MANAGED_BACKEND_PROVIDER_ID,
            "model": "text-embedding-3-small"
        });
        assert_eq!(
            managed_embedding_model(Some(&config)),
            "text-embedding-3-small"
        );
        assert_eq!(managed_embedding_model(None), "");
        // 没选模型时不得回落到任何默认模型：默认模型不在后端目录里。
        assert_eq!(
            managed_embedding_model(Some(&serde_json::json!({ "model": "  " }))),
            ""
        );
    }

    #[test]
    fn managed_embedding_backend_model_id_is_bound_to_its_model() {
        // 编号只在它所属的模型上有效：模型换了编号必须重新选，
        // 否则会用旧模型的编号去请求新模型，后端按编号定位到的仍是旧模型。
        let config = serde_json::json!({
            "providerId": MANAGED_BACKEND_PROVIDER_ID,
            "model": "text-embedding-3-small",
            "backendModelId": 42
        });
        assert_eq!(
            managed_embedding_backend_model_id(Some(&config)),
            Some(("text-embedding-3-small".to_string(), 42))
        );

        // 没记编号时不得回落到任何默认值。
        assert_eq!(
            managed_embedding_backend_model_id(Some(&serde_json::json!({
                "providerId": MANAGED_BACKEND_PROVIDER_ID,
                "model": "text-embedding-3-small"
            }))),
            None
        );
        // 没选模型时编号无意义。
        assert_eq!(
            managed_embedding_backend_model_id(Some(&serde_json::json!({
                "model": "",
                "backendModelId": 42
            }))),
            None
        );
        assert_eq!(managed_embedding_backend_model_id(None), None);
    }

    #[test]
    fn embedding_boundary_redacts_chunks_and_queries_before_provider_dispatch() {
        let raw_secret = "sk-proj-abcdefghijklmnopqrstuvwxyz123456";
        let sanitized_chunks =
            sanitize_embedding_texts(vec![format!("Document API_KEY={raw_secret}")]);
        let sanitized_query =
            sanitize_embedding_query(&format!("Find Authorization: Bearer {raw_secret}"));

        assert_eq!(sanitized_chunks.len(), 1);
        assert!(!sanitized_chunks[0].contains(raw_secret));
        assert!(!sanitized_query[0].contains(raw_secret));
        assert!(sanitized_chunks[0].contains("Document API_KEY=[REDACTED]"));
        assert!(sanitized_query[0].contains("Find Authorization: Bearer [REDACTED]"));
    }
}
