//! 移动外壳的启动流程：只负责搭建 GPUI 应用与主窗口，业务装配留给后续阶段。

use gpui::{App, AppContext, WindowOptions};
use oxideterm_gpui_shell::PortableAssets;

use crate::root::RootView;

/// 启动 iOS / iPadOS 应用。
///
/// `gpui_ios` 在 iOS 上通过 `UIApplication::main` 接管主线程并进入 UIKit 主循环，
/// 因此这里不返回。
pub fn run() {
    gpui_platform::application()
        .with_assets(PortableAssets)
        .run(|cx: &mut App| {
            cx.open_window(WindowOptions::default(), |window, cx| {
                cx.new(|cx| RootView::new(window, cx))
            })
            .expect("failed to open the Taim iOS window");
            cx.activate(true);
        });
}
