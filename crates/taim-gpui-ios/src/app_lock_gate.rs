//! 启动与回前台的应用锁拦截层。
//!
//! 它是窗口的根视图：锁定期间只渲染拦截页，壳视图（`RootView`）在解锁后才构造，
//! 因此业务内容不会被先渲染再覆盖。返回后台时重新上锁，已构造的壳视图保留但不渲染，
//! 解锁后连接与终端状态原样继续。

use gpui::{
    AppLifecyclePhase, Context, Entity, IntoElement, Render, Subscription, Window, div, prelude::*,
    rgb,
};
use oxideterm_gpui_settings_view::surface::PortableSettingsSurface;
use oxideterm_gpui_shell::shortcuts::workspace_definitions;
use oxideterm_i18n::I18n;
use oxideterm_settings::SettingsStore;
use oxideterm_theme::ThemeTokens;

use crate::{
    app_lock::{AppLockChanged, AppLockEntity, LockScreen, LockScreenEvent},
    fonts,
    root::{RootView, is_dark},
};

pub struct AppLockGate {
    settings: Entity<PortableSettingsSurface>,
    lock: Entity<AppLockEntity>,
    /// 解锁后才构造；重新上锁时保留，避免断开后台会话或重建终端。
    root: Option<Entity<RootView>>,
    lock_screen: Option<Entity<LockScreen>>,
    locked: bool,
    dark: bool,
    tokens: ThemeTokens,
    i18n: I18n,
    _lifecycle: Subscription,
    _lock_changed: Subscription,
    _lock_screen_events: Option<Subscription>,
}

impl Render for AppLockGate {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_environment(window, cx);
        if self.locked {
            self.ensure_lock_screen(window, cx);
        } else {
            self.ensure_root(window, cx);
        }
        let body = if self.locked {
            self.lock_screen
                .clone()
                .map(|screen| screen.into_any_element())
        } else {
            self.root.clone().map(|root| root.into_any_element())
        };
        div()
            .size_full()
            .bg(rgb(self.tokens.ui.bg))
            .text_color(rgb(self.tokens.ui.text))
            .child(body.unwrap_or_else(|| div().into_any_element()))
            .into_any_element()
    }
}

impl AppLockGate {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let persisted = SettingsStore::load_default()
            .map(|store| store.settings().clone())
            .unwrap_or_default();
        let settings = cx.new(|cx| {
            PortableSettingsSurface::mobile(persisted, workspace_definitions(), cx)
        });
        let lock = cx.new(AppLockEntity::load);
        let dark = is_dark(cx.window_appearance());
        let (tokens, i18n) = settings.read(cx).environment(dark, cx);
        let tokens = fonts::ios_theme_tokens(tokens);
        let locked = lock.read(cx).configured();

        // 退到后台即上锁：iOS 可能直接杀掉进程，回前台时不能假设内存状态可信。
        // 回调只拿到 `&mut App`，因此提前拿弱句柄把事件送回本视图。
        let owner = cx.weak_entity();
        let lifecycle = cx.on_app_lifecycle(move |phase, cx| {
            if matches!(
                phase,
                AppLifecyclePhase::Background | AppLifecyclePhase::Disconnected
            ) {
                let _ = owner.update(cx, |gate, cx| gate.relock(cx));
            }
        });
        let owner = cx.weak_entity();
        let lock_changed = cx.subscribe(&lock, move |_, _, event: &AppLockChanged, cx| {
            // 移除锁立即解锁；新配置的锁在下次退后台或重启时生效，不打断当前设置流程。
            if !event.configured {
                let _ = owner.update(cx, |gate, cx| {
                    gate.locked = false;
                    gate.lock_screen = None;
                    gate._lock_screen_events = None;
                    cx.notify();
                });
            }
        });

        Self {
            settings,
            lock,
            root: None,
            lock_screen: None,
            locked,
            dark,
            tokens,
            i18n,
            _lifecycle: lifecycle,
            _lock_changed: lock_changed,
            _lock_screen_events: None,
        }
    }

    /// 进入后台时重新上锁；已配置才拦，未配置时不出现多余的锁定页。
    fn relock(&mut self, cx: &mut Context<Self>) {
        if self.locked || !self.lock.read(cx).configured() {
            return;
        }
        self.locked = true;
        // 拦截页持有输入焦点与口令草稿，重新构造才能保证回到干净状态。
        self.lock_screen = None;
        self._lock_screen_events = None;
        cx.notify();
    }

    fn sync_environment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = is_dark(window.appearance());
        if dark == self.dark {
            return;
        }
        self.dark = dark;
        let (tokens, i18n) = self.settings.read(cx).environment(dark, cx);
        let tokens = fonts::ios_theme_tokens(tokens);
        self.tokens = tokens;
        self.i18n = i18n.clone();
        if let Some(screen) = &self.lock_screen {
            screen.update(cx, |screen, cx| screen.set_environment(tokens, i18n.clone(), cx));
        }
    }

    fn ensure_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.root.is_some() {
            return;
        }
        let settings = self.settings.clone();
        let lock = self.lock.clone();
        self.root = Some(cx.new(|cx| RootView::new_with_settings(settings, lock, window, cx)));
    }

    fn ensure_lock_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lock_screen.is_some() {
            return;
        }
        let lock = self.lock.clone();
        let tokens = self.tokens;
        let i18n = self.i18n.clone();
        let screen = cx.new(|cx| LockScreen::new(lock, tokens, i18n, window, cx));
        self._lock_screen_events = Some(cx.subscribe_in(
            &screen,
            window,
            |gate, _, event: &LockScreenEvent, window, cx| match event {
                LockScreenEvent::Unlocked => {
                    gate.locked = false;
                    gate.lock_screen = None;
                    gate._lock_screen_events = None;
                    gate.ensure_root(window, cx);
                    cx.notify();
                }
            },
        ));
        self.lock_screen = Some(screen);
        cx.notify();
    }
}
