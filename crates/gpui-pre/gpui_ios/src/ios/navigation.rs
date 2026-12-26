//! 紧凑布局的原生导航承载：由 `UINavigationController` 拥有 push / pop 转场与边缘返回手势。
//!
//! 三个 Tab 各持一个原生栈，外层由 `UITabBarController` 切换；GPUI 只提供页面标题与内容，
//! 不再自绘顶部返回按钮或处理返回手势。Compact / Regular 互切时保留三栈实例，
//! 使旋转、分屏和 Slide Over 不会丢失当前 Tab 与各栈深度。

use std::{cell::RefCell, rc::Rc};

use gpui_apple::main_thread_marker;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
    rc::Retained,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString};
use objc2_ui_kit::{
    UIBarButtonItem, UIBarButtonItemStyle, UIImage, UIImageRenderingMode, UINavigationBarAppearance,
    UINavigationController, UINavigationControllerDelegate, UINavigationItemBackButtonDisplayMode,
    UITabBarController, UITabBarControllerDelegate, UITabBarItem, UIColor, UIViewAutoresizing,
    UIViewController,
};

use super::presentation::SystemInteractionCallback;

/// 原生转场与右侧命令按钮只经窄回调通知 Rust；凭据不进入回调或 UIKit 属性。
pub type NativeRouteCallback = dyn Fn(SystemInteractionCallback);

thread_local! {
    // 主线程强持有导航外壳，避免 UIKit 的弱 delegate 提前释放。
    static ACTIVE_NAVIGATION: RefCell<Option<Rc<NavigationHost>>> = const { RefCell::new(None) };
    static ROUTE_CALLBACK: RefCell<Option<Rc<NativeRouteCallback>>> = const { RefCell::new(None) };
}

/// 设置路由变化的唯一接收口；由 Rust 业务壳在初始化时注入。
pub fn set_route_callback(callback: Option<Rc<NativeRouteCallback>>) {
    ROUTE_CALLBACK.with_borrow_mut(|slot| *slot = callback);
}

fn dispatch(callback: SystemInteractionCallback) {
    ROUTE_CALLBACK.with_borrow(|slot| {
        if let Some(handler) = slot {
            handler(callback);
        }
    });
}

// 原生转场回调对象：只把展示中的页面路径经窄回调同步给 Rust。
define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "TaimNavigationDelegate"]
    #[ivars = NavigationDelegateIvars]
    struct NavigationDelegate;

    unsafe impl NSObjectProtocol for NavigationDelegate {}

    unsafe impl UINavigationControllerDelegate for NavigationDelegate {
        #[unsafe(method(navigationController:didShowViewController:animated:))]
        fn did_show_view_controller(
            &self,
            _navigation_controller: &UINavigationController,
            view_controller: &UIViewController,
            _animated: bool,
        ) {
            if let Some(vc) = view_controller.downcast_ref::<RouteViewController>() {
                // 共享绘制面只能落在转场落定后展示中的页面上，先交接再同步 Rust 路由。
                vc.attach_gpu_view();
                dispatch(SystemInteractionCallback::RouteChanged {
                    route: vc.ivars().route.clone(),
                });
            }
        }
    }

    unsafe impl UITabBarControllerDelegate for NavigationDelegate {
        // 用户点底部 Tab 后 UIKit 只改选中项；必须回传 Rust 改当前 Tab，
        // 否则下一帧同步会按旧 active_tab 把选中项写回，表现为切换弹回。
        // 程序化 setSelectedIndex 不触发本回调，不会形成回环。
        #[unsafe(method(tabBarController:didSelectViewController:))]
        fn did_select_view_controller(
            &self,
            _tab_bar_controller: &UITabBarController,
            view_controller: &UIViewController,
        ) {
            let Some(nav) = view_controller.downcast_ref::<UINavigationController>() else {
                return;
            };
            let top = nav.topViewController();
            let route_vc = top
                .as_deref()
                .and_then(|vc| vc.downcast_ref::<RouteViewController>());
            if let Some(vc) = route_vc {
                vc.attach_gpu_view();
                dispatch(SystemInteractionCallback::RouteChanged {
                    route: vc.ivars().route.clone(),
                });
            }
        }
    }
);

struct NavigationDelegateIvars;

impl NavigationDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(NavigationDelegateIvars);
        unsafe { msg_send![super(this), init] }
    }
}

struct RouteIvars {
    route: String,
}

impl RouteIvars {
    /// 原生导航栏沿用 GPUI 壳的背景与标题配色，保持转场期间视觉连续。
    fn apply_appearance(&self, controller: &RouteViewController) {
        let Some(mtm) = main_thread_marker() else {
            return;
        };
        let appearance = UINavigationBarAppearance::new(mtm);
        appearance.configureWithOpaqueBackground();
        let item = controller.navigationItem();
        item.setStandardAppearance(Some(&appearance));
        item.setScrollEdgeAppearance(Some(&appearance));
        item.setCompactAppearance(Some(&appearance));
        item.setBackButtonDisplayMode(UINavigationItemBackButtonDisplayMode::Generic);
    }
}

// 每页一个原生壳控制器：只保存页面路径用于回传，页面内容由共享 GPUI 视图绘制。
define_class!(
    #[unsafe(super = UIViewController)]
    #[thread_kind = MainThreadOnly]
    #[name = "TaimRouteViewController"]
    #[ivars = RouteIvars]
    struct RouteViewController;

    impl RouteViewController {
        #[unsafe(method(viewDidLoad))]
        fn view_did_load(&self) {
            unsafe {
                let _: () = msg_send![super(self), viewDidLoad];
            }
            self.ivars().apply_appearance(self);
        }

        #[unsafe(method(viewDidLayoutSubviews))]
        fn view_did_layout_subviews(&self) {
            unsafe {
                let _: () = msg_send![super(self), viewDidLayoutSubviews];
            }
            if let Some(view) = self.view() {
                let bounds = view.bounds();
                if let Some(gpu_view) = self.gpu_view_if_attached() {
                    gpu_view.setFrame(bounds);
                }
                super::application::current_platform().map(|platform| {
                    platform.application.with_windows(|window| {
                        window.handle_layout_change()
                    })
                });
            }
        }

        /// 右侧按钮只向 Rust 发窄回调，不在 UIKit 侧执行业务。
        #[unsafe(method(openPalette:))]
        fn open_palette(&self, _sender: &UIBarButtonItem) {
            dispatch(SystemInteractionCallback::OptionSelected {
                index: 0,
                value: "palette".into(),
            });
        }
    }
);

impl RouteViewController {
    /// 共享绘制面的当前持有者：唯一挂在已展示页面上的那一份，其余页面没有绘制面。
    fn gpu_view_if_attached(&self) -> Option<Retained<objc2_ui_kit::UIView>> {
        let gpu_controller = crate::ios::platform::root_gpu_view_controller()?;
        let gpu_view = gpu_controller.view()?;
        let view = self.view()?;
        (gpu_view.superview().as_deref() == Some(&*view)).then_some(gpu_view)
    }

    /// 把唯一 GPUI 绘制面挂到当前展示的原生页面；只在转场落定回调中调用。
    fn attach_gpu_view(&self) {
        let Some(gpu_controller) = crate::ios::platform::root_gpu_view_controller() else {
            return;
        };
        let Some(gpu_view) = gpu_controller.view() else {
            return;
        };
        let Some(view) = self.view() else {
            return;
        };
        if gpu_view.superview().as_deref() == Some(&*view) {
            return;
        }
        gpu_view.removeFromSuperview();
        gpu_view.setFrame(view.bounds());
        gpu_view.setAutoresizingMask(
            UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight,
        );
        view.addSubview(&gpu_view);
        // 换页后按新页面尺寸重绘，并同步 GPUI 布局尺寸。
        super::application::current_platform().map(|platform| {
            platform
                .application
                .with_windows(|window| window.handle_layout_change())
        });
    }
}

impl RouteViewController {
    fn new(
        mtm: MainThreadMarker,
        route: String,
        title: &str,
        trailing: Option<&str>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RouteIvars { route });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.setTitle(Some(&NSString::from_str(title)));
        if let Some(view) = this.view() {
            view.setBackgroundColor(Some(&UIColor::systemBackgroundColor()));
        }
        let item = this.navigationItem();
        item.setBackButtonTitle(Some(&NSString::from_str(title)));
        if let Some(label) = trailing {
            // SAFETY: `target` 为自定义控制器，`action` 由同一控制器实现。
            let button = unsafe {
                UIBarButtonItem::initWithTitle_style_target_action(
                    UIBarButtonItem::alloc(mtm),
                    Some(&NSString::from_str(label)),
                    UIBarButtonItemStyle::Plain,
                    Some(this.as_ref()),
                    Some(sel!(openPalette:)),
                )
            };
            item.setRightBarButtonItem_animated(Some(&button), false);
        }
        this
    }
}

/// 四个 Tab 的原生栈与外层 Tab 控制器，形态切换时整体复用。
struct NavigationHost {
    tab_bar: Retained<UITabBarController>,
    stacks: Vec<Retained<UINavigationController>>,
    _delegate: Retained<NavigationDelegate>,
}

/// 原生栈需要的内容回调：页面标题、右侧命令标签、GPUI 页面控制器与 Tab 标题及图标。
pub trait NativeNavigationContent {
    fn title_for(&self, route: &str) -> String;
    fn trailing_label(&self, route: &str) -> Option<String>;
    fn tab_titles(&self) -> [String; 4];
    /// 底部 Tab 的 SF Symbol 名；空名由原生侧跳过，不影响标题显示。
    fn tab_symbol_names(&self) -> [String; 4];
}

/// 在主线程建立或更新紧凑布局的原生导航，并设为窗口根控制器。
///
/// `routes` 是四个 Tab 各自的页面路径栈，`active_tab` 为当前 Tab 下标。
/// 原生栈只在路径变化时同步，已存在的页面控制器按路径复用，不重建 GPUI 状态。
pub fn sync_compact_navigation(
    routes: [&[String]; 4],
    active_tab: usize,
    content: &dyn NativeNavigationContent,
) -> bool {
    let Some(mtm) = main_thread_marker() else {
        return false;
    };
    let Some(window) = crate::ios::platform::key_window() else {
        return false;
    };
    let host = ACTIVE_NAVIGATION.with_borrow(|active| active.clone());
    let host = match host {
        Some(host) => host,
        None => {
            let delegate = NavigationDelegate::new(mtm);
            let stacks: Vec<Retained<UINavigationController>> = (0..routes.len())
                .map(|_| {
                    let controller = UINavigationController::new(mtm);
                    // SAFETY: delegate 由同一 NavigationHost 强持有，生命周期长于控制器。
                    unsafe {
                        controller.setDelegate(Some(
                            objc2::runtime::ProtocolObject::from_ref(&*delegate),
                        ));
                    }
                    controller
                })
                .collect();
            let tab_bar = UITabBarController::new(mtm);
            // SAFETY: delegate 由同一 NavigationHost 强持有，生命周期长于控制器。
            tab_bar.setDelegate(Some(
                objc2::runtime::ProtocolObject::from_ref(&*delegate),
            ));
            let controllers: Vec<&UIViewController> = stacks
                .iter()
                .map(|stack| stack.as_ref() as &UIViewController)
                .collect();
            let controllers = NSArray::<UIViewController>::from_slice(&controllers);
            tab_bar.setViewControllers_animated(Some(&controllers), false);
            let host = Rc::new(NavigationHost {
                tab_bar,
                stacks,
                _delegate: delegate,
            });
            ACTIVE_NAVIGATION.with_borrow_mut(|slot| *slot = Some(host.clone()));
            host
        }
    };
    for (tab, tab_routes) in routes.iter().enumerate() {
        sync_stack(&host.stacks[tab], tab_routes, content);
    }
    sync_tab_bar(&host.tab_bar, active_tab, content);
    if !host.tab_bar.isViewLoaded() || host.tab_bar.view().and_then(|v| v.window()).is_none() {
        window.setRootViewController(Some(&host.tab_bar));
    }
    // 切 Tab 不触发 didShow，须在同步落定后把绘制面交给当前栈顶页，否则留在上个 Tab；
    // 转场进行中栈顶已先切换，绘制面必须等 didShow 落定才交接，避免提前换页闪烁。
    if !navigation_is_transitioning(&host.stacks[active_tab])
        && let Some(top) = host.stacks[active_tab].topViewController()
            .and_then(|vc| vc.downcast_ref::<RouteViewController>().map(|r| r.retain()))
    {
        top.attach_gpu_view();
    }
    true
}

/// 切回常规布局时把 GPUI 根控制器放回窗口；原生四栈继续保活，等待下次 Compact。
pub fn restore_regular_navigation() -> bool {
    let Some(window) = crate::ios::platform::key_window() else {
        return false;
    };
    let Some(gpu_controller) = crate::ios::platform::root_gpu_view_controller() else {
        return false;
    };
    if window.rootViewController().as_deref() != Some(&*gpu_controller) {
        window.setRootViewController(Some(&gpu_controller));
    }
    true
}

/// 原生返回手势与返回按钮是否可用（栈深大于 1）；由 UIKit 自行启用，这里只供状态查询。
pub fn is_native_back_available() -> bool {
    ACTIVE_NAVIGATION.with_borrow(|active| {
        active.as_ref().is_some_and(|host| {
            unsafe { host.tab_bar.selectedViewController() }
                .and_then(|vc| {
                    vc.downcast_ref::<UINavigationController>()
                        .map(|nav| nav.viewControllers().len() > 1)
                })
                .unwrap_or(false)
        })
    })
}

/// 当前 Compact 导航的顶部呈现者，供后续阶段的系统弹层复用。
pub fn compact_presenter() -> Option<Retained<UIViewController>> {
    ACTIVE_NAVIGATION.with_borrow(|active| {
        active
            .as_ref()
            .and_then(|host| unsafe { host.tab_bar.selectedViewController() })
    })
}

fn sync_tab_bar(
    tab_bar: &UITabBarController,
    active_tab: usize,
    content: &dyn NativeNavigationContent,
) {
    let Some(mtm) = main_thread_marker() else {
        return;
    };
    let titles = content.tab_titles();
    let symbols = content.tab_symbol_names();
    for (index, title) in titles.iter().enumerate() {
        let Some(stack) = tab_bar.viewControllers().and_then(|controllers| {
            controllers
                .objectAtIndex(index)
                .downcast_ref::<UINavigationController>()
                .map(|nav| nav.retain())
        }) else {
            continue;
        };
        // UITabBarItem 无图时仅剩标题；模板渲染让系统按选中态着色，不在此固化颜色。
        let image = (!symbols[index].is_empty()).then(|| {
            UIImage::systemImageNamed(&NSString::from_str(&symbols[index]))
                .map(|image| image.imageWithRenderingMode(UIImageRenderingMode::AlwaysTemplate))
        });
        let image = image.flatten();
        let item = UITabBarItem::alloc(mtm);
        let item = UITabBarItem::initWithTitle_image_tag(
            item,
            Some(&NSString::from_str(title)),
            image.as_deref(),
            0,
        );
        // SAFETY: `item` 非 nil，且由同一宿主控制器强持有。
        unsafe {
            stack.setTabBarItem(Some(&item));
        }
    }
    if tab_bar.selectedIndex() != active_tab {
        tab_bar.setSelectedIndex(active_tab);
    }
}

/// 是否正处于 UIKit 转场（返回手势、返回按钮或 push 动画进行中）。
/// 转场期间 UIKit 已先改动原生栈，Rust 状态要等 didShow 才同步；此时按 Rust 栈
/// 同步会把正在弹出的页面装回去，打断转场并重播一次 didShow。
fn navigation_is_transitioning(controller: &UINavigationController) -> bool {
    controller.transitionCoordinator().is_some()
}

/// 按 Rust 路由栈同步单个原生栈；前缀相同的页面控制器直接复用，不重建其 GPUI 视图。
fn sync_stack(
    controller: &UINavigationController,
    routes: &[String],
    content: &dyn NativeNavigationContent,
) {
    let Some(mtm) = main_thread_marker() else {
        return;
    };
    // 转场进行中跳过本次同步，等 didShow 回写 Rust 状态后下一帧再对齐；
    // 否则刚弹出的页面会被装回去，转场被打断并重复一次 didShow。
    if navigation_is_transitioning(controller) {
        return;
    }
    let current: Vec<(Retained<RouteViewController>, String)> = controller
        .viewControllers()
        .iter()
        .filter_map(|vc| {
            vc.downcast_ref::<RouteViewController>()
                .map(|route_vc| (route_vc.retain(), route_vc.ivars().route.clone()))
        })
        .collect();
    let common = current
        .iter()
        .zip(routes)
        .take_while(|((_, existing), route)| existing == *route)
        .count();
    let mut built: Vec<Retained<RouteViewController>> =
        current.iter().take(common).map(|(vc, _)| vc.clone()).collect();
    for route in &routes[common..] {
        let title = content.title_for(route);
        let trailing = content.trailing_label(route);
        built.push(RouteViewController::new(
            mtm,
            route.clone(),
            &title,
            trailing.as_deref(),
        ));
    }
    if built.len() == current.len()
        && built
            .iter()
            .zip(&current)
            .all(|(new, (old, _))| Retained::as_ptr(new) == Retained::as_ptr(old))
    {
        return;
    }
    let controllers: Vec<&UIViewController> = built
        .iter()
        .map(|vc| vc.as_ref() as &UIViewController)
        .collect();
    let controllers = NSArray::<UIViewController>::from_slice(&controllers);
    controller.setViewControllers_animated(&controllers, false);
}
