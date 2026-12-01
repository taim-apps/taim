// Copyright (C) 2026 Taim contributors.
// SPDX-License-Identifier: GPL-3.0-only

//! 工作区侧的 AI 失败引导入口。
//!
//! 类别判定与文案映射在 `oxideterm-ai`（见 `oxideterm_ai::ai_failure_outcome`）：
//! 那条错误串会跨越工作区边界流到多个消费点，判定必须只有一处口径。
//! 本模块只保留工作区独有的那一半——发起登录或充值引导。

use oxideterm_ai::{AiFailureAction, AiFailureOutcome};

use super::*;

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
                    None,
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
