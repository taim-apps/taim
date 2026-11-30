// Copyright (C) 2026 Taim contributors.
// SPDX-License-Identifier: GPL-3.0-only

//! 托管网关错误码与文案键映射。
//!
//! 托管路径把后端自身错误编码成 `cloud_gateway:<code>` 文本（见
//! [`crate::streaming::managed::MANAGED_ERROR_PREFIX`]）。这个文本会一路流到
//! agent 运行记录里，而 provider 的错误原文可能含响应体与凭据，因此写入
//! 运行记录之前必须先换成固定文案键。
//!
//! 映射表放在本 crate 而不是 `cloud-ai`：agent 运行记录由 `oxideterm-ai` 写入，
//! 脱敏必须发生在写入点上；若把映射留在 `cloud-ai`，`oxideterm-ai` 就得反向
//! 依赖 `cloud-ai`，而 `cloud-ai` 已依赖本 crate，会形成循环。
//!
//! 码值与 `ruoyi-pro` 的 `module/ai/enums/ErrorCodeConstants.java` 逐条对齐，
//! 改一侧必须同步另一侧。

/// 网关错误码。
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

/// 从托管错误串里取回后端错误码。
///
/// 托管错误串形如 `cloud_gateway:<code>`，只含错误码，既不含 provider 响应体
/// 也不含凭据，因此可以被识别并放行到界面。
pub fn gateway_error_code(error: &str) -> Option<i64> {
    error
        .strip_prefix(crate::streaming::managed::MANAGED_ERROR_PREFIX)?
        .trim()
        .parse::<i64>()
        .ok()
}

/// 错误串是否是可识别的托管网关错误。
///
/// 投递层只放行「已知类别」的错误串，其余一律换成通用失败标记，避免 provider 原文
/// 进入界面与持久化。托管网关错误必须在这里被认出来：它只由错误码组成，既不含
/// provider 的响应体，也不含凭据，放行它不会泄露任何敏感内容；而一旦被替换成通用
/// 标记，`cloud_gateway:401` 就再也到不了界面，未登录的登录引导也就永远不会触发。
pub fn is_gateway_error(error: &str) -> bool {
    gateway_error_code(error).is_some()
}

/// 托管错误是否是「余额不足」。
///
/// 后端把「从没发放过余额」与「余额已用尽」都归到这个码：两者的可用余额口径
/// 都是 0，客户端无法从错误码区分，而引导动作（充值）对两者一致，因此不需要区分。
pub fn is_balance_insufficient(error: &str) -> bool {
    gateway_error_code(error) == Some(backend_error_code::BALANCE_INSUFFICIENT)
}

/// 托管错误是否是「未登录」。
///
/// 后端的未登录是全局 401（`GlobalErrorCodeConstants.UNAUTHORIZED`），HTTP 状态仍是 200。
/// 它必须与余额不足分开：余额不足引导充值，未登录引导登录——混为一谈会让未登录用户
/// 看到充值入口，而那笔交易根本没有归属的账号。
pub fn is_not_logged_in(error: &str) -> bool {
    gateway_error_code(error) == Some(backend_error_code::UNAUTHORIZED)
}

/// 失败文本写入持久化记录前应替换成的文案键。
///
/// 托管网关错误走固定文案键；自管路径的既有固定标记原样保留（各自有对应
/// 本地化文案）；其余一律兜底，provider 原文不得直达界面与持久化。
pub fn failure_summary_text(content: &str) -> &str {
    if gateway_error_code(content).is_some() {
        return match backend_error_label(gateway_error_code(content).unwrap_or_default()) {
            Some(label) => label,
            None => "settings_view.ai.cloud_gateway_error",
        };
    }
    // 已有的固定标记保持不变，它们各自有对应的本地化文案。
    if crate::stream_error_label(content).is_some() {
        return content;
    }
    "settings_view.ai.acp_agent_error_unknown"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_gateway_error_maps_to_a_fixed_label() {
        assert_eq!(
            failure_summary_text("cloud_gateway:401"),
            "settings_view.ai.cloud_not_logged_in"
        );
        assert_eq!(
            failure_summary_text("cloud_gateway:1040016003"),
            "settings_view.ai.cloud_balance_insufficient"
        );
    }

    #[test]
    fn unknown_gateway_code_falls_back_to_the_generic_gateway_label() {
        assert_eq!(
            failure_summary_text("cloud_gateway:999999999"),
            "settings_view.ai.cloud_gateway_error"
        );
    }

    #[test]
    fn provider_text_never_reaches_the_summary() {
        assert_eq!(
            failure_summary_text("upstream rejected: sk-live-0123456789"),
            "settings_view.ai.acp_agent_error_unknown"
        );
    }
}
