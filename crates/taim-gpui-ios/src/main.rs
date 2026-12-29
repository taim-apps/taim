//! Taim 的 iOS / iPadOS 移动外壳入口。
//!
//! 与 macOS 侧一致，App 的主可执行文件由 Rust `bin` 提供，Xcode target 只负责组装与签名；
//! 入口写法参照 `crates/gpui-pre/gpui_ios/examples/ios.rs`。

mod app;
mod ai_drawer;
mod app_lock;
mod app_lock_gate;
mod auth_gate;
mod command_palette;
mod connection_flow;
mod connection_progress;
mod forwards;
mod fonts;
mod host_key_gate;
mod layout;
mod membership;
mod navigation;
mod pane_layout;
mod quick_commands;
mod root;
mod session;
mod sftp;

fn main() {
    // 可行性验证：确认桌面业务宿主可作为库编入 iOS 目标。
    let _ = oxideterm_gpui_app::WorkspaceApp::new_for_mobile;
    app::run();
}
