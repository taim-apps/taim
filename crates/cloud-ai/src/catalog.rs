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
pub const MANAGED_PROVIDER_PREFIX: &str = "taim-cloud:";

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

/// 一个平台下的模型集合；`platform` 是后端给的平台标识。
#[derive(Clone, Debug, PartialEq)]
pub struct BackendPlatformGroup {
    pub platform: String,
    pub entries: Vec<BackendModelEntry>,
}

/// 网关错误码；码值与 `ruoyi-pro` 的 `module/ai/enums/ErrorCodeConstants.java` 逐条对齐，
/// 改一侧必须同步另一侧。
pub mod backend_error_code {
    /// `MODEL_NOT_EXISTS`：模型不存在、协议族与端点不符，或缺少 `taim_model_id`。
    pub const MODEL_NOT_EXISTS: i64 = 1_040_001_000;
    /// `API_KEY_DISABLE`：模型的密钥缺失或已禁用。
    pub const API_KEY_DISABLE: i64 = 1_040_000_001;
    /// `CLOUD_API_KEY_URL_MISSING`：密钥未配置服务地址。
    pub const CLOUD_API_KEY_URL_MISSING: i64 = 1_040_012_000;
    /// `CLOUD_API_KEY_URL_INVALID`：密钥服务地址不合法，已拒绝转发。
    pub const CLOUD_API_KEY_URL_INVALID: i64 = 1_040_012_001;
    /// `CLOUD_UPSTREAM_ERROR`：provider 建连失败或中断。
    pub const CLOUD_UPSTREAM_ERROR: i64 = 1_040_012_002;
    /// `CLOUD_PROVIDER_UNAUTHORIZED`：provider 回 401，由网关封装为后端信封。
    /// 不是会话失效：provider 密钥问题不能引导用户重新登录。
    pub const CLOUD_PROVIDER_UNAUTHORIZED: i64 = 1_040_012_003;
    /// `CLOUD_PROVIDER_FORBIDDEN`：provider 回 403，由网关封装。
    pub const CLOUD_PROVIDER_FORBIDDEN: i64 = 1_040_012_004;
    /// `CLOUD_PROVIDER_RATE_LIMITED`：provider 回 429，由网关封装。
    pub const CLOUD_PROVIDER_RATE_LIMITED: i64 = 1_040_012_005;
    /// `CLOUD_PROVIDER_BAD_REQUEST`：provider 回其它 4xx，由网关封装。
    pub const CLOUD_PROVIDER_BAD_REQUEST: i64 = 1_040_012_006;
    /// `CLOUD_PROVIDER_ERROR`：provider 回 5xx，由网关封装。
    pub const CLOUD_PROVIDER_ERROR: i64 = 1_040_012_007;
    /// `BALANCE_INSUFFICIENT`：任一币种账户的可用余额为 0，请求被拒绝、未转发给 provider。
    pub const BALANCE_INSUFFICIENT: i64 = 1_040_016_003;
    /// `BALANCE_PRICING_RATE_MISSING`：计价币种缺少可用汇率，请求被拒绝、未转发给 provider。
    pub const BALANCE_PRICING_RATE_MISSING: i64 = 1_040_016_004;
    /// `UNAUTHORIZED`：全局错误码（`yudao-framework/yudao-common/.../GlobalErrorCodeConstants.java`）。
    /// 流式路径（对话透传、向量透传）未登录时后端回此码且 HTTP 状态仍是 200。
    /// 目录端点已免登录，不会再回此码。
    pub const UNAUTHORIZED: i64 = 401;
}

/// 已知网关错误码对应的固定文案键；未登记的码由调用方给兜底键。
///
/// 映射表放在 `cloud-ai` 侧，因为错误分类属于网关协议的一部分；前端只认键不认后端 `msg`。
pub fn backend_error_label(code: i64) -> Option<&'static str> {
    match code {
        backend_error_code::MODEL_NOT_EXISTS => Some("settings_view.ai.cloud_model_not_found"),
        backend_error_code::API_KEY_DISABLE => Some("settings_view.ai.cloud_api_key_disabled"),
        backend_error_code::CLOUD_API_KEY_URL_MISSING => {
            Some("settings_view.ai.cloud_api_key_url_missing")
        }
        backend_error_code::CLOUD_API_KEY_URL_INVALID => {
            Some("settings_view.ai.cloud_api_key_url_invalid")
        }
        backend_error_code::CLOUD_UPSTREAM_ERROR => Some("settings_view.ai.cloud_upstream_error"),
        // provider 失败由网关封装为后端信封：只展示固定文案，不引导登录。
        // provider 的 401 是 provider 侧密钥问题，与用户会话无关。
        backend_error_code::CLOUD_PROVIDER_UNAUTHORIZED => {
            Some("settings_view.ai.cloud_provider_unauthorized")
        }
        backend_error_code::CLOUD_PROVIDER_FORBIDDEN => {
            Some("settings_view.ai.cloud_provider_forbidden")
        }
        backend_error_code::CLOUD_PROVIDER_RATE_LIMITED => {
            Some("settings_view.ai.cloud_provider_rate_limited")
        }
        backend_error_code::CLOUD_PROVIDER_BAD_REQUEST => {
            Some("settings_view.ai.cloud_provider_bad_request")
        }
        backend_error_code::CLOUD_PROVIDER_ERROR => {
            Some("settings_view.ai.cloud_provider_error")
        }
        // 余额不足的文案要指向充值动作：被拒绝的只是当次请求，会话没有被终结。
        backend_error_code::BALANCE_INSUFFICIENT => {
            Some("settings_view.ai.cloud_balance_insufficient")
        }
        backend_error_code::BALANCE_PRICING_RATE_MISSING => {
            Some("settings_view.ai.cloud_balance_rate_missing")
        }
        // 未登录是流式路径的会话失效：透传与向量透传未登录时后端回全局 401
        // 且 HTTP 状态仍是 200。目录端点已免登录，不会再回此码。
        backend_error_code::UNAUTHORIZED => Some("settings_view.ai.cloud_not_logged_in"),
        _ => None,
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
