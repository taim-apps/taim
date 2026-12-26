//! 栈上可出现的页面。

use super::MobileTab;
use oxideterm_gpui_settings_view::SettingsRouteTarget;

/// 一个 Tab 的栈里只会出现属于该 Tab 的路由。
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MobileRoute {
    /// 连接列表（连接 Tab 的根页面）。
    ConnectionsCatalog,
    /// 单个已保存连接的详情，携带其存储 id；渲染与标题分支都会消费它。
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
    Forwards(String),
    /// 只读审计入口：位于「我的」Tab 下，由设置页下方的入口压栈。
    Audit,
    /// 应用锁凭证管理：位于「我的」Tab 下，与审计入口并列。
    ///
    /// 锁定时的拦截页不是路由：它在壳窗口之前拦截，不进入任何 Tab 的栈。
    AppLockSettings,
    /// 会员与支付：订阅权益、恢复购买与登录态，位于「我的」Tab 下。
    Membership,
    /// 会话列表（会话 Tab 的根页面）。
    SessionsList,
    /// 运行时概览（运行时 Tab 的根页面），复用 macOS 的连接池运行态视图。
    RuntimeOverview,
    /// Profile 入口列表（Profile Tab 的根页面）。
    Profile,
    /// 设置主页：从 Profile 的 Settings 入口压栈后进入。
    SettingsSurface,
    /// 设置页分组或下钻子页：只出现在「Profile」Tab 栈上，目标为平台无关的完整设置路由。
    SettingsDetail(SettingsRouteTarget),
    /// 知识库页面：复用设置视图的知识库分组结构。
    Knowledge,
    /// 通知与审计页面：复用系统通知中心与只读审计标签页。
    Notifications,
}

impl MobileRoute {
    /// 当前设置路由目标；根路由表示停在设置一级菜单。
    pub fn settings_target(&self) -> Option<Option<SettingsRouteTarget>> {
        match self {
            Self::SettingsSurface => Some(None),
            Self::SettingsDetail(target) => Some(Some(*target)),
            _ => None,
        }
    }
    /// 每个 Tab 的根路由。
    pub fn root(tab: MobileTab) -> Self {
        match tab {
            MobileTab::Sessions => Self::SessionsList,
            MobileTab::Connections => Self::ConnectionsCatalog,
            MobileTab::Runtime => Self::RuntimeOverview,
            MobileTab::Profile => Self::Profile,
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
            Self::RuntimeOverview => "sidebar.panels.runtime",
            Self::Profile => "sidebar.panels.settings",
            Self::Knowledge => "sidebar.panels.knowledge",
            Self::Notifications => "sidebar.panels.notifications",
            Self::Audit => "event_log.audit.title",
            Self::AppLockSettings => "settings_view.general.app_lock_title",
            Self::Membership => "settings_view.account.subscription_title",
            Self::SettingsSurface => "sidebar.panels.settings",
            Self::SettingsDetail(target) => target.page_label_key(),
        }
    }
}
