//! 紧凑布局底部 Tab 的三个入口。

use oxideterm_gpui_ui::icons::LucideIcon;

/// 紧凑布局的主导航。顺序即底部 Tab 的排列顺序，也是启动时的默认 Tab。
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum MobileTab {
    #[default]
    Connections,
    Sessions,
    Me,
}

impl MobileTab {
    pub const ALL: [Self; 3] = [Self::Connections, Self::Sessions, Self::Me];

    /// 每个 Tab 的导航栈在固定数组中的下标，避免用哈希表查找。
    pub fn index(self) -> usize {
        match self {
            Self::Connections => 0,
            Self::Sessions => 1,
            Self::Me => 2,
        }
    }

    /// 复用现有语言包里的键，不为移动端另造一套文案。
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Connections => "sidebar.tab_scope.connections",
            Self::Sessions => "sidebar.panels.sessions",
            Self::Me => "sidebar.panels.settings",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Connections => LucideIcon::Server,
            Self::Sessions => LucideIcon::Terminal,
            Self::Me => LucideIcon::Settings,
        }
    }

    /// 紧凑布局底部 Tab 由 UIKit 的 `UITabBarController` 绘制，图标必须经桥接交给原生侧；
    /// 这里只给出与 `icon()` 语义对应的 SF Symbol 名，不在业务层引入 UIKit 类型。
    pub fn native_symbol_name(self) -> &'static str {
        match self {
            Self::Connections => "server.rack",
            Self::Sessions => "terminal",
            Self::Me => "gearshape",
        }
    }
}
