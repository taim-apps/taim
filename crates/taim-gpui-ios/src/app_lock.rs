//! 移动端应用锁：锁状态实体、启动拦截页与设置页。
//!
//! 口令校验、生物识别与钥匙串读写都在后台执行器上完成，主线程只消费结果；
//! 口令输入复用 `LineField`（自带 IME、选择与掩码），不另建输入组件。

use std::time::{Duration, Instant};

use gpui::{
    ClickEvent, Context, Entity, EventEmitter, Focusable, IntoElement, Render, Subscription, Window,
    div, prelude::*, px, rgb, svg,
};
use oxideterm_app_lock::{
    AppLockStore, BiometricAvailability, BiometricOutcome, authenticate_biometric,
    biometric_availability,
};
use oxideterm_gpui_editor::line_edit::{FieldEvent, LineField};
use oxideterm_gpui_ui::{
    button::{ButtonOptions, ButtonRadius, ButtonSize, ButtonVariant, button_with},
    icons::LucideIcon,
};
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;
use zeroize::Zeroizing;

use crate::navigation::MIN_TOUCH_TARGET;

/// 失败冷却沿用桌面端的策略：首次失败短暂等待，连续失败后拉长。
/// `oxideterm-gpui-app` 是 bin crate 不能被依赖，因此这里重新实现同一规则。
const FAILURE_COOLDOWN: Duration = Duration::from_secs(1);
const EXTENDED_COOLDOWN: Duration = Duration::from_secs(30);
const EXTENDED_COOLDOWN_THRESHOLD: u32 = 5;
/// 口令最短长度与桌面端一致，避免同一把锁在不同平台有不同强度。
const MINIMUM_PASSWORD_LENGTH: usize = 6;

fn failure_cooldown(failed_attempts: u32) -> Duration {
    if failed_attempts >= EXTENDED_COOLDOWN_THRESHOLD {
        EXTENDED_COOLDOWN
    } else {
        FAILURE_COOLDOWN
    }
}

/// 设置页修改锁状态后广播给壳：新配置的锁需要立即生效。
pub struct AppLockChanged {
    pub configured: bool,
}

/// 全窗口共享的锁状态：只持有钥匙串存储句柄与是否已配置，不持有任何口令。
pub struct AppLockEntity {
    store: AppLockStore,
    configured: bool,
}

impl EventEmitter<AppLockChanged> for AppLockEntity {}

impl AppLockEntity {
    pub fn load(_cx: &mut Context<Self>) -> Self {
        let store = AppLockStore::new();
        // 读不到状态时按未配置处理：设置页会再次暴露错误，启动时不因此卡住。
        let configured = store.is_configured().unwrap_or(false);
        Self { store, configured }
    }

    pub fn configured(&self) -> bool {
        self.configured
    }

    /// 后台任务需要独立句柄；`AppLockStore` 只含服务名与账号名，可安全复制。
    pub fn store(&self) -> AppLockStore {
        self.store.clone()
    }

    pub fn set_configured(&mut self, configured: bool, cx: &mut Context<Self>) {
        if self.configured != configured {
            self.configured = configured;
            cx.emit(AppLockChanged { configured });
            cx.notify();
        }
    }
}

pub enum LockScreenEvent {
    Unlocked,
}

/// 启动拦截页：锁定期间它是窗口里唯一的视图，业务根视图尚未构造。
pub struct LockScreen {
    lock: Entity<AppLockEntity>,
    tokens: ThemeTokens,
    i18n: I18n,
    password: Entity<LineField>,
    error: Option<String>,
    pending: bool,
    failed_attempts: u32,
    retry_at: Option<Instant>,
    biometric_available: bool,
    /// 生物识别每次上锁只自动尝试一次；失败或取消后由按钮手动重试。
    biometric_attempted: bool,
    _password_events: Subscription,
}

impl EventEmitter<LockScreenEvent> for LockScreen {}

impl LockScreen {
    pub fn new(
        lock: Entity<AppLockEntity>,
        tokens: ThemeTokens,
        i18n: I18n,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let password = cx.new(|cx| {
            LineField::new(tokens, i18n.t("settings_view.general.app_lock_unlock_placeholder"), false, cx)
                .masked()
        });
        let password_events = cx.subscribe_in(
            &password,
            window,
            |this, _, event: &FieldEvent, window, cx| match event {
                FieldEvent::Submit => this.submit(window, cx),
                FieldEvent::Cancel => {
                    this.password.update(cx, |field, cx| field.reset("", false, cx))
                }
                FieldEvent::Changed => cx.notify(),
            },
        );
        window.focus(&password.read(cx).focus_handle(cx), cx);
        let biometric_available =
            matches!(biometric_availability(), BiometricAvailability::Available);
        let mut this = Self {
            lock,
            tokens,
            i18n,
            password,
            error: None,
            pending: false,
            failed_attempts: 0,
            retry_at: None,
            biometric_available,
            biometric_attempted: false,
            _password_events: password_events,
        };
        if biometric_available {
            // 上锁时先给系统一次 Face ID / 设备口令的机会；失败或取消后仍可手动重试。
            // 构造期间实体尚未注册，真正发起放到首帧渲染后（见 `render`）。
            this.biometric_attempted = false;
        }
        this
    }

    fn retry_blocked(&self) -> bool {
        self.retry_at.is_some_and(|retry_at| Instant::now() < retry_at)
    }

    pub fn set_environment(&mut self, tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.retry_blocked() {
            return;
        }
        let password = Zeroizing::new(self.password.read(cx).text().to_owned());
        if password.is_empty() {
            self.error = Some(
                self.i18n
                    .t("settings_view.general.app_lock_password_required"),
            );
            cx.notify();
            return;
        }
        // 输入框先清空：校验期间口令只存在于这次任务里，不在视图状态中留存。
        self.password.update(cx, |field, cx| field.reset("", false, cx));
        self.error = None;
        self.pending = true;
        let store = self.lock.read(cx).store();
        cx.spawn_in(window, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { store.verify_password(password) })
                .await;
            let _ = weak.update_in(cx, |this, window, cx| {
                this.pending = false;
                match result {
                    Ok(true) => cx.emit(LockScreenEvent::Unlocked),
                    Ok(false) => this.register_failure(window, cx),
                    Err(_) => {
                        this.error = Some(
                            this.i18n
                                .t("settings_view.general.app_lock_operation_failed"),
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn attempt_biometric(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending || !self.biometric_available {
            return;
        }
        let reason = self
            .i18n
            .t("settings_view.general.app_lock_biometric_reason");
        self.error = None;
        self.pending = true;
        cx.spawn_in(window, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { authenticate_biometric(&reason, None) })
                .await;
            let _ = weak.update_in(cx, |this, window, cx| {
                this.pending = false;
                match result {
                    Ok(BiometricOutcome::Verified) => cx.emit(LockScreenEvent::Unlocked),
                    // 取消不是校验失败：不计入冷却，口令输入仍然可用。
                    Ok(BiometricOutcome::Canceled) => {
                        window.focus(&this.password.read(cx).focus_handle(cx), cx);
                    }
                    Ok(BiometricOutcome::Failed) => {
                        this.error = Some(
                            this.i18n
                                .t("settings_view.general.app_lock_biometric_failed"),
                        );
                    }
                    Ok(BiometricOutcome::Unavailable) => {
                        this.biometric_available = false;
                        this.error = Some(
                            this.i18n
                                .t("settings_view.general.app_lock_biometric_unavailable"),
                        );
                    }
                    Err(_) => {
                        this.error = Some(
                            this.i18n
                                .t("settings_view.general.app_lock_biometric_failed"),
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn register_failure(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.failed_attempts = self.failed_attempts.saturating_add(1);
        let cooldown = failure_cooldown(self.failed_attempts);
        self.retry_at = Some(Instant::now() + cooldown);
        self.error = Some(self.i18n.t(if cooldown == EXTENDED_COOLDOWN {
            "settings_view.general.app_lock_too_many_attempts"
        } else {
            "settings_view.general.app_lock_incorrect_password"
        }));
        window.focus(&self.password.read(cx).focus_handle(cx), cx);
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(cooldown).await;
            let _ = weak.update(cx, |this, cx| {
                if this.retry_at.is_some_and(|retry_at| Instant::now() >= retry_at) {
                    this.retry_at = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for LockScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.tokens.ui;
        let insets = window.insets();
        let safe_top = f32::from(insets.safe_area.top);
        let safe_bottom = f32::from(insets.safe_area.bottom).max(f32::from(insets.ime.bottom));

        // 首次渲染后自动尝试一次生物识别；系统提示本身会在 Face ID 失败时回落到设备口令。
        if self.biometric_available && !self.biometric_attempted && !self.pending {
            self.biometric_attempted = true;
            let owner = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                let _ = owner.update(cx, |this, cx| this.attempt_biometric(window, cx));
            });
        }
        let blocked = self.retry_blocked();
        let can_submit = !self.pending && !blocked;
        let unlock_label = if self.pending {
            self.i18n.t("settings_view.general.app_lock_unlocking")
        } else if blocked {
            self.i18n
                .t("settings_view.general.app_lock_wait_before_retry")
        } else {
            self.i18n.t("settings_view.general.app_lock_unlock")
        };
        let unlock = button_with(
            &self.tokens,
            unlock_label,
            ButtonOptions {
                variant: ButtonVariant::Default,
                size: ButtonSize::Default,
                radius: ButtonRadius::Md,
                disabled: !can_submit,
            },
        )
        .id("mobile-app-lock-unlock")
        .h(px(MIN_TOUCH_TARGET))
        .w_full()
        .justify_center()
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.submit(window, cx)));

        let biometric = self.biometric_available.then(|| {
            button_with(
                &self.tokens,
                if self.pending {
                    self.i18n
                        .t("settings_view.general.app_lock_biometric_verifying")
                } else {
                    self.i18n
                        .t("settings_view.general.app_lock_biometric_unlock")
                },
                ButtonOptions {
                    variant: ButtonVariant::Outline,
                    size: ButtonSize::Default,
                    radius: ButtonRadius::Md,
                    disabled: self.pending,
                },
            )
            .id("mobile-app-lock-biometric")
            .h(px(MIN_TOUCH_TARGET))
            .w_full()
            .justify_center()
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.attempt_biometric(window, cx)
            }))
        });

        div()
            .id("mobile-app-lock-screen")
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(rgb(theme.bg))
            .text_color(rgb(theme.text))
            .pt(px(safe_top + 24.0))
            .pb(px(safe_bottom + 24.0))
            .px(px(24.0))
            .child(
                div()
                    .w_full()
                    .max_w(px(420.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                svg()
                                    .path(LucideIcon::Lock.path())
                                    .size(px(36.0))
                                    .text_color(rgb(theme.accent)),
                            )
                            .child(
                                div()
                                    .text_size(px(20.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme.text_heading))
                                    .child(
                                        self.i18n
                                            .t("settings_view.general.app_lock_locked_title"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_center()
                                    .text_size(px(self.tokens.metrics.ui_text_sm))
                                    .text_color(rgb(theme.text_muted))
                                    .child(
                                        self.i18n
                                            .t("settings_view.general.app_lock_locked_description"),
                                    ),
                            ),
                    )
                    .child(self.password.clone())
                    .when_some(self.error.clone(), |card, error| {
                        card.child(
                            div()
                                .w_full()
                                .rounded(px(self.tokens.radii.md))
                                .border_1()
                                .border_color(gpui::rgba((theme.error << 8) | 0x4d))
                                .px(px(10.0))
                                .py(px(8.0))
                                .text_size(px(self.tokens.metrics.ui_text_sm))
                                .text_color(rgb(theme.error))
                                .child(error),
                        )
                    })
                    .child(unlock)
                    .children(biometric),
            )
            .into_any_element()
    }
}

/// 设置页里的口令流程：一次只出现一个输入框，切换步骤时旧字段被释放并零化。
#[derive(Clone, Copy, Eq, PartialEq)]
enum LockAction {
    Configure,
    Change,
    Remove,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum FlowStep {
    Current,
    New,
    Confirm,
}

struct PasswordFlow {
    action: LockAction,
    step: FlowStep,
    /// 修改锁口令时暂存已输入的当前口令，完成时一次性交给 `change_password`。
    current: Zeroizing<String>,
    new: Zeroizing<String>,
}

enum LockOp {
    Set(Zeroizing<String>),
    Change {
        current: Zeroizing<String>,
        new: Zeroizing<String>,
    },
    Remove(Zeroizing<String>),
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum LockOpKind {
    Set,
    Change,
    Remove,
}

impl LockOp {
    fn kind(&self) -> LockOpKind {
        match self {
            Self::Set(_) => LockOpKind::Set,
            Self::Change { .. } => LockOpKind::Change,
            Self::Remove(_) => LockOpKind::Remove,
        }
    }

    fn run(self, store: &AppLockStore) -> anyhow::Result<bool> {
        match self {
            Self::Set(password) => store.set_password(password).map(|_| true),
            Self::Change { current, new } => store.change_password(current, new),
            Self::Remove(current) => store.remove_password(current),
        }
    }
}

/// 「我的」Tab 下的应用锁设置页：状态、开启 / 修改 / 移除入口与口令输入。
pub struct AppLockSettingsPage {
    lock: Entity<AppLockEntity>,
    tokens: ThemeTokens,
    i18n: I18n,
    flow: Option<PasswordFlow>,
    field: Option<Entity<LineField>>,
    _field_events: Option<Subscription>,
    error: Option<String>,
    pending: bool,
}

impl AppLockSettingsPage {
    pub fn new(
        lock: Entity<AppLockEntity>,
        tokens: ThemeTokens,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) -> Self {
        let _ = cx;
        Self {
            lock,
            tokens,
            i18n,
            flow: None,
            field: None,
            _field_events: None,
            error: None,
            pending: false,
        }
    }

    pub fn set_environment(&mut self, tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    fn placeholder_key(step: FlowStep) -> &'static str {
        match step {
            FlowStep::Current => "settings_view.general.app_lock_current_password",
            FlowStep::New => "settings_view.general.app_lock_new_password",
            FlowStep::Confirm => "settings_view.general.app_lock_confirm_password",
        }
    }

    fn start(&mut self, action: LockAction, window: &mut Window, cx: &mut Context<Self>) {
        let step = if action == LockAction::Configure {
            FlowStep::New
        } else {
            FlowStep::Current
        };
        self.flow = Some(PasswordFlow {
            action,
            step,
            current: Zeroizing::new(String::new()),
            new: Zeroizing::new(String::new()),
        });
        self.error = None;
        self.create_field(window, cx);
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        // 释放字段与流程即触发零化；不在页面里保留任何口令残片。
        self.field = None;
        self._field_events = None;
        self.flow = None;
        self.error = None;
        cx.notify();
    }

    /// 每个步骤新建字段：旧缓冲区随实体释放被零化，不会把上一步的输入带到下一步。
    fn create_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(step) = self.flow.as_ref().map(|flow| flow.step) else {
            return;
        };
        let tokens = self.tokens;
        let placeholder = self.i18n.t(Self::placeholder_key(step));
        let field = cx.new(|cx| LineField::new(tokens, placeholder, false, cx).masked());
        let events = cx.subscribe_in(&field, window, |this, _, event: &FieldEvent, window, cx| {
            match event {
                FieldEvent::Submit => this.submit(window, cx),
                FieldEvent::Cancel => this.cancel(cx),
                FieldEvent::Changed => cx.notify(),
            }
        });
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.field = Some(field);
        self._field_events = Some(events);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let Some(field) = self.field.as_ref() else {
            return;
        };
        let text = Zeroizing::new(field.read(cx).text().to_owned());
        if text.is_empty() {
            self.error = Some(
                self.i18n
                    .t("settings_view.general.app_lock_password_required"),
            );
            cx.notify();
            return;
        }
        let Some(flow) = self.flow.as_mut() else {
            return;
        };
        match flow.step {
            FlowStep::Current => {
                flow.current = text;
                // 移除只需校验当前口令：进入下一步就立刻执行，不再要求新口令。
                if flow.action == LockAction::Remove {
                    let current = std::mem::take(&mut flow.current);
                    self.field = None;
                    self._field_events = None;
                    self.run_op(LockOp::Remove(current), window, cx);
                    return;
                }
                flow.step = FlowStep::New;
                self.error = None;
                self.create_field(window, cx);
            }
            FlowStep::New => {
                if text.chars().count() < MINIMUM_PASSWORD_LENGTH {
                    self.error = Some(
                        self.i18n
                            .t("settings_view.general.app_lock_password_too_short"),
                    );
                    cx.notify();
                    return;
                }
                flow.new = text;
                flow.step = FlowStep::Confirm;
                self.error = None;
                self.create_field(window, cx);
            }
            FlowStep::Confirm => {
                if *text != *flow.new {
                    self.error = Some(
                        self.i18n
                            .t("settings_view.general.app_lock_password_mismatch"),
                    );
                    cx.notify();
                    return;
                }
                let op = match flow.action {
                    LockAction::Configure => LockOp::Set(std::mem::take(&mut flow.new)),
                    LockAction::Change => LockOp::Change {
                        current: std::mem::take(&mut flow.current),
                        new: std::mem::take(&mut flow.new),
                    },
                    LockAction::Remove => unreachable!("移除流程在上一步已完成"),
                };
                self.field = None;
                self._field_events = None;
                self.run_op(op, window, cx);
            }
        }
    }

    fn run_op(&mut self, op: LockOp, window: &mut Window, cx: &mut Context<Self>) {
        let kind = op.kind();
        let store = self.lock.read(cx).store();
        self.pending = true;
        self.error = None;
        cx.spawn_in(window, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { op.run(&store) })
                .await;
            let _ = weak.update_in(cx, |this, _window, cx| {
                this.pending = false;
                this.finish_op(kind, result, cx);
            });
        })
        .detach();
    }

    fn finish_op(
        &mut self,
        kind: LockOpKind,
        result: anyhow::Result<bool>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(true) => {
                let configured = kind != LockOpKind::Remove;
                self.flow = None;
                self.field = None;
                self._field_events = None;
                self.error = None;
                self.lock.update(cx, |lock, cx| lock.set_configured(configured, cx));
            }
            Ok(false) => {
                self.error = Some(
                    self.i18n
                        .t("settings_view.general.app_lock_incorrect_password"),
                );
                // 校验失败回到第一步：已输入的新口令不再可信，释放并零化。
                if let Some(flow) = self.flow.as_mut() {
                    flow.step = if flow.action == LockAction::Configure {
                        FlowStep::New
                    } else {
                        FlowStep::Current
                    };
                    flow.current.clear();
                    flow.new.clear();
                }
                self.field = None;
                self._field_events = None;
            }
            Err(_) => {
                self.error = Some(
                    self.i18n
                        .t("settings_view.general.app_lock_operation_failed"),
                );
            }
        }
        cx.notify();
    }

    fn action_button(
        &self,
        id: &'static str,
        label_key: &'static str,
        variant: ButtonVariant,
        action: LockAction,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        button_with(
            &self.tokens,
            self.i18n.t(label_key),
            ButtonOptions {
                variant,
                size: ButtonSize::Sm,
                radius: ButtonRadius::Md,
                disabled: self.pending || self.flow.is_some(),
            },
        )
        .id(id)
        .min_h(px(MIN_TOUCH_TARGET))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.start(action, window, cx)
        }))
    }
}

impl Render for AppLockSettingsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.tokens.ui;
        let configured = self.lock.read(cx).configured();
        let status = self.i18n.t(if configured {
            "settings_view.general.app_lock_configured"
        } else {
            "settings_view.general.app_lock_not_configured"
        });
        let status_color = if configured { theme.success } else { theme.text_muted };

        let mut actions = div().flex().flex_row().flex_wrap().gap(px(8.0));
        if configured {
            actions = actions
                .child(self.action_button(
                    "mobile-app-lock-change",
                    "settings_view.general.app_lock_change_password",
                    ButtonVariant::Outline,
                    LockAction::Change,
                    cx,
                ))
                .child(self.action_button(
                    "mobile-app-lock-remove",
                    "settings_view.general.app_lock_remove",
                    ButtonVariant::Destructive,
                    LockAction::Remove,
                    cx,
                ));
        } else {
            actions = actions.child(self.action_button(
                "mobile-app-lock-configure",
                "settings_view.general.app_lock_set_password",
                ButtonVariant::Default,
                LockAction::Configure,
                cx,
            ));
        }

        let flow = self.flow.as_ref().map(|flow| {
            let submit_key = match flow.step {
                FlowStep::Current => "settings_view.general.app_lock_unlock",
                FlowStep::New | FlowStep::Confirm => match flow.action {
                    LockAction::Remove => "settings_view.general.app_lock_remove",
                    LockAction::Change => "settings_view.general.app_lock_change_password",
                    LockAction::Configure => "settings_view.general.app_lock_set_password",
                },
            };
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    self.field
                        .clone()
                        .map(|field| field.into_any_element())
                        .unwrap_or_else(|| div().into_any_element()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(
                            button_with(
                                &self.tokens,
                                self.i18n.t("common.actions.cancel"),
                                ButtonOptions {
                                    variant: ButtonVariant::Outline,
                                    size: ButtonSize::Default,
                                    radius: ButtonRadius::Md,
                                    disabled: self.pending,
                                },
                            )
                            .id("mobile-app-lock-cancel")
                            .min_h(px(MIN_TOUCH_TARGET))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.cancel(cx))),
                        )
                        .child(
                            button_with(
                                &self.tokens,
                                if self.pending {
                                    self.i18n.t("settings_view.general.app_lock_pending")
                                } else {
                                    self.i18n.t(submit_key)
                                },
                                ButtonOptions {
                                    variant: if flow.action == LockAction::Remove {
                                        ButtonVariant::Destructive
                                    } else {
                                        ButtonVariant::Default
                                    },
                                    size: ButtonSize::Default,
                                    radius: ButtonRadius::Md,
                                    disabled: self.pending,
                                },
                            )
                            .id("mobile-app-lock-submit")
                            .min_h(px(MIN_TOUCH_TARGET))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.submit(window, cx)
                            })),
                        ),
                )
        });

        div()
            .id("mobile-app-lock-settings")
            .size_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .bg(rgb(theme.bg))
            .text_color(rgb(theme.text))
            .child(
                div()
                    .w_full()
                    .rounded(px(self.tokens.radii.md))
                    .border_1()
                    .border_color(rgb(theme.border))
                    .bg(rgb(theme.bg_card))
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                svg()
                                    .path(LucideIcon::Lock.path())
                                    .size(px(18.0))
                                    .text_color(rgb(theme.accent)),
                            )
                            .child(
                                div()
                                    .text_size(px(self.tokens.metrics.ui_text_sm))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(
                                        self.i18n.t("settings_view.general.app_lock_label"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(self.tokens.metrics.ui_text_xs))
                                    .text_color(rgb(status_color))
                                    .child(status),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(self.tokens.metrics.ui_text_xs))
                            .text_color(rgb(theme.text_muted))
                            .child(
                                self.i18n
                                    .t("settings_view.general.app_lock_description"),
                            ),
                    )
                    .child(actions),
            )
            .when_some(self.error.clone(), |page, error| {
                page.child(
                    div()
                        .w_full()
                        .rounded(px(self.tokens.radii.md))
                        .border_1()
                        .border_color(gpui::rgba((theme.error << 8) | 0x4d))
                        .px(px(10.0))
                        .py(px(8.0))
                        .text_size(px(self.tokens.metrics.ui_text_sm))
                        .text_color(rgb(theme.error))
                        .child(error),
                )
            })
            .children(flow)
            .into_any_element()
    }
}
