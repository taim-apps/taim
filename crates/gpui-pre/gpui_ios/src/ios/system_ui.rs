//! 系统界面：action sheet / 确认弹层、分享面板、扁平单选选择器。
//!
//! 三类界面都复用基座 `present` 的单次呈现、回调只触发一次与关闭释放语义；
//! 文案与选项 id 由宿主以已预定义的字符串传入，系统侧不写死业务文案、
//! 不持有凭据，调用方给定的 `destructive` 只决定系统动作样式。

use std::{cell::RefCell, ptr::NonNull, rc::Rc};

use block2::RcBlock;
use gpui_apple::main_thread_marker;
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{
    UIActivityType, UIActivityViewController, UIAlertAction, UIAlertActionStyle, UIAlertController,
    UIAlertControllerStyle, UIBarButtonItem, UIBarButtonItemStyle, UIColor, UIPickerView,
    UIPickerViewDataSource, UIPickerViewDelegate, UIToolbar, UIUserInterfaceSizeClass,
    UITraitEnvironment, UIViewAutoresizing, UIViewController,
};

use super::platform;
use super::presentation::{SystemInteractionCallback, present};

/// 系统界面回调接收口；由宿主（taim-gpui-ios）注入，经弱实体异步入口写回 Rust 实体。
pub type SystemUiCallback = dyn Fn(SystemInteractionCallback);

thread_local! {
    // 系统界面的唯一回调由应用壳在初始化时注入；完成/取消都只经这一条窄通道回传。
    static SYSTEM_UI_CALLBACK: RefCell<Option<Rc<SystemUiCallback>>> = const { RefCell::new(None) };
    // 选择器的 dataSource / delegate 为弱引用，必须强持有到界面关闭；
    // 下一次选择器呈现时直接替换，旧控制器随之释放。
    static ACTIVE_PICKER: RefCell<Option<Retained<SystemPickerController>>> = const {
        RefCell::new(None)
    };
}

/// 注册系统界面回调接收口；由应用壳在初始化时注入一次。
pub fn set_system_ui_callback(callback: Option<Rc<SystemUiCallback>>) {
    SYSTEM_UI_CALLBACK.with_borrow_mut(|slot| *slot = callback);
}

fn dispatch(callback: SystemInteractionCallback) {
    SYSTEM_UI_CALLBACK.with_borrow(|slot| {
        if let Some(handler) = slot.as_ref() {
            handler(callback);
        }
    });
}

/// action sheet / 确认弹层中的一个动作规格；文案由调用方以已本地化字符串传入。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SystemAction {
    /// 回传给宿主的预定义 id；不回传界面文案本身用于业务判断。
    pub id: String,
    /// 已本地化的展示文案。
    pub label: String,
    /// 破坏性动作（删除等）与普通动作严格按调用方给定的样式区分，不在桥接层写死业务文案。
    pub destructive: bool,
}

/// 扁平单选选择器中的一个选项；两级选择（提供方 + 模型）属页面接入，不在此展开。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SystemOption {
    /// 回传给宿主的预定义 id。
    pub id: String,
    /// 已本地化的展示文案。
    pub label: String,
}

/// iPad popover 锚点：宿主已知的触发视图矩形（presenter 视图坐标系）。
/// 无锚点时 action sheet 回退 alert 样式；分享/选择器以 presenter 视图中心为
/// 系统要求的 popover 锚点，避免在 iPad 上因缺锚点崩溃，不猜测业务视图位置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverAnchor {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn is_regular_width(presenter: &UIViewController) -> bool {
    let Some(view) = presenter.view() else {
        return false;
    };
    // SAFETY: 主线程只读 trait collection 尺寸类。
    unsafe { view.traitCollection().horizontalSizeClass() == UIUserInterfaceSizeClass::Regular }
}

fn center_anchor(presenter: &UIViewController) -> Option<PopoverAnchor> {
    let view = presenter.view()?;
    let bounds = view.bounds();
    Some(PopoverAnchor {
        x: bounds.origin.x + bounds.size.width / 2.0,
        y: bounds.origin.y + bounds.size.height / 2.0,
        width: 1.0,
        height: 1.0,
    })
}

fn apply_popover_anchor(
    controller: &UIViewController,
    presenter: &UIViewController,
    anchor: Option<PopoverAnchor>,
) {
    let Some(popover) = controller.popoverPresentationController() else {
        return;
    };
    let Some(source_view) = presenter.view() else {
        return;
    };
    let anchor = anchor.or_else(|| center_anchor(presenter));
    let Some(anchor) = anchor else {
        return;
    };
    popover.setSourceView(Some(&source_view));
    popover.setSourceRect(CGRect::new(
        CGPoint::new(anchor.x, anchor.y),
        CGSize::new(anchor.width.max(1.0), anchor.height.max(1.0)),
    ));
}

/// 用 `UIAlertController` 呈现 action sheet / 确认弹层。
/// iPad 上 action sheet 必须有 popover 锚点：无锚点时改用 alert 样式兜底，不空白、不崩溃。
pub fn present_action_sheet(
    title: Option<String>,
    message: Option<String>,
    actions: Vec<SystemAction>,
    cancel_label: Option<String>,
    anchor: Option<PopoverAnchor>,
) -> bool {
    if actions.is_empty() {
        return false;
    }
    platform::spawn_on_main_thread(move |presenter| {
        let Some(presenter) = presenter else {
            return;
        };
        let Some(mtm) = main_thread_marker() else {
            return;
        };
        let style = if anchor.is_none() && is_regular_width(&presenter) {
            UIAlertControllerStyle::Alert
        } else {
            UIAlertControllerStyle::ActionSheet
        };
        let handler: Rc<SystemUiCallback> = Rc::new(dispatch);
        let presenter_for_build = presenter.clone();
        present(
            Some(presenter),
            handler,
            |complete| {
                let title_ns = title.as_deref().map(NSString::from_str);
                let message_ns = message.as_deref().map(NSString::from_str);
                let sheet = UIAlertController::alertControllerWithTitle_message_preferredStyle(
                    title_ns.as_deref(),
                    message_ns.as_deref(),
                    style,
                    mtm,
                );
                for (index, action) in actions.iter().enumerate() {
                    let on_select = complete.clone();
                    let id = action.id.clone();
                    let ui_action = UIAlertAction::actionWithTitle_style_handler(
                        Some(&NSString::from_str(&action.label)),
                        if action.destructive {
                            UIAlertActionStyle::Destructive
                        } else {
                            UIAlertActionStyle::Default
                        },
                        Some(&RcBlock::new(move |_: NonNull<UIAlertAction>| {
                            on_select(SystemInteractionCallback::OptionSelected {
                                index,
                                value: id.clone(),
                            });
                        })),
                        mtm,
                    );
                    sheet.addAction(&ui_action);
                }
                if let Some(label) = &cancel_label {
                    let on_cancel = complete.clone();
                    let cancel = UIAlertAction::actionWithTitle_style_handler(
                        Some(&NSString::from_str(label)),
                        UIAlertActionStyle::Cancel,
                        Some(&RcBlock::new(move |_: NonNull<UIAlertAction>| {
                            on_cancel(SystemInteractionCallback::Dismissed);
                        })),
                        mtm,
                    );
                    sheet.addAction(&cancel);
                }
                let controller: Retained<UIViewController> = sheet.into_super();
                if style == UIAlertControllerStyle::ActionSheet {
                    apply_popover_anchor(&controller, &presenter_for_build, anchor);
                }
                controller
            },
            SystemInteractionCallback::Dismissed,
        );
    });
    true
}

/// 用 `UIActivityViewController` 呈现系统分享面板；活动项由调用方给出文件路径或 URL，关闭后统一回传 `Dismissed`。
/// 与 `open_with_system` 的 open-in 菜单并存：分享面板负责发送到其它应用，不替换现有打开方式。
pub fn present_activity_sheet(items: Vec<String>, anchor: Option<PopoverAnchor>) -> bool {
    if items.is_empty() {
        return false;
    }
    platform::spawn_on_main_thread(move |presenter| {
        let Some(presenter) = presenter else {
            return;
        };
        let Some(mtm) = main_thread_marker() else {
            return;
        };
        let mut urls: Vec<Retained<NSURL>> = Vec::new();
        for item in &items {
            // 本地路径优先按 file URL 构造，避免被当作相对 URL；其余按字符串 URL 构造。
            let url = if item.starts_with('/') {
                NSURL::from_file_path(item.as_str())
            } else {
                NSURL::URLWithString(&NSString::from_str(item))
                    .or_else(|| NSURL::from_file_path(item.as_str()))
            };
            if let Some(url) = url {
                urls.push(url);
            }
        }
        if urls.is_empty() {
            return;
        }
        let handler: Rc<SystemUiCallback> = Rc::new(dispatch);
        let presenter_for_build = presenter.clone();
        present(
            Some(presenter),
            handler,
            |complete| {
                let refs: Vec<&NSURL> = urls.iter().map(|url| url.as_ref()).collect();
                let ns_items_typed = NSArray::<NSURL>::from_slice(&refs);
                // 系统接口期望元素类型擦除的数组；元素均为 NSURL，擦除泛型不改变对象布局。
                let ns_items: Retained<NSArray> =
                    unsafe { Retained::cast_unchecked(ns_items_typed) };
                // SAFETY: 活动项数组元素为 NSURL，与系统期望的活动项类型一致。
                let controller = unsafe {
                    UIActivityViewController::initWithActivityItems_applicationActivities(
                        UIActivityViewController::alloc(mtm),
                        &ns_items,
                        None,
                    )
                };
                let on_done = complete.clone();
                // completionWithItemsHandler 签名：activityType、completed、returnedItems、error；
                // 分享完成与取消都只回传 Dismissed，关闭释放统一走基座语义。
                let block: RcBlock<
                    dyn Fn(
                        *mut UIActivityType,
                        objc2::runtime::Bool,
                        *mut NSArray,
                        *mut objc2_foundation::NSError,
                    ),
                > = RcBlock::new(move |_, _, _, _| {
                    on_done(SystemInteractionCallback::Dismissed);
                });
                // SAFETY: block 布局与系统 completionWithItemsHandler 声明一致，控制器复制并持有该 block。
                unsafe {
                    controller.setCompletionWithItemsHandler(RcBlock::into_raw(block));
                }
                let controller: Retained<UIViewController> = controller.into_super();
                if is_regular_width(&presenter_for_build) {
                    apply_popover_anchor(&controller, &presenter_for_build, anchor);
                }
                controller
            },
            SystemInteractionCallback::Dismissed,
        );
    });
    true
}

/// 呈现扁平单选系统选择器（`UIPickerView`），回传选中项下标与预定义 id；取消回传 `Dismissed`。
pub fn present_option_picker(
    title: String,
    options: Vec<SystemOption>,
    selected: Option<usize>,
    cancel_label: String,
    done_label: String,
    anchor: Option<PopoverAnchor>,
) -> bool {
    if options.is_empty() {
        return false;
    }
    platform::spawn_on_main_thread(move |presenter| {
        let Some(presenter) = presenter else {
            return;
        };
        let Some(mtm) = main_thread_marker() else {
            return;
        };
        // 选择器关闭时先释放强持有的 delegate 本体再回传宿主，避免关闭后静态槽继续保活已结束的界面；
        // 确认与系统手势关闭都经基座 handler 回传，两条路径共用这一释放点。
        let handler: Rc<SystemUiCallback> = Rc::new(move |callback| {
            ACTIVE_PICKER.with_borrow_mut(|slot| *slot = None);
            dispatch(callback);
        });
        let presenter_for_build = presenter.clone();
        present(
            Some(presenter),
            handler,
            |complete| {
                let controller = SystemPickerController::new(
                    mtm, title, options, selected, cancel_label, done_label, complete,
                );
                // picker delegate 为弱引用：在呈现期间强持有控制器，关闭后下一次呈现替换并释放。
                ACTIVE_PICKER.with_borrow_mut(|slot| *slot = Some(controller.clone()));
                let controller: Retained<UIViewController> = controller.into_super();
                if is_regular_width(&presenter_for_build) {
                    apply_popover_anchor(&controller, &presenter_for_build, anchor);
                }
                controller
            },
            SystemInteractionCallback::Dismissed,
        );
    });
    true
}

struct PickerIvars {
    options: Vec<SystemOption>,
    selected: Option<usize>,
    cancel_label: String,
    done_label: String,
    complete: Rc<dyn Fn(SystemInteractionCallback)>,
    picker: RefCell<Option<Retained<UIPickerView>>>,
}

define_class!(
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "TaimSystemOptionPicker"]
    #[ivars = PickerIvars]
    struct SystemPickerController;

    impl SystemPickerController {
        #[unsafe(method(viewDidLoad))]
        fn view_did_load(&self) {
            unsafe {
                let _: () = msg_send![super(self), viewDidLoad];
            }
            let Some(mtm) = main_thread_marker() else {
                return;
            };
            let Some(view) = self.view() else {
                return;
            };
            view.setBackgroundColor(Some(&UIColor::systemBackgroundColor()));
            let bounds = view.bounds();
            let width = if bounds.size.width > 0.0 {
                bounds.size.width
            } else {
                320.0
            };
            // 工具栏提供取消/完成：picker 滚动选择本身不回传，必须等用户明确确认才写回宿主。
            let toolbar = UIToolbar::initWithFrame(
                UIToolbar::alloc(mtm),
                CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width, 44.0)),
            );
            let cancel = unsafe {
                UIBarButtonItem::initWithTitle_style_target_action(
                    UIBarButtonItem::alloc(mtm),
                    Some(&NSString::from_str(&self.ivars().cancel_label)),
                    UIBarButtonItemStyle::Plain,
                    Some(self),
                    Some(sel!(pickerCancel:)),
                )
            };
            let done = unsafe {
                UIBarButtonItem::initWithTitle_style_target_action(
                    UIBarButtonItem::alloc(mtm),
                    Some(&NSString::from_str(&self.ivars().done_label)),
                    UIBarButtonItemStyle::Prominent,
                    Some(self),
                    Some(sel!(pickerDone:)),
                )
            };
            let items = NSArray::from_slice(&[&*cancel, &*done]);
            toolbar.setItems(Some(&items));
            toolbar.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth);
            view.addSubview(&toolbar);

            let picker = UIPickerView::initWithFrame(
                UIPickerView::alloc(mtm),
                CGRect::new(CGPoint::new(0.0, 44.0), CGSize::new(width, 216.0)),
            );
            picker.setDataSource(Some(objc2::runtime::ProtocolObject::from_ref(self)));
            picker.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(self)));
            picker.setAutoresizingMask(
                UIViewAutoresizing::FlexibleWidth
                    | UIViewAutoresizing::FlexibleTopMargin
                    | UIViewAutoresizing::FlexibleBottomMargin,
            );
            if let Some(index) = self.ivars().selected {
                picker.selectRow_inComponent_animated(index as isize, 0, false);
            }
            *self.ivars().picker.borrow_mut() = Some(picker.clone());
            view.addSubview(&picker);
            self.setPreferredContentSize(CGSize::new(320.0, 260.0));
        }

        #[unsafe(method(pickerCancel:))]
        fn picker_cancel(&self, _sender: &UIBarButtonItem) {
            (self.ivars().complete)(SystemInteractionCallback::Dismissed);
        }

        #[unsafe(method(pickerDone:))]
        fn picker_done(&self, _sender: &UIBarButtonItem) {
            let row = self
                .ivars()
                .picker
                .borrow()
                .as_ref()
                .map(|picker| picker.selectedRowInComponent(0))
                .unwrap_or(-1);
            let index = row.max(0) as usize;
            let value = self
                .ivars()
                .options
                .get(index)
                .map(|option| option.id.clone())
                .unwrap_or_default();
            (self.ivars().complete)(SystemInteractionCallback::OptionSelected { index, value });
        }
    }

    unsafe impl NSObjectProtocol for SystemPickerController {}

    #[allow(non_snake_case)]
    unsafe impl UIPickerViewDataSource for SystemPickerController {
        #[unsafe(method(numberOfComponentsInPickerView:))]
        fn numberOfComponentsInPickerView(&self, _picker_view: &UIPickerView) -> objc2_foundation::NSInteger {
            1
        }

        #[unsafe(method(pickerView:numberOfRowsInComponent:))]
        fn pickerView_numberOfRowsInComponent(
            &self,
            _picker_view: &UIPickerView,
            _component: objc2_foundation::NSInteger,
        ) -> objc2_foundation::NSInteger {
            self.ivars().options.len() as objc2_foundation::NSInteger
        }
    }

    #[allow(non_snake_case)]
    unsafe impl UIPickerViewDelegate for SystemPickerController {
        #[unsafe(method_id(pickerView:titleForRow:forComponent:))]
        fn pickerView_titleForRow_forComponent(
            &self,
            _picker_view: &UIPickerView,
            row: objc2_foundation::NSInteger,
            _component: objc2_foundation::NSInteger,
        ) -> Option<Retained<NSString>> {
            self.ivars()
                .options
                .get(row.max(0) as usize)
                .map(|option| NSString::from_str(&option.label))
        }
    }
);

impl SystemPickerController {
    fn new(
        mtm: objc2::MainThreadMarker,
        title: String,
        options: Vec<SystemOption>,
        selected: Option<usize>,
        cancel_label: String,
        done_label: String,
        complete: Rc<dyn Fn(SystemInteractionCallback)>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PickerIvars {
            options,
            selected,
            cancel_label,
            done_label,
            complete,
            picker: RefCell::new(None),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.setTitle(Some(&NSString::from_str(&title)));
        this
    }
}
