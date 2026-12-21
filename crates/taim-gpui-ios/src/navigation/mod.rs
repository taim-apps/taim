//! 导航内核：底部 Tab、每个 Tab 各自的导航栈与栈上的路由。
//!
//! 紧凑与常规两套壳布局共用同一份导航状态，因此旋转或分屏切换布局时
//! 当前 Tab 与各栈内容都原样保留，不需要重建。

mod bar;
mod route;
mod stack;
mod state;
mod tab;

pub use bar::{MIN_TOUCH_TARGET, compact_bottom_bar, compact_top_bar};
pub use route::MobileRoute;
pub use stack::NavigationStack;
pub use state::MobileShellState;
pub use tab::MobileTab;
