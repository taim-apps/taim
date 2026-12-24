//! UIKit 呈现与窄回调基座。
//!
//! 统一持有被呈现的视图控制器与一次性回调，防止 UIKit 的弱 delegate 提前释放，
//! 并阻止同一时间重复呈现系统界面。具体系统组件只负责构建控制器与注入回调。

use block2::RcBlock;
use gpui_apple::main_thread_marker;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::NSString;
use objc2_ui_kit::{
    UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIViewController,
};
use std::{cell::RefCell, ptr::NonNull, rc::Rc};

/// GPUI 与 UIKit 之间允许同步的四类窄回调；业务状态只由 Rust 侧实体持有。
/// 凭据不进入这些回调，也不写入 UIKit 控制器属性或日志。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemInteractionCallback {
    /// 路由变化，供后续 `UINavigationController` 转场同步导航栈。
    RouteChanged { route: String },
    /// 选项选择，供 action sheet 与系统选择器回传选中项。
    OptionSelected { index: usize, value: String },
    /// 输入文本，供系统键盘与输入框回传内容。
    TextEntered { value: String },
    /// 系统界面关闭或取消。
    Dismissed,
}

/// 一次呈现的保活对象：回调被 `take` 后只触发一次，关闭后由基座释放。
pub(crate) struct PresentationGuard {
    controller: RefCell<Option<Retained<UIViewController>>>,
    callback: RefCell<Option<SystemInteractionCallback>>,
}

impl PresentationGuard {
    pub(crate) fn new(callback: SystemInteractionCallback) -> Self {
        Self {
            controller: RefCell::new(None),
            callback: RefCell::new(Some(callback)),
        }
    }

    fn set_controller(&self, controller: Retained<UIViewController>) {
        *self.controller.borrow_mut() = Some(controller);
    }

    /// 取出本次呈现唯一一次窄回调；重复到达的原生回调返回 `None`。
    pub(crate) fn take_callback(&self) -> Option<SystemInteractionCallback> {
        self.callback.borrow_mut().take()
    }

    pub(crate) fn controller(&self) -> Option<Retained<UIViewController>> {
        self.controller.borrow().clone()
    }
}

/// 窄回调统一交给 Rust 侧订阅者；当前阶段仅基座提供接收口，不做具体路由分发。
fn dispatch(callback: &SystemInteractionCallback) {
    log::debug!("iOS system interaction: {callback:?}");
}

/// 结束当前呈现并释放保活对象；只回收与 `guard` 身份相同的那一次呈现。
fn finish(guard: &Rc<PresentationGuard>, callback: Option<SystemInteractionCallback>) {
    super::platform::clear_active_presentation(guard);
    if let Some(callback) = callback.or_else(|| guard.take_callback()) {
        dispatch(&callback);
    }
}

/// 统一呈现入口：一次只允许一个系统界面，关闭后自动释放保活对象。
/// 返回 `false` 表示已有系统界面在呈现或缺少 presenter。
pub(crate) fn present(
    presenter: Option<Retained<UIViewController>>,
    build: impl FnOnce(Rc<dyn Fn(SystemInteractionCallback)>) -> Retained<UIViewController>,
    callback: SystemInteractionCallback,
) -> bool {
    let Some(presenter) = presenter else {
        return false;
    };
    if !super::platform::is_presentation_idle() {
        return false;
    }
    let guard = Rc::new(PresentationGuard::new(callback));
    let complete = Rc::new({
        let guard = guard.clone();
        move |callback| {
            let Some(controller) = super::platform::active_controller(&guard) else {
                return;
            };
            let callback = guard.take_callback().or(Some(callback));
            controller.dismissViewControllerAnimated_completion(true, None);
            finish(&guard, callback);
        }
    });
    let controller = build(complete);
    guard.set_controller(controller.clone());
    super::platform::set_active_presentation(Some(guard.clone()));
    let on_dismiss = guard.clone();
    let completion = RcBlock::new(move || {
        finish(&on_dismiss, None);
    });
    presenter.presentViewController_animated_completion(
        &controller,
        true,
        Some(&completion),
    );
    true
}

/// 最小系统弹层验证用例：呈现一个系统 action sheet 并把选择结果经窄回调回传 Rust。
/// 仅用于证明基座可用，不挂接任何业务页面或文案键。
pub(crate) fn present_verification_sheet(presenter: Option<Retained<UIViewController>>) -> bool {
    present(
        presenter,
        |complete| {
            let mtm = main_thread_marker().expect("UIKit requires the main thread");
            let sheet = UIAlertController::alertControllerWithTitle_message_preferredStyle(
                Some(&NSString::from_str("System Bridge")),
                None,
                UIAlertControllerStyle::ActionSheet,
                mtm,
            );
            let on_confirm = complete.clone();
            let confirm = UIAlertAction::actionWithTitle_style_handler(
                Some(&NSString::from_str("Confirm")),
                UIAlertActionStyle::Default,
                Some(&RcBlock::new(move |_: NonNull<UIAlertAction>| {
                    on_confirm(SystemInteractionCallback::OptionSelected {
                        index: 0,
                        value: "confirm".into(),
                    });
                })),
                mtm,
            );
            let cancel = UIAlertAction::actionWithTitle_style_handler(
                Some(&NSString::from_str("Cancel")),
                UIAlertActionStyle::Cancel,
                Some(&RcBlock::new(move |_: NonNull<UIAlertAction>| {
                    complete(SystemInteractionCallback::Dismissed);
                })),
                mtm,
            );
            sheet.addAction(&confirm);
            sheet.addAction(&cancel);
            // SAFETY: `UIAlertController` 是 `UIViewController` 的子类，向上转换不增加引用计数。
            unsafe {
                Retained::cast_unchecked::<UIViewController>(Retained::<AnyObject>::from(sheet))
            }
        },
        SystemInteractionCallback::Dismissed,
    )
}

/// 供最小验证用例在真机/模拟器上触发，不挂接业务页面。
pub fn verify_system_bridge(presenter: Option<Retained<UIViewController>>) -> bool {
    present_verification_sheet(presenter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_delivers_callback_only_once() {
        let guard = PresentationGuard::new(SystemInteractionCallback::Dismissed);
        assert_eq!(
            guard.take_callback(),
            Some(SystemInteractionCallback::Dismissed)
        );
        assert_eq!(guard.take_callback(), None);
    }
}
