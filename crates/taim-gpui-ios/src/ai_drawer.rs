//! 移动端 AI 抽屉：紧凑布局是底部抽屉，常规布局是右侧面板。
//!
//! 会话、流式回复、模型选择与凭据全部复用 `oxideterm-gpui-ai` 的现有实体，
//! 本模块只负责呈现、焦点与终端上下文采样，不另建提示词拼装。

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Render, SharedString, Styled, Subscription, Window, div, prelude::*,
    px, rgb, rgba,
};
use oxideterm_ai::{
    AiProviderView, AiStreamEvent, active_model_selection, active_provider_view,
    provider_chat_requires_key, provider_view, tool_loop::AiStreamDeliveryEvent,
};
use oxideterm_gpui_ai::{
    background::{AiBackgroundTaskEntity, AiBackgroundTaskFrame, AiBackgroundTaskView},
    conversation::{AiConversationController, AiConversationPrompt, AiProviderSendPlan, AiMemoryScope},
    model_picker::{
        AiModelPickerBindings, AiModelPickerFrame, AiModelPickerRequest, AiModelPickerStatus,
        AiModelPickerViews,
    },
    sidebar::{
        AiChatHeaderFrame, AiChatHeaderRequest, AiChatHeaderView,
        transcript::{
            AiAssistantSidebarView, AiComposerFrame, AiOverlayFrame, AiRenameFrame,
            AiSidebarChildren, AiSidebarLayer, AiSidebarLayerKind, AiTranscriptFrame,
            AiTranscriptRequest, PortableTranscriptBindings,
        },
    },
    state::{
        AiChatConfirmKeyAction, AiChatConfirmOwnerKind, AiModelSelectorScope, AiPendingChatStream,
        AiWorkspaceEntity, AiWorkspaceEvent, ai_now_ms, conversation_queue::AiDraftContext,
        conversation_queue::AiDraftSubmission, skills::AiSkillCatalog,
    },
    stream::{AiChatWindowDelivery},
};
use oxideterm_gpui_editor::line_edit::{FieldEvent, LineField};
use oxideterm_gpui_settings_view::surface::PortableSettingsSurface;
use oxideterm_gpui_ui::{
    icons::LucideIcon,
    select::{OverlayAnchor, SelectAnchorId},
    text_input::TextInputAnchorId,
};
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;

use crate::{layout::LayoutMode, navigation::MIN_TOUCH_TARGET};

/// 终端上下文采样上限：与桌面侧上下文预算同一量级，超出部分由采样函数裁剪。
pub(crate) const TERMINAL_CONTEXT_BUDGET: usize = 8_000;

/// 一轮发送的来源，与桌面端的草稿 / 重试 / 编辑三种入口对应。
#[derive(Clone, Copy)]
enum Turn {
    Draft,
    Retry,
    Edit,
}

type Anchors = Rc<RefCell<HashMap<SelectAnchorId, OverlayAnchor>>>;

pub struct MobileAiDrawer {
    state: Entity<AiWorkspaceEntity>,
    sidebar: Entity<AiAssistantSidebarView>,
    models: AiModelPickerViews,
    conversations: AiConversationController<String, ()>,
    composer: Entity<LineField>,
    edit: Entity<LineField>,
    rename: Entity<LineField>,
    skills: AiSkillCatalog,
    settings: Entity<PortableSettingsSurface>,
    tokens: ThemeTokens,
    i18n: I18n,
    focus: FocusHandle,
    /// 打开抽屉前持有焦点的元素；关闭时还回去。
    previous_focus: Option<FocusHandle>,
    open: bool,
    /// 终端上下文采样由根视图提供：抽屉不持有会话，也不推断连接存活状态。
    terminal_context: Rc<dyn Fn(&App) -> Option<String>>,
    /// 最近一次发送被拦下的原因；成功发送或关闭时清空。
    notice: Option<String>,
    /// 清空对话/删除消息系统确认已呈现标记：与既有待决状态机对应，只弹一次。
    confirm_presented: bool,
    _composer_events: Subscription,
    _edit_events: Subscription,
    _rename_events: Subscription,
    _state_observer: Subscription,
    _stream: Subscription,
}

impl MobileAiDrawer {
    pub fn new(
        settings: Entity<PortableSettingsSurface>,
        runtime: Arc<tokio::runtime::Runtime>,
        tokens: ThemeTokens,
        i18n: I18n,
        terminal_context: Rc<dyn Fn(&App) -> Option<String>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| {
            AiWorkspaceEntity::new(runtime.clone(), oxideterm_ai::AiProviderKeyStore::new(), cx)
        });
        let skills = AiSkillCatalog::discover(Default::default());
        let authority = cx.new(|_| oxideterm_ai::AiRuntimeAuthority::<String>::new());
        let acp = cx.new(|cx| {
            oxideterm_gpui_ai::acp::AcpWorkspaceEntity::<()>::new(runtime.clone(), |_| {}, cx)
        });
        let background = cx.new(|cx| AiBackgroundTaskEntity::new(runtime.clone(), cx));
        let conversations =
            AiConversationController::new(state.clone(), authority, acp, background.clone());

        let placeholder = i18n.t("ai.input.placeholder");
        let composer = cx.new(|cx| LineField::new(tokens, placeholder, true, cx));
        let edit = cx.new(|cx| LineField::new(tokens, String::new(), true, cx));
        let rename = cx.new(|cx| LineField::new(tokens, String::new(), true, cx));

        // 输入框只负责文本与组字；草稿同步到会话实体，提交 / 取消交给同一处处理。
        let composer_events = cx.subscribe(&composer, |drawer, field, event: &FieldEvent, cx| {
            match event {
                FieldEvent::Changed => {
                    let text = field.read(cx).text().to_owned();
                    drawer.state.update(cx, |ai, cx| {
                        ai.set_chat_draft(text);
                        ai.focus_chat_input();
                        cx.notify();
                    });
                }
                FieldEvent::Submit => drawer.start_turn(Turn::Draft, cx),
                FieldEvent::Cancel => drawer.dismiss(cx),
            }
        });
        let edit_events = cx.subscribe(&edit, |drawer, field, event: &FieldEvent, cx| {
            match event {
                FieldEvent::Changed => {
                    let text = field.read(cx).text().to_owned();
                    let end = drawer
                        .state
                        .read(cx)
                        .chat_ui()
                        .editing_message_draft
                        .encode_utf16()
                        .count();
                    drawer
                        .state
                        .update(cx, |ai, _| ai.replace_message_edit(Some(0..end), &text));
                }
                FieldEvent::Submit => drawer.start_turn(Turn::Edit, cx),
                FieldEvent::Cancel => drawer.state.update(cx, |ai, cx| ai.cancel_message_edit(cx)),
            }
        });
        let rename_events = cx.subscribe(&rename, |drawer, field, event: &FieldEvent, cx| {
            match event {
                FieldEvent::Changed => {
                    let text = field.read(cx).text().to_owned();
                    let end = drawer
                        .state
                        .read(cx)
                        .chat_ui()
                        .renaming_conversation_draft
                        .encode_utf16()
                        .count();
                    drawer
                        .state
                        .update(cx, |ai, _| ai.replace_conversation_rename(Some(0..end), &text));
                }
                FieldEvent::Submit => {
                    drawer
                        .state
                        .update(cx, |ai, cx| ai.save_conversation_rename(cx));
                }
                FieldEvent::Cancel => {
                    drawer.state.update(cx, |ai, _| ai.clear_conversation_rename())
                }
            }
        });

        // 外部改动（提交后清空、引用注入、切换会话）回写输入框；内容相同不回写，避免覆盖用户输入。
        let state_observer = cx.observe(&state, |drawer, state, cx| {
            let (draft, editing, editing_draft, renaming, rename_draft) = {
                let ai = state.read(cx);
                let chat = ai.chat_ui();
                (
                    chat.draft.clone(),
                    chat.editing_message_id.is_some(),
                    chat.editing_message_draft.clone(),
                    chat.renaming_conversation_id.is_some(),
                    chat.renaming_conversation_draft.clone(),
                )
            };
            if drawer.composer.read(cx).text() != draft {
                drawer.composer.update(cx, |field, cx| field.reset(&draft, false, cx));
            }
            if editing && drawer.edit.read(cx).text() != editing_draft {
                drawer.edit.update(cx, |field, cx| field.reset(&editing_draft, false, cx));
            }
            if renaming && drawer.rename.read(cx).text() != rename_draft {
                drawer.rename.update(cx, |field, cx| field.reset(&rename_draft, false, cx));
            }
            cx.notify();
        });

        // 流式事件由会话实体投递：取走窗口请求并逐条应用到消息，结束时收尾生成代。
        let stream = cx.subscribe(&state, |_, state, event: &AiWorkspaceEvent, cx| {
            if !matches!(event, AiWorkspaceEvent::ChatStreamDeliveryReady) {
                return;
            }
            state.update(cx, |ai, cx| {
                while let Some((ticket, delivery)) = ai.take_chat_window_request(cx) {
                    if let AiChatWindowDelivery::Host(delivery) = delivery
                        && let AiStreamDeliveryEvent::Stream(event) = delivery.event
                    {
                        let finished =
                            matches!(event, AiStreamEvent::Done | AiStreamEvent::Error(_));
                        let safe_error = match &event {
                            AiStreamEvent::Error(reason) => Some(reason.clone()),
                            _ => None,
                        };
                        ai.apply_stream_event_state(
                            delivery.generation,
                            &delivery.conversation_id,
                            &delivery.assistant_id,
                            event,
                            safe_error,
                        );
                        if finished {
                            ai.complete_chat_stream(delivery.generation);
                            ai.set_conversation_loading(&delivery.conversation_id, false);
                        }
                    }
                    ai.acknowledge_chat_window_request(ticket, cx);
                    cx.notify();
                }
            });
        });

        let anchors: Anchors = Rc::new(RefCell::new(HashMap::new()));
        // 移动端抽屉内不带浮层定位：锚点只记录，不做二次刷新。
        let anchor = Rc::new(move |anchor: OverlayAnchor, _: &mut Window, _: &mut App| {
            anchors.borrow_mut().insert(anchor.id.clone(), anchor);
        });

        let picker_owner = cx.weak_entity();
        let picker_request_owner = picker_owner.clone();
        let picker_anchor = anchor.clone();
        let models = AiModelPickerViews::mount(
            &state,
            AiModelPickerBindings {
                frame: Rc::new(move |cx: &App| {
                    let drawer = picker_owner.upgrade()?;
                    drawer.read(cx).picker_frame(cx)
                }),
                request: Rc::new(move |request, _window, cx| {
                    let _ = picker_request_owner
                        .update(cx, |drawer, cx| drawer.model_request(request, cx));
                }),
                anchor: picker_anchor,
                text_anchor: Rc::new(|_, _, _| {}),
            },
            cx,
        );
        let model_trigger = models.sidebar.clone();

        let header_frame_owner = cx.weak_entity();
        let header_request_owner = cx.weak_entity();
        let header_anchor = anchor.clone();
        let header = cx.new(|_| {
            AiChatHeaderView::new(
                state.clone(),
                Rc::new(move |cx| {
                    let drawer = header_frame_owner.upgrade()?.read(cx);
                    Some(AiChatHeaderFrame {
                        tokens: drawer.tokens,
                        i18n: drawer.i18n.clone(),
                        background: rgb(drawer.tokens.ui.bg_panel),
                        font: SharedString::from(drawer.tokens.metrics.font_family),
                    })
                }),
                Rc::new(move |request, _window, cx| {
                    let _ = header_request_owner.update(cx, |drawer, cx| match request {
                        AiChatHeaderRequest::NewConversation => {
                            drawer.state.update(cx, |ai, cx| {
                                ai.create_sidebar_conversation(None, cx);
                            });
                        }
                        AiChatHeaderRequest::OpenPopover(popover, open) => {
                            drawer.state.update(cx, |ai, cx| {
                                ai.set_chat_popover_open(popover, open);
                                cx.notify();
                            });
                        }
                    });
                }),
                header_anchor,
            )
        });

        let background_owner = cx.weak_entity();
        let background_view = cx.new(|cx| {
            let initial = AiBackgroundTaskFrame {
                tokens,
                i18n: i18n.clone(),
                background: rgb(tokens.ui.bg_panel),
            };
            AiBackgroundTaskView::new(
                state.clone(),
                background.clone(),
                Rc::new(move |cx| {
                    let drawer = background_owner.upgrade()?.read(cx);
                    Some(AiBackgroundTaskFrame {
                        tokens: drawer.tokens,
                        i18n: drawer.i18n.clone(),
                        background: rgb(drawer.tokens.ui.bg_panel),
                    })
                }),
                initial,
                cx,
            )
        });

        let history_path = oxideterm_settings::default_settings_path()
            .parent()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("chat_history.redb");
        let transcript_frame_owner = cx.weak_entity();
        let transcript_request_owner = cx.weak_entity();
        let transcript_anchor = anchor.clone();
        let edit_view = edit.clone();
        let composer_view = composer.clone();
        let sidebar = cx.new(|cx| {
            AiAssistantSidebarView::with_bindings(
                state.clone(),
                edit_view,
                AiSidebarChildren {
                    header,
                    background: background_view,
                    model_trigger,
                    composer: composer_view.into(),
                },
                PortableTranscriptBindings {
                    initialize: Rc::new(move |ai, _, cx| {
                        if !ai.history_ready() {
                            ai.initialize_history(history_path.clone(), cx);
                        }
                    }),
                    image_bytes: Rc::new(|_, _, _| Box::pin(async { None })),
                    frame: Rc::new(move |cx| {
                        let drawer = transcript_frame_owner.upgrade()?.read(cx);
                        Some(drawer.transcript_frame(cx))
                    }),
                    request: Rc::new(move |request, window, cx| {
                        let _ = transcript_request_owner.update(cx, |drawer, cx| {
                            drawer.transcript_request(request, window, cx)
                        });
                    }),
                    file_preview: Rc::new(|_, _| None),
                    markdown_actions: Default::default(),
                    select_anchor: transcript_anchor,
                    text_anchor: Rc::new(|_, _, _| {}),
                },
                tokens,
                i18n.clone(),
                cx,
            )
        });

        Self {
            state,
            sidebar,
            models,
            conversations,
            composer,
            edit,
            rename,
            skills,
            settings,
            tokens,
            i18n,
            focus: cx.focus_handle(),
            previous_focus: None,
            open: false,
            terminal_context,
            notice: None,
            confirm_presented: false,
            _composer_events: composer_events,
            _edit_events: edit_events,
            _rename_events: rename_events,
            _state_observer: state_observer,
            _stream: stream,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(
        &mut self,
        previous: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.previous_focus = previous;
        self.open = true;
        let focus = self.composer.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        self.notice = None;
        if let Some(previous) = self.previous_focus.take() {
            window.focus(&previous, cx);
        }
        cx.notify();
    }

    /// 没有窗口时的关闭路径：输入框自身取消组字时使用，焦点由下一次交互重新指定。
    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        self.notice = None;
        cx.notify();
    }

    pub fn set_environment(&mut self, tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    /// 发送一轮：草稿走会话队列，重试与编辑复用同一份流式配置。
    fn start_turn(&mut self, turn: Turn, cx: &mut Context<Self>) {
        let settings = self.settings.read(cx).settings(cx).ai.clone();
        let i18n = self.i18n.clone();
        if !settings.enabled || !self.state.read(cx).history_ready() {
            return;
        }
        if matches!(turn, Turn::Draft) && self.state.read(cx).chat_ui().draft.trim().is_empty() {
            return;
        }
        let config = match self.state.read(cx).resolve_ai_stream_config(
            false,
            &settings,
            &i18n,
            false,
            None,
            AiMemoryScope {
                user: None,
                project: None,
                host: None,
            },
        ) {
            Ok(config) => config,
            Err(error) => {
                self.notice(error, cx);
                return;
            }
        };
        let context = AiDraftContext {
            terminal: (self.terminal_context)(cx),
            sidebar: None,
            references: None,
        };
        let pending = if matches!(turn, Turn::Draft) {
            let submission = self
                .state
                .update(cx, |ai, cx| ai.prepare_draft_submission(&settings, &i18n, cx));
            match submission {
                AiDraftSubmission::Prepare(draft) => {
                    let skills = settings.skills.enabled.then_some(&self.skills);
                    self.state.update(cx, |ai, cx| {
                        ai.enqueue_submitted_draft(draft, context, None, config, skills, cx)
                    })
                }
                AiDraftSubmission::Warning(key) => {
                    self.notice(i18n.t(key), cx);
                    return;
                }
                AiDraftSubmission::Ignore | AiDraftSubmission::Answered => return,
                // 压缩走独立的摘要流程；移动端首版不在此自动展开，草稿保留。
                AiDraftSubmission::Compact => return,
            }
        } else {
            let now = ai_now_ms();
            self.state.update(cx, |ai, cx| match turn {
                Turn::Draft => None,
                Turn::Retry => {
                    let id = ai.conversation_state().active_conversation_id.clone()?;
                    let id = ai.truncate_conversation_after_last_user(&id, now)?;
                    Some(AiPendingChatStream {
                        launch_id: None,
                        conversation_id: id,
                        config,
                        request_content: None,
                        task_system_prompt: None,
                        rag_system_prompt: None,
                    })
                }
                Turn::Edit => {
                    let (message_id, content) = ai.editable_message_draft()?;
                    let request_content = Some(content.clone());
                    let conversation_id =
                        ai.commit_message_edit(&message_id, content, &config, cx)?;
                    ai.clear_message_edit();
                    Some(AiPendingChatStream {
                        launch_id: None,
                        conversation_id,
                        config,
                        request_content,
                        task_system_prompt: None,
                        rag_system_prompt: None,
                    })
                }
            })
        };
        let Some(pending) = pending else {
            return;
        };
        self.notice = None;
        let plan = {
            let state = self.state.read(cx);
            AiConversationPrompt {
                state,
                settings: &settings,
                settings_updated_at: 0,
                skills: &self.skills,
            }
            .plan_provider_turn(pending, false)
        };
        match plan {
            Some(AiProviderSendPlan::Launch(turn)) => {
                let services = self.state.read(cx).model_backend_services(&settings, None);
                self.conversations.launch_provider_turn(
                    *turn,
                    services,
                    oxideterm_ai::agent::DEFAULT_AGENT_CONCURRENCY,
                    |value| value,
                    cx,
                );
            }
            Some(AiProviderSendPlan::Compact(_)) | None => {}
        }
    }

    fn notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.notice = Some(message);
        cx.notify();
    }

    fn model_request(&mut self, request: AiModelPickerRequest, cx: &mut Context<Self>) {
        match request {
            AiModelPickerRequest::Toggle(scope) => {
                let _ = scope;
                // iOS 用两级串行系统选择器接管模型切换：先选提供方，选定后再选该提供方模型；
                // 系统选择器未接受呈现时不打开 GPUI 菜单，用户可再次点击入口重试。
                #[cfg(target_os = "ios")]
                self.present_provider_picker(cx);
                #[cfg(not(target_os = "ios"))]
                self.state.update(cx, |ai, cx| {
                    let open = !ai.model_selector_is_open(scope);
                    ai.set_model_selector_open(scope, open);
                    cx.notify();
                });
            }
            AiModelPickerRequest::Select(provider_id, model_id) => {
                self.settings.update(cx, |surface, cx| {
                    surface.edit_preferences(cx, |prefs| {
                        prefs.ai.active_provider_id = Some(provider_id);
                        prefs.ai.active_model = Some(model_id);
                    });
                });
                self.state.update(cx, |ai, cx| {
                    ai.set_model_selector_open(AiModelSelectorScope::Sidebar, false);
                    cx.notify();
                });
            }
            AiModelPickerRequest::Settings { close } => {
                if close {
                    self.state.update(cx, |ai, cx| {
                        ai.set_model_selector_open(AiModelSelectorScope::Sidebar, false);
                        cx.notify();
                    });
                }
            }
            _ => {}
        }
    }

    /// 第一级：提供方扁平系统选择器；选中回写由根分发转入 `present_model_picker`。
    #[cfg(target_os = "ios")]
    fn present_provider_picker(&mut self, cx: &mut Context<Self>) {
        let Some(frame) = self.picker_frame(cx) else {
            return;
        };
        if frame.providers.is_empty() {
            self.notice("ai.model_selector.no_provider".to_string(), cx);
            return;
        }
        let selected = frame
            .active_provider
            .as_deref()
            .and_then(|active| frame.providers.iter().position(|p| p.id == active));
        let options = frame
            .providers
            .iter()
            .map(|provider| gpui_ios::SystemOption {
                id: format!("ai-provider:{}", provider.id),
                label: provider.name.clone(),
            })
            .collect();
        gpui_ios::present_option_picker(
            self.i18n.t("ai.model_selector.manage_providers"),
            options,
            selected,
            self.i18n.t("common.actions.cancel"),
            self.i18n.t("common.actions.confirm"),
            None,
        );
    }

    /// 第二级：给定提供方的模型扁平系统选择器；模型 id 与名称同串，选中后直写活动模型。
    #[cfg(target_os = "ios")]
    pub fn present_model_picker(&mut self, provider_id: &str, cx: &mut Context<Self>) {
        let Some(frame) = self.picker_frame(cx) else {
            return;
        };
        let Some(provider) = frame.providers.iter().find(|p| p.id == provider_id) else {
            return;
        };
        if provider.models.is_empty() {
            return;
        }
        let selected = frame
            .active_provider
            .as_deref()
            .filter(|active| *active == provider_id)
            .and_then(|_| frame.active_model.as_deref())
            .and_then(|active| provider.models.iter().position(|m| m == active));
        let options = provider
            .models
            .iter()
            .map(|model| gpui_ios::SystemOption {
                id: format!("ai-model:{}:{}", provider.id, model),
                label: model.clone(),
            })
            .collect();
        gpui_ios::present_option_picker(
            provider.name.clone(),
            options,
            selected,
            self.i18n.t("common.actions.cancel"),
            self.i18n.t("common.actions.confirm"),
            None,
        );
    }

    /// 第二级选择回写：解析 `ai-model:<provider_id>:<model>` 后由根分发同步调用，
    /// 与 GPUI 模型菜单的 Select 走同一活动提供方/模型写回。
    #[cfg(target_os = "ios")]
    pub fn apply_system_model(&mut self, value: &str, cx: &mut Context<Self>) {
        let Some(rest) = value.strip_prefix("ai-model:") else {
            return;
        };
        let Some((provider_id, model_id)) = rest.split_once(':') else {
            return;
        };
        self.model_request(
            AiModelPickerRequest::Select(provider_id.to_string(), model_id.to_string()),
            cx,
        );
    }

    /// 清空对话/删除消息确认：系统弹层接管确认语义，确认后仍走既有 begin_chat_confirm_exit。
    pub fn handle_system_confirm(&mut self, value: &str, cx: &mut Context<Self>) {
        if value == "confirm" {
            self.confirm_chat(true, cx);
        } else {
            self.cancel_system_confirm(cx);
        }
    }

    pub fn cancel_system_confirm(&mut self, cx: &mut Context<Self>) {
        // 统一 Dismissed 分发会到达所有页面：本页没有待决确认时直接返回，
        // 不走 confirm_chat(false)，避免误触发确认退出状态机。
        if !self.confirm_presented
            && self.state.read(cx).chat_confirm_owner_snapshot().is_none()
        {
            return;
        }
        self.confirm_presented = false;
        self.confirm_chat(false, cx);
    }

    fn present_confirm_if_needed(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "ios")]
        {
            let Some(owner) = self.state.read(cx).chat_confirm_owner_snapshot() else {
                self.confirm_presented = false;
                return;
            };
            if self.confirm_presented {
                return;
            }
            let (title, message, confirm_label) = match owner.kind {
                AiChatConfirmOwnerKind::ClearAll => (
                    self.i18n.t("ai.chat.clear_all"),
                    self.i18n.t("ai.chat.clear_all_confirm"),
                    self.i18n.t("ai.chat.clear_all"),
                ),
                AiChatConfirmOwnerKind::DeleteMessage => (
                    self.i18n.t("ai.message.delete"),
                    self.i18n.t("ai.message.delete_confirm"),
                    self.i18n.t("ai.message.delete"),
                ),
            };
            self.confirm_presented = gpui_ios::present_action_sheet(
                Some(title),
                Some(message),
                vec![gpui_ios::SystemAction {
                    id: "confirm".to_string(),
                    label: confirm_label,
                    destructive: true,
                }],
                Some(self.i18n.t("common.actions.cancel")),
                None,
            );
        }
    }

    fn picker_frame(&self, cx: &App) -> Option<AiModelPickerFrame> {
        let ai = &self.settings.read(cx).settings(cx).ai;
        let providers: Vec<AiProviderView> = ai.providers.iter().filter_map(provider_view).collect();
        let selected = active_provider_view(&providers, ai.active_provider_id.as_deref());
        let active_provider = selected.map(|provider| provider.id.clone());
        let active_model = selected.and_then(|provider| {
            active_model_selection(ai.active_model.as_deref())
                .or_else(|| provider.models.first().cloned())
        });
        let status = providers
            .iter()
            .map(|provider| {
                let has_key = !provider_chat_requires_key(&provider.provider_type)
                    || provider.provider_type == "lmstudio"
                    || self.settings.read(cx).has_provider_api_key(&provider.id, cx);
                (
                    provider.id.clone(),
                    AiModelPickerStatus {
                        has_key,
                        // 移动端没有独立的异步探测窗口，直接以钥匙串查询结果为准。
                        key_status_known: true,
                        ..Default::default()
                    },
                )
            })
            .collect();
        Some(AiModelPickerFrame {
            tokens: self.tokens,
            i18n: self.i18n.clone(),
            providers,
            cloud_groups: Vec::new(),
            status,
            active_provider,
            active_model,
            acp_active: false,
            active_acp_agent_id: None,
            marked: None,
            search_anchor: TextInputAnchorId(3),
            caret_visible: true,
        })
    }

    fn transcript_frame(&self, cx: &App) -> AiTranscriptFrame {
        let ai = self.state.read(cx);
        let chat = ai.chat_ui();
        let settings = self.settings.read(cx).settings(cx);
        AiTranscriptFrame {
            can_insert_command: false,
            overlay: AiOverlayFrame {
                rename: AiRenameFrame {
                    field: Some(self.rename.clone().into()),
                    anchor: TextInputAnchorId(4),
                    viewport: Default::default(),
                    marked: None,
                    selected_range: None,
                    active_offset: None,
                    caret_visible: true,
                },
                reasoning: None,
                breakdown: None,
                confirm_focus: None,
            },
            composer: AiComposerFrame {
                enabled: settings.ai.enabled,
                model_selected: true,
                images_allowed: chat.images.is_empty(),
                backend: settings.ai.active_backend,
                context_counts: None,
                terminal_context: (self.terminal_context)(cx).is_some(),
                split_context: false,
                ide_context: false,
                sftp_context: false,
                tools: (false, 0),
                reasoning: None,
                auth_methods: None,
            },
            tokens: self.tokens,
            i18n: self.i18n.clone(),
            font: SharedString::from(self.tokens.metrics.font_family),
            mono_font: SharedString::from(self.tokens.metrics.markdown_code_font_family),
            panel_background: rgb(self.tokens.ui.bg_panel),
            divider: rgb(self.tokens.ui.divider),
            window_background: false,
            thinking_style: Default::default(),
            thinking_default_expanded: false,
            agent_models: Vec::new(),
            markdown: Default::default(),
            selectable_text: Rc::new(|fragment| div().child(fragment.text).into_any_element()),
        }
    }

    fn transcript_request(
        &mut self,
        request: AiTranscriptRequest,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        match request {
            AiTranscriptRequest::Send => self.start_turn(Turn::Draft, cx),
            AiTranscriptRequest::Stop => {
                self.state.update(cx, |ai, cx| {
                    ai.cancel_chat_stream();
                    cx.notify();
                });
            }
            AiTranscriptRequest::Regenerate => self.start_turn(Turn::Retry, cx),
            AiTranscriptRequest::SaveEdit => self.start_turn(Turn::Edit, cx),
            AiTranscriptRequest::CancelEdit => {
                self.state.update(cx, |ai, cx| ai.cancel_message_edit(cx));
            }
            AiTranscriptRequest::EditMessage(id) => {
                self.state
                    .update(cx, |ai, cx| ai.load_message_edit(id, |_| {}, cx));
                if let Some(window) = window {
                    let focus = self.edit.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                }
            }
            AiTranscriptRequest::NewConversation => {
                self.state.update(cx, |ai, cx| {
                    ai.create_sidebar_conversation(None, cx);
                });
            }
            AiTranscriptRequest::ClosePopovers => {
                self.state.update(cx, |ai, cx| {
                    ai.close_chat_popovers();
                    ai.dismiss_model_selector();
                    cx.notify();
                });
            }
            AiTranscriptRequest::FocusComposer => {
                if let Some(window) = window {
                    let focus = self.composer.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                }
                self.state.update(cx, |ai, cx| {
                    ai.focus_chat_input();
                    cx.notify();
                });
            }
            AiTranscriptRequest::FollowUp(text) => {
                self.state.update(cx, |ai, _| ai.set_chat_draft(text));
                self.start_turn(Turn::Draft, cx);
            }
            AiTranscriptRequest::BeginRename(id, title) => {
                self.state.update(cx, |ai, cx| {
                    ai.begin_conversation_rename(id, title.clone());
                    cx.notify();
                });
                self.rename.update(cx, |field, cx| field.reset(&title, true, cx));
                if let Some(window) = window {
                    let focus = self.rename.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                }
            }
            AiTranscriptRequest::SaveRename => {
                self.state.update(cx, |ai, cx| ai.save_conversation_rename(cx));
            }
            AiTranscriptRequest::DeleteConversation(id) => {
                self.state.update(cx, |ai, cx| {
                    ai.cancel_chat_stream_for(&id);
                    ai.delete_conversation(&id);
                    ai.persist_chat_state();
                    cx.notify();
                });
            }
            AiTranscriptRequest::ConfirmClearAll(confirmed)
            | AiTranscriptRequest::ConfirmDeleteMessage(confirmed) => {
                self.confirm_chat(confirmed, cx);
            }
            AiTranscriptRequest::QueueAction(conversation, id, action) => {
                let _ = self.state.update(cx, |ai, cx| {
                    ai.apply_ai_queue_action(&conversation, &id, action, cx)
                });
            }
            _ => {}
        }
    }

    /// 确认弹层与桌面端同一状态机：只延时收尾动画，不复制一份确认逻辑。
    fn confirm_chat(&mut self, confirmed: bool, cx: &mut Context<Self>) {
        self.state.update(cx, |ai, cx| {
            let delay = Duration::from_millis(120);
            match ai.begin_chat_confirm_exit(confirmed, delay, cx).1 {
                Some(oxideterm_gpui_ai::state::AiChatConfirmEffect::DeleteMessage {
                    message_id,
                }) => ai.delete_ai_message(&message_id, cx),
                Some(oxideterm_gpui_ai::state::AiChatConfirmEffect::ClearAll) => {
                    ai.cancel_chat_stream();
                    ai.reset_conversation_lists_after_clear();
                    ai.clear_conversations();
                    ai.clear_chat_expansions();
                    ai.reset_chat_for_new_conversation();
                    ai.close_chat_popovers();
                    ai.dismiss_model_selector();
                    ai.persist_chat_state();
                    cx.notify();
                }
                None => {}
            }
        });
    }

    /// 抽屉根部的按键：确认弹层优先，其次 Esc 关闭模型菜单或抽屉；
    /// 文本编辑与输入法组字由 `LineField` 自己处理。
    fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.state.read(cx).chat_confirm_owner_snapshot().is_some() {
            let action = self.state.update(cx, |ai, cx| {
                ai.handle_chat_confirm_key(
                    &event.keystroke.key,
                    event.keystroke.modifiers.shift,
                    event.keystroke.modifiers.platform || event.keystroke.modifiers.control,
                    cx,
                )
            });
            match action {
                Some(AiChatConfirmKeyAction::Cancel) => self.confirm_chat(false, cx),
                Some(AiChatConfirmKeyAction::Confirm) => self.confirm_chat(true, cx),
                _ => {}
            }
            return true;
        }
        if event.keystroke.key != "escape" {
            return false;
        }
        if self
            .state
            .read(cx)
            .model_selector_is_open(AiModelSelectorScope::Sidebar)
        {
            self.state.update(cx, |ai, cx| {
                ai.set_model_selector_open(AiModelSelectorScope::Sidebar, false);
                cx.notify();
            });
            return true;
        }
        if self.state.read(cx).chat_ui().renaming_conversation_id.is_some() {
            self.state
                .update(cx, |ai, _| ai.clear_conversation_rename());
            return true;
        }
        self.close(window, cx);
        true
    }

    fn sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        layout: LayoutMode,
    ) -> AnyElement {
        let tokens = self.tokens;
        let model_open = self
            .state
            .read(cx)
            .model_selector_is_open(AiModelSelectorScope::Sidebar);
        self.present_confirm_if_needed(cx);
        let native_confirm = self.confirm_presented;
        let confirm = self.state.read(cx).chat_confirm_owner_snapshot().and_then(|owner| {
            // iOS 系统确认已接管时不再叠加 GPUI 确认层；未接管（如桥接未接受）仍走 GPUI 兜底。
            if native_confirm {
                return None;
            }
            let kind = match owner.kind {
                AiChatConfirmOwnerKind::ClearAll => AiSidebarLayerKind::ClearAllConfirm,
                AiChatConfirmOwnerKind::DeleteMessage => AiSidebarLayerKind::DeleteMessageConfirm,
            };
            Some(AiSidebarLayer::new(&self.sidebar, kind).into_any_element())
        });
        let menu = self.models.menu.clone().into_any_element();
        let composer = self.composer.clone().into_any_element();
        let notice = self.notice.clone();

        let handle = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px(px(16.0))
            .py(px(10.0))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .justify_center()
                    .child(div().w(px(40.0)).h(px(4.0)).rounded_full().bg(rgb(tokens.ui.divider))),
            )
            .child(
                div()
                    .id("mobile-ai-drawer-close")
                    .flex_none()
                    .min_w(px(MIN_TOUCH_TARGET))
                    .min_h(px(MIN_TOUCH_TARGET))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|drawer, _: &gpui::ClickEvent, window, cx| {
                        drawer.close(window, cx)
                    }))
                    .child(
                        gpui::svg()
                            .path(LucideIcon::X.path())
                            .size(px(20.0))
                            .text_color(rgb(tokens.ui.text_muted)),
                    ),
            );
        let body = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(self.sidebar.clone())
            .when(model_open, |el| el.child(div().max_h(px(280.0)).child(menu)))
            .children(confirm);
        let insets = window.insets();
        let ime = f32::from(insets.ime.bottom);
        let safe = f32::from(insets.safe_area.bottom);
        let panel = div()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(tokens.ui.bg_panel))
            .border_color(rgb(tokens.ui.divider))
            .pb(px(if ime > 0.0 { ime } else { safe }))
            .child(handle)
            .child(body)
            .when_some(notice, |panel, notice| {
                panel.child(
                    div()
                        .flex_none()
                        .px(px(16.0))
                        .pb(px(6.0))
                        .text_size(px(13.0))
                        .text_color(rgb(tokens.ui.warning))
                        .child(notice),
                )
            })
            .child(div().flex_none().px(px(12.0)).pb(px(8.0)).child(composer));
        let backdrop = div()
            .absolute()
            .inset_0()
            .bg(rgba(0x00000080))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|drawer, _: &gpui::MouseDownEvent, window, cx| {
                    drawer.close(window, cx)
                }),
            );
        match layout {
            LayoutMode::Compact => div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .justify_end()
                .child(backdrop)
                .child(
                    panel
                        .w_full()
                        .max_h(gpui::relative(0.86))
                        .rounded_t(px(16.0))
                        .border_t_1(),
                )
                .into_any_element(),
            LayoutMode::Regular => div()
                .absolute()
                .inset_0()
                .flex()
                .flex_row()
                .justify_end()
                .child(backdrop)
                .child(panel.h_full().w(px(380.0)).border_l_1())
                .into_any_element(),
        }
    }
}

impl Focusable for MobileAiDrawer {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for MobileAiDrawer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = LayoutMode::for_viewport(window.viewport_size());
        let sheet = self.sheet(window, cx, layout);
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|drawer, event: &KeyDownEvent, window, cx| {
                if drawer.handle_key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(sheet)
    }
}
