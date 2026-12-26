//! 布局模式与导航状态的组合：切换布局时只换布局，导航状态原样保留。

use crate::layout::LayoutMode;
use super::{MobileRoute, MobileTab, NavigationStack};

/// 四个 Tab 各自的导航栈与当前 Tab。
///
/// 状态与布局模式无关，因此旋转、分屏或 Slide Over 造成的 Compact / Regular
/// 互切不会重建它，用户正在看的页面与栈深都不变。
pub struct MobileNavigation {
    active_tab: MobileTab,
    stacks: [NavigationStack<MobileRoute>; 4],
}

impl MobileNavigation {
    pub fn new() -> Self {
        Self {
            active_tab: MobileTab::default(),
            stacks: MobileTab::ALL.map(|tab| NavigationStack::new(MobileRoute::root(tab))),
        }
    }

    pub fn active_tab(&self) -> MobileTab {
        self.active_tab
    }

    /// 切换 Tab 只改变当前 Tab，各栈内容保留，回到旧 Tab 时仍在原来的页面。
    pub fn select(&mut self, tab: MobileTab) {
        self.active_tab = tab;
    }

    pub fn stack(&self) -> &NavigationStack<MobileRoute> {
        &self.stacks[self.active_tab.index()]
    }

    fn stack_mut(&mut self) -> &mut NavigationStack<MobileRoute> {
        let index = self.active_tab.index();
        &mut self.stacks[index]
    }

    pub fn top(&self) -> &MobileRoute {
        self.stack().top()
    }

    /// 按 Tab 下标读取该 Tab 的栈，用于同步原生四栈而不改变当前选择。
    pub fn stack_for_tab(&self, tab: MobileTab) -> &NavigationStack<MobileRoute> {
        &self.stacks[tab.index()]
    }

    /// 原生 Tab 切换后的选择同步；不改变任何栈内容。
    pub fn select_from_native(&mut self, tab: MobileTab) {
        self.active_tab = tab;
    }

    pub fn depth(&self) -> usize {
        self.stack().depth()
    }

    /// 压入二级页面；只有当前 Tab 的栈变化。
    pub fn push(&mut self, route: MobileRoute) {
        self.stack_mut().push(route);
    }

    /// 返回上一页；根部返回 `false`，调用方据此不消费手势。
    pub fn go_back(&mut self) -> bool {
        self.stack_mut().pop().is_some()
    }

    /// 清掉当前栈连续重复的同值层，避免返回时停在同一页多次。
    pub fn trim_consecutive_duplicates(&mut self) {
        self.stack_mut().trim_consecutive_duplicates();
    }
}

impl Default for MobileNavigation {
    fn default() -> Self {
        Self::new()
    }
}

/// 壳的全部状态：布局模式按窗口尺寸重算，导航状态独立保存。
pub struct MobileShellState {
    layout: LayoutMode,
    navigation: MobileNavigation,
}

impl MobileShellState {
    pub fn new() -> Self {
        Self {
            layout: LayoutMode::Compact,
            navigation: MobileNavigation::new(),
        }
    }

    /// 每帧按可用尺寸重算布局；这是唯一会因旋转或分屏而改变的部分。
    pub fn apply_viewport(&mut self, viewport: gpui::Size<gpui::Pixels>) -> bool {
        let layout = LayoutMode::for_viewport(viewport);
        let changed = layout != self.layout;
        self.layout = layout;
        changed
    }

    pub fn layout(&self) -> LayoutMode {
        self.layout
    }

    pub fn navigation(&self) -> &MobileNavigation {
        &self.navigation
    }

    pub fn navigation_mut(&mut self) -> &mut MobileNavigation {
        &mut self.navigation
    }
}

impl Default for MobileShellState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Pixels, Size, px, size};

    /// 单个 Tab 栈的可比较快照：栈深与栈顶路由。
    type StackSnapshot = Vec<(MobileTab, usize, MobileRoute)>;

    fn snapshot(nav: &MobileNavigation) -> (MobileTab, StackSnapshot) {
        // 直接读私有栈字段：逐个 select 再取 top 会改动被测状态。
        let stacks: StackSnapshot = MobileTab::ALL
            .iter()
            .map(|tab| {
                let stack = &nav.stacks[tab.index()];
                (*tab, stack.depth(), stack.top().clone())
            })
            .collect();
        (nav.active_tab, stacks)
    }

    /// 布局往返切换必须只影响布局：若切换时把导航状态一起重建，
    /// iPad 旋转或分屏会让用户丢失当前 Tab 与已压入的页面。
    /// 两个方向都覆盖，因为「从哪种模式出发」决定走的是哪条切换分支。
    #[test]
    fn layout_round_trip_preserves_navigation_state() {
        let iphone = size(px(402.0), px(874.0));
        let ipad = size(px(820.0), px(1180.0));
        // 两条路径的步骤分开命名，避免数组字面量里嵌套的临时切片。
        let compact_first: &[(&str, Size<Pixels>, LayoutMode)] = &[
            ("转 iPad", ipad, LayoutMode::Regular),
            ("转回 iPhone", iphone, LayoutMode::Compact),
        ];
        let regular_first: &[(&str, Size<Pixels>, LayoutMode)] = &[
            ("退回 iPhone", iphone, LayoutMode::Compact),
            ("转回 iPad", ipad, LayoutMode::Regular),
        ];
        // (场景, 起始尺寸, 起始模式, 依次切换的 (步骤, 尺寸, 期望模式))
        let cases: [(&str, Size<Pixels>, LayoutMode, &[(&str, Size<Pixels>, LayoutMode)]); 2] = [
            (
                "Compact → Regular → Compact",
                iphone,
                LayoutMode::Compact,
                compact_first,
            ),
            (
                "Regular → Compact → Regular",
                ipad,
                LayoutMode::Regular,
                regular_first,
            ),
        ];

        for (scenario, initial, initial_mode, steps) in cases {
            let mut shell = MobileShellState::new();
            // 非默认 Tab 为当前 Tab，且在非活动 Tab 上压两层：
            // 重建导航时会同时暴露「当前 Tab 丢失」与「各栈内容丢失」。
            shell.navigation_mut().select(MobileTab::Connections);
            shell
                .navigation_mut()
                .push(MobileRoute::ConnectionDetail("cfg-1".into()));
            shell
                .navigation_mut()
                .push(MobileRoute::ConnectionDetail("cfg-2".into()));
            shell.navigation_mut().select(MobileTab::Sessions);

            // 起始尺寸与默认的 Compact 可能相同，这一步的返回值不是断言目标。
            let _ = shell.apply_viewport(initial);
            assert_eq!(shell.layout(), initial_mode, "{scenario}: 起始布局");
            let before = snapshot(shell.navigation());

            for (step, viewport, expected) in steps {
                assert!(shell.apply_viewport(*viewport), "{scenario} / {step}: 模式应切换");
                assert_eq!(shell.layout(), *expected, "{scenario} / {step}: 布局模式");
                assert_eq!(snapshot(shell.navigation()), before, "{scenario} / {step}: 导航状态");
            }

            assert_eq!(shell.navigation().active_tab(), MobileTab::Sessions, "{scenario}: 当前 Tab");
            assert_eq!(
                shell.navigation().stacks[MobileTab::Connections.index()].depth(),
                3,
                "{scenario}: 连接 Tab 的栈深"
            );
            assert_eq!(
                shell.navigation().stacks[MobileTab::Connections.index()].top(),
                &MobileRoute::ConnectionDetail("cfg-2".into()),
                "{scenario}: 连接 Tab 的栈顶"
            );
            assert_eq!(
                shell.navigation().stacks[MobileTab::Sessions.index()].depth(),
                1,
                "{scenario}: 会话 Tab 仍是根页面"
            );
            assert_eq!(
                shell.navigation().stacks[MobileTab::Profile.index()].top(),
                &MobileRoute::Profile,
                "{scenario}: Profile Tab 仍是根页面"
            );
        }
    }

    /// 每个 Tab 的栈互相独立：在一个 Tab 里压栈，不会改变另一个 Tab 的栈深。
    #[test]
    fn tabs_keep_independent_stacks() {
        let mut nav = MobileNavigation::new();
        nav.select(MobileTab::Connections);
        nav.push(MobileRoute::ConnectionDetail("cfg-1".into()));
        assert_eq!(nav.depth(), 2);

        nav.select(MobileTab::Profile);
        assert_eq!(nav.depth(), 1, "另一个 Tab 仍是自己的根页面");
        assert_eq!(nav.top(), &MobileRoute::Profile);

        nav.select(MobileTab::Connections);
        assert_eq!(nav.top(), &MobileRoute::ConnectionDetail("cfg-1".into()));

        assert!(nav.go_back());
        assert!(!nav.go_back(), "根页面不应被弹出");
        assert_eq!(nav.top(), &MobileRoute::ConnectionsCatalog);
    }

    /// 底部四入口顺序、根路由及 Profile 三项入口对应路由必须与文档一致，
    /// 否则 iPhone / iPadOS 的 Tab 栏与 Profile 列表会错位。
    #[test]
    fn four_tabs_and_profile_routes_follow_documented_order() {
        assert_eq!(
            MobileTab::ALL,
            [
                MobileTab::Sessions,
                MobileTab::Connections,
                MobileTab::Runtime,
                MobileTab::Profile,
            ]
        );
        for (index, tab) in MobileTab::ALL.iter().enumerate() {
            assert_eq!(tab.index(), index, "Tab 下标须等于底部栏位置");
        }
        assert_eq!(MobileRoute::root(MobileTab::Sessions), MobileRoute::SessionsList);
        assert_eq!(
            MobileRoute::root(MobileTab::Connections),
            MobileRoute::ConnectionsCatalog
        );
        assert_eq!(MobileRoute::root(MobileTab::Runtime), MobileRoute::RuntimeOverview);
        assert_eq!(MobileRoute::root(MobileTab::Profile), MobileRoute::Profile);

        let mut nav = MobileNavigation::new();
        nav.select(MobileTab::Profile);
        for route in [
            MobileRoute::SettingsSurface,
            MobileRoute::Knowledge,
            MobileRoute::Notifications,
        ] {
            nav.push(route.clone());
            assert_eq!(nav.top(), &route, "Profile 入口 push 应到达对应既有页面");
            assert!(nav.go_back(), "Profile 入口应能返回列表");
        }
        assert_eq!(nav.top(), &MobileRoute::Profile);
    }
}
