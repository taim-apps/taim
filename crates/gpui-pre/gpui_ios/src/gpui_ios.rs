//! Native iOS platform support for GPUI.
//!
//! This crate connects GPUI to UIKit, CoreText, and Metal through the shared
//! Apple renderer. It owns iOS application lifecycle, windowing, native
//! text input, safe-area and keyboard insets, and raw touch delivery.

#[cfg(target_os = "ios")]
pub mod ios;

// 编辑菜单的放行策略只在 iOS 上被 UIKit 层使用；主机上仅由单元测试使用。
#[cfg(any(target_os = "ios", test))]
mod edit_menu;

#[cfg(target_os = "ios")]
pub use ios::{
    AccessoryCallback, AccessoryItem, IosPlatform, NativeNavigationContent, NativeRouteCallback,
    PopoverAnchor, SystemAction, SystemInteractionCallback, SystemOption, SystemUiCallback,
    compact_presenter, current_platform, is_native_back_available, present_action_sheet,
    present_activity_sheet, present_option_picker, restore_regular_navigation,
    set_accessory_callback, set_route_callback, set_system_ui_callback, sync_compact_navigation,
    sync_keyboard_accessory, verify_system_bridge,
};

/// The foreground color used by the iOS status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusBarContentStyle {
    /// Light status-bar content for dark backgrounds.
    Light,
    /// Dark status-bar content for light backgrounds.
    #[default]
    Dark,
}
