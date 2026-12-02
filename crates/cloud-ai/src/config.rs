use oxideterm_ai::{AiChatMessage, AiChatStreamConfig, AiStreamEvent};

use crate::catalog::{BackendModelCatalog, BackendModelEntry, CloudAiError};

/// 透传端点根相对后端根的固定路径段。
///
/// yudao 把 app-api 控制器挂在 `/app-api` 前缀下（`WebProperties#appApi`），
/// AI 透传控制器在其下声明 `/ai/v1/chat`；客户端必须逐字对齐，改这里等于改契约。
const MANAGED_CHAT_PATH: &str = "/app-api/ai/v1/chat";

/// 托管向量透传端点根相对后端根的固定路径段。
///
/// 与对话透传同级（`/app-api/ai/v1/embeddings`），但不是对话根的子路径：
/// 向量响应是完整 JSON 而不是 SSE，两者的请求体与响应体处理方式完全不同。
const MANAGED_EMBEDDING_PATH: &str = "/app-api/ai/v1/embeddings";

/// 托管向量目录相对后端根的固定路径段。
///
/// 目录与对话目录分开端点：客户端按模型类型分流，向量模型混进对话目录会让
/// 对话选择器出现不能对话的模型，对话模型混进向量目录同理。
const MANAGED_EMBEDDING_MODELS_PATH: &str = "/app-api/ai/v1/embedding-models";

/// 由后端根推出托管透传端点根。
///
/// 后端根来自 `base_config::ApiProfile#backend_base_url`，不含 `/app-api`，
/// 因此这里补上前缀与控制器路径。
pub fn managed_chat_root(backend_base_url: &str) -> String {
    format!(
        "{}{MANAGED_CHAT_PATH}",
        backend_base_url.trim().trim_end_matches('/')
    )
}

/// 由后端根推出托管向量透传端点根。
pub fn managed_embedding_root(backend_base_url: &str) -> String {
    format!(
        "{}{MANAGED_EMBEDDING_PATH}",
        backend_base_url.trim().trim_end_matches('/')
    )
}

/// 由后端根推出托管向量目录端点根。
pub fn managed_embedding_models_root(backend_base_url: &str) -> String {
    format!(
        "{}{MANAGED_EMBEDDING_MODELS_PATH}",
        backend_base_url.trim().trim_end_matches('/')
    )
}

/// 托管路径的透传端点根；三协议族共用根，按族拼各自路径。
pub fn managed_base_url(gateway_root: &str) -> String {
    gateway_root.trim().trim_end_matches('/').to_string()
}

/// 托管判别只看 `backend_model_id`，不引入新标记位。
pub fn is_managed_config(config: &AiChatStreamConfig) -> bool {
    config.backend_model_id.is_some()
}

/// 发请求前按展示用模型标识查 `ai_model.id`；查不到必须报错，不猜 id 硬发。
pub fn resolve_backend_model_id(
    catalog: &BackendModelCatalog,
    active_model: &str,
) -> Result<u64, CloudAiError> {
    catalog
        .backend_model_id(active_model)
        .ok_or_else(|| CloudAiError::UnknownModel(active_model.to_string()))
}

/// 按用户选定的目录条目装配托管请求配置；认证客户端由调用方注入。
pub fn select_backend_model(
    mut config: AiChatStreamConfig,
    entry: &BackendModelEntry,
    gateway_root: &str,
    client: reqwest_middleware::ClientWithMiddleware,
    catalog: &BackendModelCatalog,
) -> AiChatStreamConfig {
    // 协议族决定用哪种原生协议构造请求；平台级 `provider_type` 决定厂商级参数与推理档位。
    // 两者必须分开：协议族只有三个值，丢掉平台维度会让 DeepSeek / Kimi / GLM / Grok 的
    // 档位与请求参数全部失准。
    config.protocol_type = Some(entry.taim_protocol.as_provider_type().to_string());
    config.provider_type = crate::catalog::platform_provider_type(&entry.taim_platform).to_string();
    // 上下文窗口配置按 `provider -> model` 两级存放；托管路径用「平台 + 前缀」当
    // provider 维度，用户为托管模型配的窗口值才能查到，否则一律回落 8192。
    // 前缀保证与自管 provider id 不会撞键。
    config.context_window_provider =
        Some(crate::catalog::managed_provider_dimension(&entry.taim_platform));
    // 后端给的窗口是权威值：模型标识推断可能与实际能力不符。
    config.context_window = entry
        .taim_context_window
        .and_then(|tokens| usize::try_from(tokens).ok())
        .filter(|tokens| *tokens > 0);
    config.base_url = managed_base_url(gateway_root);
    // 托管路径的 provider key 只存在后端；`api_key` 为空即不调 `bearer_auth`。
    config.api_key = None;
    config.model = entry.id.clone();
    config.http_client = Some(client);
    config.backend_model_ids = catalog.backend_model_ids();
    config.backend_model_id = Some(entry.taim_model_id);
    config
}

/// 只调高层入口；分派、重试、`tool_choice` 回退与 SSE 累积收敛在该入口内部。
pub async fn stream_managed_completion(
    config: AiChatStreamConfig,
    messages: Vec<AiChatMessage>,
    events: tokio::sync::mpsc::UnboundedSender<AiStreamEvent>,
) {
    if !is_managed_config(&config) {
        let _ = events.send(AiStreamEvent::Error(
            "managed stream requires `backend_model_id`; reselect a cloud model".to_string(),
        ));
        return;
    }
    oxideterm_ai::stream_chat_completion(config, messages, events).await
}
