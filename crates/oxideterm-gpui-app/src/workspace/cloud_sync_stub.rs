//! Cloud Sync 缺席时的空实现。
//!
//! Cloud Sync 移出默认构建后，宿主仍然会在多处数据变更边界与渲染分支调用同步相关方法。
//! 这些调用点在 feature 关闭时不产生任何同步行为，因此在此提供签名一致的空实现，
//! 避免在数十个无关文件里逐处加条件编译。

use gpui::prelude::*;
use gpui::{AnyElement, Context, Window, div};

use super::{SettingsInput, WorkspaceApp};

impl WorkspaceApp {
    /// Cloud Sync 缺席时没有任何脏数据需要刷新，因此只有这条边界被真正调用。
    pub(in crate::workspace) fn queue_cloud_sync_dirty_refresh(&mut self, _cx: &mut Context<Self>) {}

    /// Cloud Sync 缺席时不存在聚焦的同步输入框，返回 false 表示没有草稿需要提交。
    pub(in crate::workspace) fn apply_focused_cloud_sync_input_draft(
        &mut self,
        _cx: &mut Context<Self>,
    ) -> bool {
        false
    }

    /// Cloud Sync 缺席时没有同步表单可提交，返回 false 让调用方丢弃草稿。
    pub(in crate::workspace) fn commit_focused_cloud_sync_input(
        &mut self,
        _input: SettingsInput,
        _cx: &mut Context<Self>,
    ) -> bool {
        false
    }

    /// Cloud Sync 缺席时没有确认弹窗，交给后续按键处理分支。
    pub(in crate::workspace) fn handle_cloud_sync_confirm_key(
        &mut self,
        _event: &gpui::KeyDownEvent,
        _cx: &mut Context<Self>,
    ) -> bool {
        false
    }

    /// Cloud Sync 缺席时没有选择框，交给后续按键处理分支。
    pub(in crate::workspace) fn handle_cloud_sync_select_key(
        &mut self,
        _event: &gpui::KeyDownEvent,
        _cx: &mut Context<Self>,
    ) -> bool {
        false
    }

    /// Cloud Sync 缺席时不打开同步标签页，插件跳转请求因此不会改变工作区。
    pub(in crate::workspace) fn open_cloud_sync_tab(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }

    /// Cloud Sync 缺席时没有同步页面，渲染空白内容占位。
    pub(in crate::workspace) fn render_cloud_sync_surface(
        &mut self,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        div().into_any_element()
    }

    /// Cloud Sync 缺席时没有同步侧栏内容，渲染空白内容占位。
    pub(in crate::workspace) fn render_cloud_sync_sidebar_content(
        &self,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        div().into_any_element()
    }

    /// Cloud Sync 缺席时没有同步确认弹窗，渲染空白内容占位。
    pub(in crate::workspace) fn render_cloud_sync_confirm_dialog(
        &self,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        div().into_any_element()
    }
}
