//! 栈上可出现的页面。

use super::MobileTab;

/// 一个 Tab 的栈里只会出现属于该 Tab 的路由。
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MobileRoute {
    /// 连接列表（连接 Tab 的根页面）。
    ConnectionsCatalog,
    /// 单个已保存连接的详情，携带其存储 id。
    ///
    /// 详情页在阶段 6 接入；现在只在渲染与标题分支中消费，暂无入口构造它。
    #[allow(dead_code)]
    ConnectionDetail(String),
    /// 已保存连接的终端会话，携带存储 id 与连接名。
    Session {
        connection_id: String,
        title: String,
    },
    /// 会话列表（会话 Tab 的根页面）。
    SessionsList,
    /// 设置主页（我的 Tab 的根页面）。
    SettingsSurface,
}

impl MobileRoute {
    /// 每个 Tab 的根路由。
    pub fn root(tab: MobileTab) -> Self {
        match tab {
            MobileTab::Connections => Self::ConnectionsCatalog,
            MobileTab::Sessions => Self::SessionsList,
            MobileTab::Me => Self::SettingsSurface,
        }
    }

    /// 顶部标题栏的兜底文案键；详情页优先显示连接名。
    pub fn title_key(&self) -> &'static str {
        match self {
            Self::ConnectionsCatalog => "sidebar.tab_scope.connections",
            Self::ConnectionDetail(_) => "sidebar.panels.connections_header",
            Self::SessionsList => "sidebar.panels.sessions",
            Self::Session { .. } => "sidebar.panels.sessions",
            Self::SettingsSurface => "sidebar.panels.settings",
        }
    }
}
