use std::sync::Arc;

use oxideterm_settings_model::{
    AiSettingsPage, SettingsNavigationLayout, SettingsTab, TerminalSettingsPage,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SettingsRouteTarget {
    pub tab: SettingsTab,
    pub terminal_page: TerminalSettingsPage,
    pub ai_page: AiSettingsPage,
}

impl Default for SettingsRouteTarget {
    fn default() -> Self {
        Self {
            tab: SettingsTab::General,
            terminal_page: TerminalSettingsPage::Index,
            ai_page: AiSettingsPage::Index,
        }
    }
}

impl SettingsRouteTarget {
    pub fn with_tab(self, tab: SettingsTab) -> Self {
        match tab {
            SettingsTab::Terminal => self.with_terminal_page(TerminalSettingsPage::Index),
            SettingsTab::Ai => self.with_ai_page(AiSettingsPage::Index),
            _ => Self { tab, ..self },
        }
    }

    pub fn with_terminal_page(self, terminal_page: TerminalSettingsPage) -> Self {
        Self {
            tab: SettingsTab::Terminal,
            terminal_page,
            ..self
        }
    }

    pub fn with_ai_page(self, ai_page: AiSettingsPage) -> Self {
        Self {
            tab: SettingsTab::Ai,
            ai_page,
            ..self
        }
    }

    pub fn page_label_key(self) -> &'static str {
        match self.tab {
            SettingsTab::Terminal => self.terminal_page.label_key(),
            SettingsTab::Ai => self.ai_page.label_key(),
            _ => self.tab.title_key(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SettingsRouteSnapshot {
    pub target: SettingsRouteTarget,
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

/// Keeps settings route history and its navigation editor draft under one writer.
pub struct SettingsRouteState {
    history: Vec<SettingsRouteTarget>,
    history_index: usize,
    navigation_draft: Option<Arc<SettingsNavigationLayout>>,
}

impl Default for SettingsRouteState {
    fn default() -> Self {
        Self {
            history: vec![SettingsRouteTarget::default()],
            history_index: 0,
            navigation_draft: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SettingsNavigationDraftAction {
    MoveTabBefore {
        tab: SettingsTab,
        target: SettingsTab,
    },
    MoveTabToGroupStart {
        tab: SettingsTab,
        group_index: usize,
    },
    MoveTabToGroupEnd {
        tab: SettingsTab,
        group_index: usize,
    },
    MoveGroupToPosition {
        source_index: usize,
        target_index: usize,
    },
    MoveGroupToEnd {
        source_index: usize,
    },
    RemoveEmptyGroup {
        group_index: usize,
    },
    AddGroup,
    AddGroupWithTab(SettingsTab),
    RestoreDefault,
}

impl SettingsRouteState {
    pub fn route_snapshot(&self) -> SettingsRouteSnapshot {
        SettingsRouteSnapshot {
            target: self.history[self.history_index],
            can_go_back: self.history_index > 0,
            can_go_forward: self.history_index + 1 < self.history.len(),
        }
    }

    pub fn set_active_tab(&mut self, tab: SettingsTab) -> bool {
        self.navigate(self.route_snapshot().target.with_tab(tab))
    }

    pub fn set_terminal_page(&mut self, page: TerminalSettingsPage) -> bool {
        self.navigate(self.route_snapshot().target.with_terminal_page(page))
    }

    pub fn set_ai_page(&mut self, page: AiSettingsPage) -> bool {
        self.navigate(self.route_snapshot().target.with_ai_page(page))
    }

    /// 搜索与外部跳入点共用的完整目标跳转。
    pub fn go_to_target(&mut self, target: SettingsRouteTarget) -> bool {
        self.navigate(target)
    }

    /// Compact 下只替换当前目标，不追加历史记录也不移动历史游标。
    pub fn replace_target(&mut self, target: SettingsRouteTarget) -> bool {
        let changed = self.history[self.history_index] != target;
        self.history[self.history_index] = target;
        changed
    }

    pub fn go_back(&mut self) -> bool {
        if self.history_index == 0 {
            return false;
        }
        // 返回只移动历史游标；重新进入同一目标时才追加新记录。
        self.history_index -= 1;
        true
    }

    pub fn go_forward(&mut self) -> bool {
        if self.history_index + 1 >= self.history.len() {
            return false;
        }
        self.history_index += 1;
        true
    }

    fn navigate(&mut self, target: SettingsRouteTarget) -> bool {
        if self.route_snapshot().target == target {
            return false;
        }
        self.history.truncate(self.history_index + 1);
        self.history.push(target);
        self.history_index = self.history.len() - 1;
        true
    }

    pub fn open_navigation_editor(&mut self, persisted_groups: &[Vec<String>]) {
        self.navigation_draft = Some(Arc::new(SettingsNavigationLayout::from_persisted_groups(
            persisted_groups,
        )));
    }

    pub fn close_navigation_editor(&mut self) -> bool {
        self.navigation_draft.take().is_some()
    }

    /// Returns a shallow immutable render snapshot of the navigation draft.
    pub fn navigation_draft_snapshot(&self) -> Option<Arc<SettingsNavigationLayout>> {
        self.navigation_draft.as_ref().map(Arc::clone)
    }

    pub fn navigation_editor_open(&self) -> bool {
        self.navigation_draft.is_some()
    }

    pub fn apply_navigation_draft_action(&mut self, action: SettingsNavigationDraftAction) -> bool {
        let Some(layout) = self.navigation_draft.as_mut() else {
            return false;
        };
        let layout = Arc::make_mut(layout);
        match action {
            SettingsNavigationDraftAction::MoveTabBefore { tab, target } => {
                layout.move_tab_to_position(tab, target)
            }
            SettingsNavigationDraftAction::MoveTabToGroupStart { tab, group_index } => {
                layout.move_tab_to_group_start(tab, group_index)
            }
            SettingsNavigationDraftAction::MoveTabToGroupEnd { tab, group_index } => {
                layout.move_tab_to_group_end(tab, group_index)
            }
            SettingsNavigationDraftAction::MoveGroupToPosition {
                source_index,
                target_index,
            } => layout.move_group_to_position(source_index, target_index),
            SettingsNavigationDraftAction::MoveGroupToEnd { source_index } => {
                layout.move_group_to_end(source_index)
            }
            SettingsNavigationDraftAction::RemoveEmptyGroup { group_index } => {
                layout.remove_empty_group(group_index)
            }
            SettingsNavigationDraftAction::AddGroup => {
                layout.add_group();
                true
            }
            SettingsNavigationDraftAction::AddGroupWithTab(tab) => {
                layout.add_group();
                let destination_group = layout.group_count() - 1;
                // The group addition is itself a state change even if a
                // malformed draft no longer contains the requested page.
                let _ = layout.move_tab_to_group_end(tab, destination_group);
                true
            }
            SettingsNavigationDraftAction::RestoreDefault => {
                if layout.is_default() {
                    false
                } else {
                    *layout = SettingsNavigationLayout::default();
                    true
                }
            }
        }
    }

    /// Closes the editor and serializes only the persistence payload.
    pub fn take_navigation_editor_persisted_groups(&mut self) -> Option<Vec<Vec<String>>> {
        let layout = self.navigation_draft.take()?;
        let serialized_groups = layout.to_persisted_groups();
        let default_groups = SettingsNavigationLayout::default().to_persisted_groups();
        // Empty groups are not persisted, so compare serialized forms before
        // choosing the "follow future product defaults" empty payload.
        let persisted_groups = if serialized_groups == default_groups {
            Vec::new()
        } else {
            serialized_groups
        };
        Some(persisted_groups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_history_moves_between_full_targets() {
        let mut route = SettingsRouteState::default();
        let initial = route.route_snapshot().target;
        let terminal = initial.with_terminal_page(TerminalSettingsPage::Logging);

        assert!(route.go_to_target(terminal));
        assert_eq!(route.route_snapshot().target.tab, SettingsTab::Terminal);
        assert!(route.route_snapshot().can_go_back);
        assert!(!route.route_snapshot().can_go_forward);

        assert!(route.go_back());
        assert_eq!(route.route_snapshot().target, initial);
        assert!(!route.route_snapshot().can_go_back);
        assert!(route.route_snapshot().can_go_forward);

        assert!(route.go_forward());
        assert_eq!(route.route_snapshot().target, terminal);
        assert!(!route.route_snapshot().can_go_forward);
    }

    #[test]
    fn navigation_draft_persists_reordered_group_but_not_restored_defaults() {
        let mut route = SettingsRouteState::default();
        route.open_navigation_editor(&[]);
        assert!(route.apply_navigation_draft_action(
            SettingsNavigationDraftAction::AddGroupWithTab(SettingsTab::General),
        ));
        let groups = route.take_navigation_editor_persisted_groups().unwrap();
        assert_eq!(
            groups.last(),
            Some(&vec![SettingsTab::General.id().to_owned()])
        );
        assert_eq!(
            groups
                .iter()
                .flatten()
                .filter(|id| *id == SettingsTab::General.id())
                .count(),
            1
        );

        route.open_navigation_editor(&groups);
        assert!(route.apply_navigation_draft_action(SettingsNavigationDraftAction::RestoreDefault));
        assert_eq!(
            route.take_navigation_editor_persisted_groups(),
            Some(Vec::new())
        );
    }
}
