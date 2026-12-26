use crate::surface::nav::{SETTINGS_BADGE_SIZE, render_settings_badge};
use crate::{SettingsRouteTarget, SettingsSearchResult, SettingsTab, TerminalSettingsPage};
use gpui::{
    AnyElement, App, Context, Pixels, Point, Rgba, ScrollHandle, SharedString, Task, WeakEntity,
    Window, div, prelude::*, px, rgb, rgba,
};
use oxideterm_gpui_ui::{
    button::{ButtonRadius, IconButtonOptions, icon_button},
    entity_row::EntityListRowDensity,
    icons::LucideIcon,
    motion::UserSegmentedControlMotionState,
    scroll::Scrollbar,
    surface::{SurfaceKind, SurfaceOptions, surface_chrome},
    virtual_list::tauri_virtual_list,
};
use oxideterm_i18n::I18n;
use oxideterm_settings_model::{
    AiSettingsPage, SETTINGS_SECTION_HEADER_ITEM_COUNT, SettingsDynamicSectionCounts,
    SettingsSectionId, settings_tab_section_at,
};
use oxideterm_theme::ThemeTokens;
use std::{collections::HashMap, rc::Rc};

#[cfg(not(target_family = "wasm"))]
use {
    crate::entity::SettingsWorkspaceEntity,
    gpui::{Entity, MouseButton, Render, Subscription, svg},
};
#[cfg(not(target_family = "wasm"))]
mod host;
pub(crate) mod nav;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod pages;
#[cfg(not(target_family = "wasm"))]
pub use host::{SettingsDocumentText, SettingsSurfaceHost, settings_controls_source};
#[cfg(feature = "public-mcp")]
pub use host::McpTargetLabel;
#[cfg(not(target_family = "wasm"))]
mod desktop_layout;
mod search_filter;
mod section_cache;

#[cfg(not(target_family = "wasm"))]
pub use desktop_layout::SettingsSectionLayout;
#[cfg(not(target_family = "wasm"))]
pub use pages::{
    KnowledgePageData, PreparedSettingsPage, SettingsPageAction, SettingsPageData,
    SettingsPageFrame, SettingsPageWindowAction, TriggerPageRuntime,
};
pub use section_cache::SettingsSectionList;
mod portable;
pub use crate::known_hosts_page::{PortableKnownHostEntry, PortableKnownHostsSnapshot};
pub use portable::{
    SettingsSelectHostSink, SettingsSelectPresentation,
    BrowserWallpaperGallery, PortableKnowledgeLibrary, PortableKnownHostsAction,
    PortableProxyProbe, PortableSettingsChanged, PortableSettingsSurface, WallpaperAction,
    WallpaperTile,
};

#[derive(Clone)]
pub struct SettingsSurfaceFrame {
    pub tokens: ThemeTokens,
    pub i18n: I18n,
    pub has_background: bool,
    pub ui_font: SharedString,
    pub counts: SettingsDynamicSectionCounts,
    pub signatures: Vec<u64>,
    pub divider: Rgba,
    pub groups: Vec<Vec<SettingsTab>>,
    pub route: SettingsRouteTarget,
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

/// The application supplies data and window operations; the surface owns page layout.
#[cfg(not(target_family = "wasm"))]
pub struct SettingsSurfaceBindings {
    pub frame: Rc<dyn Fn(&App) -> Option<SettingsSurfaceFrame>>,
    pub page: Rc<
        dyn for<'a> Fn(
            SettingsSectionId,
            Option<PreparedSettingsPage>,
            &'a App,
        ) -> Option<SettingsPageFrame<'a>>,
    >,
    pub prepare_page: Rc<dyn Fn(SettingsSectionId, &mut App) -> Option<PreparedSettingsPage>>,
    pub scrolled: Rc<dyn Fn(&mut App)>,
    pub keybinding_note: Rc<dyn Fn(String, u32, &mut App) -> Option<AnyElement>>,
    pub dispatch: Rc<dyn Fn(SettingsSurfaceRequest, &mut Window, &mut App)>,
    pub search_field: Rc<dyn Fn(&str, bool, &App) -> Option<AnyElement>>,
    pub knowledge_available: Rc<dyn Fn(&App) -> bool>,
    /// 帐号页的卡片由宿主自持状态渲染：登录态、订阅、额度与保险库
    /// 只在应用层有意义，设置视图不解释这些字段。
    pub account_section: Rc<dyn Fn(SettingsSectionId, &mut App) -> AnyElement>,
}

#[derive(Clone)]
pub enum SettingsSurfaceRequest {
    ToggleSearch,
    ClearSearch,
    SearchResult(SettingsSearchResult),
    SelectSearchResult(usize),
    OpenNavigationEditor,
    SelectedTab(SettingsTab),
    SelectTerminalPage(TerminalSettingsPage),
    SelectAiPage(AiSettingsPage),
    NavigateBack,
    NavigateForward,
    Tooltip(String, Option<Point<Pixels>>),
}

#[cfg(not(target_family = "wasm"))]
pub struct SettingsSurfaceView {
    settings: Entity<SettingsWorkspaceEntity>,
    bindings: SettingsSurfaceBindings,
    _settings_changed: Subscription,
    navigation: NavigationState,
    search_filter: search_filter::SettingsSearchFilter,
}

#[cfg(not(target_family = "wasm"))]
impl SettingsSurfaceView {
    pub fn follow_knowledge_progress<T: 'static>(
        &self,
        source: &Entity<T>,
        cx: &mut Context<Self>,
    ) {
        cx.observe(source, |surface, _, cx| {
            if surface.settings.read(cx).route_snapshot().target.tab == SettingsTab::Knowledge {
                cx.notify();
            }
        })
        .detach();
    }

    pub fn new(
        settings: Entity<SettingsWorkspaceEntity>,
        bindings: SettingsSurfaceBindings,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings_changed = cx.observe(&settings, |view, settings, cx| {
            let state = settings.read(cx);
            let query = state.settings_search_query().trim();
            if query != view.search_filter.observed_query() {
                view.queue_search_filter(query.to_owned(), cx);
            }
            cx.notify();
        });
        Self {
            settings,
            bindings,
            _settings_changed: settings_changed,
            navigation: Default::default(),
            search_filter: Default::default(),
        }
    }
}

#[derive(Default)]
struct NavigationState {
    nav_scroll: ScrollHandle,
    search_scroll: ScrollHandle,
    search_selected_index: Option<usize>,
    motion: UserSegmentedControlMotionState,
    tasks: HashMap<&'static str, Task<()>>,
}

trait SettingsRouteOwner: Sized + 'static {
    fn navigation_mut(&mut self) -> &mut NavigationState;
    fn active_tab(&self, cx: &App) -> SettingsTab;
    fn select_tab(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>);

    fn animate_route(
        &mut self,
        id: &'static str,
        tokens: &ThemeTokens,
        target_index: usize,
        offset: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        let navigation = self.navigation_mut();
        let Some(motion) = oxideterm_gpui_ui::segmented_control_motion(tokens) else {
            navigation.motion.clear(id);
            navigation.tasks.remove(id);
            return;
        };
        let generation = navigation
            .motion
            .begin_with_vertical_offset(id, target_index, offset);
        let task = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(motion.duration).await;
            let _ = view.update(cx, |view, cx| {
                if view.navigation_mut().motion.finish(id, generation) {
                    cx.notify();
                }
            });
        });
        navigation.tasks.insert(id, task);
    }
}

#[cfg(not(target_family = "wasm"))]
impl SettingsRouteOwner for SettingsSurfaceView {
    fn navigation_mut(&mut self) -> &mut NavigationState {
        &mut self.navigation
    }

    fn active_tab(&self, cx: &App) -> SettingsTab {
        self.settings.read(cx).route_snapshot().target.tab
    }

    fn select_tab(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) {
        self.settings
            .update(cx, |settings, cx| settings.set_active_tab(tab, cx));
        (self.bindings.dispatch)(SettingsSurfaceRequest::SelectedTab(tab), window, cx);
    }
}

#[cfg(not(target_family = "wasm"))]
impl Render for SettingsSurfaceView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(frame) = (self.bindings.frame)(cx) else {
            return div().into_any_element();
        };
        let settings = self.settings.read(cx);
        let tab = settings.route_snapshot().target.tab;
        settings
            .section_list
            .sync(tab, frame.counts, &frame.signatures);
        let state = settings.section_list.state().clone();
        let cached;
        let query = settings.settings_search_query();
        cached = self.search_filter.results(&frame.i18n);
        let search = nav::SearchPanel {
            query,
            input: (self.bindings.search_field)(
                query,
                settings.settings_entity_focused_input()
                    == Some(crate::SettingsInput::SettingsSearch),
                cx,
            ),
            selected_index: settings.settings_search_selected_index(),
            show_results: !query.trim().is_empty(),
            results: cached
                .iter()
                .filter(|result| {
                    result.section != SettingsSectionId::KnowledgeDocuments
                        || (self.bindings.knowledge_available)(cx)
                })
                .collect(),
        };
        let navigation = nav::Sidebar {
            state: &self.navigation,
            owner: cx.entity().downgrade(),
            active_tab: tab,
            dispatch: self.bindings.dispatch.clone(),
            desktop_toolbar: true,
            compact_list: false,
            ios_grouped: false,
        }
        .render(&frame, search);
        let page = self.bindings.page.clone();
        let prepare_page = self.bindings.prepare_page.clone();
        let account_section = self.bindings.account_section.clone();
        let settings_owner = self.settings.clone();
        let scrolled = self.bindings.scrolled.clone();
        let keybinding_note = self.bindings.keybinding_note.clone();
        let dispatch = self.bindings.dispatch.clone();
        let tokens = frame.tokens;
        let has_background = frame.has_background;
        let counts = frame.counts;
        let content = settings_content(
            frame.clone(),
            tab,
            state,
            move |index| settings_tab_section_at(tab, index, counts),
            move |s, color, cx| keybinding_note(s, color, cx),
            move |cx| scrolled(cx),
            {
                let dispatch = self.bindings.dispatch.clone();
                Rc::new(move |request, window, cx| {
                    let dispatch = dispatch.clone();
                    window.defer(cx, move |window, cx| dispatch(request, window, cx));
                })
            },
            false,
            move |frame, id, cx| match id {
                SettingsSectionId::TerminalPageSwitcher
                | SettingsSectionId::AiPageSwitcher
                | SettingsSectionId::ConnectionsSshKeys => {
                    let dispatch = dispatch.clone();
                    let shell_frame = frame.clone();
                    drilldown_card(
                        if id == SettingsSectionId::TerminalPageSwitcher {
                            TerminalSettingsPage::all()
                                .iter()
                                .copied()
                                .filter(|page| *page != TerminalSettingsPage::Index)
                                .map(|page| {
                                    (
                                        TerminalSettingsPage::label_key(page),
                                        terminal_page_badge(page),
                                        SettingsSurfaceRequest::SelectTerminalPage(page),
                                    )
                                })
                                .collect()
                        } else if id == SettingsSectionId::AiPageSwitcher {
                            AiSettingsPage::all()
                                .iter()
                                .copied()
                                .filter(|page| *page != AiSettingsPage::Index)
                                .map(|page| {
                                    (
                                        AiSettingsPage::label_key(page),
                                        ai_page_badge(page),
                                        SettingsSurfaceRequest::SelectAiPage(page),
                                    )
                                })
                                .collect()
                        } else {
                            vec![(
                                "settings_view.tabs.ssh",
                                SettingsTab::Connections.settings_badge(),
                                SettingsSurfaceRequest::SelectedTab(SettingsTab::Connections),
                            )]
                        },
                        move |request, window, cx| dispatch(request, window, cx),
                        &shell_frame,
                    )
                }
                id @ (SettingsSectionId::AccountProfile
                | SettingsSectionId::AccountSubscription
                | SettingsSectionId::AccountUsage
                | SettingsSectionId::AccountVault) => account_section(id, cx),
                id => {
                    let prepared = prepare_page(id, cx);
                    if let Some(page) = page(id, prepared, cx) {
                        page.render(&settings_owner, id, cx)
                    } else {
                        div().into_any_element()
                    }
                }
            },
        );
        settings_layout(&tokens, has_background, navigation, content).into_any_element()
    }
}

pub(super) fn terminal_page_badge(page: TerminalSettingsPage) -> &'static str {
    match page {
        TerminalSettingsPage::Index
        | TerminalSettingsPage::Display
        | TerminalSettingsPage::Input
        | TerminalSettingsPage::Local => SettingsTab::Terminal.settings_badge(),
        TerminalSettingsPage::CommandBar | TerminalSettingsPage::Highlight => {
            "settings-badges/ide.svg"
        }
        TerminalSettingsPage::Awareness | TerminalSettingsPage::Transfer => {
            "settings-badges/network.svg"
        }
        TerminalSettingsPage::Logging => "settings-badges/help.svg",
    }
}

pub(super) fn ai_page_badge(page: AiSettingsPage) -> &'static str {
    match page {
        AiSettingsPage::Index
        | AiSettingsPage::General
        | AiSettingsPage::Providers
        | AiSettingsPage::Context => SettingsTab::Ai.settings_badge(),
        AiSettingsPage::Tools => SettingsTab::Ide.settings_badge(),
    }
}

fn drilldown_card(
    pages: Vec<(&'static str, &'static str, SettingsSurfaceRequest)>,
    dispatch: impl Fn(SettingsSurfaceRequest, &mut Window, &mut App) + 'static,
    frame: &SettingsSurfaceFrame,
) -> AnyElement {
    if oxideterm_gpui_ui::is_ios_grouped_cards() {
        let mut card = oxideterm_gpui_ui::ios_group_card(&frame.tokens);
        let dispatch = Rc::new(dispatch);
        for (index, (label, badge, request)) in pages.into_iter().enumerate() {
            if index > 0 {
                card = card.child(oxideterm_gpui_ui::ios_group_row_separator(&frame.tokens));
            }
            let dispatch = dispatch.clone();
            card = card.child(
                oxideterm_gpui_ui::ios_group_row(&frame.tokens, Some(44.0))
                    .gap(px(10.0))
                    .debug_selector(move || label.into())
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        dispatch(request.clone(), window, cx);
                        cx.stop_propagation();
                    })
                    .child(div().flex_none().child(render_settings_badge(
                        badge,
                        SETTINGS_BADGE_SIZE,
                    )))
                    .child(
                        div()
                            .min_w(px(0.0))
                            .flex_1()
                            .truncate()
                            .text_size(px(frame.tokens.metrics.ui_text_base))
                            .text_color(rgb(frame.tokens.ui.text))
                            .child(frame.i18n.t(label)),
                    )
                    .child(oxideterm_gpui_ui::ios_group_chevron(&frame.tokens)),
            );
        }
        return card.into_any_element();
    }
    let tokens = frame.tokens;
    let chrome = surface_chrome(
        &tokens,
        SurfaceOptions::new(SurfaceKind::Inspector)
            .padding(oxideterm_gpui_ui::surface::SurfacePadding::None)
            .has_background_image(frame.has_background),
    );
    let mut rows = Vec::with_capacity(pages.len());
    let page_count = pages.len();
    let dispatch = Rc::new(dispatch);
    for (index, (label, badge, request)) in pages.into_iter().enumerate() {
        let dispatch = dispatch.clone();
        let row = crate::components::settings_nav_entity_row(
            &tokens,
            EntityListRowDensity::Compact,
            Some(render_settings_badge(badge, SETTINGS_BADGE_SIZE).into_any_element()),
            div()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(tokens.metrics.form_text_font_size))
                .text_color(rgb(tokens.ui.text))
                .child(frame.i18n.t(label))
                .into_any_element(),
            None,
            vec![nav::render_icon("lucide/chevron-right.svg", 14.0, rgb(tokens.ui.text_muted))
                .into_any_element()],
        )
        .debug_selector(move || label.into())
        .cursor(gpui::CursorStyle::PointingHand)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            dispatch(request.clone(), window, cx);
            cx.stop_propagation();
        });
        rows.push(row.into_any_element());
        if index + 1 < page_count {
            rows.push(
                oxideterm_gpui_ui::separator::separator(
                    &tokens,
                    oxideterm_gpui_ui::separator::SeparatorOrientation::Horizontal,
                )
                .into_any_element(),
            );
        }
    }
    div()
        .w_full()
        .min_w(px(0.0))
        .rounded(px(chrome.radius.max(10.0)))
        .border_1()
        .border_color(chrome.border)
        .bg(chrome.background)
        .p(px(tokens.metrics.settings_card_padding))
        .flex()
        .flex_col()
        .gap(px(tokens.metrics.settings_card_gap))
        .children(rows)
        .into_any_element()
}

fn history_nav_button(
    frame: &SettingsSurfaceFrame,
    icon: LucideIcon,
    label: String,
    disabled: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let options = IconButtonOptions::opaque_toolbar(
        frame.tokens.metrics.settings_history_button_size,
        ButtonRadius::Sm,
    );
    icon_button(
        &frame.tokens,
        svg()
            .path(icon.path())
            .size(px(14.0))
            .text_color(rgb(frame.tokens.ui.text))
            .into_any_element(),
        IconButtonOptions { disabled, ..options },
    )
    .id(label)
    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
        action(window, cx);
        cx.stop_propagation();
    })
    .into_any_element()
}

fn settings_content(
    frame: SettingsSurfaceFrame,
    tab: SettingsTab,
    state: gpui::ListState,
    section_at: impl Fn(usize) -> Option<SettingsSectionId> + 'static,
    keybinding_note: impl Fn(String, u32, &mut App) -> Option<AnyElement> + 'static,
    scrolled: impl Fn(&mut App) + 'static,
    history_nav: Rc<dyn Fn(SettingsSurfaceRequest, &mut Window, &mut App)>,
    compact_content: bool,
    mut render_section: impl FnMut(&SettingsSurfaceFrame, SettingsSectionId, &mut App) -> AnyElement
    + 'static,
) -> AnyElement {
    let tokens = frame.tokens;
    let count = state.item_count();
    let scrollbar = Scrollbar::for_list(&state).id("settings-content-scrollbar");
    let rows = tauri_virtual_list(
        state,
        SettingsSectionList::spec(tab),
        move |index, _, cx| {
            let section = index
                .checked_sub(SETTINGS_SECTION_HEADER_ITEM_COUNT)
                .and_then(&section_at);
            let row = match section {
                Some(id) => render_section(&frame, id, cx),
                None if index == 0 => {
                    if compact_content {
                        div().into_any_element()
                    } else {
                        page_header(&frame, tab, &keybinding_note, &history_nav, cx)
                    }
                }
                None => div().into_any_element(),
            };
            let padding = if oxideterm_gpui_ui::is_ios_grouped_cards() && section.is_some() {
                16.0
            } else {
                tokens.metrics.settings_content_padding
            };
            let gap = if oxideterm_gpui_ui::is_ios_grouped_cards() && section.is_some() {
                12.0
            } else {
                tokens.metrics.settings_page_gap
            };
            div()
                .w_full()
                .min_w(px(0.0))
                .debug_selector(move || format!("{section:?}"))
                .px(px(padding))
                .pb(px(if index + 1 == count { padding } else { gap }))
                .when(index == 0, |item| item.pt(px(padding)))
                .child(row)
                .into_any_element()
        },
    );
    let body = div()
        .id("settings-content-scroll")
        .size_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .on_scroll(move |_, _, cx| scrolled(cx))
        .relative()
        .child(rows)
        .child(scrollbar);
    div()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .relative()
        .child(oxideterm_gpui_ui::motion::fade_in(
            &tokens,
            SharedString::from(format!("settings-page-{tab:?}")),
            body,
            oxideterm_gpui_ui::motion::MotionDuration::Micro,
        ))
        .into_any_element()
}

fn settings_layout(
    tokens: &ThemeTokens,
    has_background: bool,
    navigation: AnyElement,
    content: AnyElement,
) -> gpui::Div {
    div()
        .size_full()
        .relative()
        .flex()
        .flex_row()
        .bg(if has_background {
            rgba(0x00000000)
        } else {
            rgb(tokens.ui.bg)
        })
        .text_color(rgb(tokens.ui.text))
        .child(navigation)
        .child(content)
}

fn page_header(
    frame: &SettingsSurfaceFrame,
    tab: SettingsTab,
    keybinding_note: &dyn Fn(String, u32, &mut App) -> Option<AnyElement>,
    history_nav: &Rc<dyn Fn(SettingsSurfaceRequest, &mut Window, &mut App)>,
    cx: &mut App,
) -> AnyElement {
    let tokens = frame.tokens;
    let size = tokens.metrics.modal_title_font_size;
    let description_size = tokens.metrics.form_text_font_size;
    let header = div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(tokens.spacing.two))
        .font_family(frame.ui_font.clone())
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(tokens.spacing.two))
                .child(history_nav_button(
                    frame,
                    LucideIcon::ChevronLeft,
                    frame.i18n.t("plugin.previous_page"),
                    !frame.can_go_back,
                    {
                        let history_nav = history_nav.clone();
                        move |window, cx| {
                            history_nav(SettingsSurfaceRequest::NavigateBack, window, cx)
                        }
                    },
                ))
                .child(history_nav_button(
                    frame,
                    LucideIcon::ChevronRight,
                    frame.i18n.t("plugin.next_page"),
                    !frame.can_go_forward,
                    {
                        let history_nav = history_nav.clone();
                        move |window, cx| {
                            history_nav(SettingsSurfaceRequest::NavigateForward, window, cx)
                        }
                    },
                ))
                .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .text_size(px(size))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(tokens.ui.text_heading))
                .line_height(px(size + 5.0))
                .child(frame.i18n.t(frame.route.page_label_key())),
        ))
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .text_size(px(description_size))
                .text_color(rgb(tokens.ui.text_muted))
                .line_height(px(description_size + 3.0))
                .child(frame.i18n.t(tab.description_key())),
        )
        .when(tab == SettingsTab::Keybindings, |header| {
            let note = keybinding_note(
                frame.i18n.t("settings_view.keybindings.intl_keyboard_note"),
                tokens.ui.text_muted,
                cx,
            );
            header.child(
                div()
                    .mt(px(2.0))
                    .w_full()
                    .min_w(px(0.0))
                    .text_size(px(tokens.metrics.ui_text_xs))
                    .text_color(rgba((tokens.ui.text_muted << 8) | 0xb3))
                    .line_height(px((tokens.metrics.ui_text_xs + 4.0).max(16.0)))
                    .children(note),
            )
        });
    div()
        .w_full()
        .relative()
        .flex()
        .flex_col()
        .gap(px(tokens.spacing.three + tokens.spacing.one))
        .child(header)
        .child(
            div()
                .h(px(1.0))
                .w_full()
                .bg(rgba((tokens.ui.border << 8) | 0x66)),
        )
        .into_any_element()
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use gpui::AppContext;
    use oxideterm_i18n::Locale;
    use oxideterm_settings_model::{AiSettingsPage, settings_section_list_item_count};
    use std::{cell::RefCell, time::Duration};

    #[gpui::test]
    fn settings_search_filters_only_the_latest_query_after_the_delay(
        cx: &mut gpui::TestAppContext,
    ) {
        let settings = cx.new(SettingsWorkspaceEntity::new);
        let surface = cx.new(|cx| {
            SettingsSurfaceView::new(
                settings.clone(),
                SettingsSurfaceBindings {
                    frame: Rc::new(|_| None),
                    page: Rc::new(|_, _, _| None),
                    prepare_page: Rc::new(|_, _| None),
                    scrolled: Rc::new(|_| {}),
                    keybinding_note: Rc::new(|_, _, _| None),
                    dispatch: Rc::new(|_, _, _| {}),
                    search_field: Rc::new(|_, _, _| Some(div().into_any_element())),
                    knowledge_available: Rc::new(|_| false),
                    account_section: Rc::new(|_, _| div().into_any_element()),
                },
                cx,
            )
        });
        let input = crate::SettingsInput::SettingsSearch;
        settings.update(cx, |settings, cx| {
            settings.open_settings_search(cx);
            assert!(settings.focus_settings_entity_input(input, cx));
            assert!(settings.replace_settings_entity_input(input, None, "Semantic Search", cx));
        });
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(80));
        settings.update(cx, |settings, cx| {
            assert!(settings.replace_settings_entity_input(
                input,
                Some(0.."Semantic Search".len()),
                "MCP Servers",
                cx,
            ));
        });
        cx.run_until_parked();
        let locale = I18n::new(Locale::En);
        let first = |cx: &mut gpui::TestAppContext| {
            surface.read_with(cx, |view, _| {
                view.search_filter
                    .results(&locale)
                    .first()
                    .map(|result| result.section)
            })
        };
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        assert_eq!(first(cx), None);
        cx.executor().advance_clock(Duration::from_millis(80));
        cx.run_until_parked();
        assert_eq!(first(cx), Some(SettingsSectionId::AiToolsMcpServers));

        settings.update(cx, |settings, cx| {
            settings.clear_settings_search_query(cx);
        });
        assert_eq!(first(cx), None);
    }

    #[gpui::test]
    fn terminal_subpage_click_replaces_the_index_page(
        cx: &mut gpui::TestAppContext,
    ) {
        let settings = cx.new(SettingsWorkspaceEntity::new);
        settings.update(cx, |state, cx| {
            state.set_active_tab(SettingsTab::Terminal, cx)
        });
        let seen_pages = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|_, cx| {
            let frame_state = settings.clone();
            let dispatch_state = settings.clone();
            let seen_pages = seen_pages.clone();
            SettingsSurfaceView::new(
                settings.clone(),
                SettingsSurfaceBindings {
                    frame: Rc::new(move |cx| {
                        let route = frame_state.read(cx).route_snapshot();
                        let counts = SettingsDynamicSectionCounts {
                            terminal_page: route.target.terminal_page,
                            ai_page: route.target.ai_page,
                            visible_keybinding_scope_count: 0,
                            knowledge_has_error: false,
                            knowledge_has_selected_collection: false,
                        };
                        Some(SettingsSurfaceFrame {
                            tokens: oxideterm_theme::default_tokens(),
                            i18n: I18n::new(Locale::En),
                            has_background: false,
                            ui_font: ".SystemUIFont".into(),
                            counts,
                            signatures: (0
                                ..oxideterm_settings_model::settings_section_list_item_count(
                                    route.target.tab,
                                    counts,
                                ) as u64)
                                .collect(),
                            divider: rgb(0xcccccc),
                            groups: vec![vec![SettingsTab::Terminal]],
                            route: route.target,
                            can_go_back: route.can_go_back,
                            can_go_forward: route.can_go_forward,
                        })
                    }),
                    page: Rc::new(|_, _, _| None),
                    prepare_page: Rc::new(|_, _| None),
                    scrolled: Rc::new(|_| {}),
                    keybinding_note: Rc::new(|_, _, _| None),
                    dispatch: {
                        let seen_pages = seen_pages.clone();
                        let dispatch_state = dispatch_state.clone();
                        Rc::new(move |request, _, cx| {
                            if let SettingsSurfaceRequest::SelectTerminalPage(page) = request {
                                seen_pages.borrow_mut().push(page);
                                dispatch_state.update(cx, |state, cx| {
                                    state.set_terminal_page(page, cx);
                                });
                            }
                        })
                    },
                    search_field: Rc::new(|_, _, _| Some(div().into_any_element())),
                    knowledge_available: Rc::new(|_| false),
                    account_section: Rc::new(|_, _| div().into_any_element()),
                },
                cx,
            )
        });
        cx.simulate_resize(gpui::size(px(1280.0), px(750.0)));
        cx.update(|window, app| window.draw(app).clear(app));
        assert!(cx.debug_bounds("Some(TerminalPageSwitcher)").is_some());
        let logging = cx
            .debug_bounds(TerminalSettingsPage::Logging.label_key())
            .unwrap();
        cx.simulate_mouse_down(
            logging.center(),
            gpui::MouseButton::Left,
            gpui::Modifiers::default(),
        );
        cx.update(|window, app| window.draw(app).clear(app));
        assert_eq!(*seen_pages.borrow(), vec![TerminalSettingsPage::Logging]);
        assert_eq!(
            settings.read_with(cx, |state, _| state.route_snapshot().target.terminal_page),
            TerminalSettingsPage::Logging
        );
        assert!(cx.debug_bounds("Some(TerminalLoggingSession)").is_some());
        assert!(cx.debug_bounds("Some(TerminalPageSwitcher)").is_none());
    }

    #[gpui::test]
    fn account_sections_call_the_host_router(cx: &mut gpui::TestAppContext) {
        let settings = cx.new(SettingsWorkspaceEntity::new);
        settings.update(cx, |state, cx| {
            state.set_active_tab(SettingsTab::Account, cx)
        });
        let seen = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|_, cx| {
            let seen = seen.clone();
            SettingsSurfaceView::new(
                settings.clone(),
                SettingsSurfaceBindings {
                    frame: Rc::new(move |_cx| {
                        let counts = SettingsDynamicSectionCounts {
                            terminal_page: TerminalSettingsPage::Display,
                            ai_page: AiSettingsPage::General,
                            visible_keybinding_scope_count: 0,
                            knowledge_has_error: false,
                            knowledge_has_selected_collection: false,
                        };
                        Some(SettingsSurfaceFrame {
                            tokens: oxideterm_theme::default_tokens(),
                            i18n: I18n::new(Locale::En),
                            has_background: false,
                            ui_font: ".SystemUIFont".into(),
                            counts,
                            signatures: (0
                                ..settings_section_list_item_count(
                                    SettingsTab::Account,
                                    counts,
                                ) as u64)
                                .collect(),
                            divider: rgb(0xcccccc),
                            groups: vec![vec![SettingsTab::Account]],
                            route: SettingsRouteTarget {
                                tab: SettingsTab::Account,
                                ..Default::default()
                            },
                            can_go_back: false,
                            can_go_forward: false,
                        })
                    }),
                    page: Rc::new(|_, _, _| None),
                    prepare_page: Rc::new(|_, _| None),
                    scrolled: Rc::new(|_| {}),
                    keybinding_note: Rc::new(|_, _, _| None),
                    dispatch: Rc::new(|_, _, _| {}),
                    search_field: Rc::new(|_, _, _| Some(div().into_any_element())),
                    knowledge_available: Rc::new(|_| false),
                    account_section: Rc::new(move |section, _| {
                        seen.borrow_mut().push(section);
                        div().into_any_element()
                    }),
                },
                cx,
            )
        });
        cx.simulate_resize(gpui::size(px(1280.0), px(2000.0)));
        cx.update(|window, app| window.draw(app).clear(app));
        let unique: Vec<_> = seen
            .borrow()
            .iter()
            .fold(Vec::new(), |mut unique, section| {
                if !unique.contains(section) {
                    unique.push(*section);
                }
                unique
            });
        assert_eq!(
            unique,
            vec![
                SettingsSectionId::AccountProfile,
                SettingsSectionId::AccountSubscription,
                SettingsSectionId::AccountUsage,
                SettingsSectionId::AccountVault,
            ]
        );
    }
}
