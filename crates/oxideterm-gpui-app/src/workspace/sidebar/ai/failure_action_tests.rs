//! 主对话面板的失败引导：流式失败必须驱动工作区的统一引导入口。
//!
//! 终端内联面板、摘要压缩等路径都会把失败类别接到引导动作上，主对话面板是
//! 用户最常看到的那条路径，它原先只映射文案——「未登录」这个事实只剩一句提示，
//! 再也驱动不了登录引导。
//!
//! 类别到动作的映射由 `oxideterm_ai::ai_failure_outcome` 判定，那一层已有自己的
//! 用例；这里要证明的是工作区这一侧的接线：每种失败类别接到对应的引导入口。

use crate::workspace::sign_in_prompt::{SignInPromptReason, SignInPromptState};
use crate::workspace::test_support::install_test_runtime;
use crate::workspace::{SettingsStore, WorkspaceApp, default_settings_path};
use gpui::{AppContext, Entity};

/// 建一个空的工作区实体：引导动作只依赖工作区自身的状态，不需要对话内容。
fn workspace_entity(
    cx: &mut gpui::TestAppContext,
) -> (Entity<WorkspaceApp>, &mut gpui::VisualTestContext) {
    install_test_runtime();
    let settings_path = default_settings_path();
    let mut settings = SettingsStore::load_from_path(settings_path).unwrap();
    settings.settings_mut().ssh_config.auto_load_hosts = false;
    settings.settings_mut().onboarding_completed = true;
    settings.save().unwrap();
    cx.executor().allow_parking();
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| WorkspaceApp::new(window, cx, None, None).unwrap());
        crate::workspace::window_shell::WorkspaceWindowShell::new(workspace, window, cx)
    });
    let workspace = shell.read_with(cx, |shell, _| shell.session_entity());
    (workspace, cx)
}

/// 未登录必须发起登录引导。
///
/// 拦截的具体错误：主对话面板只把错误映射成文案，不发起引导动作——用户在
/// 主对话面板里看到「未登录」却等不到登录弹窗，而终端内联面板上的同一类失败
/// 能正常弹窗，两条路径的口径因此不一致。
///
/// 断言落在工作区的引导状态上：未登录必须把引导打开，且原因是对话续接。
#[gpui::test]
fn a_not_logged_in_stream_failure_opens_the_sign_in_prompt(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx) = workspace_entity(cx);

    workspace.update(cx, |workspace, cx| {
        workspace.apply_ai_failure_action(
            oxideterm_ai::ai_failure_outcome(
                "cloud_gateway:401",
                "settings_view.ai.acp_agent_error_unknown",
            ),
            cx,
        );

        assert_eq!(
            workspace.sign_in_prompt,
            SignInPromptState::AwaitingSignIn(SignInPromptReason::CloudModel),
            "未登录必须发起登录引导"
        );
    });
}

/// 余额不足不得走登录引导。
///
/// 拦截的具体错误：余额不足被接到登录引导上——用户被引去登录，而那笔交易
/// 根本没有归属的账号，登录后依然无法继续；该走的是充值。
///
/// 断言：登录引导没有被打开。充值入口在非 App Store 构建下没有内购能力，
/// 因此这里断言的是「没有走到登录引导」这一侧，而不是付费墙。
#[gpui::test]
fn a_balance_insufficient_stream_failure_does_not_open_the_sign_in_prompt(
    cx: &mut gpui::TestAppContext,
) {
    let (workspace, cx) = workspace_entity(cx);

    workspace.update(cx, |workspace, cx| {
        workspace.apply_ai_failure_action(
            oxideterm_ai::ai_failure_outcome(
                "cloud_gateway:1040016003",
                "settings_view.ai.acp_agent_error_unknown",
            ),
            cx,
        );

        assert_eq!(
            workspace.sign_in_prompt,
            SignInPromptState::Closed,
            "余额不足不得发起登录引导：没有归属账号时登录解决不了问题"
        );
    });
}

/// 未知失败不得发起任何引导。
///
/// 拦截的具体错误：provider 原文被归到某一类失败而弹出引导，用户被引去登录
/// 或充值，而真正的原因（provider 侧错误）完全没变。
///
/// 断言：登录引导没有被打开。
#[gpui::test]
fn an_unknown_stream_failure_opens_no_prompt(cx: &mut gpui::TestAppContext) {
    let (workspace, cx) = workspace_entity(cx);

    workspace.update(cx, |workspace, cx| {
        workspace.apply_ai_failure_action(
            oxideterm_ai::ai_failure_outcome(
                "upstream rejected: sk-live-0123456789",
                "settings_view.ai.acp_agent_error_unknown",
            ),
            cx,
        );

        assert_eq!(
            workspace.sign_in_prompt,
            SignInPromptState::Closed,
            "未知失败不得发起任何引导"
        );
    });
}
