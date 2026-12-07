//! 原生窗口句柄：把 `NSWindow` 的地址交给需要它的原生 API。
//!
//! macOS 的原生购买面板可以锚定到指定窗口（`Product.purchase(confirmIn:)`）。
//! 锚定与不锚定的差别不是外观：系统挑选锚点时可能把面板摆到屏幕边缘，
//! 确认按钮因此被裁掉，界面上看不到「购买」入口。
//!
//! ## 线程约束
//!
//! `NSWindow` 是主线程对象：取它的地址只能在主线程做。
//! 这里**不接管所有权**：只把地址读出来交给工作线程上的原生调用。
//! `storekit-rs` 的窗口版购买接口会在调用期间自行持有窗口，
//! 因此只要调用发生时窗口还活着即可。

use gpui::Window;

/// 原生窗口的地址。
///
/// 指针以 `usize` 传递：它是 FFI 地址，不是 Rust 引用，
/// 跨线程传递时不触发借用检查，也不依赖目标指针类型的线程约束。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeWindowPtr(usize);

impl NativeWindowPtr {
    /// 地址；`0` 表示没有可用窗口。
    pub fn as_usize(self) -> usize {
        self.0
    }
}

/// 取得当前窗口的原生地址。
///
/// 拿不到时返回空指针：调用方据此走不锚定的原生路径，
/// 而不是让购买直接不可用。
#[cfg(target_os = "macos")]
pub fn native_window_ptr(window: &Window) -> NativeWindowPtr {
    use objc2::rc::Retained;
    use objc2_app_kit::NSView;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return NativeWindowPtr(0);
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return NativeWindowPtr(0);
    };
    // SAFETY: GPUI 交出的是自己那个仍存活的 `NSView`，
    // 它的 `window` 返回所属的 `NSWindow`。
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let native_window: Retained<objc2_app_kit::NSWindow> = match view.window() {
        Some(window) => window,
        None => return NativeWindowPtr(0),
    };
    NativeWindowPtr(Retained::as_ptr(&native_window).cast::<u8>() as usize)
}

#[cfg(not(target_os = "macos"))]
pub fn native_window_ptr(_window: &Window) -> NativeWindowPtr {
    // 只有 macOS 有原生购买面板可锚定。
    NativeWindowPtr(0)
}
