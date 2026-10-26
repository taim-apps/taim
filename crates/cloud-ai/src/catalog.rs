use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// 后端目录的协议族取值；与 `oxideterm-ai` 的 provider 分派表严格对齐。
/// 不含 `ollama`：本地服务不进托管目录。
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendProtocol {
    OpenaiCompatible,
    Anthropic,
    Gemini,
}

impl BackendProtocol {
    pub fn as_provider_type(&self) -> &'static str {
        // 托管路径的 `provider_type` 直接取目录值，分派走同一批 `stream_*` 函数。
        match self {
            BackendProtocol::OpenaiCompatible => "openai_compatible",
            BackendProtocol::Anthropic => "anthropic",
            BackendProtocol::Gemini => "gemini",
        }
    }

    pub fn from_taim_protocol(value: &str) -> Option<Self> {
        match value {
            "openai_compatible" => Some(BackendProtocol::OpenaiCompatible),
            "anthropic" => Some(BackendProtocol::Anthropic),
            "gemini" => Some(BackendProtocol::Gemini),
            _ => None,
        }
    }
}

/// 后端 `GET /app-api/ai/v1/models` 返回的单行；`id` 是 OpenAI 发现路径的模型标识。
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct BackendModelEntry {
    pub id: String,
    pub owned_by: Option<String>,
    pub taim_model_id: u64,
    pub taim_platform: String,
    pub taim_display_name: String,
    pub taim_protocol: BackendProtocol,
}

/// 模型标识到 `ai_model.id` 的映射表；目录拉取后缓存，发请求前查表。
#[derive(Clone, Debug, Default)]
pub struct BackendModelCatalog {
    entries: Vec<BackendModelEntry>,
    by_model_id: HashMap<String, u64>,
}

impl BackendModelCatalog {
    pub fn from_models_response(body: &serde_json::Value) -> Result<Self, CloudAiError> {
        // 目录是 OpenAI 兼容的 `{"object":"list","data":[...]}` 形态，直接复用发现路径。
        let entries: Vec<BackendModelEntry> = body
            .get("data")
            .ok_or_else(|| CloudAiError::InvalidCatalog("missing `data` array".to_string()))
            .and_then(|data| {
                serde_json::from_value(data.clone())
                    .map_err(|error| CloudAiError::InvalidCatalog(error.to_string()))
            })?;
        Ok(Self::from_entries(entries))
    }

    pub fn from_entries(entries: Vec<BackendModelEntry>) -> Self {
        let by_model_id = entries
            .iter()
            .map(|entry| (entry.id.clone(), entry.taim_model_id))
            .collect();
        Self {
            entries,
            by_model_id,
        }
    }

    pub fn entries(&self) -> &[BackendModelEntry] {
        &self.entries
    }

    pub fn backend_model_id(&self, model: &str) -> Option<u64> {
        self.by_model_id.get(model).copied()
    }

    pub fn backend_model_ids(&self) -> HashMap<String, u64> {
        self.by_model_id.clone()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CloudAiError {
    #[error("backend model catalog is invalid: {0}")]
    InvalidCatalog(String),
    #[error("model `{0}` is not in the backend catalog; reselect a cloud model")]
    UnknownModel(String),
    #[error("backend model catalog is unavailable: {0}")]
    CatalogUnavailable(String),
}
