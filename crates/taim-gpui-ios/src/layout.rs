//! 宽度判定：决定当前窗口用紧凑（iPhone）还是常规（iPad）壳布局。
//!
//! 判定只看可用尺寸，不看设备型号：iPad 分屏或 Slide Over 变窄时退回紧凑布局，
//! 而 iPhone 横屏只是变宽、不应升级为常规布局，因此按较短边而不是横向宽度判定。

use gpui::{Pixels, Size};

/// 常规布局要求的最短边下限：iPad 竖屏最短边约 744pt，iPhone 横屏最长边虽大，最短边仍不足 440pt。
pub const REGULAR_MIN_SHORT_EDGE: f32 = 700.0;

/// 两套壳布局的形态。后续阶段分别对应底部 Tab 与侧栏两套导航。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayoutMode {
    /// 单列导航 + 底部 Tab，对应 iPhone 与 iPad 的窄分屏。
    Compact,
    /// 侧栏 + 标签页 + 主区域，对应 iPad。
    Regular,
}

impl LayoutMode {
    /// 按窗口可用尺寸选择布局。
    pub fn for_viewport(viewport: Size<Pixels>) -> Self {
        let short_edge = f32::from(viewport.width.min(viewport.height));
        if short_edge >= REGULAR_MIN_SHORT_EDGE {
            Self::Regular
        } else {
            Self::Compact
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{px, size};

    /// 阈值必须按最短边判定：iPhone 横屏变宽不能升级为常规布局，
    /// iPad 分屏变窄必须退回紧凑布局。
    #[test]
    fn layout_mode_follows_the_short_edge() {
        let cases = [
            ("iPhone 竖屏", 402.0, 874.0, LayoutMode::Compact),
            ("iPhone 横屏", 874.0, 402.0, LayoutMode::Compact),
            ("iPad 竖屏", 820.0, 1180.0, LayoutMode::Regular),
            ("iPad 横屏", 1180.0, 820.0, LayoutMode::Regular),
            ("iPad Slide Over", 320.0, 1180.0, LayoutMode::Compact),
            (
                "阈值边界",
                REGULAR_MIN_SHORT_EDGE,
                REGULAR_MIN_SHORT_EDGE,
                LayoutMode::Regular,
            ),
            (
                "阈值下沿",
                REGULAR_MIN_SHORT_EDGE - 1.0,
                REGULAR_MIN_SHORT_EDGE,
                LayoutMode::Compact,
            ),
        ];
        for (scenario, width, height, expected) in cases {
            let actual = LayoutMode::for_viewport(size(px(width), px(height)));
            assert_eq!(actual, expected, "{scenario}: {width}x{height}");
        }
    }
}
