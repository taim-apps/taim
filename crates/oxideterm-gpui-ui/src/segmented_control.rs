use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, ScrollHandle, ScrollEvent,
    Styled, Window, div, prelude::*, px, relative, rgb, rgba,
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

/// 高亮块的滑动轨道。
///
/// 位置轨道在连续选择之间保留速度，只有用户切换才播放动画；
/// 恢复页面或策略变化时直接落到目标位置。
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
            policy.from(previous_left),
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
    // Stale previous indices are presentation history, not animation intent.
    // Only an explicit user transition may turn that history into movement.
    let motion = should_animate_selection(options, active_index, previous_index)
        .then(|| segmented_control_motion(tokens))
        .flatten();
    let animation_id = (id, format!("{previous_index}-to-{active_index}"));
    // The outer control already supplies its inset. The moving highlight must
    // fill the option cell so its size matches the pre-animation selection.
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
    let indicator: AnyElement = match motion {
        None => indicator.left(relative(active_left)).into_any_element(),
        Some(motion) if !motion.spatial => indicator
            .left(relative(active_left))
            .with_animation(
                animation_id,
                Animation::new(motion.duration),
                |indicator, progress| indicator.opacity(progress),
            )
            .into_any_element(),
        Some(motion) => indicator
            .with_animation(
                animation_id,
                Animation::new(motion.duration).with_easing(crate::motion::ease_in_out_cubic),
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

pub fn segmented_control_item(tokens: &ThemeTokens, label: String, active: bool) -> Div {
    segmented_control_item_content(
        tokens,
        active,
        div()
            .w_full()
            .text_align(gpui::TextAlign::Center)
            .child(label)
            .into_any_element(),
    )
}

/// 按内容宽度排布的页签。
///
/// 均分宽度会把长文案压到与相邻页签重叠，而填满容器宽度的分段控件必须能
/// 容纳宽度差异很大的本地化文案。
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, InteractiveElement, Render, TestAppContext, size};

    /// 设置页顶部页签的夹具：文案宽度差异大，且容器比内容窄。
    ///
    /// 回归测试:页签曾按等分宽度排布,长文案被压到与相邻页签重叠,
    /// 窄窗口下整排页签挤成一团。
    struct SwitcherFixture {
        tokens: ThemeTokens,
        labels: Vec<String>,
        active_index: usize,
    }

    impl Render for SwitcherFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let items = self
                .labels
                .iter()
                .enumerate()
                .map(|(index, label)| {
                    segmented_control_item_auto_sized(
                        &self.tokens,
                        label.clone(),
                        index == self.active_index,
                    )
                    .debug_selector(|| format!("segmented-control-item-{index}"))
                    .into_any_element()
                })
                .collect::<Vec<_>>();
            segmented_control(
                &self.tokens,
                "settings-switcher",
                SegmentedControlOptions::new(self.active_index, self.active_index, items.len()),
                items,
            )
        }
    }

    /// 页面页签文案宽度差异明显时，页签不得被压缩到与相邻页签重叠。
    #[gpui::test]
    fn wide_option_labels_do_not_overlap_neighbours(cx: &mut TestAppContext) {
        let labels = [
            "显示".to_string(),
            "Shell 集成与触发器".to_string(),
            "日志".to_string(),
        ];
        let (_, cx) = cx.add_window_view(|_, _| SwitcherFixture {
            tokens: oxideterm_theme::default_tokens(),
            labels: labels.to_vec(),
            active_index: 1,
        });
        cx.simulate_resize(size(px(220.0), px(120.0)));
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let first = cx.debug_bounds("segmented-control-item-0").expect("first item");
        let second = cx
            .debug_bounds("segmented-control-item-1")
            .expect("long item");
        let third = cx
            .debug_bounds("segmented-control-item-2")
            .expect("third item");

        // 长文案页签必须保留内容宽度：被压缩就说明退回了等分排布。
        assert!(
            second.size.width > first.size.width * 2,
            "长文案页签应保持内容宽度: second={second:?} first={first:?}"
        );
        // 相邻页签不得重叠。
        assert!(
            first.right() <= second.left(),
            "相邻页签不得重叠: first={first:?} second={second:?}"
        );
        assert!(
            second.right() <= third.left(),
            "相邻页签不得重叠: second={second:?} third={third:?}"
        );
    }

    /// 选中高亮块必须与选中页签对齐，而不是按等分比例定位。
    #[gpui::test]
    fn selection_indicator_aligns_with_the_active_option(cx: &mut TestAppContext) {
        let labels = [
            "显示".to_string(),
            "Shell 集成与触发器".to_string(),
            "日志".to_string(),
        ];
        let (_, cx) = cx.add_window_view(|_, _| SwitcherFixture {
            tokens: oxideterm_theme::default_tokens(),
            labels: labels.to_vec(),
            active_index: 1,
        });
        cx.simulate_resize(size(px(700.0), px(120.0)));
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let indicator = cx
            .debug_bounds(SEGMENTED_CONTROL_INDICATOR_SELECTOR)
            .expect("selection indicator");
        let active = cx
            .debug_bounds("segmented-control-item-1")
            .expect("active item");

        assert!(
            f32::from(indicator.origin.x - active.origin.x).abs() < 1.0,
            "高亮块左边缘应与选中页签对齐: indicator={indicator:?} active={active:?}"
        );
        assert!(
            f32::from(indicator.size.width - active.size.width).abs() < 1.0,
            "高亮块宽度应与选中页签一致: indicator={indicator:?} active={active:?}"
        );
    }

    /// 容器窄于页签总宽时，整行必须能横向滚动，滚轮才能看到被裁掉的页签。
    #[gpui::test]
    fn overflowing_row_scrolls_horizontally_on_wheel(cx: &mut TestAppContext) {
        let labels = [
            "显示".to_string(),
            "Shell 集成与触发器".to_string(),
            "日志".to_string(),
            "外观".to_string(),
        ];
        let (_, cx) = cx.add_window_view(|_, _| SwitcherFixture {
            tokens: oxideterm_theme::default_tokens(),
            labels: labels.to_vec(),
            active_index: 0,
        });
        // 窗口必须比页签总宽窄，否则不会产生横向溢出。
        cx.simulate_resize(size(px(220.0), px(120.0)));
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let before = cx
            .debug_bounds("segmented-control-item-3")
            .expect("last item before scroll");
        let row_before = cx
            .debug_bounds(SEGMENTED_CONTROL_ROW_SELECTOR)
            .expect("scroll row before scroll");

        // 鼠标必须落在滚动行上，滚轮事件才会命中该行。
        cx.simulate_mouse_move(row_before.center(), None, gpui::Modifiers::default());
        // 向下滚（负增量）应当把内容向右推进，露出末尾页签。
        cx.simulate_event(gpui::ScrollEvent {
            position: row_before.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-60.0))),
            ..Default::default()
        });
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let after = cx
            .debug_bounds("segmented-control-item-3")
            .expect("last item after scroll");
        assert!(
            after.origin.x < before.origin.x,
            "横向滚动后末尾页签应向左移动: before={before:?} after={after:?}"
        );

        // 滚动后高亮块必须仍与选中页签对齐：高亮块位于滚动内容里，
        // 不能被固定在视口上。
        let indicator = cx
            .debug_bounds(SEGMENTED_CONTROL_INDICATOR_SELECTOR)
            .expect("indicator after scroll");
        let active = cx
            .debug_bounds("segmented-control-item-0")
            .expect("active item after scroll");
        assert!(
            f32::from(indicator.origin.x - active.origin.x).abs() < 1.0,
            "滚动后高亮块左边缘应仍与选中页签对齐: indicator={indicator:?} active={active:?}"
        );
        assert!(
            f32::from(indicator.size.width - active.size.width).abs() < 1.0,
            "滚动后高亮块宽度应仍与选中页签一致: indicator={indicator:?} active={active:?}"
        );
    }

    #[test]
    fn selection_motion_follows_all_four_profiles() {
        use oxideterm_theme::{UiMotion, UiMotionProfile, default_tokens};

        for (profile, expected) in [
            (UiMotionProfile::Off, None),
            (UiMotionProfile::Reduced, Some((120, false))),
            (UiMotionProfile::Normal, Some((200, true))),
            (UiMotionProfile::Fast, Some((110, true))),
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
