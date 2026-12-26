use super::*;
use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent};
use gpui::{Rgba, img, svg};
use oxideterm_gpui_ui::{
    button::{ButtonRadius, IconButtonOptions, icon_button},
    scroll::vertical_scrollbar_layer,
    separator::{SeparatorOrientation, separator},
};

const SETTINGS_NAVIGATION_ID: &str = "settings-navigation";
pub(crate) const SETTINGS_BADGE_SIZE: f32 = 24.0;

pub(crate) fn render_icon(icon: &'static str, size: f32, color: Rgba) -> AnyElement {
    svg()
        .path(icon)
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

// 只接收自带配色的徽标资源；图片渲染不应用主题前景色。
pub(crate) fn render_settings_badge(asset: &'static str, size: f32) -> AnyElement {
    img(asset)
        .size(px(size))
        .object_fit(gpui::ObjectFit::Contain)
        .into_any_element()
}

fn nav_hover_background(theme: oxideterm_theme::AppUiColors) -> Rgba {
    rgba((theme.bg_hover << 8) | 0x80)
}

fn settings_nav_item_index(groups: &[Vec<SettingsTab>], tab: SettingsTab) -> Option<usize> {
    let mut item_index = 0;
    for (group_index, group) in groups.iter().enumerate() {
        if group_index > 0 {
            item_index += 1;
        }
        for candidate in group {
            if *candidate == tab {
                return Some(item_index);
            }
            item_index += 1;
        }
    }
    None
}

fn settings_nav_vertical_offset(
    scroll_handle: &ScrollHandle,
    source_index: usize,
    target_index: usize,
) -> Option<f32> {
    let source_bounds = scroll_handle.bounds_for_item(source_index)?;
    let target_bounds = scroll_handle.bounds_for_item(target_index)?;
    Some(f32::from(source_bounds.origin.y - target_bounds.origin.y))
}

pub(super) struct SearchPanel<'a> {
    pub query: &'a str,
    pub input: Option<AnyElement>,
    pub results: Vec<&'a SettingsSearchResult>,
    pub selected_index: Option<usize>,
    pub show_results: bool,
}

pub(super) struct Sidebar<'a, T> {
    pub state: &'a NavigationState,
    pub owner: WeakEntity<T>,
    pub active_tab: SettingsTab,
    pub dispatch: Rc<dyn Fn(SettingsSurfaceRequest, &mut Window, &mut App)>,
    pub desktop_toolbar: bool,
    /// Compact 单列列表模式：行高与宽度按触控目标展开，不显示桌面搜索面板。
    pub compact_list: bool,
    /// iOS 分组卡片呈现：保持同一分组顺序与选中状态，只改变列表容器与行样式。
    pub ios_grouped: bool,
}

impl<T: SettingsRouteOwner> Sidebar<'_, T> {
    fn action(
        &self,
        request: impl Fn() -> SettingsSurfaceRequest + 'static,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        let dispatch = self.dispatch.clone();
        move |_, window, cx| {
            dispatch(request(), window, cx);
            cx.stop_propagation();
        }
    }

    fn nav_button(
        &self,
        frame: &SettingsSurfaceFrame,
        icon: &'static str,
        icon_size: f32,
        icon_color: Rgba,
        options: IconButtonOptions,
        tooltip: String,
        id: &'static str,
        flex_none: bool,
        on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        if !self.desktop_toolbar {
            return oxideterm_gpui_ui::button::icon_button_with_tooltip(
                &frame.tokens,
                icon,
                icon_size,
                icon_color,
                options,
                tooltip,
                id,
                flex_none,
                on_click,
            );
        }
        let move_dispatch = self.dispatch.clone();
        let leave_dispatch = self.dispatch.clone();
        let moved = tooltip.clone();
        icon_button(
            &frame.tokens,
            render_icon(icon, icon_size, icon_color),
            options,
        )
        .id((gpui::ElementId::from(id), tooltip.clone()))
        .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
            move_dispatch(
                SettingsSurfaceRequest::Tooltip(moved.clone(), Some(event.position)),
                window,
                cx,
            );
        })
        .on_hover(move |hovering: &bool, window, cx| {
            if !hovering {
                leave_dispatch(
                    SettingsSurfaceRequest::Tooltip(tooltip.clone(), None),
                    window,
                    cx,
                );
            }
        })
        .on_mouse_down(MouseButton::Left, on_click)
        .when(flex_none, |button| button.flex_none())
        .into_any_element()
    }

    pub(super) fn render(
        &self,
        frame: &SettingsSurfaceFrame,
        mut search: SearchPanel<'_>,
    ) -> AnyElement {
        let theme = frame.tokens.ui;
        let settings_nav_scroll = self.state.nav_scroll.clone();
        let settings_nav_width = frame.tokens.metrics.settings_nav_width;
        let navigation_groups = &frame.groups;
        let nav = if self.compact_list {
            div()
                .size_full()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .pb_4()
                .bg(if frame.has_background {
                    rgba(0x00000000)
                } else {
                    rgb(theme.bg_panel)
                })
        } else {
            div()
                .w(px(settings_nav_width))
                .min_w(px(settings_nav_width))
                .max_w(px(settings_nav_width))
                .h_full()
                .flex_none()
                .overflow_hidden()
                // Mirrors Tauri's `min-h-0` settings sidebar contract: the title
                // stays fixed and the tab list owns vertical overflow instead of
                // forcing the sidebar to grow with every added settings category.
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .pb_4()
                // The enclosing `tab_canvas_surface` already paints the uniform
                // base tint when a background image is active; keeping the nav
                // column transparent preserves the sidebar seam and leaves card
                // budget for the active selection pill.
                .bg(if frame.has_background {
                    rgba(0x00000000)
                } else {
                    rgb(theme.bg_panel)
                })
                .border_r_1()
                .border_color(rgb(theme.border))
        };

        let show_results = search.show_results;
        let search_field = self.render_settings_search_field(frame, &mut search);

        if self.ios_grouped && self.compact_list {
            // iOS 设置一级菜单按系统分组卡片呈现；搜索输入仍复用 macOS 既有实现。
            let mut list = oxideterm_gpui_ui::ios_group_card(&frame.tokens);
            for (group_index, group) in navigation_groups.iter().enumerate() {
                if group_index > 0 {
                    list = list.child(oxideterm_gpui_ui::ios_group_separator(
                        &frame.tokens,
                        0.0,
                    ));
                }
                for tab in group {
                    list = list.child(self.render_settings_nav_item(
                        frame,
                        *tab,
                        navigation_groups,
                        &settings_nav_scroll,
                    ));
                }
            }
            return oxideterm_gpui_ui::ios_grouped_list(&frame.tokens)
                .child(search_field)
                .child(list)
                .into_any_element();
        }

        let mut list = div()
            .id("settings-nav-scroll")
            .size_full()
            .min_w_0()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&settings_nav_scroll)
            // Keep enough inner inset for the active card's rounded shadow
            // (6px blur, +2px vertical offset) on the first, last, and side edges.
            .px(px(10.0))
            .pt(px(4.0))
            .pb(px(6.0))
            .flex()
            .flex_col();

        for (group_index, group) in navigation_groups.iter().enumerate() {
            if group_index > 0 {
                list = list.child(
                    div()
                        .flex_none()
                        .py_2()
                        .child(separator(&frame.tokens, SeparatorOrientation::Horizontal)),
                );
            }
            for tab in group {
                list = list.child(self.render_settings_nav_item(
                    frame,
                    *tab,
                    navigation_groups,
                    &settings_nav_scroll,
                ));
            }
        }

        if self.compact_list {
            return nav.child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .relative()
                    .child(list)
                    .child(vertical_scrollbar_layer(
                        "settings-nav-scrollbar",
                        &settings_nav_scroll,
                    )),
            )
            .into_any_element();
        }

        if show_results {
            nav.child(search_field)
                .child(self.render_settings_search_results(frame, search))
                .into_any_element()
        } else {
            nav.child(search_field).child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .relative()
                    .child(list)
                    .child(vertical_scrollbar_layer(
                        "settings-nav-scrollbar",
                        &settings_nav_scroll,
                    )),
            )
            .into_any_element()
        }
    }

    fn render_settings_nav_item(
        &self,
        frame: &SettingsSurfaceFrame,
        tab: SettingsTab,
        navigation_groups: &[Vec<SettingsTab>],
        settings_nav_scroll: &ScrollHandle,
    ) -> AnyElement {
        let theme = frame.tokens.ui;
        let active = self.active_tab == tab;
        let nav_item_index = settings_nav_item_index(navigation_groups, tab);
        let navigation_groups_for_click = navigation_groups.to_vec();
        let transition_scroll_handle = settings_nav_scroll.clone();
        let tokens = frame.tokens;
        let owner = self.owner.clone();
        let ios_nav = self.ios_grouped && self.compact_list;
        // iOS 单列栈的一级菜单只承担入口职责，没有同时显示的右侧分组，
        // 因此不复用 macOS 双栏侧栏的选中高亮；Regular 双栏保持原选中态。
        let selection_surface = (!ios_nav).then(|| {
            let surface = div()
                .absolute()
                .inset_0()
                .rounded(px(frame.tokens.radii.md))
                .bg(rgb(theme.nav_selected));

            match nav_item_index {
                Some(index) => self.state.motion.render_vertical(
                    SETTINGS_NAVIGATION_ID,
                    index,
                    &frame.tokens,
                    surface,
                ),
                None => surface.into_any_element(),
            }
        });
        nav_row(
            &frame.tokens,
            &frame.i18n,
            tab,
            active,
            selection_surface,
            self.compact_list,
            ios_nav,
        )
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let _ = owner.update(cx, |this, cx| {
                    let active_tab = this.active_tab(cx);
                    if active_tab != tab
                        && let Some(source) =
                            settings_nav_item_index(&navigation_groups_for_click, active_tab)
                        && let Some(target) =
                            settings_nav_item_index(&navigation_groups_for_click, tab)
                    {
                        let offset =
                            settings_nav_vertical_offset(&transition_scroll_handle, source, target);
                        this.animate_route(SETTINGS_NAVIGATION_ID, &tokens, target, offset, cx);
                    }
                    this.select_tab(tab, window, cx);
                });
                cx.stop_propagation();
            })
            .into_any_element()
    }

    fn render_settings_search_field(
        &self,
        frame: &SettingsSurfaceFrame,
        search: &mut SearchPanel<'_>,
    ) -> AnyElement {
        let query = search.query;
        let input = search.input.take().expect("settings search field is available");
        // The navigation surface already owns its image tint.
        // 外层留白只负责与侧栏边缘的间距，输入框本体用圆角底色区分于导航列表。
        div()
            .w_full()
            .min_w_0()
            .flex_none()
            .px_2()
            .py_2()
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .h(px(30.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap(px(frame.tokens.spacing.one))
                    .rounded_full()
                    // 与应用内其它输入框保持一致：bg_sunken 高不透明度打底，加一圈细边框。
                    .bg(rgba((frame.tokens.ui.bg_sunken << 8) | 0xd9))
                    .border_1()
                    .border_color(rgba((frame.tokens.ui.border << 8) | 0x80))
                    .child(render_icon(
                        "lucide/search.svg",
                        14.0,
                        rgb(frame.tokens.ui.text_muted),
                    ))
                    .child(input)
                    .when(!query.is_empty(), |input| {
                        input.child(self.nav_button(
                            frame,
                            "lucide/x.svg",
                            12.0,
                            rgb(frame.tokens.ui.text_muted),
                            IconButtonOptions {
                                hover_background: Some(rgb(frame.tokens.ui.bg_hover)),
                                ..IconButtonOptions::opaque_toolbar(22.0, ButtonRadius::Sm)
                            },
                            frame.i18n.t("settings_view.search.clear"),
                            "settings-search-clear",
                            true,
                            self.action(|| SettingsSurfaceRequest::ClearSearch),
                        ))
                    }),
            )
            .into_any_element()
    }

    fn render_settings_search_results(
        &self,
        frame: &SettingsSurfaceFrame,
        SearchPanel {
            query,
            results,
            selected_index,
            ..
        }: SearchPanel<'_>,
    ) -> AnyElement {
        let theme = frame.tokens.ui;
        let result_scroll = self.state.search_scroll.clone();
        let mut result_list = div()
            .id("settings-search-results-scroll")
            .size_full()
            .min_w_0()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&result_scroll)
            .pt_3()
            .px_2()
            .pb_3()
            .flex()
            .flex_col()
            .gap(px(2.0));

        if query.trim().is_empty() || results.is_empty() {
            let message_key = if query.trim().is_empty() {
                "settings_view.search.hint"
            } else {
                "settings_view.search.no_results"
            };
            result_list = result_list.child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex_1()
                    .min_h(px(120.0))
                    .px_3()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .text_size(px(frame.tokens.metrics.form_text_font_size))
                    .text_color(rgb(frame.tokens.ui.text_muted))
                    .child(render_icon(
                        "lucide/search.svg",
                        20.0,
                        rgb(frame.tokens.ui.text_muted),
                    ))
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .child(frame.i18n.t(message_key)),
                    ),
            );
        } else {
            for (index, result) in results.into_iter().enumerate() {
                let tab = result.tab;
                let action_result = result.clone();
                let select_dispatch = self.dispatch.clone();
                let highlighted = selected_index == Some(index) && !query.is_empty();
                let row = div()
                    .w_full()
                    .min_w_0()
                    .flex_none()
                    .flex()
                    .items_start()
                    .gap(px(frame.tokens.spacing.two))
                    .rounded(px(frame.tokens.radii.md))
                    .px(px(frame.tokens.spacing.two))
                    .pt(px(frame.tokens.spacing.one))
                    .pb(px(frame.tokens.spacing.two))
                    .when(highlighted, |row| row.bg(rgb(theme.nav_selected)))
                    .when(!highlighted, |row| {
                        row.hover(move |item| {
                            item.bg(nav_hover_background(theme))
                        })
                    })
                    .child(render_settings_badge(
                        tab.settings_badge(),
                        SETTINGS_BADGE_SIZE,
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(frame.tokens.spacing.one / 4.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .h(px(SETTINGS_BADGE_SIZE))
                                    .flex()
                                    .items_center()
                                    .truncate()
                                    .text_size(px(frame.tokens.metrics.form_text_font_size))
                                    .text_color(rgb(if highlighted {
                                        0xffffff
                                    } else {
                                        theme.text
                                    }))
                                    .child(result.label.clone()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .line_height(px(frame.tokens.metrics.ui_text_xs))
                                    .text_size(px(frame.tokens.metrics.ui_text_xs))
                                    .text_color(rgb(if highlighted {
                                        0xffffff
                                    } else {
                                        theme.text_muted
                                    }))
                                    .child(result.breadcrumb.clone()),
                            ),
                    )
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    select_dispatch(
                        SettingsSurfaceRequest::SelectSearchResult(index),
                        window,
                        cx,
                    );
                    select_dispatch(
                        SettingsSurfaceRequest::SearchResult(action_result.clone()),
                        window,
                        cx,
                    );
                    cx.stop_propagation();
                });
                result_list = result_list.child(row);
            }
        }

        div()
            .w_full()
            .min_w_0()
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .relative()
            .child(result_list)
            .child(vertical_scrollbar_layer(
                "settings-search-results-scrollbar",
                &result_scroll,
            ))
            .into_any_element()
    }
}

pub(super) fn nav_row(
    tokens: &ThemeTokens,
    i18n: &I18n,
    tab: SettingsTab,
    active: bool,
    selection_surface: Option<AnyElement>,
    compact_list: bool,
    ios_grouped: bool,
) -> gpui::Div {
    let theme = tokens.ui;
    let row_height = if compact_list {
        tokens
            .metrics
            .settings_nav_entry_height
            .max(super::portable::COMPACT_SETTINGS_MIN_TOUCH_TARGET)
    } else {
        tokens.metrics.settings_nav_entry_height
    };
    // iOS 分组行复用既有徽标、文案与右箭头；单列栈首屏不显示选中高亮（见 render_settings_nav_item）。
    if ios_grouped {
        let badge = render_settings_badge(tab.settings_badge(), SETTINGS_BADGE_SIZE);
        return oxideterm_gpui_ui::ios_group_nav_row(
            tokens,
            "",
            gpui::SharedString::from(i18n.t(tab.label_key())),
            false,
            Some(oxideterm_gpui_ui::ios_group_chevron(tokens)),
        )
        .h(px(row_height))
        .when_some(selection_surface, |item, surface| item.child(surface))
        .child(
            div()
                .absolute()
                .left(px(16.0))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(badge),
        );
    }
    div()
        // Focus/hover surfaces slide with the active tab, so keep the fixed row
        // height free of padding that would stretch the 24px badge identity.
        .h(px(row_height))
        .w_full()
        .min_w_0()
        .flex_none()
        .mb(px(4.0))
        .px_3()
        .relative()
        .flex()
        .items_center()
        .gap(px(10.0))
        .rounded(px(tokens.radii.md))
        .bg(rgba(0x00000000))
        .text_size(px(tokens.metrics.form_text_font_size))
        .font_weight(gpui::FontWeight::NORMAL)
        .text_color(rgb(if active {
            0xffffff
        } else {
            theme.text
        }))
        .cursor_pointer()
        .hover(move |item| {
            if active {
                item
            } else {
                item.bg(nav_hover_background(theme))
            }
        })
        .when_some(selection_surface, |item, surface| item.child(surface))
        .child(
            div()
                .flex_none()
                .child(render_settings_badge(tab.settings_badge(), SETTINGS_BADGE_SIZE)),
        )
        .child(
            div()
                .min_w(px(0.0))
                .flex_1()
                .truncate()
                .child(i18n.t(tab.label_key())),
        )
}
