//! 根视图：阶段 1 只验证窗口与布局判定，导航与页面在阶段 4 接入。

use gpui::{Context, Render, Window, div, prelude::*, rgb};

use crate::layout::LayoutMode;

pub struct RootView {
    layout: LayoutMode,
}

impl RootView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            layout: LayoutMode::Compact,
        }
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // 每帧按当前可用尺寸重算：旋转、分屏与 Slide Over 都会改变它。
        self.layout = LayoutMode::for_viewport(window.viewport_size());

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(rgb(0x101622))
            .text_color(rgb(0xf5f7ff))
            .child(div().text_3xl().child("Taim"))
            .child(div().text_lg().child(match self.layout {
                LayoutMode::Compact => "compact",
                LayoutMode::Regular => "regular",
            }))
    }
}
