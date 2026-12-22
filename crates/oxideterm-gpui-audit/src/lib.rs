//! Audit activity, session summaries, and offline recording playback.

use std::{path::PathBuf, rc::Rc};

use gpui::{App, Entity, Task, Window};
use oxideterm_gpui_terminal::TerminalPane;

mod surface;

pub use surface::{AuditFrame, AuditState, AuditView};

pub struct AuditBindings {
    pub frame: Rc<dyn Fn(&App) -> Option<AuditFrame>>,
    pub is_showing: Rc<dyn Fn(&App) -> bool>,
    pub dispatch: Rc<dyn Fn(AuditWindowRequest, &mut App)>,
    pub save_export: Rc<dyn Fn(&str, &mut App) -> Task<Option<PathBuf>>>,
    pub playback: Rc<dyn Fn(&mut Window, &mut App) -> Option<Entity<TerminalPane>>>,
    /// 只读宿主（移动端审计入口）隐藏导出、启停与清理等写操作；
    /// 状态仍是同一份 `AuditState`，只裁剪控件与写入口，不另建审计模型。
    pub read_only: bool,
}

pub enum AuditWindowRequest {
    ClearWorkspaceTextFocus,
    PrepareFilter,
    StorageUnavailable,
    Notice {
        title: String,
        description: Option<String>,
        success: bool,
    },
}
