//! 紧凑布局的顶部标题栏与底部 Tab 栏。
//!
//! 两块都是触屏语义：只响应点按，不设置悬停或指针样式；
//! 每个可点元素的命中区域都不小于 44pt。

use gpui::{
    AnyElement, App, ClickEvent, IntoElement, SharedString, Window, div, prelude::*, px, rgb, svg,
};
use oxideterm_gpui_ui::icons::LucideIcon;
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;

use super::MobileTab;

/// 触摸命中区下限（Apple HIG 的点按目标最小尺寸）。
pub const MIN_TOUCH_TARGET: f32 = 44.0;

/// 二级页面的返回按钮：`depth > 1` 时才出现，根部不拦截系统手势。
///
/// `action` 是按钮的无障碍名称，`destination` 是返回目标（上一页标题），
/// 同时作为可见文案与描述，两者都不依赖子文本节点被无障碍树暴露。
fn back_button(
    tokens: &ThemeTokens,
    action: String,
    destination: SharedString,
    on_back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = tokens.ui;
    div()
        .id("mobile-compact-back")
        .flex_none()
        .flex()
        .items_center()
        .gap(px(2.0))
        .min_w(px(MIN_TOUCH_TARGET))
        .h(px(MIN_TOUCH_TARGET))
        .pl(px(6.0))
        .pr(px(10.0))
        .rounded(px(10.0))
        .text_color(rgb(theme.accent))
        .role(gpui::Role::Button)
        .aria_label(action)
        .aria_description(destination.clone())
        .child(
            svg()
                .path(LucideIcon::ChevronLeft.path())
                .size(px(22.0))
                .text_color(rgb(theme.accent)),
        )
        .child(
            div()
                .text_size(px(16.0))
                .max_w(px(120.0))
                .truncate()
                .child(destination),
        )
        .on_click(on_back)
        .into_any_element()
}

/// 顶部标题栏。`safe_top` 来自 `window.insets().safe_area.top`，让标题避开刘海与状态栏。
pub fn compact_top_bar(
    tokens: &ThemeTokens,
    i18n: &I18n,
    title: SharedString,
    back_label: Option<SharedString>,
    safe_top: f32,
    trailing: Option<AnyElement>,
    on_back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = tokens.ui;
    let has_back = back_label.is_some();
    div()
        .id("mobile-compact-top-bar")
        .flex_none()
        .w_full()
        .flex()
        .flex_row()
        .items_end()
        .h(px(safe_top + MIN_TOUCH_TARGET))
        .pl(px(4.0))
        .pr(px(12.0))
        .bg(rgb(theme.bg_panel))
        .border_b_1()
        .border_color(rgb(theme.border))
        .when_some(back_label, |bar, label| {
            // 可见文案是上一页标题，按钮的无障碍名称用动作名，两者互补。
            bar.child(back_button(
                tokens,
                i18n.t("command_palette.cmd_go_back"),
                label,
                on_back,
            ))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h(px(MIN_TOUCH_TARGET))
                .flex()
                .items_center()
                .when(!has_back, |row| row.pl(px(12.0)))
                .child(
                    div()
                        .id("mobile-compact-title")
                        // 标题是子文本节点，默认不会进入无障碍树，因此显式声明为一级标题。
                        .role(gpui::Role::Heading)
                        .aria_level(1)
                        .aria_label(title.clone())
                        .text_size(px(17.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme.text))
                        .truncate()
                        .child(title),
                ),
        )
        .when(!has_back, |bar| {
            // 根页面没有返回按钮时，用无障碍标签说明当前页，避免标题栏成为纯装饰。
            bar.child(
                div()
                    .flex_none()
                    .h(px(MIN_TOUCH_TARGET))
                    .flex()
                    .items_center()
                    .text_size(px(12.0))
                    .text_color(rgb(theme.text_muted))
                    .child(i18n.t("layout.empty.title")),
            )
        })
        .children(trailing)
        .into_any_element()
}

/// 底部 Tab 栏。`safe_bottom` 来自 `window.insets().safe_area.bottom`，为 iPhone 的手势条让位。
pub fn compact_bottom_bar(
    tokens: &ThemeTokens,
    i18n: &I18n,
    active: MobileTab,
    safe_bottom: f32,
    on_select: impl Fn(MobileTab, &ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = tokens.ui;
    // 每个 Tab 各自注册一个 'static 点击回调，循环内共享同一份 handler 只能经 Rc 复制。
    let on_select = std::rc::Rc::new(on_select);
    let mut bar = div()
        .id("mobile-compact-tab-bar")
        .role(gpui::Role::TabList)
        .flex_none()
        .w_full()
        .flex()
        .flex_row()
        .items_start()
        .pb(px(safe_bottom))
        .bg(rgb(theme.bg_panel))
        .border_t_1()
        .border_color(rgb(theme.border));
    for tab in MobileTab::ALL {
        let selected = tab == active;
        let color = if selected {
            theme.accent
        } else {
            theme.text_muted
        };
        let label = i18n.t(tab.label_key());
        let on_select = on_select.clone();
        bar = bar.child(
            div()
                .id(gpui::ElementId::Name(
                    format!("mobile-tab-{:?}", tab).into(),
                ))
                .role(gpui::Role::Tab)
                .aria_selected(selected)
                .aria_label(label.clone())
                .flex_1()
                .min_w(px(MIN_TOUCH_TARGET))
                .min_h(px(MIN_TOUCH_TARGET))
                .pt(px(7.0))
                .pb(px(5.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(3.0))
                .text_color(rgb(color))
                .child(
                    svg()
                        .path(tab.icon().path())
                        .size(px(23.0))
                        .text_color(rgb(color)),
                )
                .child(div().text_size(px(10.0)).text_color(rgb(color)).child(label))
                .on_click(move |event, window, cx| on_select(tab, event, window, cx)),
        );
    }
    bar.into_any_element()
}
