//! iOS 分组卡片：统一 iPhone / iPadOS 列表的卡片容器、行与细分隔线。
//!
//! 只在 iOS 编译期启用；桌面端沿用既有系统设置分组侧栏与细分隔线，避免两套视觉互相影响。

use gpui::{AnyElement, Div, ParentElement, Styled, div, prelude::*, px, rgb, rgba};
use oxideterm_theme::ThemeTokens;

use crate::icons::LucideIcon;

/// 卡片圆角比桌面分组更大，贴近 iOS 系统设置的分组卡片。
const GROUP_CARD_RADIUS: f32 = 12.0;
const GROUP_CARD_INSET: f32 = 16.0;
const GROUP_CARD_GAP: f32 = 12.0;
/// 行内分隔线相对左侧图标内缩，与 iOS 系统设置列表一致。
const ROW_SEPARATOR_INSET: f32 = 56.0;
const ROW_ICON_SIZE: f32 = 28.0;
const ROW_ICON_RADIUS: f32 = 7.0;
const ROW_ICON_GLYPH_SIZE: f32 = 16.0;

#[inline]
pub const fn is_ios_compact_sheet() -> bool {
    cfg!(target_os = "ios")
}

#[inline]
pub const fn is_ios_grouped_cards() -> bool {
    cfg!(target_os = "ios")
}

/// 分组卡片容器：复用主题令牌的表面色与描边，卡片之间留出间隙。
pub fn ios_group_card(tokens: &ThemeTokens) -> Div {
    let ui = tokens.ui;
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(GROUP_CARD_RADIUS))
        .bg(rgb(ui.bg_card))
        .border_1()
        .border_color(rgba((ui.border << 8) | 0x40))
}

/// 卡片外层滚动/排列容器：统一左右留白与卡片间距。
pub fn ios_grouped_list(tokens: &ThemeTokens) -> Div {
    div()
        .size_full()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(GROUP_CARD_GAP))
        .px(px(GROUP_CARD_INSET))
        .pt(px(GROUP_CARD_INSET))
        .bg(rgb(tokens.ui.bg))
}

/// 卡片内行间细分隔线；`inset` 控制左侧内缩（通常是图标加内边距宽度）。
pub fn ios_group_separator(tokens: &ThemeTokens, inset: f32) -> Div {
    div()
        .h(px(1.0))
        .ml(px(inset))
        .bg(rgb(tokens.ui.divider))
}

/// 标题式分组行：设置页卡片内的纯行（无图标），左侧留白与图标行文字对齐。
pub fn ios_group_row(tokens: &ThemeTokens, height: Option<f32>) -> Div {
    let mut row = div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(GROUP_CARD_INSET));
    if let Some(height) = height {
        row = row.h(px(height));
    }
    row.text_size(px(tokens.metrics.form_text_font_size))
        .text_color(rgb(tokens.ui.text))
}

/// 行左侧彩色圆角图标：使用现有主题强调色与 lucide 图标路径。
pub fn ios_group_icon(tokens: &ThemeTokens, icon: &'static str) -> gpui::AnyElement {
    let ui = tokens.ui;
    div()
        .w(px(ROW_ICON_SIZE))
        .h(px(ROW_ICON_SIZE))
        .flex_none()
        .rounded(px(ROW_ICON_RADIUS))
        .bg(rgb(ui.accent))
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui::svg()
                .path(icon)
                .size(px(ROW_ICON_GLYPH_SIZE))
                .text_color(rgb(ui.bg_card)),
        )
        .into_any_element()
}

/// 行右侧箭头：入口行和可下钻行的统一尾件。
pub fn ios_group_chevron(tokens: &ThemeTokens) -> gpui::AnyElement {
    gpui::svg()
        .path(LucideIcon::ChevronRight.path())
        .size(px(16.0))
        .text_color(rgb(tokens.ui.text_muted))
        .into_any_element()
}

/// 卡片式入口行（左侧彩色圆角图标 + 标题 + 右箭头或自定义尾件），用于 Profile 等入口列表。
pub fn ios_group_nav_row(
    tokens: &ThemeTokens,
    icon: &'static str,
    label: gpui::SharedString,
    selected: bool,
    trailing: Option<AnyElement>,
) -> Div {
    ios_group_nav_row_with_leading(tokens, icon, None, label, selected, trailing)
}

/// 左侧图标为自带配色的徽标资源（如设置分组徽标）时走此入口，保持行内正常占位。
pub fn ios_group_nav_row_with_leading(
    tokens: &ThemeTokens,
    icon: &'static str,
    leading_badge: Option<AnyElement>,
    label: gpui::SharedString,
    selected: bool,
    trailing: Option<AnyElement>,
) -> Div {
    let row = ios_group_row(tokens, Some(tokens.metrics.settings_nav_entry_height.max(44.0)));
    let row = if selected {
        row.bg(rgb(tokens.ui.nav_selected))
    } else {
        row
    };
    let mut row = row.child(if let Some(badge) = leading_badge {
        div()
            .w(px(ROW_ICON_SIZE))
            .h(px(ROW_ICON_SIZE))
            .flex_none()
            .items_center()
            .justify_center()
            .child(badge)
            .into_any_element()
    } else if icon.is_empty() {
        div()
            .w(px(ROW_ICON_SIZE))
            .h(px(ROW_ICON_SIZE))
            .flex_none()
            .into_any_element()
    } else {
        ios_group_icon(tokens, icon)
    });
    row = row
        .child(div().min_w_0().flex_1().truncate().child(label))
        .child(trailing.unwrap_or_else(|| ios_group_chevron(tokens)));
    row
}

/// 行间分隔线（图标行的标准内缩）。
pub fn ios_group_row_separator(tokens: &ThemeTokens) -> Div {
    ios_group_separator(tokens, ROW_SEPARATOR_INSET)
}
