//! 会员与支付页：登录态、订阅权益、恢复购买与购买入口。
//!
//! 权益与 AI 配额只展示服务端结果：本页不缓存、不重算余额，
//! 每次进入或恢复成功后都重新拉取。交易凭据、收据与 `appAccountToken`
//! 只在支付链内部流转，不进入本页文本或日志。

use base_config::TaimEnv;
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Render, SharedString, Styled, Task, Window,
    div, prelude::*, px, rgb,
};
use oxideterm_gpui_ui::icons::LucideIcon;
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;
use taim_member::{
    AccountSession, SubscriptionStatusPayload, TaimMemberConfig, TaimMemberError,
    fetch_subscription_status, start_taim_sign_in,
};
use taim_pay::{
    PayConfig, PayError,
    apple::{AppleProvider, RestoreSummary},
};

use crate::navigation::MIN_TOUCH_TARGET;

/// 本页的单行操作都按触屏目标高度排布。
const ROW_HEIGHT: f32 = 52.0;

pub struct MembershipPage {
    tokens: ThemeTokens,
    i18n: I18n,
    member: Option<TaimMemberConfig>,
    pay: Option<PayConfig>,
    signed_in: bool,
    subscription: Option<SubscriptionStatusPayload>,
    busy: bool,
    /// 最近一次操作的结果文案；成功与失败共用一处展示。
    status: Option<String>,
    _task: Option<Task<()>>,
}

impl MembershipPage {
    /// 部署配置缺失时页面仍然可用：入口保留但置灰，并给出可读提示，
    /// 而不是让一处配置错误拖垮整个「我的」页。
    pub fn new(tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) -> Self {
        let env = TaimEnv::from_env().unwrap_or(TaimEnv::Prod);
        let member = TaimMemberConfig::for_env(env).ok();
        let pay = Some(PayConfig::for_env(env));
        let signed_in = token_store::current_session().is_some();
        let mut page = Self {
            tokens,
            i18n,
            member,
            pay,
            signed_in,
            subscription: None,
            busy: false,
            status: None,
            _task: None,
        };
        if signed_in {
            page.reload_subscription(cx);
        }
        page
    }

    pub fn set_environment(&mut self, tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    /// 权益只取服务端结果；失败时保留旧值并给出可读提示，不臆测余额。
    fn reload_subscription(&mut self, cx: &mut Context<Self>) {
        let Some(member) = self.member.clone() else {
            return;
        };
        self.busy = true;
        self._task = Some(cx.spawn(async move |page, cx| {
            let result = fetch_subscription_status(process_runtime::api_client(), &member).await;
            page.update(cx, |page, cx| {
                page.busy = false;
                match result {
                    Ok(subscription) => page.subscription = Some(subscription),
                    Err(TaimMemberError::SessionExpired(_)) => {
                        page.signed_in = false;
                        page.subscription = None;
                    }
                    Err(error) => page.status = Some(member_error_text(&page.i18n, &error)),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// 未登录时购买入口先登录：沿用 Apple 登录流程，不新增账号体系。
    fn sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(member) = self.member.clone() else {
            self.status = Some(self.i18n.t("settings_view.account.signin_failed"));
            cx.notify();
            return;
        };
        self.busy = true;
        self._task = Some(cx.spawn(async move |page, cx| {
            let result = start_taim_sign_in(&member).await;
            page.update(cx, |page, cx| {
                page.busy = false;
                match result {
                    Ok(session) => match persist_session(&session) {
                        Ok(()) => {
                            page.signed_in = true;
                            page.status = None;
                            page.reload_subscription(cx);
                        }
                        Err(_) => {
                            page.status =
                                Some(page.i18n.t("settings_view.account.signin_failed"))
                        }
                    },
                    Err(error) => {
                        page.status = Some(member_error_text(&page.i18n, &error));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        let cleared = token_store::clear().is_ok();
        self.signed_in = false;
        self.subscription = None;
        self.status = (!cleared).then(|| self.i18n.t("settings_view.account.logout"));
        cx.notify();
    }

    /// 恢复购买是审核必查项：逐笔上报由 `taim-pay` 负责，成功后刷新权益。
    fn restore(&mut self, cx: &mut Context<Self>) {
        let Some(pay) = self.pay.clone() else {
            self.status = Some(self.i18n.t("settings_view.account.restore_failed"));
            cx.notify();
            return;
        };
        self.busy = true;
        self._task = Some(cx.spawn(async move |page, cx| {
            let provider = AppleProvider::new(process_runtime::api_client(), pay, Vec::new());
            let result: Result<RestoreSummary, PayError> = provider.restore_summary().await;
            page.update(cx, |page, cx| {
                page.busy = false;
                match result {
                    Ok(_) => {
                        page.status = None;
                        page.reload_subscription(cx);
                    }
                    Err(error) => {
                        page.status = Some(pay_error_text(&page.i18n, &error));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// 未登录时把用户带到登录流程，而不是展示一个点了也没反应的购买按钮。
    fn subscribe(&mut self, cx: &mut Context<Self>) {
        if !self.signed_in {
            self.sign_in(cx);
        }
    }

    fn row(
        &self,
        id: &'static str,
        icon: LucideIcon,
        label: SharedString,
        disabled: bool,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let tokens = self.tokens;
        div()
            .id(id)
            .w_full()
            .min_h(px(ROW_HEIGHT.max(MIN_TOUCH_TARGET)))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_t_1()
            .border_color(rgb(tokens.ui.divider))
            .text_color(rgb(if disabled {
                tokens.ui.text_muted
            } else {
                tokens.ui.text
            }))
            .when(!disabled, |row| {
                row.on_click(cx.listener(move |page, _: &gpui::ClickEvent, _, cx| on_click(page, cx)))
            })
            .child(
                gpui::svg()
                    .path(icon.path())
                    .size(px(20.0))
                    .text_color(rgb(tokens.ui.accent)),
            )
            .child(div().flex_1().text_size(px(15.0)).child(label))
            .into_any_element()
    }
}

impl Render for MembershipPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let signed_in = self.signed_in;
        let busy = self.busy;
        let title = if signed_in {
            self.i18n.t("settings_view.account.signed_in")
        } else {
            self.i18n.t("settings_view.account.signed_out")
        };
        let subtitle = match &self.subscription {
            Some(subscription) if subscription.active => {
                self.i18n.t("settings_view.account.subscription_status_active")
            }
            Some(_) => self.i18n.t("settings_view.account.subscription_status_inactive"),
            None if signed_in => self.i18n.t("settings_view.account.subscription_status_checking"),
            None => self.i18n.t("settings_view.account.session_restore_hint"),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(tokens.ui.bg))
            .child(
                div()
                    .px(px(16.0))
                    .py(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .text_color(rgb(tokens.ui.text))
                            .child(self.i18n.t("settings_view.account.subscription_title")),
                    )
                    .child(div().text_size(px(15.0)).text_color(rgb(tokens.ui.text)).child(title))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(rgb(tokens.ui.text_muted))
                            .child(subtitle),
                    ),
            )
            .when(!signed_in, |page| {
                page.child(self.row(
                    "membership-sign-in",
                    LucideIcon::UserRound,
                    self.i18n.t("settings_view.account.sign_in_with_apple").into(),
                    busy,
                    cx,
                    |page, cx| page.sign_in(cx),
                ))
            })
            .when(signed_in, |page| {
                page.child(self.row(
                    "membership-subscribe",
                    LucideIcon::Sparkles,
                    self.i18n.t("settings_view.account.subscription_title").into(),
                    busy,
                    cx,
                    |page, cx| page.subscribe(cx),
                ))
                .child(self.row(
                    "membership-restore",
                    LucideIcon::RotateCcw,
                    self.i18n.t("settings_view.account.restore_purchases").into(),
                    busy,
                    cx,
                    |page, cx| page.restore(cx),
                ))
                .child(self.row(
                    "membership-sign-out",
                    LucideIcon::Power,
                    self.i18n.t("settings_view.account.logout").into(),
                    busy,
                    cx,
                    |page, cx| page.sign_out(cx),
                ))
            })
            .when_some(self.status.clone(), |page, status| {
                page.child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .text_size(px(13.0))
                        .text_color(rgb(tokens.ui.warning))
                        .child(status),
                )
            })
    }
}

/// 会话写入只走仓库指定的钥匙串存储，本页不保留令牌副本。
fn persist_session(session: &AccountSession) -> Result<(), anyhow::Error> {
    token_store::install_session(&token_store::SessionBlob::from(session))
}

fn member_error_text(i18n: &I18n, error: &TaimMemberError) -> String {
    match error {
        TaimMemberError::SessionExpired(_) => i18n.t("settings_view.account.generic_sign_in_title"),
        TaimMemberError::Misconfigured(_) => i18n.t("settings_view.account.vault_operation_failed"),
        _ => i18n.t("settings_view.account.signin_failed"),
    }
}

fn pay_error_text(i18n: &I18n, error: &PayError) -> String {
    match error {
        PayError::SessionExpired => i18n.t("settings_view.account.generic_sign_in_title"),
        PayError::StoreUnavailable(_) | PayError::ProductUnavailable(_) => {
            i18n.t("settings_view.account.restore_failed")
        }
        _ => i18n.t("settings_view.account.topup_failed"),
    }
}
