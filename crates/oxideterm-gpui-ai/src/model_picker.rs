pub mod host;
use std::{collections::HashMap, rc::Rc};

use gpui::{
    AnyElement, App, Context, CursorStyle, Div, Entity, MouseButton, MouseDownEvent,
    MouseMoveEvent, Render, Rgba, Window, div, prelude::*, px, rgb, rgba, svg,
};
use oxideterm_ai::{
    AcpSessionConfigOption, AiProviderView, ModelSelectorProviderProbe, active_provider_view,
    model_selector_display_name, model_selector_truncated_label,
    model_selector_visible_provider_groups,
    provider_chat_requires_key as ai_provider_chat_requires_key,
    resolve_model_selector_provider_probe,
};
use oxideterm_gpui_ui::{
    ai::*,
    icons::LucideIcon,
    select::{
        BrowserFocusOrigin, OverlayAnchor, SelectAnchorId, browser_focus_visible,
        select_anchor_probe,
    },
    text_input::{TextInputAnchor, TextInputAnchorId, text_caret, text_input_anchor_probe},
};
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;

use crate::state::{
    AiAcpSessionState, AiModelSelectorScope, AiWorkspaceEntity, ai_acp_session_state,
};
use controller::ai_model_selector_provider_hidden;

#[derive(Default)]
pub struct AiModelPickerStatus {
    pub has_key: bool,
    /// Key 状态是否已有确定结果。
    ///
    /// 钥匙串查询是异步的，未完成时 `has_key` 恒为 `false`；只有探测完成后
    /// 才能把「没有 Key」当作结论，否则会把已配置的 provider 短暂藏掉。
    pub key_status_known: bool,
    pub online: bool,
    pub acp_fallback_label: Option<String>,
    pub acp_discovery_pending: bool,
    pub acp_options: Option<Vec<AcpSessionConfigOption>>,
}

/// 选择器里的一个云端平台分组。
///
/// 云端模型不进自管 provider 列表：它们的凭据在服务端，本机没有 API Key，
/// 也没有 `base_url` 可探测。分成独立的一组后，选择器可以按平台展示目录
/// 里的模型，而不必给自管 provider 的形态硬套一个假的来源。
///
/// `id` 是托管维度键（平台名加前缀），与自管 provider id 不可能撞键，
/// 因此选中云端模型写回 `active_provider_id` 时不会覆盖自管的选中态。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AiCloudModelGroup {
    /// 托管维度键，同时也是选择器里的 provider id。
    pub id: String,
    /// 平台展示名。
    pub name: String,
    /// 平台下的模型：`(模型标识, 展示名)`。
    ///
    /// 标识是发请求用的，展示名是给人看的；两者不一定相同
    /// （目录里 `id` 是 `gpt-4o`，展示名是 `GPT-4o`）。
    pub models: Vec<(String, String)>,
}

pub struct AiModelPickerFrame {
    pub tokens: ThemeTokens,
    pub i18n: I18n,
    pub providers: Vec<AiProviderView>,
    /// 云端平台分组；目录未到手时为空。
    pub cloud_groups: Vec<AiCloudModelGroup>,
    pub status: HashMap<String, AiModelPickerStatus>,
    pub active_provider: Option<String>,
    pub active_model: Option<String>,
    pub acp_active: bool,
    pub active_acp_agent_id: Option<String>,
    pub marked: Option<String>,
    pub search_anchor: TextInputAnchorId,
    pub caret_visible: bool,
}

pub enum AiModelPickerRequest {
    Toggle(AiModelSelectorScope),
    Settings { close: bool },
    ManageAcp(bool),
    SearchPointer(MouseDownEvent),
    SearchDrag(MouseMoveEvent),
    Refresh(AiProviderView),
    Discover(String),
    Select(String, String),
    SelectAcpModel(String, String, String),
    SelectAcpConfig(String, String, String),
    SelectAcpMode(String, String),
}

#[derive(Clone)]
pub struct AiModelPickerBindings {
    pub frame: Rc<dyn Fn(&App) -> Option<AiModelPickerFrame>>,
    pub request: Rc<dyn Fn(AiModelPickerRequest, &mut Window, &mut App)>,
    pub anchor: Rc<dyn Fn(OverlayAnchor, &mut Window, &mut App)>,
    pub text_anchor: Rc<dyn Fn(TextInputAnchor, &mut Window, &mut App)>,
}

pub enum AiModelPickerPart {
    Trigger(AiModelSelectorScope, SelectAnchorId),
    Menu,
}

pub struct AiModelPickerView {
    state: Entity<AiWorkspaceEntity>,
    bindings: AiModelPickerBindings,
    part: AiModelPickerPart,
    frame: Option<AiModelPickerFrame>,
}

pub struct AiModelPickerViews {
    pub sidebar: Entity<AiModelPickerView>,
    pub inline: Entity<AiModelPickerView>,
    pub menu: Entity<AiModelPickerView>,
}

impl AiModelPickerView {
    pub fn new(
        state: Entity<AiWorkspaceEntity>,
        bindings: AiModelPickerBindings,
        part: AiModelPickerPart,
    ) -> Self {
        Self {
            state,
            bindings,
            part,
            frame: None,
        }
    }

    fn display(&self) -> &AiModelPickerFrame {
        self.frame
            .as_ref()
            .expect("model picker must have a display frame")
    }

    fn ai_model_selector_status(&self, provider: &AiProviderView) -> Option<&AiModelPickerStatus> {
        self.display().status.get(&provider.id)
    }

    fn ai_model_selector_has_key(&self, provider: &AiProviderView, _: &App) -> bool {
        self.ai_model_selector_status(provider)
            .is_some_and(|status| status.has_key)
    }

    fn ai_model_selector_provider_is_online(&self, provider: &AiProviderView, _: &App) -> bool {
        self.display()
            .status
            .get(&provider.id)
            .is_some_and(|status| status.online)
    }

    fn ai_active_model_selector_provider_id(&self) -> Option<String> {
        self.display().active_provider.clone()
    }

    /// 当前选中的云端模型的展示名。
    ///
    /// 只有选中的 provider 确实是云端平台分组时才返回：自管 provider 的
    /// 模型标识按既有约定取末段显示，不能走这条路径。
    fn active_cloud_model_label(&self) -> Option<String> {
        let provider_id = self.display().active_provider.as_deref()?;
        if !oxideterm_ai::is_managed_cloud_provider_id(provider_id) {
            return None;
        }
        let model_id = self.display().active_model.as_deref()?;
        self.display()
            .cloud_groups
            .iter()
            .find(|group| group.id == provider_id)
            .and_then(|group| {
                group
                    .models
                    .iter()
                    .find(|(id, _)| id == model_id)
                    .map(|(_, label)| label.clone())
            })
    }

    fn active_ai_acp_session_state(&self, agent_id: &str, cx: &App) -> Option<AiAcpSessionState> {
        ai_acp_session_state(
            self.state
                .read(cx)
                .conversation_state()
                .active_conversation()?,
        )
        .filter(|state| state.agent_id == agent_id)
    }

    fn ai_acp_agent_model_fallback_label(&self, agent_id: &str, _: &App) -> String {
        self.display()
            .status
            .get(&ai_acp_provider_id(agent_id))
            .and_then(|status| status.acp_fallback_label.clone())
            .unwrap_or_else(|| {
                self.display()
                    .i18n
                    .t("ai.model_selector.agent_model_unavailable")
            })
    }

    fn ai_acp_model_options_for_agent(
        &self,
        agent_id: &str,
        _: &App,
    ) -> Option<Vec<AcpSessionConfigOption>> {
        self.display()
            .status
            .get(&ai_acp_provider_id(agent_id))
            .and_then(|status| status.acp_options.clone())
    }

    fn ai_acp_model_discovery_is_pending(&self, agent_id: &str, _: &App) -> bool {
        self.display()
            .status
            .get(&ai_acp_provider_id(agent_id))
            .is_some_and(|status| status.acp_discovery_pending)
    }

    fn render_animated_chevron(
        &self,
        id: impl Into<gpui::ElementId>,
        expanded: bool,
        size: f32,
        color: Rgba,
    ) -> AnyElement {
        oxideterm_gpui_ui::motion::animated_chevron(
            &self.display().tokens,
            id,
            svg()
                .path(LucideIcon::ChevronRight.path())
                .size(px(size))
                .text_color(color),
            expanded,
        )
        .into_any_element()
    }
}

impl Render for AiModelPickerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame = (self.bindings.frame)(cx);
        if self.frame.is_none() {
            return div().into_any_element();
        }
        match self.part {
            AiModelPickerPart::Trigger(scope, anchor) => {
                self.render_ai_model_selector(scope, anchor, cx)
            }
            AiModelPickerPart::Menu => {
                self.render_ai_model_selector_dropdown(&self.display().providers, cx)
            }
        }
    }
}

fn render_lucide_icon(icon: LucideIcon, size: f32, color: Rgba) -> AnyElement {
    svg()
        .path(icon.path())
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

include!("model_picker/trigger.rs");
include!("model_picker/list.rs");
include!("model_picker/models.rs");

mod controller;
pub use controller::AiPickerSelection;
pub use controller::{
    active_model_picker_provider, ai_acp_agent_id_from_provider_id, ai_acp_provider_id,
};

impl AiModelPickerFrame {
    pub fn from_state(
        ai: &AiWorkspaceEntity,
        settings: &oxideterm_settings::AiSettings,
        tokens: ThemeTokens,
        i18n: I18n,
        marked: Option<String>,
        search_anchor: TextInputAnchorId,
        caret_visible: bool,
        plugin_available: impl Fn(&str) -> bool,
    ) -> Self {
        let providers = ai.picker_providers(settings, &i18n);
        let status = providers
            .iter()
            .map(|provider| {
                (
                    provider.id.clone(),
                    ai.picker_status(provider, settings, &i18n, &plugin_available),
                )
            })
            .collect();
        // 云端分组来自托管目录：目录未到手时没有分组可选，用户看到的
        // 就是空列表而不是一个失败的占位。
        let cloud_groups = ai
            .backend_catalog()
            .map(|catalog| {
                catalog
                    .cloud_provider_groups()
                    .into_iter()
                    .map(|group| AiCloudModelGroup {
                        id: group.id,
                        name: group.name,
                        models: group.models,
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            tokens,
            i18n,
            providers,
            cloud_groups,
            status,
            active_provider: active_model_picker_provider(settings),
            active_model: settings.active_model.clone(),
            acp_active: settings.active_backend == oxideterm_settings::AiActiveBackend::Acp,
            active_acp_agent_id: settings.active_acp_agent_id.clone(),
            marked,
            search_anchor,
            caret_visible,
        }
    }
}

impl AiModelPickerViews {
    pub fn mount(
        state: &Entity<AiWorkspaceEntity>,
        bindings: AiModelPickerBindings,
        cx: &mut App,
    ) -> Self {
        let mut mount = |part| {
            gpui::AppContext::new(cx, |_| {
                AiModelPickerView::new(state.clone(), bindings.clone(), part)
            })
        };
        Self {
            sidebar: mount(AiModelPickerPart::Trigger(
                AiModelSelectorScope::Sidebar,
                SelectAnchorId::AiModelSelector,
            )),
            inline: mount(AiModelPickerPart::Trigger(
                AiModelSelectorScope::TerminalInline,
                SelectAnchorId::AiInlineModelSelector,
            )),
            menu: mount(AiModelPickerPart::Menu),
        }
    }
}
