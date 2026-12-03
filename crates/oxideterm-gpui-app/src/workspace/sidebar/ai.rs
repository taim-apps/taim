use crate::workspace::ai_state::AiPendingChatStream;
use crate::workspace::ai_state::AiWorkspaceVisibility;
use crate::workspace::ime::WorkspaceImeTarget;
use crate::workspace::*;
use gpui::{Context, Window};
use oxideterm_ai::AiExecutedToolResult;
use oxideterm_ai::{
    AiAutocompleteCandidate, AiChatStreamConfig, AiExecutionBackend, AiPolicySafetyMode,
    AiProviderView, AiReferenceMatch, AiStreamEvent, AiToolCall, AiToolUsePolicy,
    ToolSessionId, active_model_selection, infer_ai_cwd,
};
use oxideterm_ai::chat_tools::ai_stream_tool_definitions;
use oxideterm_gpui_ai::state::ai_conversation_reasoning_effort;
use oxideterm_gpui_settings_view::SettingsTab;
use oxideterm_gpui_ui::ai::AiSafetyMode;
use oxideterm_settings::AiActiveBackend;

include!("ai/render.rs");
include!("ai/input.rs");
include!("ai/images.rs");
include!("ai/model_selector.rs");
include!("ai/actions.rs");
include!("ai/helpers.rs");
include!("ai/terminal_inline.rs");

#[cfg(test)]
#[path = "ai/failure_action_tests.rs"]
mod failure_action_tests;
