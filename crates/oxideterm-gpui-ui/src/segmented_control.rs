use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, ScrollHandle, ScrollEvent, Styled,
    Window, div, prelude::*, px, relative, rgb, rgba,
};
use oxideterm_theme::ThemeTokens;

use crate::{color_for_background, theme_card_shadow, theme_glass_card_background_alpha};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SegmentedControlOptions {
    pub active_index: usize,
    pub previous_index: usize,
    pub item_count: usize,
    pub user_transition_active: bool,
    pub has_background_image: bool,
    pub layout: SegmentedControlLayout,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SegmentedControlLayout {
    Fill,
    Compact { width: f32 },
    Underline { width: f32 },
}

impl SegmentedControlOptions {
    pub const fn new(active_index: usize, previous_index: usize, item_count: usize) -> Self {
        Self {
            active_index,
            previous_index,
            item_count,
            user_transition_active: false,
            has_background_image: false,
            layout: SegmentedControlLayout::Fill,
        }
    }

    pub const fn user_transition_active(mut self, user_transition_active: bool) -> Self {
        self.user_transition_active = user_transition_active;
        self
    }

    pub const fn has_background_image(mut self, has_background_image: bool) -> Self {
        self.has_background_image = has_background_image;
        self
    }

    pub const fn underline(mut self, width: f32) -> Self {
        self.layout = SegmentedControlLayout::Underline { width };
        self
    }

    pub const fn compact(mut self, width: f32) -> Self {
        self.layout = SegmentedControlLayout::Compact { width };
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SegmentedControlMotion {
    pub duration: Duration,
    pub spatial: bool,
}

/// Disabled motion returns no transition at all. Callers must not construct a
/// zero-duration GPUI animation because it still participates in scheduling.
pub fn segmented_control_motion(tokens: &ThemeTokens) -> Option<SegmentedControlMotion> {
    tokens.motion.enabled.then_some(SegmentedControlMotion {
        duration: Duration::from_millis(tokens.motion.normal_duration_ms),
        spatial: tokens.motion.spatial_enabled,
    })
}

fn should_animate_selection(
    options: SegmentedControlOptions,
    active_index: usize,
    previous_index: usize,
) -> bool {
    options.user_transition_active && previous_index != active_index
}

pub fn segmented_control(
    tokens: &ThemeTokens,
    id: impl Into<ElementId>,
    options: SegmentedControlOptions,
    items: Vec<AnyElement>,
) -> AnyElement {
    match options.layout {
        // 固定宽度布局的页签数量少、文案短，等分宽度既不溢出又能填满控件，
        // 沿用原有的等分高亮定位。
        SegmentedControlLayout::Compact { .. } | SegmentedControlLayout::Underline { .. } => {
            fixed_width_segmented_control(tokens, id.into(), options, items).into_any_element()
        }
        SegmentedControlLayout::Fill => {
            FillSegmentedControl::new(tokens, id.into(), options, items).into_any_element()
        }
    }
}

/// 固定宽度布局的分段控件：选项等分填满控件，高亮按等分比例定位。
fn fixed_width_segmented_control(
    tokens: &ThemeTokens,
    id: ElementId,
    options: SegmentedControlOptions,
    items: Vec<AnyElement>,
) -> Div {
    let item_count = options.item_count.max(1);
    let active_index = options.active_index.min(item_count - 1);
    let previous_index = options.previous_index.min(item_count - 1);
    let item_width = 1.0 / item_count as f32;
    let active_left = active_index as f32 * item_width;
    let previous_left = previous_index as f32 * item_width;
    let animate = should_animate_selection(options, active_index, previous_index);
    let indicator = div()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .w(relative(item_width))
        .rounded(px(tokens.radii.md));
    let indicator = match options.layout {
        SegmentedControlLayout::Underline { .. } => indicator
            .top(gpui::auto())
            .h(px(2.0))
            .rounded_none()
            .bg(rgb(tokens.ui.accent)),
        SegmentedControlLayout::Compact { .. } => indicator
            .border_1()
            .border_color(color_for_background(
                tokens.ui.border,
                options.has_background_image,
                0xb3,
            ))
            .bg(color_for_background(
                tokens.ui.bg_panel,
                options.has_background_image,
                theme_glass_card_background_alpha(tokens),
            ))
            .shadow(theme_card_shadow(tokens)),
        SegmentedControlLayout::Fill => unreachable!("Fill 由 FillSegmentedControl 承载"),
    };
    let indicator: AnyElement = match animate {
        false => indicator.left(relative(active_left)).into_any_element(),
        true => indicator
            .left(relative(active_left))
            .with_animation(
                (id, format!("{previous_index}-to-{active_index}")),
                Animation::new(Duration::from_millis(tokens.motion.normal_duration_ms)),
                move |indicator, progress| {
                    indicator.left(relative(crate::motion::lerp(
                        previous_left,
                        active_left,
                        progress,
                    )))
                },
            )
            .into_any_element(),
    };

    let mut inner = div().relative().w_full().flex().flex_row().child(indicator);
    for item in items {
        inner = inner.child(item);
    }

    match options.layout {
        SegmentedControlLayout::Fill => unreachable!("Fill 由 FillSegmentedControl 承载"),
        SegmentedControlLayout::Compact { width } | SegmentedControlLayout::Underline { width } => {
            div().flex_none().w(px(width)).max_w_full().child(inner)
        }
    }
}

/// A stable position track carries velocity through repeated selections. Only
/// user navigation animates; restoring a page or changing policy settles it.
pub fn selection_indicator(
    tokens: &ThemeTokens,
    id: impl Into<ElementId>,
    indicator: Div,
    previous_left: f32,
    active_left: f32,
    animate: bool,
) -> AnyElement {
    let id = id.into();
    let mut policy =
        crate::motion::spatial_spring(tokens, crate::motion::MotionDuration::Control, active_left);
    if !animate {
        policy = policy.playback(gpui::SpringPlayback::Completed);
    }
    let reduced = tokens.motion.enabled && !tokens.motion.spatial_enabled && animate;
    let indicator = if reduced {
        crate::motion::fade_in(
            tokens,
            (id.clone(), format!("fade-{active_left}")),
            indicator,
            crate::motion::MotionDuration::Control,
        )
    } else {
        indicator.into_any_element()
    };
    // The outer positioned element remains the same in all four profiles.
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w_full()
        .child(indicator)
        .with_spring(
            (id, "position"),
            policy.from(previous_left).with_epsilon(0.0005),
            |element, left| element.left(relative(left)),
        )
        .into_any_element()
}

/// 高亮块的调试选择器，供布局回归测试确认它与选中页签对齐。
const SEGMENTED_CONTROL_INDICATOR_SELECTOR: &str = "segmented-control-indicator";

/// 页签滚动行的调试选择器，供滚动回归测试确认整行确实可以横向位移。
const SEGMENTED_CONTROL_ROW_SELECTOR: &str = "segmented-control-row";

/// 一个选项格在滚动行内容坐标系里的位置与宽度。
///
/// 本地化页签文案宽度差异很大，选中高亮只能依据实测位置定位，不能把控件
/// 等分成若干份后按比例换算。
#[derive(Clone, Copy, Debug, PartialEq)]
struct SegmentedControlCell {
    left: f32,
    width: f32,
}

/// 读取实测到的选项格。
///
/// 高亮块是滚动行的第一个子元素，因此页签在子元素序列里的下标整体后移一位。
/// 实测值来自上一帧的布局结果：布局完成前拿不到页签位置。
fn measured_cell(
    scroll_handle: &ScrollHandle,
    item_index: usize,
) -> Option<SegmentedControlCell> {
    let row = scroll_handle.bounds();
    let cell = scroll_handle.bounds_for_item(item_index + 1)?;
    Some(SegmentedControlCell {
        left: f32::from(cell.origin.x) - f32::from(row.origin.x),
        width: f32::from(cell.size.width),
    })
}

/// 实测页签是否与布局时使用的一致。
fn same_cell(left: Option<SegmentedControlCell>, right: Option<SegmentedControlCell>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => {
            (left.left - right.left).abs() < 0.5 && (left.width - right.width).abs() < 0.5
        }
        (None, None) => true,
        _ => false,
    }
}

/// 页签滚动的水平位移。
///
/// GPUI 的滚轮增量是负向偏移，这里保持与工作区标签栏一致的浏览器式正向
/// `scrollLeft` 语义：内容右移时正向值递增。
fn segmented_control_scroll_x_after_wheel(
    current_scroll_x: f32,
    wheel_delta: f32,
    max_scroll: f32,
) -> f32 {
    (current_scroll_x - wheel_delta).clamp(0.0, max_scroll)
}

/// 填满容器宽度的分段控件：页签按内容宽度排布，宽度不足时整行横向滚动。
///
/// 均分宽度会把长文案压到与相邻页签重叠，而本地化文案宽度差异大，均分假设
/// 根本不成立。高亮块依据实测页签位置定位。
struct FillSegmentedControl {
    id: ElementId,
    tokens: ThemeTokens,
    options: SegmentedControlOptions,
    items: Vec<AnyElement>,
    rendered: Option<AnyElement>,
}

/// 布局阶段测得的页签几何，用于在预绘制阶段判断高亮位置是否已经过时。
struct SegmentedControlLayoutState {
    scroll_handle: ScrollHandle,
    active_cell: Option<SegmentedControlCell>,
}

impl IntoElement for FillSegmentedControl {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl FillSegmentedControl {
    fn new(
        tokens: &ThemeTokens,
        id: ElementId,
        options: SegmentedControlOptions,
        items: Vec<AnyElement>,
    ) -> Self {
        Self {
            id,
            tokens: *tokens,
            options,
            items,
            rendered: None,
        }
    }

    fn active_index(&self) -> usize {
        let item_count = self.options.item_count.max(1);
        self.options.active_index.min(item_count - 1)
    }

    fn previous_index(&self) -> usize {
        let item_count = self.options.item_count.max(1);
        self.options.previous_index.min(item_count - 1)
    }

    fn build_indicator(
        &self,
        animation_id: impl Into<ElementId>,
        motion: Option<SegmentedControlMotion>,
        active_cell: Option<SegmentedControlCell>,
        previous_cell: Option<SegmentedControlCell>,
    ) -> AnyElement {
        // 高亮块的基础外观在两处复用：静止态与空间过渡的起点。
        let build_base = || {
            div()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .rounded(px(self.tokens.radii.md))
                .bg(rgba((self.tokens.ui.accent << 8) | 0x26))
                .debug_selector(|| SEGMENTED_CONTROL_INDICATOR_SELECTOR.to_string())
        };
        let Some(active_cell) = active_cell else {
            // 尚未完成布局时没有可信的页签位置，先不绘制高亮。
            return build_base().left(px(0.0)).w(px(0.0)).into_any_element();
        };
        let resting = build_base().left(px(active_cell.left)).w(px(active_cell.width));
        match motion {
            None => resting.into_any_element(),
            Some(motion) if !motion.spatial => resting
                .with_animation(
                    animation_id,
                    Animation::new(motion.duration),
                    |indicator, progress| indicator.opacity(progress),
                )
                .into_any_element(),
            Some(motion) => {
                let Some(previous_cell) = previous_cell else {
                    return resting
                        .with_animation(
                            animation_id,
                            Animation::new(motion.duration),
                            |indicator, progress| indicator.opacity(progress),
                        )
                        .into_any_element();
                };
                build_base().with_animation(
                    animation_id,
                    Animation::new(motion.duration)
                        .with_easing(crate::motion::ease_in_out_cubic),
                    move |indicator, progress| {
                        // 页签宽度不等分，选中态的宽度必须独立插值。
                        indicator
                            .left(px(crate::motion::lerp(
                                previous_cell.left,
                                active_cell.left,
                                progress,
                            )))
                            .w(px(crate::motion::lerp(
                                previous_cell.width,
                                active_cell.width,
                                progress,
                            )))
                    },
                )
                .into_any_element()
            }
        }
    }
}

impl Element for FillSegmentedControl {
    type RequestLayoutState = SegmentedControlLayoutState;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, SegmentedControlLayoutState) {
        // 滚动句柄必须跨帧保持，才能读到上一页签的实测位置。
        let scroll_handle =
            window.with_element_state(id.unwrap(), |state: Option<ScrollHandle>, _window| {
                let handle = state.unwrap_or_else(ScrollHandle::new);
                (handle.clone(), handle)
            });
        let active_cell = measured_cell(&scroll_handle, self.active_index());
        let previous_cell = measured_cell(&scroll_handle, self.previous_index());
        let motion = should_animate_selection(
            self.options,
            self.active_index(),
            self.previous_index(),
        )
        .then(|| segmented_control_motion(&self.tokens))
        .flatten();
        let animation_id = (
            self.id.clone(),
            format!("{}-to-{}", self.previous_index(), self.active_index()),
        );
        let indicator =
            self.build_indicator(animation_id, motion, active_cell, previous_cell);

        // 高亮块是滚动行的第一个子元素：既是页签下标后移一位的原因，
        // 也保证它绘制在页签文字之下。
        let mut row = div()
            .id((self.id.clone(), "segmented-control-row"))
            .relative()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_row()
            .overflow_hidden()
            .track_scroll(&scroll_handle)
            .debug_selector(|| SEGMENTED_CONTROL_ROW_SELECTOR.to_string())
            .child(indicator);
        for item in self.items.drain(..) {
            row = row.child(item);
        }
        let wheel_handle = scroll_handle.clone();
        let row = row.on_scroll(move |event, window, cx| {
            handle_segmented_control_wheel(&wheel_handle, event, window, cx);
        });

        let mut container = div()
            .w_full()
            .rounded(px(self.tokens.radii.lg))
            .border_1()
            .border_color(rgb(self.tokens.ui.border))
            .bg(color_for_background(
                self.tokens.ui.bg_card,
                self.options.has_background_image,
                theme_glass_card_background_alpha(&self.tokens),
            ))
            .shadow(theme_card_shadow(&self.tokens))
            .p(px(8.0))
            .child(row)
            .into_any_element();
        let layout = container.request_layout(window, cx);
        self.rendered = Some(container);
        (
            layout,
            SegmentedControlLayoutState {
                scroll_handle,
                active_cell,
            },
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: gpui::Bounds<Pixels>,
        request_layout: &mut SegmentedControlLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.rendered.as_mut().unwrap().prepaint(window, cx);
        // 布局完成后才拿得到实测页签尺寸。尺寸与布局时使用的不一致说明高亮
        // 位置已经过时，需要再排一帧把它挪到正确位置。
        let current = measured_cell(&request_layout.scroll_handle, self.active_index());
        if !same_cell(current, request_layout.active_cell) {
            window.request_animation_frame();
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: gpui::Bounds<Pixels>,
        _: &mut SegmentedControlLayoutState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.rendered.as_mut().unwrap().paint(window, cx);
    }
}

/// 把滚轮增量映射为横向滚动位移。
///
/// 没有溢出时不吞掉滚轮事件，设置页正文仍需能正常纵向滚动。
fn handle_segmented_control_wheel(
    scroll_handle: &ScrollHandle,
    event: &ScrollEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let max_scroll = f32::from(scroll_handle.max_offset().x);
    if max_scroll <= 1.0 {
        return;
    }
    let delta = event.delta.pixel_delta(window.line_height());
    let wheel_delta = if delta.y != Pixels::ZERO {
        f32::from(delta.y)
    } else {
        f32::from(delta.x)
    };
    if wheel_delta == 0.0 {
        return;
    }
    let current_scroll_x = (-f32::from(scroll_handle.offset().x)).clamp(0.0, max_scroll);
    let next_scroll_x =
        segmented_control_scroll_x_after_wheel(current_scroll_x, wheel_delta, max_scroll);
    if (next_scroll_x - current_scroll_x).abs() < 0.01 {
        // 已经滚到边界：不吞掉事件，交给外层容器继续纵向滚动。
        return;
    }
    scroll_handle.set_offset(Point::new(px(-next_scroll_x), px(0.0)));
    window.refresh();
    cx.stop_propagation();
}


/// Computes a total width for an equal-width compact/underline segmented
/// control in `[min_total_width, max_total_width]` so the widest localized
/// segment (including optional leading icon and trailing badge) fits without
/// clipping inside its `1 / item_count` cell.
pub fn estimate_segmented_control_width<'a>(
    tokens: &ThemeTokens,
    min_total_width: f32,
    max_total_width: f32,
    has_icon: bool,
    items: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
) -> f32 {
    let mut count = 0usize;
    let mut widest_item = 0.0_f32;
    let font_size = tokens.metrics.ui_text_sm;
    let badge_font = tokens.metrics.ui_text_xs;
    // Match segmented_control_item_content horizontal padding (px(12) * 2),
    // optional 16px icon + 8px gap, and breathing room around text.
    let icon_chrome = if has_icon { 24.0 } else { 0.0 };
    let base_chrome = 24.0 + icon_chrome + 16.0;

    for (label, badge) in items {
        count += 1;
        let label_w = crate::estimate_text_width(label, font_size);
        let badge_w = badge
            .filter(|text| !text.is_empty())
            .map(|text| 4.0 + 16.0 + crate::estimate_text_width(text, badge_font))
            .unwrap_or(0.0);
        widest_item = widest_item.max((label_w + badge_w + base_chrome).ceil());
    }

    if count == 0 {
        return min_total_width;
    }
    let total = (widest_item * count as f32).ceil();
    total.clamp(min_total_width, max_total_width.max(min_total_width))
}

pub fn segmented_control_item(tokens: &ThemeTokens, label: String, active: bool) -> Div {
    segmented_control_item_content(
        tokens,
        active,
        div()
            .w_full()
            .min_w_0()
            .truncate()
            .text_align(gpui::TextAlign::Center)
            .child(label)
            .into_any_element(),
    )
}

pub fn segmented_control_item_content(
    tokens: &ThemeTokens,
    active: bool,
    child: AnyElement,
) -> Div {
    segmented_control_item_content_sized(tokens, active, child, false)
}

/// 按内容宽度排布的页签内容。
fn segmented_control_item_content_auto_sized(
    tokens: &ThemeTokens,
    active: bool,
    child: AnyElement,
) -> Div {
    segmented_control_item_content_sized(tokens, active, child, true)
}

fn segmented_control_item_content_sized(
    tokens: &ThemeTokens,
    active: bool,
    child: AnyElement,
    auto_sized: bool,
) -> Div {
    let theme = tokens.ui;
    let item = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(tokens.radii.md))
        .overflow_hidden()
        .px(px(12.0))
        .py(px(6.0))
        .whitespace_nowrap()
        .text_align(gpui::TextAlign::Center)
        .text_size(px(tokens.metrics.ui_text_sm))
        .text_color(if active {
            rgb(theme.accent)
        } else {
            rgb(theme.text_muted)
        })
        .cursor_pointer();
    // 内容宽度的页签不允许收缩，否则长文案仍会被压窄到与相邻页签重叠。
    let item = if auto_sized {
        item.flex_none()
    } else {
        item.flex_1().min_w(px(0.0))
    };
    item.hover(move |style| {
        if active {
            style
        } else {
            style.bg(rgb(theme.bg_hover)).text_color(rgb(theme.text))
        }
    })
    .child(child)
}

/// 内容宽度的页签：宽度由文案决定，不参与等分。
pub fn segmented_control_item_auto_sized(tokens: &ThemeTokens, label: String, active: bool) -> Div {
    segmented_control_item_content_auto_sized(
        tokens,
        active,
        div()
            .text_align(gpui::TextAlign::Center)
            .child(label)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, InteractiveElement, Render, TestAppContext, Window, size};

    struct SelectionView {
        index: usize,
        previous: usize,
        animated: bool,
    }

    impl Render for SelectionView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(200.0))
                .h(px(40.0))
                .relative()
                .child(selection_indicator(
                    &oxideterm_theme::default_tokens(),
                    "selection",
                    div()
                        .absolute()
                        .w(px(50.0))
                        .h_full()
                        .debug_selector(|| "indicator".into()),
                    self.previous as f32 / 4.0,
                    self.index as f32 / 4.0,
                    self.animated,
                ))
        }
    }

    #[gpui::test]
    fn selection_motion_reverses_from_current_position_and_programmatic_changes_snap(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|_, _| SelectionView {
            index: 0,
            previous: 0,
            animated: false,
        });
        cx.simulate_resize(size(px(300.0), px(100.0)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        view.update(cx, |view, cx| {
            view.previous = 0;
            view.index = 3;
            view.animated = true;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let moving = cx.debug_bounds("indicator").unwrap().left();
        assert!((f32::from(moving) - 89.1).abs() <= 0.6);
        view.update(cx, |view, cx| {
            view.previous = 3;
            view.index = 1;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(cx.debug_bounds("indicator").unwrap().left(), moving);
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
        });
        assert_eq!(cx.debug_bounds("indicator").unwrap().left(), px(50.0));
        cx.update(|window, cx| assert_eq!(window.simulate_next_frame(cx), 0));
        view.update(cx, |view, cx| {
            view.previous = 1;
            view.index = 2;
            view.animated = false;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(cx.debug_bounds("indicator").unwrap().left(), px(100.0));
    }
    #[test]
    fn selection_motion_follows_all_four_profiles() {
        use oxideterm_theme::{UiMotion, UiMotionProfile, default_tokens};

        for (profile, expected) in [
            (UiMotionProfile::Off, None),
            (UiMotionProfile::Reduced, Some((120, false))),
            (UiMotionProfile::Normal, Some((150, true))),
            (UiMotionProfile::Fast, Some((120, true))),
        ] {
            let mut tokens = default_tokens();
            tokens.motion = UiMotion::from_profile(profile);
            assert_eq!(
                segmented_control_motion(&tokens)
                    .map(|motion| (motion.duration.as_millis(), motion.spatial)),
                expected,
                "{profile:?}"
            );
        }
    }

    #[test]
    fn settled_transition_suppresses_stale_previous_index_motion() {
        let settled = SegmentedControlOptions::new(3, 0, 5);
        let user_transition = settled.user_transition_active(true);

        assert!(!should_animate_selection(settled, 3, 0));
        assert!(should_animate_selection(user_transition, 3, 0));
    }

    #[test]
    fn estimate_segmented_control_width_scales_equal_cells_for_long_labels_and_badges() {
        let tokens = oxideterm_theme::default_tokens();

        let compact = estimate_segmented_control_width(
            &tokens,
            200.0,
            420.0,
            false,
            [("Source", None), ("Split", None)],
        );
        assert_eq!(compact, 200.0);

        let french = estimate_segmented_control_width(
            &tokens,
            260.0,
            540.0,
            true,
            [("Installées", Some("18")), ("Marché des extensions", None)],
        );
        assert!(
            french > 400.0 && french <= 540.0,
            "expected French segmented control to widen for equal-width cells, got {french}"
        );

        let with_updates_badge = estimate_segmented_control_width(
            &tokens,
            260.0,
            640.0,
            true,
            [
                ("Installées", Some("18")),
                ("Marché des extensions", Some("2 mises à jour")),
            ],
        );
        assert!(with_updates_badge > french);

        let capped = estimate_segmented_control_width(
            &tokens,
            260.0,
            460.0,
            true,
            [
                ("Installées", Some("18")),
                ("Marché des extensions", Some("2 mises à jour")),
            ],
        );
        assert_eq!(capped, 460.0);
    }

    #[test]
    fn wheel_scroll_stays_within_the_scrollable_range() {
        // 向上滚动（正增量）回到更靠左的位置，向下滚动（负增量）向右推进。
        assert_eq!(
            segmented_control_scroll_x_after_wheel(0.0, 40.0, 120.0),
            0.0
        );
        assert_eq!(
            segmented_control_scroll_x_after_wheel(30.0, 40.0, 120.0),
            0.0
        );
        assert_eq!(
            segmented_control_scroll_x_after_wheel(100.0, 40.0, 120.0),
            60.0
        );
        assert_eq!(
            segmented_control_scroll_x_after_wheel(0.0, -40.0, 120.0),
            40.0
        );
        assert_eq!(
            segmented_control_scroll_x_after_wheel(30.0, -40.0, 120.0),
            70.0
        );
        // 不得超过可滚动范围。
        assert_eq!(
            segmented_control_scroll_x_after_wheel(100.0, -40.0, 120.0),
            120.0
        );
    }
}
