use gpui::{Div, Styled, div, px};

/// 卡片内的纵向堆叠容器。
///
/// 纵向堆叠必须用 flex 列而不是 grid：grid 未声明列模板时会生成一条
/// `auto` 隐式轨道，轨道按内容的最大宽度定尺，长文案整行不折行地冲出
/// 卡片右边界；flex 列在交叉轴拉伸子项，子项拿到确定宽度，文本才会按
/// 卡片宽度折行。
///
/// `min_w(0)` 同样不可省：作为可伸缩 flex 子项时，缺省的最小尺寸是内容
/// 尺寸，子项不会收缩到容器宽度以内，长文案依然会溢出。
pub fn vertical_stack() -> Div {
    div().min_w(px(0.0)).flex().flex_col()
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, TestAppContext,
        Window, div, px,
    };

    use super::vertical_stack;

    const CARD_WIDTH: f32 = 320.0;
    const LONG_TEXT: &str = "这是一段很长的说明文字，用来验证纵向堆叠是否会把内容挤出卡片右边界，这段文字会一直延伸到超过三百二十像素的宽度，确保它必然需要折行才能放得下，否则这个测试就失去意义了";

    /// 复刻设置卡片里"标签 + 说明"的纵向堆叠结构。
    ///
    /// 堆叠容器是行式 flex 容器里 `min_w(0) + flex_1 + flex_basis` 的子项，
    /// 与 `network_checkbox_row` 等设置项一致。
    struct FieldStackFixture;

    impl Render for FieldStackFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(CARD_WIDTH))
                .border_1()
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            vertical_stack()
                                .flex_1()
                                .flex_basis(px(CARD_WIDTH))
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .debug_selector(|| "label".to_string())
                                        .child("标题"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .debug_selector(|| "hint".to_string())
                                        .child(LONG_TEXT),
                                ),
                        ),
                )
        }
    }

    /// 纵向堆叠中的长文案必须折行并留在卡片内。
    ///
    /// 回归测试：纵向堆叠曾用 grid 实现，未声明列模板时 Taffy 生成 `auto`
    /// 隐式轨道并按内容最大宽度定尺，说明文案整行不折行地冲出卡片右边界
    /// （实测 598px 宽度落在 320px 卡片里）。改为 flex 列后子项拿到确定
    /// 宽度，文本按卡片宽度折行。
    #[gpui::test]
    fn vertical_stack_keeps_long_text_inside_the_card(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| FieldStackFixture);
        cx.simulate_resize(gpui::size(px(600.0), px(300.0)));
        cx.update(|window, app| {
            window.draw(app).clear(app);
        });

        let label = cx.debug_bounds("label").expect("label bounds");
        let hint = cx.debug_bounds("hint").expect("hint bounds");

        assert!(
            label.right() <= px(CARD_WIDTH),
            "标签不得超出卡片右边界: label={label:?}"
        );
        assert!(
            hint.right() <= px(CARD_WIDTH),
            "说明文案不得超出卡片右边界: hint={hint:?}"
        );
        // 折行后的说明文案高度大于单行行高，说明它确实按卡片宽度换行。
        assert!(
            hint.size.height > px(12.0),
            "说明文案应按卡片宽度折行: hint={hint:?}"
        );
    }
}
