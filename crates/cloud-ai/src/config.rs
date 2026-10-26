use oxideterm_ai::{AiChatMessage, AiChatStreamConfig, AiStreamEvent};

use crate::catalog::{BackendModelCatalog, BackendModelEntry, CloudAiError};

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
    config.provider_type = entry.taim_protocol.as_provider_type().to_string();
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
