use crate::workspace::ai_state::AiPendingChatStream;
use crate::workspace::ai_state::AiWorkspaceVisibility;
use crate::workspace::ime::WorkspaceImeTarget;
use crate::workspace::*;
use gpui::{Context, Window};
use oxideterm_ai::AiExecutedToolResult;
use oxideterm_ai::{
    AiAutocompleteCandidate, AiChatStreamConfig, AiExecutionBackend, AiPolicySafetyMode,
    AiProviderView, AiReasoningLevel, AiReferenceMatch, AiStreamEvent, AiToolCall, AiToolUsePolicy,
    ToolSessionId, active_model_selection, active_provider_view, ai_conversation_turn_count,
    infer_ai_cwd, model_reasoning_capability, provider_views as ai_provider_views,
};
use oxideterm_ai::chat_tools::ai_stream_tool_definitions;
use oxideterm_gpui_ai::state::ai_conversation_reasoning_effort;
use oxideterm_gpui_settings_view::SettingsTab;
use oxideterm_gpui_ui::ai::AiSafetyMode;
use oxideterm_gpui_ui::ai::{
    AiModelSelectorProviderState, ai_model_selector_model_row, ai_model_selector_models_panel,
    ai_model_selector_no_provider_button, ai_model_selector_provider_message,
};
use oxideterm_settings::{AiActiveBackend, AiThinkingStyle};
use oxideterm_settings_model::AiSettingsPage;

include!("ai/render.rs");
include!("ai/input.rs");
include!("ai/images.rs");
include!("ai/model_selector.rs");
include!("ai/actions.rs");
include!("ai/helpers.rs");
include!("ai/terminal_inline.rs");
