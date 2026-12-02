use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// 后端目录的协议族取值；与 `taim-ai` 的 provider 分派表严格对齐。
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

/// 后端平台值 → 客户端平台级 `provider_type`。
///
/// 后端的 `AiPlatformEnum` 用首字母大写的平台名（`DeepSeek` / `Moonshot` / `Grok`…），
/// 客户端的 `provider_type` 用小写短名（`deepseek` / `kimi` / `xai`…）。两者不是同一套
/// 字符串，必须显式映射。
///
/// **为什么需要这层映射**：协议族（`openai_compatible` / `anthropic` / `gemini`）只决定
/// 用哪种原生协议构造请求，不含厂商级参数差异。客户端的推理档位（`CAPABILITY_ROWS`）与
/// 厂商级参数（`apply_reasoning_options` / `apply_tool_options`）都按**平台级**
/// `provider_type` 判断，只给协议族会让 DeepSeek / Kimi / GLM / Grok 的档位与请求参数全部失准。
pub fn platform_provider_type(taim_platform: &str) -> &'static str {
    match taim_platform {
        "Anthropic" => "anthropic",
        "Gemini" => "gemini",
        "OpenAI" | "AzureOpenAI" => "openai",
        "DeepSeek" => "deepseek",
        // 后端的 Moonshot 就是 KIMI，客户端的 `kimi` 即该平台。
        "Moonshot" => "kimi",
        "ZhiPu" => "glm",
        "Grok" => "xai",
        // 其余平台在客户端侧统一按 OpenAI 兼容处理：协议与厂商级参数都走同一套。
        _ => "openai_compatible",
    }
}

/// 托管路径在用户配置里的 provider 维度前缀。
///
/// 用户的上下文窗口与推理档位都按 `provider -> model` 两级存放，而托管路径没有自管
/// provider id。加前缀是为了让托管维度与自管 provider id（形如 `custom-openai-1756…`）
/// 不可能撞键。
pub use oxideterm_ai::MANAGED_PROVIDER_PREFIX;

/// 托管路径的 provider 维度键：后端平台值加前缀。
pub fn managed_provider_dimension(taim_platform: &str) -> String {
    format!("{MANAGED_PROVIDER_PREFIX}{taim_platform}")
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
    /// 后端给的上下文窗口 token 数。
    ///
    /// 为空表示后端未指定，客户端按模型标识推断；给了就是权威值，
    /// 客户端优先采用，避免推断与模型实际能力不符。
    #[serde(default)]
    pub taim_context_window: Option<u64>,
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

    /// 按 `taim_platform` 分组，组内保持后端返回的顺序。
    ///
    /// 平台是后端给定的权威维度，客户端不按模型标识猜平台，也不做内置排序偏好。
    pub fn platform_groups(&self) -> Vec<BackendPlatformGroup> {
        let mut groups: Vec<BackendPlatformGroup> = Vec::new();
        for entry in &self.entries {
            match groups
                .iter_mut()
                .find(|group| group.platform == entry.taim_platform)
            {
                Some(group) => group.entries.push(entry.clone()),
                None => groups.push(BackendPlatformGroup {
                    platform: entry.taim_platform.clone(),
                    entries: vec![entry.clone()],
                }),
            }
        }
        groups
    }
}

/// 托管路径在模型选择器里的平台分组。
///
/// 选择器把云端模型按平台分组展示，与自管 provider 的分组形态一致，
/// 但 id 是托管维度前缀加平台名：这样选中云端模型时写回的
/// `active_provider_id` 不会与自管 provider id 撞键。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CloudProviderGroup {
    /// 选择器里的 provider id：`taim-cloud:<平台>`。
    pub id: String,
    /// 平台展示名。
    pub name: String,
    /// 平台下的模型：`(模型标识, 展示名)`。
    pub models: Vec<(String, String)>,
}

impl BackendModelCatalog {
    /// 按平台给出模型选择器可直接渲染的分组。
    ///
    /// 平台名直接用后端给的 `taim_platform`：客户端不维护第二份平台名表，
    /// 否则后端新增平台时客户端会把它显示成一个不认识的原始串。
    pub fn cloud_provider_groups(&self) -> Vec<CloudProviderGroup> {
        self.platform_groups()
            .into_iter()
            .map(|group| CloudProviderGroup {
                id: format!("{MANAGED_PROVIDER_PREFIX}{}", group.platform),
                name: group.platform,
                models: group
                    .entries
                    .iter()
                    .map(|entry| (entry.id.clone(), entry.taim_display_name.clone()))
                    .collect(),
            })
            .collect()
    }
}

/// 一个平台下的模型集合；`platform` 是后端给的平台标识。
#[derive(Clone, Debug, PartialEq)]
pub struct BackendPlatformGroup {
    pub platform: String,
    pub entries: Vec<BackendModelEntry>,
}

/// 网关错误码；码值与 `ruoyi-pro` 的 `module/ai/enums/ErrorCodeConstants.java` 逐条对齐，
/// 改一侧必须同步另一侧。
///
/// 错误码与文案映射已下沉到 `oxideterm-ai`：agent 运行记录由该 crate 写入，
/// 脱敏必须发生在写入点上，这里只做转发。
pub use oxideterm_ai::backend_error_code;

/// 已知网关错误码对应的固定文案键；未登记的码由调用方给兜底键。
///
/// 映射表放在 `oxideterm-ai` 侧，因为错误分类属于网关协议的一部分；前端只认键不认后端 `msg`。
pub use oxideterm_ai::backend_error_label;


#[derive(Debug, thiserror::Error)]
pub enum CloudAiError {
    #[error("backend model catalog is invalid: {0}")]
    InvalidCatalog(String),
    #[error("model `{0}` is not in the backend catalog; reselect a cloud model")]
    UnknownModel(String),
    #[error("backend model catalog is unavailable: {0}")]
    CatalogUnavailable(String),
    /// 后端自身错误；`code` 决定文案键，响应里的 `msg` 已被丢弃。
    #[error("backend gateway error {code}")]
    Backend { code: i64 },
}

impl CloudAiError {
    /// 后端自身错误的文案键；其他错误没有固定文案。
    pub fn label(&self) -> Option<&'static str> {
        match self {
            CloudAiError::Backend { code } => Some(
                backend_error_label(*code).unwrap_or(crate::error::GATEWAY_ERROR_FALLBACK_LABEL),
            ),
            _ => None,
        }
    }
}
