//! 移动外壳的启动流程：只负责搭建 GPUI 应用与主窗口，业务装配留给后续阶段。

use gpui::{App, AppContext, WindowOptions};
use oxideterm_gpui_shell::PortableAssets;

use crate::{app_lock_gate::AppLockGate, fonts};

/// 启动 iOS / iPadOS 应用。
///
/// `gpui_ios` 在 iOS 上通过 `UIApplication::main` 接管主线程并进入 UIKit 主循环，
/// 因此这里不返回。
pub fn run() {
    // 会员与支付走进程级后端客户端；部署档位与桌面端一致，由 `TAIM_ENV` 决定。
    let taim_env = base_config::TaimEnv::from_env().unwrap_or(base_config::TaimEnv::Prod);
    process_runtime::install_api_client(&base_config::ApiProfile::for_env(taim_env))
        .expect("failed to build the process-wide API client");
    gpui_platform::application()
        .with_assets(PortableAssets)
        .run(|cx: &mut App| {
            fonts::register_ios_fonts(cx).expect("failed to register bundled iOS fonts");
            // 根视图是应用锁拦截层：已配置锁时先展示拦截页，解锁后才构造壳视图。
            cx.open_window(WindowOptions::default(), |window, cx| {
                cx.new(|cx| AppLockGate::new(window, cx))
            })
            .expect("failed to open the Taim iOS window");
            cx.activate(true);
        });
}
