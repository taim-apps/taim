//! 终端工具栏的系统键盘附件（input accessory）承载。
//!
//! 工具栏挂在文本输入视图的 `inputAccessoryView` 上：键盘升起时随键盘上移、
//! 收起时由 UIKit 收起，不再占用 GPUI 内容区。工具栏按钮只回传预定义的动作 id，
//! 文本输入内容本身不进入这里，也不写入 UIKit 控制器属性或日志。

use std::{cell::RefCell, rc::Rc};

use gpui_apple::main_thread_marker;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    sel,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString};
use objc2_ui_kit::{
    UIBarButtonItem, UIBarButtonItemStyle, UIBarButtonSystemItem, UIResponder, UIToolbar, UIView,
};

use super::presentation::SystemInteractionCallback;

/// 工具栏按钮动作的唯一接收口；回传的 id 由 Rust 侧映射为预定义控制序列或页面动作。
pub type AccessoryCallback = dyn Fn(SystemInteractionCallback);

/// 附件工具栏中的一个按钮规格；文案已由调用方完成国际化。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccessoryItem {
    pub id: String,
    pub label: String,
}

thread_local! {
    // 主线程强持有响应者、工具栏与动作目标，避免 UIKit 的弱引用提前释放。
    static ACTIVE_RESPONDER: RefCell<Option<Retained<UIResponder>>> = const { RefCell::new(None) };
    static ACTIVE_TOOLBAR: RefCell<Option<Retained<UIToolbar>>> = const { RefCell::new(None) };
    static ACTIVE_TARGET: RefCell<Option<Retained<AccessoryTarget>>> = const { RefCell::new(None) };
    static ACCESSORY_CALLBACK: RefCell<Option<Rc<AccessoryCallback>>> = const { RefCell::new(None) };
    static ACTIVE_SIGNATURE: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}

/// 窗口创建时登记文本输入响应者；附件视图由它的 `inputAccessoryView` 返回。
pub(super) fn register_responder(responder: Retained<UIResponder>) {
    ACTIVE_RESPONDER.with_borrow_mut(|slot| *slot = Some(responder));
}

/// 设置工具栏按钮动作的唯一接收口；由应用壳在初始化时注入一次。
pub fn set_accessory_callback(callback: Option<Rc<AccessoryCallback>>) {
    ACCESSORY_CALLBACK.with_borrow_mut(|slot| *slot = callback);
}

fn dispatch(callback: SystemInteractionCallback) {
    ACCESSORY_CALLBACK.with_borrow(|slot| {
        if let Some(handler) = slot {
            handler(callback);
        }
    });
}

/// 当前应作为 `inputAccessoryView` 返回的工具栏；无会话等非工具栏页面返回 `None`。
pub(super) fn current_accessory_view() -> Option<Retained<UIView>> {
    ACTIVE_TOOLBAR.with_borrow(|slot| slot.as_ref().map(|toolbar| toolbar.clone().into_super()))
}

/// 同步附件工具栏按钮；签名未变时直接返回，不在每帧重建系统工具栏。
pub fn sync_keyboard_accessory(items: &[AccessoryItem]) -> bool {
    let Some(mtm) = main_thread_marker() else {
        return false;
    };
    let signature: Vec<(String, String)> =
        items.iter().map(|item| (item.id.clone(), item.label.clone())).collect();
    let unchanged = ACTIVE_SIGNATURE.with_borrow(|active| *active == signature);
    if unchanged {
        return true;
    }

    let toolbar = if items.is_empty() {
        None
    } else {
        let target = AccessoryTarget::new(mtm);
        ACTIVE_TARGET.with_borrow_mut(|slot| *slot = Some(target.clone()));
        let toolbar = UIToolbar::initWithFrame(
            UIToolbar::alloc(mtm),
            CGRect::new(CGPoint::ZERO, CGSize::new(0., 44.)),
        );
        let mut buttons: Vec<Retained<UIBarButtonItem>> = Vec::new();
        let spacer = |buttons: &mut Vec<Retained<UIBarButtonItem>>| {
            // SAFETY: flexibleSpace 系统项不带 target/action，allocator 由 mtm 创建。
            let item = unsafe {
                UIBarButtonItem::initWithBarButtonSystemItem_target_action(
                    UIBarButtonItem::alloc(mtm),
                    UIBarButtonSystemItem::FlexibleSpace,
                    None,
                    None,
                )
            };
            buttons.push(item);
        };
        spacer(&mut buttons);
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                spacer(&mut buttons);
            }
            // SAFETY: target 为本模块的 AccessoryTarget，action 由它实现。
            let button = unsafe {
                UIBarButtonItem::initWithTitle_style_target_action(
                    UIBarButtonItem::alloc(mtm),
                    Some(&NSString::from_str(&item.label)),
                    UIBarButtonItemStyle::Plain,
                    Some(target.as_ref()),
                    Some(sel!(accessoryTapped:)),
                )
            };
            button.setTag(index as isize);
            // 工具栏高度 44pt 配合最小宽度保证触控目标不小于 44pt。
            // SAFETY: UIBarItem 暴露 setWidth:，参数为 CGFloat。
            unsafe {
                let _: () = msg_send![&*button, setWidth: 44.0f64];
            }
            buttons.push(button);
        }
        spacer(&mut buttons);
        let refs: Vec<&UIBarButtonItem> = buttons.iter().map(|b| b.as_ref()).collect();
        toolbar.setItems(Some(&NSArray::from_slice(&refs)));
        Some(toolbar)
    };

    ACTIVE_TOOLBAR.with_borrow_mut(|slot| *slot = toolbar);
    ACTIVE_SIGNATURE.with_borrow_mut(|slot| *slot = signature);
    // 附件集合变化后让第一响应者重新取用 inputAccessoryView；不在响应者时 UIKit 会忽略。
    ACTIVE_RESPONDER.with_borrow(|slot| {
        if let Some(responder) = slot {
            responder.reloadInputViews();
        }
    });
    true
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "TaimKeyboardAccessoryTarget"]
    #[ivars = AccessoryTargetIvars]
    struct AccessoryTarget;

    unsafe impl NSObjectProtocol for AccessoryTarget {}

    impl AccessoryTarget {
        /// 只回传按钮位置对应的 id；按钮创建顺序与同步签名一致。
        #[unsafe(method(accessoryTapped:))]
        fn accessory_tapped(&self, sender: &UIBarButtonItem) {
            let index = sender.tag();
            let item = ACTIVE_SIGNATURE.with_borrow(|signature| {
                signature
                    .get(index.max(0) as usize)
                    .map(|(id, _)| id.clone())
            });
            if let Some(id) = item {
                dispatch(SystemInteractionCallback::OptionSelected {
                    index: index.max(0) as usize,
                    value: id,
                });
            }
        }
    }
);

struct AccessoryTargetIvars;

impl AccessoryTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AccessoryTargetIvars);
        unsafe { msg_send![super(this), init] }
    }
}

