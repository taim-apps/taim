// Copyright (C) 2026 OxideTerm contributors.
// SPDX-License-Identifier: GPL-3.0-only

//! 流式错误的类别判定与文案映射。
//!
//! 识别层已经把「这次失败是不是会话失效」判定出来了，产出的是一个错误串：
//! 托管路径是 `cloud_gateway:<code>`，自管路径是固定标记。这两条消费路径
//! （终端内联面板、摘要压缩、检查点、终端 Git）此前各自处置这个错误串，口径不一致：
//! 有的换成通用文案、有的压成布尔值、有的原文透传，导致会话失效既看不到真实原因，
//! 也等不到登录引导。
//!
//! 本模块把口径收在一处：
//! - **判定**在错误类别被消费之前完成，未登录与余额不足是两个独立判定；
//! - **文案**只映射到固定文案键，provider 原文与后端 `msg` 不得直达界面；
//! - **引导**只有工作区层能发起，实体层只负责把事实带过去。

use super::*;

/// 流式失败的类别。
///
/// 分类只依据错误串本身：错误串里保留着错误码时才有余额与未登录的判定，
/// 固定标记只能映射到「AI 侧失败」这一档。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum AiFailureCategory {
    /// 会话失效：会话没建立起来，唯一能推进的动作是登录。
    NotLoggedIn,
    /// 余额不足：被拒绝的只是当次请求，用户充值后可在同一会话继续。
    BalanceInsufficient,
    /// 已知失败类别：映射到固定文案键。
    Known(&'static str),
    /// 未知失败：只显示兜底文案，provider 原文不得直达界面。
    Unknown,
}

/// 失败类别对应的引导动作。
///
/// 引导只能由工作区的统一入口发起，实体层不决定动作，只上报事实。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) enum AiFailureAction {
    /// 引导登录。
    SignIn,
    /// 引导充值。
    TopUp,
    /// 无引导动作，只显示文案。
    None,
}

/// 一条失败在界面上呈现的结果。
///
/// 文案键与引导动作在这里一次算定：判定必须在文案映射之前完成，否则
/// 「未登录」这个事实就只剩下一句文案，再也驱动不了登录引导。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workspace) struct AiFailureOutcome {
    /// 界面显示的文案键。
    pub(in crate::workspace) label_key: &'static str,
    /// 该失败触发的引导动作。
    pub(in crate::workspace) action: AiFailureAction,
}

/// 未识别错误时使用的兜底文案键。
///
/// 兜底文案是本地固定文案，绝不是 provider 原文：provider 的错误可能含响应体、
/// 进程路径或请求元数据，直接显示等于泄露。
const UNKNOWN_FAILURE_LABEL: &str = "settings_view.ai.acp_agent_error_unknown";

impl AiFailureCategory {
    /// 错误串属于哪一类。
    ///
    /// 未登录与余额不足必须先于文案映射判定：它们决定的是引导动作而不是文案，
    /// 一旦先映射成文案，事实就没了。两者互不吞掉——未登录引导登录，余额不足引导充值，
    /// 混用会让没有账号的用户看到充值入口。
    pub(in crate::workspace) fn classify(error: &str) -> Self {
        if cloud_ai::is_not_logged_in(error) {
            return Self::NotLoggedIn;
        }
        if cloud_ai::is_balance_insufficient(error) {
            return Self::BalanceInsufficient;
        }
        match cloud_ai::gateway_error_label(error) {
            Some(label) => Self::Known(label),
            None => match oxideterm_ai::stream_error_label(error) {
                Some(label) => Self::Known(label),
                None => Self::Unknown,
            },
        }
    }

    /// 该类别对应的文案键。
    pub(in crate::workspace) fn label_key(self) -> &'static str {
        match self {
            Self::NotLoggedIn => "settings_view.ai.cloud_not_logged_in",
            Self::BalanceInsufficient => "settings_view.ai.cloud_balance_insufficient",
            Self::Known(label) => label,
            Self::Unknown => UNKNOWN_FAILURE_LABEL,
        }
    }

    /// 该类别对应的引导动作。
    pub(in crate::workspace) fn action(self) -> AiFailureAction {
        match self {
            Self::NotLoggedIn => AiFailureAction::SignIn,
            Self::BalanceInsufficient => AiFailureAction::TopUp,
            Self::Known(_) | Self::Unknown => AiFailureAction::None,
        }
    }
}

/// 判定一条失败的呈现结果：文案键与引导动作。
///
/// 判定与文案映射在同一次计算里完成，但顺序固定：先定类别，再定文案与动作。
/// 未登录与余额不足是独立判定，互不吞掉——未登录引导登录，余额不足引导充值，
/// 混用会让没有账号的用户看到充值入口，而那笔交易根本没有归属的账号。
///
/// `unknown_label` 是该路径自己的兜底文案键：各条路径的兜底语义不同
/// （例如 Git 路径要说「生成提交信息失败」），但兜底一律是本地固定文案，
/// 不接受 provider 原文。
pub(in crate::workspace) fn ai_failure_outcome(
    error: &str,
    unknown_label: &'static str,
) -> AiFailureOutcome {
    let category = AiFailureCategory::classify(error);
    let label_key = match category {
        AiFailureCategory::Unknown => unknown_label,
        other => other.label_key(),
    };
    AiFailureOutcome {
        label_key,
        action: category.action(),
    }
}

/// 失败摘要里允许出现的文本。
///
/// 摘要（agent 运行记录）直接显示在界面上，既没有本地化的机会，也不经过投递层的
/// 脱敏，因此只有两种文本可以进去：本地固定标记与文案键。托管网关 token 是协议
/// 细节，provider 原文可能含响应体与凭据，两者都不得出现在摘要里。
///
/// 文案键而不是现成文案：摘要在渲染时才本地化，存文案会固定成一种语言。
/// 只用于失败摘要：成功时的摘要是模型回复本身，不是错误文本。
pub(in crate::workspace) fn ai_failure_summary_text(content: &str) -> &str {
    if cloud_ai::is_gateway_error(content) {
        return match AiFailureCategory::classify(content) {
            AiFailureCategory::NotLoggedIn => "settings_view.ai.cloud_not_logged_in",
            AiFailureCategory::BalanceInsufficient => "settings_view.ai.cloud_balance_insufficient",
            _ => "settings_view.ai.cloud_gateway_error",
        };
    }
    // 已有的固定标记保持不变，它们各自有对应的本地化文案。
    if oxideterm_ai::stream_error_label(content).is_some() {
        return content;
    }
    "settings_view.ai.acp_agent_error_unknown"
}

/// 摘要里存放的文案键。
///
/// 失败摘要在写入时只放文案键（见 `ai_failure_summary_text`），渲染时才知道
/// 当前语言。这里把键还原出来；不是键的文本是模型回复本身，原样显示。
pub(in crate::workspace) fn ai_failure_summary_label_key(summary: &str) -> Option<&'static str> {
    match summary {
        "settings_view.ai.cloud_not_logged_in" => Some("settings_view.ai.cloud_not_logged_in"),
        "settings_view.ai.cloud_balance_insufficient" => {
            Some("settings_view.ai.cloud_balance_insufficient")
        }
        "settings_view.ai.cloud_gateway_error" => Some("settings_view.ai.cloud_gateway_error"),
        "settings_view.ai.acp_agent_error_unknown" => {
            Some("settings_view.ai.acp_agent_error_unknown")
        }
        _ => None,
    }
}

impl WorkspaceApp {
    /// 发起失败对应的引导动作。
    ///
    /// 引导只能由工作区的统一入口发起：各条消费路径只负责把「会话失效」这个事实
    /// 接上来，不自行弹窗、不自行清理跨账号状态——清理与去重、冷却都在统一入口里。
    pub(in crate::workspace) fn apply_ai_failure_action(
        &mut self,
        outcome: AiFailureOutcome,
        cx: &mut Context<Self>,
    ) {
        match outcome.action {
            AiFailureAction::SignIn => {
                // 未登录引导登录：会话没建立起来，请求根本发不出去，
                // 唯一能推进的动作是登录。
                self.handle_session_expired(
                    crate::workspace::sign_in_prompt::SignInPromptReason::CloudModel,
                    cx,
                );
            }
            AiFailureAction::TopUp => {
                // 余额不足引导充值：被拒绝的只是当次请求，充值后可在同一会话继续。
                self.prompt_top_up_for_insufficient_balance(cx);
            }
            AiFailureAction::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_not_logged_in_keeps_its_category_and_sign_in_action() {
        let error = "cloud_gateway:401";
        let category = AiFailureCategory::classify(error);
        assert_eq!(category, AiFailureCategory::NotLoggedIn);
        assert_eq!(category.label_key(), "settings_view.ai.cloud_not_logged_in");
        assert_eq!(category.action(), AiFailureAction::SignIn);
    }

    #[test]
    fn not_logged_in_is_not_swallowed_by_the_balance_judgement() {
        // 两个判定独立：未登录引导登录，余额不足引导充值。
        // 混用会让没有账号的用户看到充值入口，而那笔交易根本没有归属的账号。
        assert_ne!(
            AiFailureCategory::classify("cloud_gateway:401"),
            AiFailureCategory::BalanceInsufficient
        );
        assert_eq!(
            AiFailureCategory::classify("cloud_gateway:1040016003").action(),
            AiFailureAction::TopUp
        );
    }

    #[test]
    fn unknown_provider_text_never_becomes_a_visible_label() {
        // provider 原文没有类别，只能落到兜底文案。
        let category = AiFailureCategory::classify("rate limit exceeded: sk-secret-value");
        assert_eq!(category, AiFailureCategory::Unknown);
        assert_eq!(category.label_key(), UNKNOWN_FAILURE_LABEL);
        assert_eq!(category.action(), AiFailureAction::None);
    }

    #[test]
    fn known_transport_marker_keeps_its_fixed_label() {
        let category = AiFailureCategory::classify("agent_compaction_failed");
        assert_eq!(
            category,
            AiFailureCategory::Known("settings_view.ai.agent_compaction_failed")
        );
        assert_eq!(category.action(), AiFailureAction::None);
    }

    #[test]
    fn known_gateway_code_maps_to_its_fixed_label() {
        let category = AiFailureCategory::classify("cloud_gateway:1040001000");
        assert_eq!(
            category,
            AiFailureCategory::Known("settings_view.ai.cloud_model_not_found")
        );
        assert_eq!(category.action(), AiFailureAction::None);
    }

    #[test]
    fn a_managed_not_logged_in_error_drives_the_sign_in_action_on_every_path() {
        // 四条路径共用这一套判定：未登录必须产生登录引导动作，
        // 否则用户在那些界面上永远等不到引导。
        for unknown_label in [
            "settings_view.ai.acp_agent_error_unknown",
            "terminal.git.ai_commit_failed",
        ] {
            let outcome = ai_failure_outcome("cloud_gateway:401", unknown_label);
            assert_eq!(outcome.label_key, "settings_view.ai.cloud_not_logged_in");
            assert_eq!(
                outcome.action,
                AiFailureAction::SignIn,
                "未登录必须发起登录引导：{unknown_label}"
            );
        }
    }

    #[test]
    fn an_unknown_provider_error_is_never_shown_as_provider_text() {
        // provider 原文含敏感片段时，不能出现在界面上。
        let secret = "sk-live-abcdef0123456789";
        let provider_error = format!("upstream rejected request: {secret}");
        let outcome = ai_failure_outcome(&provider_error, "terminal.git.ai_commit_failed");
        assert_eq!(outcome.label_key, "terminal.git.ai_commit_failed");
        assert!(
            !outcome.label_key.contains(secret),
            "provider 原文不得成为可见文案"
        );
        assert_eq!(outcome.action, AiFailureAction::None);
    }

    #[test]
    fn a_gateway_token_never_reaches_the_agent_summary() {
        // 摘要没有本地化机会，也不经过投递层脱敏，托管 token 不能直接进去。
        // 存的是文案键而不是现成文案：渲染时才知道当前语言。
        assert_eq!(
            ai_failure_summary_text("cloud_gateway:401"),
            "settings_view.ai.cloud_not_logged_in"
        );
        assert_eq!(
            ai_failure_summary_text("cloud_gateway:1040016003"),
            "settings_view.ai.cloud_balance_insufficient"
        );
        assert_eq!(
            ai_failure_summary_text("cloud_gateway:1040001000"),
            "settings_view.ai.cloud_gateway_error"
        );
    }

    #[test]
    fn a_provider_error_never_reaches_the_agent_summary() {
        // provider 原文可能含响应体与凭据，失败摘要只放文案键。
        assert_eq!(
            ai_failure_summary_text("upstream rejected: sk-live-0123456789"),
            "settings_view.ai.acp_agent_error_unknown"
        );
    }

    #[test]
    fn a_fixed_transport_marker_keeps_its_own_label_in_the_summary() {
        // 固定标记各自有对应的本地化文案，不能被换成通用文案键。
        assert_eq!(
            ai_failure_summary_text("agent_compaction_failed"),
            "agent_compaction_failed"
        );
    }

    #[test]
    fn a_summary_label_key_is_recognized_for_rendering() {
        assert_eq!(
            ai_failure_summary_label_key("settings_view.ai.cloud_not_logged_in"),
            Some("settings_view.ai.cloud_not_logged_in")
        );
        assert_eq!(ai_failure_summary_label_key("agent_compaction_failed"), None);
    }
}
