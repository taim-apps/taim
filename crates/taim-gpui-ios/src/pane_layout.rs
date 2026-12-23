//! 移动端窗格布局：一个会话页内的窗格树、活动窗格与分隔条拖动状态。
//!
//! 树结构、尺寸归一、渲染与拖拽手势都复用共享的 `oxideterm-workspace::PaneNode`
//! 与 `oxideterm-gpui-shell::panes::PaneTree`；本模块只负责移动端自己的
//! 窗格注册表与 id 分配，不复制桌面主包里的窗格实现。

use std::collections::HashMap;

use gpui::Entity;
use oxideterm_gpui_shell::panes::SplitDrag;
use oxideterm_gpui_terminal::TerminalPane;
use oxideterm_workspace::{
    MAX_PANES_PER_TAB, PaneId, PaneNode, SplitDirection, TabId, TerminalSessionId,
};

/// 一个终端窗格：连接标识由同一次分屏共享，终端实体各自独立。
pub struct MobilePaneSession {
    pub connection_id: String,
    pub title: String,
    pub pane: Entity<TerminalPane>,
}

/// 会话页的窗格布局。
///
/// `tab` 只是共享 `PaneTree` 需要的稳定容器标识：移动端一个会话页就是一个容器，
/// 请求与元素 id 都以它为键，不参与标签页管理。
pub struct MobilePaneLayout {
    tab: TabId,
    root: Option<PaneNode>,
    active: Option<PaneId>,
    zoomed: Option<PaneId>,
    panes: HashMap<PaneId, MobilePaneSession>,
    drag: Option<SplitDrag>,
    next_pane_id: u64,
    next_session_id: u64,
}

impl MobilePaneLayout {
    pub fn new() -> Self {
        Self {
            tab: TabId(1),
            root: None,
            active: None,
            zoomed: None,
            panes: HashMap::new(),
            drag: None,
            next_pane_id: 1,
            next_session_id: 1,
        }
    }

    pub fn tab_id(&self) -> TabId {
        self.tab
    }

    pub fn root(&self) -> Option<&PaneNode> {
        self.root.as_ref()
    }

    pub fn active_pane_id(&self) -> Option<PaneId> {
        self.active
    }

    pub fn zoomed(&self) -> Option<PaneId> {
        self.zoomed
    }

    pub fn drag(&self) -> Option<SplitDrag> {
        self.drag.clone()
    }

    pub fn set_drag(&mut self, drag: Option<SplitDrag>) {
        self.drag = drag;
    }

    pub fn pane(&self, id: PaneId) -> Option<&MobilePaneSession> {
        self.panes.get(&id)
    }

    pub fn active_pane(&self) -> Option<&MobilePaneSession> {
        self.active.and_then(|id| self.panes.get(&id))
    }

    /// 路由只携带连接 id，同一次分屏的所有窗格共享它。
    pub fn contains_connection(&self, connection_id: &str) -> bool {
        self.panes
            .values()
            .any(|pane| pane.connection_id == connection_id)
    }

    pub fn alloc_pane_id(&mut self) -> PaneId {
        let id = self.next_pane_id;
        self.next_pane_id += 1;
        PaneId(id)
    }

    pub fn alloc_session_id(&mut self) -> TerminalSessionId {
        let id = self.next_session_id;
        self.next_session_id += 1;
        TerminalSessionId(id)
    }

    /// 用新会话替换整页布局：连接页每次 Connect 都从单窗格开始，旧窗格随替换释放。
    pub fn reset(&mut self, session: MobilePaneSession) -> PaneId {
        let pane_id = self.alloc_pane_id();
        let session_id = self.alloc_session_id();
        self.panes.clear();
        self.zoomed = None;
        self.drag = None;
        self.root = Some(PaneNode::leaf(pane_id, session_id));
        self.active = Some(pane_id);
        self.panes.insert(pane_id, session);
        pane_id
    }

    pub fn insert_pane(&mut self, pane_id: PaneId, session: MobilePaneSession) {
        self.panes.insert(pane_id, session);
    }

    /// 在活动窗格旁插入一个叶子；达到上限或活动窗格不在树里时返回 `None`。
    pub fn split_active(
        &mut self,
        direction: SplitDirection,
        pane_id: PaneId,
        session_id: TerminalSessionId,
    ) -> Option<PaneId> {
        let active = self.active?;
        if self.root.as_ref()?.pane_count() >= MAX_PANES_PER_TAB {
            return None;
        }
        let group_id = self.alloc_pane_id();
        let root = self.root.as_mut()?;
        if !root.split_active(active, group_id, direction, pane_id, session_id) {
            return None;
        }
        self.active = Some(pane_id);
        self.zoomed = None;
        Some(pane_id)
    }

    /// 把窗格树收敛回单个窗格；离开会话或连接重建时使用。
    pub fn clear(&mut self) {
        self.root = None;
        self.active = None;
        self.zoomed = None;
        self.drag = None;
        self.panes.clear();
    }

    pub fn set_active(&mut self, pane: PaneId) -> bool {
        if !self.root.as_ref().is_some_and(|root| root.contains_pane(pane)) {
            return false;
        }
        if self.active == Some(pane) {
            return false;
        }
        self.active = Some(pane);
        if self.zoomed.is_some() {
            self.zoomed = Some(pane);
        }
        true
    }

    pub fn toggle_zoom(&mut self) -> bool {
        let Some(active) = self.active else {
            return false;
        };
        if self.root.as_ref().is_none_or(|root| root.pane_count() <= 1) {
            return false;
        }
        self.zoomed = (self.zoomed != Some(active)).then_some(active);
        true
    }

    pub fn update_group_sizes(&mut self, group: PaneId, sizes: &[f32]) -> bool {
        self.root
            .as_mut()
            .is_some_and(|root| root.update_group_sizes(group, sizes))
    }

    pub fn reset_group_sizes(&mut self, group: PaneId) -> bool {
        self.root
            .as_mut()
            .is_some_and(|root| root.reset_group_sizes(group))
    }

    /// 交换两个叶子窗格的内容：窗格 id 与终端会话必须一起移动，
    /// 否则注册表里按 id 索引的终端会错位。
    pub fn swap_panes(&mut self, a: PaneId, b: PaneId) -> bool {
        if a == b {
            return false;
        }
        let Some(root) = self.root.as_mut() else {
            return false;
        };
        let mut leaves = Vec::new();
        collect_leaves(root, &mut leaves);
        let (Some(first), Some(second)) = (
            leaves.iter().position(|(pane, _)| *pane == a),
            leaves.iter().position(|(pane, _)| *pane == b),
        ) else {
            return false;
        };
        leaves.swap(first, second);
        let mut leaves = leaves.into_iter();
        write_leaves(root, &mut leaves);
        true
    }

    /// 关闭窗格；返回是否还剩下窗格。最后一个窗格由调用方连同路由一起退出。
    pub fn close_pane(&mut self, pane: PaneId) -> bool {
        let Some(root) = self.root.as_mut() else {
            return false;
        };
        if self.panes.len() <= 1 {
            self.root = None;
            self.active = None;
            self.zoomed = None;
            self.panes.clear();
            return false;
        }
        if !root.contains_pane(pane) {
            return true;
        }
        let fallback = root.close_pane(pane);
        if let Some(only) = root.single_child_replacement() {
            *root = only;
        }
        self.panes.remove(&pane);
        if self.zoomed == Some(pane) {
            self.zoomed = None;
        }
        let active = self.active.filter(|id| *id != pane);
        self.active = active
            .or(fallback)
            .or_else(|| self.root.as_ref().map(|root| root.first_pane_id()));
        !self.panes.is_empty()
    }
}

fn collect_leaves(node: &PaneNode, leaves: &mut Vec<(PaneId, TerminalSessionId)>) {
    match node {
        PaneNode::Leaf {
            pane_id,
            session_id,
        } => leaves.push((*pane_id, *session_id)),
        PaneNode::Page { .. } => {}
        PaneNode::Group { children, .. } => {
            for child in children {
                collect_leaves(&child.node, leaves);
            }
        }
    }
}

fn write_leaves(
    node: &mut PaneNode,
    leaves: &mut impl Iterator<Item = (PaneId, TerminalSessionId)>,
) {
    match node {
        PaneNode::Leaf {
            pane_id,
            session_id,
        } => {
            if let Some((next_pane, next_session)) = leaves.next() {
                *pane_id = next_pane;
                *session_id = next_session;
            }
        }
        PaneNode::Page { .. } => {}
        PaneNode::Group { children, .. } => {
            for child in children {
                write_leaves(&mut child.node, leaves);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 交换窗格必须连同终端会话 id 一起移动：只换位置会让注册表按窗格 id 索引错终端。
    #[test]
    fn rewriting_leaves_moves_pane_and_session_identities_together() {
        let mut root = PaneNode::Group {
            id: PaneId(9),
            direction: SplitDirection::Horizontal,
            children: vec![
                oxideterm_workspace::PaneSplitChild::new(
                    PaneNode::leaf(PaneId(1), TerminalSessionId(11)),
                    50.0,
                ),
                oxideterm_workspace::PaneSplitChild::new(
                    PaneNode::leaf(PaneId(2), TerminalSessionId(22)),
                    50.0,
                ),
            ],
        };
        let mut leaves = Vec::new();
        collect_leaves(&root, &mut leaves);
        leaves.swap(0, 1);
        write_leaves(&mut root, &mut leaves.into_iter());

        // 位置互换后，窗格 id 与它对应的会话 id 仍然绑定在一起。
        let mut after = Vec::new();
        collect_leaves(&root, &mut after);
        assert_eq!(
            after,
            vec![(PaneId(2), TerminalSessionId(22)), (PaneId(1), TerminalSessionId(11))]
        );
    }
}

