//! 阶段 2 的原生导航桥接：把三个 Tab 的 `MobileRoute` 栈与 `UINavigationController` 同步。
//!
//! 转场与边缘返回手势归 UIKit；原生页面只保存页面路径，每次转场经 `RouteChanged`
//! 窄回调回到这里，由 `RootView` 同步 `MobileShellState` 与页面级消费者。不带 UIKit 类型的
//! 路径编解码与非 iOS 支撑保留在本文件，便于常规测试验证序列化契约。

use std::rc::Rc;

#[cfg(target_os = "ios")]
use gpui_ios::{
    NativeNavigationContent, NativeRouteCallback, SystemInteractionCallback,
    restore_regular_navigation, set_route_callback, sync_compact_navigation,
};

use oxideterm_gpui_settings_view::SettingsRouteTarget;
use oxideterm_settings_model::{AiSettingsPage, SettingsTab, TerminalSettingsPage};

use super::MobileRoute;

/// 原生栈的页面路径串：Tab 序号 + 路由，按 `/` 分隔且转义路由文本中的分隔符。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeRoute(String);

impl NativeRoute {
    pub fn new(tab: usize, route: &MobileRoute) -> Self {
        let mut encoded = String::with_capacity(16);
        encoded.push_str(&tab.to_string());
        encoded.push('/');
        push_escaped(&mut encoded, &route_key(route));
        Self(encoded)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 解析原生回传的路径串；非法或过期路径返回 `None`，不改变 Rust 导航状态。
    pub fn parse(value: &str) -> Option<(usize, MobileRoute)> {
        let (tab, rest) = value.split_once('/')?;
        let tab = tab.parse::<usize>().ok()?;
        let decoded = unescape(rest)?;
        let route = match decoded.split_once('|') {
            Some(("ConnectionDetail", id)) => MobileRoute::ConnectionDetail(id.to_owned()),
            Some(("Session", rest)) => {
                let (connection_id, title) = rest.split_once('|')?;
                MobileRoute::Session {
                    connection_id: connection_id.to_owned(),
                    title: title.to_owned(),
                }
            }
            Some(("SftpFiles", id)) => MobileRoute::SftpFiles(id.to_owned()),
            Some(("Forwards", id)) => MobileRoute::Forwards(id.to_owned()),
            Some(("SettingsDetail", rest)) => {
                let [tab, terminal_page, ai_page] = rest.split('|').collect::<Vec<_>>()[..] else {
                    return None;
                };
                // 三个内部目标字段均来自预定义枚举 id，非法或过期路径不改变 Rust 导航状态。
                let tab = SettingsTab::from_id(tab)?;
                let terminal_page = parse_terminal_page(terminal_page)?;
                let ai_page = parse_ai_page(ai_page)?;
                MobileRoute::SettingsDetail(SettingsRouteTarget {
                    tab,
                    terminal_page,
                    ai_page,
                })
            }
            None => match decoded.as_str() {
                "ConnectionsCatalog" => MobileRoute::ConnectionsCatalog,
                "SessionsList" => MobileRoute::SessionsList,
                "RuntimeOverview" => MobileRoute::RuntimeOverview,
                "Profile" => MobileRoute::Profile,
                "Knowledge" => MobileRoute::Knowledge,
                "Notifications" => MobileRoute::Notifications,
                "SettingsSurface" => MobileRoute::SettingsSurface,
                "Audit" => MobileRoute::Audit,
                "AppLockSettings" => MobileRoute::AppLockSettings,
                "Membership" => MobileRoute::Membership,
                _ => return None,
            },
            _ => return None,
        };
        (tab < 4).then_some((tab, route))
    }
}

fn route_key(route: &MobileRoute) -> String {
    match route {
        MobileRoute::ConnectionsCatalog => "ConnectionsCatalog".into(),
        MobileRoute::ConnectionDetail(id) => format!("ConnectionDetail|{id}"),
        MobileRoute::Session {
            connection_id,
            title,
        } => format!("Session|{connection_id}|{title}"),
        MobileRoute::SftpFiles(id) => format!("SftpFiles|{id}"),
        MobileRoute::Forwards(id) => format!("Forwards|{id}"),
        MobileRoute::Audit => "Audit".into(),
        MobileRoute::AppLockSettings => "AppLockSettings".into(),
        MobileRoute::Membership => "Membership".into(),
        MobileRoute::SessionsList => "SessionsList".into(),
        MobileRoute::RuntimeOverview => "RuntimeOverview".into(),
        MobileRoute::Profile => "Profile".into(),
        MobileRoute::Knowledge => "Knowledge".into(),
        MobileRoute::Notifications => "Notifications".into(),
        MobileRoute::SettingsSurface => "SettingsSurface".into(),
        MobileRoute::SettingsDetail(target) => format!(
            "SettingsDetail|{}|{}|{}",
            target.tab.id(),
            terminal_page_id(target.terminal_page),
            ai_page_id(target.ai_page),
        ),
    }
}

fn terminal_page_id(page: TerminalSettingsPage) -> &'static str {
    match page {
        TerminalSettingsPage::Index => "index",
        TerminalSettingsPage::Display => "display",
        TerminalSettingsPage::Input => "input",
        TerminalSettingsPage::Local => "local",
        TerminalSettingsPage::CommandBar => "commandBar",
        TerminalSettingsPage::Awareness => "awareness",
        TerminalSettingsPage::Transfer => "transfer",
        TerminalSettingsPage::Logging => "logging",
        TerminalSettingsPage::Highlight => "highlight",
    }
}

fn parse_terminal_page(id: &str) -> Option<TerminalSettingsPage> {
    TerminalSettingsPage::all()
        .iter()
        .copied()
        .find(|page| terminal_page_id(*page) == id)
}

fn ai_page_id(page: AiSettingsPage) -> &'static str {
    match page {
        AiSettingsPage::Index => "index",
        AiSettingsPage::General => "general",
        AiSettingsPage::Providers => "providers",
        AiSettingsPage::Context => "context",
        AiSettingsPage::Tools => "tools",
    }
}

fn parse_ai_page(id: &str) -> Option<AiSettingsPage> {
    AiSettingsPage::all()
        .iter()
        .copied()
        .find(|page| ai_page_id(*page) == id)
}

fn push_escaped(out: &mut String, value: &str) {
    for ch in value.chars() {
        if ch == '%' {
            out.push_str("%25");
        } else if ch == '/' {
            out.push_str("%2F");
        } else if ch == '|' {
            // `|` 是路由字段分隔符，文本里的 `|` 必须转义才能无损往返。
            out.push_str("%7C");
        } else {
            out.push(ch);
        }
    }
}

fn unescape(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            let byte = u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// 原生侧回传的事件；凭据与业务实体均不进入该枚举。
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NativeBridgeEvent {
    /// 原生栈已完成 push / pop，携带最新页面路径。
    RouteChanged(String),
    /// 原生导航栏右侧命令按钮被点击。
    OpenPalette,
}

/// 原生导航与 `RootView` 之间的窄桥：只传递路径栈、标题与回调事件。
pub struct NativeNavigationBridge {
    on_route: Rc<dyn Fn(NativeBridgeEvent)>,
}

impl NativeNavigationBridge {
    pub fn new(on_route: Rc<dyn Fn(NativeBridgeEvent)>) -> Self {
        Self { on_route }
    }

    /// 由 `RootView` 在初始化时注入原生回调，随后每次渲染同步三栈。
    pub fn install(&self) {
        #[cfg(target_os = "ios")]
        {
            let handler: Rc<NativeRouteCallback> = Rc::new({
                let on_route = self.on_route.clone();
                move |callback: SystemInteractionCallback| match callback {
                    SystemInteractionCallback::RouteChanged { route } => {
                        on_route(NativeBridgeEvent::RouteChanged(route));
                    }
                    SystemInteractionCallback::OptionSelected { value, .. }
                        if value == "palette" =>
                    {
                        on_route(NativeBridgeEvent::OpenPalette);
                    }
                    _ => {}
                }
            });
            set_route_callback(Some(handler));
        }
    }

    /// 把 Rust 侧三栈同步到原生导航；返回 `false` 表示当前不在 iOS 或缺少窗口。
    pub fn sync(
        &self,
        routes: [&[String]; 4],
        active_tab: usize,
        content: &dyn NativeContentAdapter,
    ) -> bool {
        #[cfg(target_os = "ios")]
        {
            sync_compact_navigation(routes, active_tab, &ContentAdapter(content))
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (routes, active_tab, content);
            false
        }
    }

    /// 切回常规布局时把 GPUI 根控制器放回窗口，原生三栈继续保活。
    pub fn restore_regular(&self) -> bool {
        #[cfg(target_os = "ios")]
        {
            restore_regular_navigation()
        }
        #[cfg(not(target_os = "ios"))]
        {
            false
        }
    }
}

/// 原生导航所需内容的最小适配口，由 `RootView` 提供真实标题与页面构造。
pub trait NativeContentAdapter {
    fn title_for(&self, route: &str) -> String;
    fn trailing_label(&self, route: &str) -> Option<String>;
    fn tab_titles(&self) -> [String; 4];
    /// 底部 Tab 的 SF Symbol 名；原生栏无图片时只显示文字，与系统导航形态不符。
    fn tab_symbol_names(&self) -> [String; 4];
}

#[cfg(target_os = "ios")]
struct ContentAdapter<'a>(&'a dyn NativeContentAdapter);

#[cfg(target_os = "ios")]
impl NativeNavigationContent for ContentAdapter<'_> {
    fn title_for(&self, route: &str) -> String {
        self.0.title_for(route)
    }

    fn trailing_label(&self, route: &str) -> Option<String> {
        self.0.trailing_label(route)
    }

    fn tab_titles(&self) -> [String; 4] {
        self.0.tab_titles()
    }

    fn tab_symbol_names(&self) -> [String; 4] {
        self.0.tab_symbol_names()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 原生路径串必须往返保真，且能区分携带存储 id 的路由与非法路径。
    #[test]
    fn native_route_round_trips_and_rejects_invalid() {
        let cases = [
            MobileRoute::ConnectionsCatalog,
            MobileRoute::ConnectionDetail("cfg/1%2".into()),
            MobileRoute::Session {
                connection_id: "cfg-1".into(),
                title: "生产/测试 服务器".into(),
            },
            MobileRoute::SftpFiles("cfg-2".into()),
            MobileRoute::Forwards("cfg-3".into()),
            MobileRoute::Audit,
            MobileRoute::AppLockSettings,
            MobileRoute::Membership,
            MobileRoute::RuntimeOverview,
            MobileRoute::Profile,
            MobileRoute::Knowledge,
            MobileRoute::Notifications,
            MobileRoute::SessionsList,
            MobileRoute::SettingsSurface,
            MobileRoute::SettingsDetail(SettingsRouteTarget {
                tab: SettingsTab::General,
                terminal_page: TerminalSettingsPage::Index,
                ai_page: AiSettingsPage::Index,
            }),
            MobileRoute::SettingsDetail(SettingsRouteTarget {
                tab: SettingsTab::Terminal,
                terminal_page: TerminalSettingsPage::Logging,
                ai_page: AiSettingsPage::Providers,
            }),
        ];
        for (index, route) in cases.iter().enumerate() {
            // 路径串的序号是 Tab 下标（仅 0..=3），用例复用序号验证各路由往返。
            let tab = index % 4;
            let encoded = NativeRoute::new(tab, route);
            assert_eq!(NativeRoute::parse(encoded.as_str()), Some((tab, route.clone())));
        }
        assert_eq!(NativeRoute::parse("4/ConnectionsCatalog"), None);
        assert_eq!(NativeRoute::parse("0/Unknown"), None);
        assert_eq!(
            NativeRoute::parse("2/SettingsDetail|unknown|index|index"),
            None
        );
        assert_eq!(
            NativeRoute::parse("2/SettingsDetail|terminal|unknown|index"),
            None
        );
        assert_eq!(
            NativeRoute::parse("2/SettingsDetail|ai|index|unknown"),
            None
        );
        assert_eq!(NativeRoute::parse("2/SettingsDetail|terminal|index"), None);
        assert_eq!(NativeRoute::parse("invalid"), None);
    }
}
