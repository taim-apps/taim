//! 紧凑布局的触屏规格常量。
//!
//! 顶部导航栏与底部 Tab 栏由 UIKit 的 `UINavigationController` 与
//! `UITabBarController` 绘制；GPUI 只保留触屏命中区下限供入口行复用。

/// 触摸命中区下限（Apple HIG 的点按目标最小尺寸）。
pub const MIN_TOUCH_TARGET: f32 = 44.0;
