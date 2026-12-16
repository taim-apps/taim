//! 系统编辑菜单动作的放行策略。
//!
//! 这里只有与 UIKit 无关的判断：给定当前焦点、文档、选中与剪贴板状态，
//! 决定 `selectAll:` / `copy:` / `cut:` / `paste:` 是否可用。
//! UIKit 选择器、剪贴板访问与 handler 查询留在 `ios/text_input.rs`。
//! 放在平台模块之外是为了能在没有 UIKit 的主机上直接运行条件表的单元测试。

use std::ops::Range;

/// 系统编辑菜单里由 GPUI 接管的四个动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditAction {
    SelectAll,
    Copy,
    Cut,
    Paste,
}

impl EditAction {
    /// 条件表检查用的固定顺序，与菜单里常见的排列一致。
    #[cfg(test)]
    pub(crate) const ALL: [Self; 4] = [Self::SelectAll, Self::Copy, Self::Cut, Self::Paste];
}

/// 判断某个动作是否放行所需的全部事实。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EditActionFacts {
    /// 当前 GPUI 焦点是否接受文本输入。
    pub(crate) accepts_text_input: bool,
    /// 文档（可编辑区间）范围；不可得时所有动作都不放行。
    pub(crate) document: Option<Range<usize>>,
    /// 当前选中范围。
    pub(crate) selection: Option<Range<usize>>,
    /// 能否写入：选中范围必须存在且落在可编辑区间内，组合文本也不能越界。
    /// 与 `TextInputView::edit` 的判断保持一致，菜单显示的项才与实际执行相同。
    pub(crate) can_edit: bool,
    /// 系统剪贴板里是否有字符串。
    pub(crate) pasteboard_has_strings: bool,
}

/// 动作的放行条件表。
pub(crate) fn edit_action_available(action: EditAction, facts: &EditActionFacts) -> bool {
    if !facts.accepts_text_input {
        return false;
    }
    let Some(document) = facts.document.clone() else {
        return false;
    };
    match action {
        // 全选只在文档非空、且当前选中还不是整个文档时有意义。
        EditAction::SelectAll => {
            !document.is_empty()
                && facts
                    .selection
                    .as_ref()
                    .is_none_or(|selection| *selection != document)
        }
        // 复制只需要非空选中；剪切还要能写回文档。
        EditAction::Copy | EditAction::Cut => {
            let selected = facts
                .selection
                .as_ref()
                .is_some_and(|selection| !selection.is_empty());
            selected && (action == EditAction::Copy || facts.can_edit)
        }
        EditAction::Paste => facts.can_edit && facts.pasteboard_has_strings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 放行条件表的契约：无焦点、无文档、有焦点但无选中、能否编辑、剪贴板有无字符串。
    #[test]
    fn edit_action_availability_follows_the_condition_table() {
        let focused = EditActionFacts {
            accepts_text_input: true,
            document: Some(0..5),
            selection: Some(1..3),
            can_edit: true,
            pasteboard_has_strings: true,
        };
        let with = |change: &dyn Fn(&mut EditActionFacts)| {
            let mut facts = focused.clone();
            change(&mut facts);
            facts
        };
        let available = |facts: &EditActionFacts| EditAction::ALL.map(|action| edit_action_available(action, facts));
        // 每个期望值都按 selectAll / copy / cut / paste 的顺序书写。
        let cases: [(&str, EditActionFacts, [bool; 4]); 7] = [
            ("可选中可编辑可粘贴", focused.clone(), [true, true, true, true]),
            (
                "无焦点时全部不放行",
                with(&|facts| facts.accepts_text_input = false),
                [false, false, false, false],
            ),
            (
                "没有文档时全部不放行",
                with(&|facts| facts.document = None),
                [false, false, false, false],
            ),
            (
                "空文档不能全选，其余依赖选中",
                with(&|facts| {
                    facts.document = Some(3..3);
                    facts.selection = Some(3..3);
                }),
                [false, false, false, true],
            ),
            (
                "已选中整个文档时不再提供全选",
                with(&|facts| facts.selection = Some(0..5)),
                [false, true, true, true],
            ),
            (
                "无选中时不能复制或剪切",
                with(&|facts| facts.selection = Some(2..2)),
                [true, false, false, true],
            ),
            (
                "不可编辑时不能剪切或粘贴，但仍可复制",
                with(&|facts| facts.can_edit = false),
                [true, true, false, false],
            ),
        ];
        for (name, facts, expected) in cases {
            assert_eq!(available(&facts), expected, "{name}");
        }

        // 剪贴板为空只影响粘贴。
        assert_eq!(
            available(&with(&|facts| facts.pasteboard_has_strings = false)),
            [true, true, true, false]
        );
    }
}
