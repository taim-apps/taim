//! Taim 的 iOS / iPadOS 移动外壳入口。
//!
//! 与 macOS 侧一致，App 的主可执行文件由 Rust `bin` 提供，Xcode target 只负责组装与签名；
//! 入口写法参照 `crates/gpui-pre/gpui_ios/examples/ios.rs`。

mod app;
mod app_lock;
mod app_lock_gate;
mod forwards;
mod layout;
mod navigation;
mod quick_commands;
mod root;
mod session;
mod sftp;

fn main() {
    app::run();
}
