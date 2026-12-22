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
    /// SFTP 文件页：从已建立的会话进入，携带同一连接 id。
    ///
    /// 同一连接复用 `SshConnectionRegistry` 中的物理连接，页面只持有 SFTP 消费者租约。
    SftpFiles(String),
    /// 端口转发页：以连接 id 为键展示规则与状态。
    ///
    /// 入口尚未接入，没有构造点；保留变体供标题映射与后续压栈使用。
    #[allow(dead_code)]
    Forwards(String),
    /// 快捷命令入口：从会话终端工具栏进入，视图仍复用现有弹层。
    ///
    /// 工具栏入口尚未接入，没有构造点；保留变体供标题映射使用。
    #[allow(dead_code)]
    QuickCommands,
    /// 只读审计入口：位于「我的」Tab 下。
    ///
    /// 入口尚未接入，没有构造点；保留变体供标题映射与后续压栈使用。
    #[allow(dead_code)]
    Audit,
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
            Self::SftpFiles(_) => "sidebar.panels.sftp",
            Self::Forwards(_) => "sidebar.panels.forwards",
            Self::QuickCommands => "terminal.quick_commands.title",
            Self::Audit => "event_log.audit.title",
            Self::SettingsSurface => "sidebar.panels.settings",
        }
    }
}
