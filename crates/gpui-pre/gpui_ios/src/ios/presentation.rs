//! UIKit 呈现与窄回调基座。
//!
//! 统一持有被呈现的视图控制器与一次性回调，防止 UIKit 的弱 delegate 提前释放，
//! 并阻止同一时间重复呈现系统界面。具体系统组件只负责构建控制器与注入回调。

use block2::RcBlock;
use gpui_apple::main_thread_marker;
use objc2::{
    DefinedClass, MainThreadOnly, define_class, rc::Retained, runtime::AnyObject,
    runtime::ProtocolObject,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};
use objc2_ui_kit::{
    UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle,
    UIAdaptivePresentationControllerDelegate, UIPresentationController, UIViewController,
};
use std::{
    cell::RefCell,
    ptr::NonNull,
    rc::{Rc, Weak},
};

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

/// 一次呈现的保活对象：回调处理者与默认回调都只被取走一次，
/// 重复到达的原生回调（动作点击与关闭通知先后到达）第二次取不到处理者直接忽略。
pub(crate) struct PresentationGuard {
    controller: RefCell<Option<Retained<UIViewController>>>,
    handler: RefCell<Option<Rc<dyn Fn(SystemInteractionCallback)>>>,
    default_callback: RefCell<Option<SystemInteractionCallback>>,
    // 系统关闭通知的 delegate 是弱引用，必须由 guard 强持有到关闭为止。
    dismiss_delegate: RefCell<Option<Retained<PresentationDismissDelegate>>>,
}

impl PresentationGuard {
    pub(crate) fn new(
        handler: Rc<dyn Fn(SystemInteractionCallback)>,
        default_callback: SystemInteractionCallback,
    ) -> Self {
        Self {
            controller: RefCell::new(None),
            handler: RefCell::new(Some(handler)),
            default_callback: RefCell::new(Some(default_callback)),
            dismiss_delegate: RefCell::new(None),
        }
    }

    fn set_controller(&self, controller: Retained<UIViewController>) {
        *self.controller.borrow_mut() = Some(controller);
    }

    fn set_dismiss_delegate(&self, delegate: Retained<PresentationDismissDelegate>) {
        *self.dismiss_delegate.borrow_mut() = Some(delegate);
    }

    /// 取出本次呈现唯一一次回调处理者；已被动作触发取走时返回 `None`。
    pub(crate) fn take_handler(&self) -> Option<Rc<dyn Fn(SystemInteractionCallback)>> {
        self.handler.borrow_mut().take()
    }

    /// 取出本次呈现的默认回调；只供系统关闭而无动作选择时回传取消语义。
    pub(crate) fn take_default_callback(&self) -> Option<SystemInteractionCallback> {
        self.default_callback.borrow_mut().take()
    }

    pub(crate) fn controller(&self) -> Option<Retained<UIViewController>> {
        self.controller.borrow().clone()
    }

    /// 关闭路径统一取走控制器持有权，切断「guard 持有控制器、控制器回调持有 guard」的循环持有。
    fn take_controller(&self) -> Option<Retained<UIViewController>> {
        self.controller.borrow_mut().take()
    }
}

/// 系统界面关闭后结束本次呈现并释放保活对象；只回收与 `guard` 身份相同的那一次呈现。
/// 动作点击走完成入口时已先取走处理者并回传选择结果，这里再到达只做释放、不重复回传。
fn finish(guard: &Rc<PresentationGuard>) {
    super::platform::clear_active_presentation(guard);
    let _ = guard.take_controller();
    if let Some(handler) = guard.take_handler() {
        let callback = guard
            .take_default_callback()
            .unwrap_or(SystemInteractionCallback::Dismissed);
        handler(callback);
    }
}

/// 统一呈现入口：一次只允许一个系统界面，关闭后自动释放保活对象。
/// 返回 `false` 表示已有系统界面在呈现或缺少 presenter。
///
/// 关闭有两条路径：动作/确认经完成入口回传选择结果，系统关闭（取消、下拉、点遮罩）
/// 经 `presentationControllerDidDismiss` 落到 `finish` 回传默认回调；两条路径共用
/// guard 的一次性取走语义，先到者生效，后到者只释放。
pub(crate) fn present(
    presenter: Option<Retained<UIViewController>>,
    handler: Rc<dyn Fn(SystemInteractionCallback)>,
    build: impl FnOnce(Rc<dyn Fn(SystemInteractionCallback)>) -> Retained<UIViewController>,
    default_callback: SystemInteractionCallback,
) -> bool {
    let Some(presenter) = presenter else {
        return false;
    };
    if !super::platform::is_presentation_idle() {
        return false;
    }
    let guard = Rc::new(PresentationGuard::new(handler, default_callback));
    let complete = Rc::new({
        let guard = guard.clone();
        move |callback: SystemInteractionCallback| {
            let Some(handler) = guard.take_handler() else {
                return;
            };
            let _ = guard.take_default_callback();
            super::platform::clear_active_presentation(&guard);
            // alert / action sheet 由系统自动关闭，自绘选择器需要显式 dismiss；
            // 对已在关闭中的系统控制器重复 dismiss 是无操作，两条路径统一调用。
            if let Some(controller) = guard.controller() {
                controller.dismissViewControllerAnimated_completion(true, None);
            }
            let _ = guard.take_controller();
            handler(callback);
        }
    });
    let controller = build(complete);
    guard.set_controller(controller.clone());
    // 系统手势关闭（滑动取消、下拉关闭）不走动作回调，必须靠 presentationController
    // 的关闭通知回收 guard 并回传默认回调；delegate 为弱引用，由 guard 保活。
    // delegate 只弱持有 guard（guard 强持有 delegate），避免两者循环持有导致永不释放。
    let dismiss_delegate = PresentationDismissDelegate::new(presenter.mtm(), Rc::downgrade(&guard));
    if let Some(presentation_controller) = controller.presentationController() {
        // SAFETY: delegate 存活至 guard 释放，回调期间只经 guard 的一次性语义写回。
        unsafe {
            presentation_controller.setDelegate(Some(ProtocolObject::from_ref(
                &*dismiss_delegate,
            )));
        }
    }
    guard.set_dismiss_delegate(dismiss_delegate);
    super::platform::set_active_presentation(Some(guard.clone()));
    // 呈现动画的完成回调在动画结束时即触发，不能当作关闭信号，只传 `None`。
    presenter.presentViewController_animated_completion(&controller, true, None);
    true
}

struct PresentationDismissDelegateIvars {
    // 弱持有 guard：guard 已强持有本 delegate，强引用会形成永不释放的循环。
    guard: Weak<PresentationGuard>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "TaimPresentationDismissDelegate"]
    #[ivars = PresentationDismissDelegateIvars]
    struct PresentationDismissDelegate;

    unsafe impl NSObjectProtocol for PresentationDismissDelegate {}

    unsafe impl UIAdaptivePresentationControllerDelegate for PresentationDismissDelegate {
        #[unsafe(method(presentationControllerDidDismiss:))]
        fn presentation_controller_did_dismiss(
            &self,
            _presentation_controller: &UIPresentationController,
        ) {
            if let Some(guard) = self.ivars().guard.upgrade() {
                finish(&guard);
            }
        }
    }
);

impl PresentationDismissDelegate {
    fn new(mtm: objc2::MainThreadMarker, guard: Weak<PresentationGuard>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PresentationDismissDelegateIvars { guard });
        unsafe { objc2::msg_send![super(this), init] }
    }
}

/// 最小系统弹层验证用例：呈现一个系统 action sheet 并把选择结果经窄回调回传 Rust。
/// 仅用于证明基座可用，不挂接任何业务页面或文案键。
pub(crate) fn present_verification_sheet(presenter: Option<Retained<UIViewController>>) -> bool {
    present(
        presenter,
        Rc::new(|callback| {
            log::debug!("iOS system bridge verification: {callback:?}");
        }),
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
        let guard = PresentationGuard::new(
            Rc::new(|_| {}),
            SystemInteractionCallback::Dismissed,
        );
        assert_eq!(
            guard.take_default_callback(),
            Some(SystemInteractionCallback::Dismissed)
        );
        assert_eq!(guard.take_default_callback(), None);
        assert!(guard.take_handler().is_some());
        assert!(guard.take_handler().is_none());
    }
}
