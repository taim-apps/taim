//! 紧凑布局底部 Tab 的四个入口。

use oxideterm_gpui_ui::icons::LucideIcon;

/// 紧凑布局的主导航。顺序即底部 Tab 的排列顺序，也是启动时的默认 Tab。
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum MobileTab {
    #[default]
    Sessions,
    Connections,
    Runtime,
    Profile,
}

impl MobileTab {
    /// 底部四入口固定顺序：会话、连接、运行时、Profile。
    pub const ALL: [Self; 4] = [Self::Sessions, Self::Connections, Self::Runtime, Self::Profile];

    /// 每个 Tab 的导航栈在固定数组中的下标，避免用哈希表查找。
    pub fn index(self) -> usize {
        match self {
            Self::Sessions => 0,
            Self::Connections => 1,
            Self::Runtime => 2,
            Self::Profile => 3,
        }
    }

    /// 复用现有语言包里的键，不为移动端另造一套文案。
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Sessions => "sidebar.panels.sessions_header",
            Self::Connections => "sidebar.tab_scope.connections",
            Self::Runtime => "sidebar.panels.runtime",
            Self::Profile => "sidebar.panels.settings",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Sessions => LucideIcon::Terminal,
            Self::Connections => LucideIcon::Server,
            Self::Runtime => LucideIcon::Gauge,
            Self::Profile => LucideIcon::Settings,
        }
    }

    /// 紧凑布局底部 Tab 由 UIKit 的 `UITabBarController` 绘制，图标必须经桥接交给原生侧；
    /// 这里只给出与 `icon()` 语义对应的 SF Symbol 名，不在业务层引入 UIKit 类型。
    pub fn native_symbol_name(self) -> &'static str {
        match self {
            Self::Sessions => "terminal",
            Self::Connections => "server.rack",
            Self::Runtime => "gauge",
            Self::Profile => "person.crop.circle",
        }
    }
}
