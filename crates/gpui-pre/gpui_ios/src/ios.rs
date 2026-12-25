//! UIKit-backed implementation details for the iOS GPUI platform.
//!
//! OxideTerm modification: `keyboard` and `keyboard_inset` come from Parallax's
//! iOS patch series; see crates/gpui-pre/gpui/OXIDETERM_PATCHES.md. 键盘动画与工具栏由 UIKit 同步，
//! 本仓库不再逐帧采样弹簧曲线，见 `keyboard_accessory`。

mod application;
mod display;
mod document_picker;
mod events;
mod keyboard;
mod keyboard_accessory;
mod keyboard_inset;
mod navigation;
mod platform;
mod presentation;
mod system_ui;
mod text_input;
mod window;

use std::cell::{Cell, RefCell};

pub(super) struct CallbackSlot<T> {
    value: RefCell<Option<T>>,
    generation: Cell<u64>,
}

impl<T> Default for CallbackSlot<T> {
    fn default() -> Self {
        Self {
            value: RefCell::new(None),
            generation: Cell::new(0),
        }
    }
}

impl<T> CallbackSlot<T> {
    pub(super) fn set(&self, value: T) {
        self.generation.set(self.generation.get().wrapping_add(1));
        drop(self.value.replace(Some(value)));
    }

    pub(super) fn take(&self) -> Option<T> {
        // Even an empty take can mean the focused handler was withdrawn during a callback.
        self.generation.set(self.generation.get().wrapping_add(1));
        self.value.borrow_mut().take()
    }

    pub(super) fn with<R>(&self, callback: impl FnOnce(&mut T) -> R) -> Option<R> {
        let mut value = self.value.borrow_mut().take()?;
        let generation = self.generation.get();
        let result = callback(&mut value);
        // Do not resurrect a handler that application code replaced or removed.
        if self.generation.get() == generation {
            drop(self.value.replace(Some(value)));
        }
        Some(result)
    }
}

pub(crate) use display::*;
pub use navigation::{
    NativeNavigationContent, NativeRouteCallback, compact_presenter, is_native_back_available,
    restore_regular_navigation, set_route_callback, sync_compact_navigation,
};
pub use platform::*;
pub use presentation::{SystemInteractionCallback, verify_system_bridge};
pub use system_ui::{
    PopoverAnchor, SystemAction, SystemOption, SystemUiCallback, present_action_sheet,
    present_activity_sheet, present_option_picker, set_system_ui_callback,
};
pub use keyboard_accessory::{
    AccessoryCallback, AccessoryItem, set_accessory_callback, sync_keyboard_accessory,
};
pub use window::set_status_bar_style;
pub(crate) use window::*;

/// Returns the native platform implementation for iOS.
pub fn current_platform(_headless: bool) -> std::rc::Rc<dyn gpui::Platform> {
    std::rc::Rc::new(IosPlatform::new())
}
