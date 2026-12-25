//! 会员与支付页：登录态、订阅权益、恢复购买与购买入口。
//!
//! 权益与 AI 配额只展示服务端结果：本页不缓存、不重算余额，
//! 每次进入或恢复成功后都重新拉取。交易凭据、收据与 `appAccountToken`
//! 只在支付链内部流转，不进入本页文本或日志。

use base_config::TaimEnv;
use gpui::{
    AnyElement, Context, ElementId, IntoElement, ParentElement, Render, SharedString, Styled, Task,
    Window, div, prelude::*, px, rgb,
};
use oxideterm_gpui_ui::icons::LucideIcon;
use oxideterm_i18n::I18n;
use oxideterm_theme::ThemeTokens;
use taim_member::{
    AccountSession, SubscriptionStatusPayload, TaimMemberConfig, TaimMemberError,
    fetch_subscription_status, start_taim_sign_in,
};
use taim_pay::{
    PayConfig, PayError, PaymentProvider, PurchaseOutcome,
    apple::{AppleProvider, RestoreSummary},
    catalog::{BillingPeriod, CatalogEntry, Offering},
};

use crate::navigation::MIN_TOUCH_TARGET;

/// 购买/恢复的外层系统确认待决动作：回传只带预定义动作 id，不含凭据或价格。
enum MembershipConfirm {
    Purchase(Offering),
    Restore,
}

/// 本页的单行操作都按触屏目标高度排布。
const ROW_HEIGHT: f32 = 52.0;

pub struct MembershipPage {
    tokens: ThemeTokens,
    i18n: I18n,
    member: Option<TaimMemberConfig>,
    pay: Option<PayConfig>,
    signed_in: bool,
    subscription: Option<SubscriptionStatusPayload>,
    /// Apple 渠道商品目录（已用 StoreKit 本地化价格回填）。
    catalog: Vec<CatalogEntry>,
    /// 目录拉取失败的原因；成功或未拉取时为 `None`。
    ///
    /// 目录失败不能阻塞页面：恢复购买与登录仍然可用，
    /// 因此只记录提示文案，不进入 `busy`。
    catalog_error: Option<String>,
    /// 目录取数是否在途：决定空目录时显示加载态还是「暂无可购买的商品」。
    catalog_loading: bool,
    busy: bool,
    /// 最近一次操作的结果文案；成功与失败共用一处展示。
    status: Option<String>,
    /// 待系统确认的动作：先弹外层确认，确认后才进入 StoreKit 原生面板（购买/恢复）。
    pending_confirm: Option<MembershipConfirm>,
    /// 外层确认已呈现标记：桥接层对重复呈现不去重，粘滞标记保证只弹一次。
    confirm_presented: bool,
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
            catalog: Vec::new(),
            catalog_error: None,
            catalog_loading: false,
            busy: false,
            status: None,
            pending_confirm: None,
            confirm_presented: false,
            _task: None,
        };
        if signed_in {
            page.reload_subscription(cx);
            page.load_catalog(cx);
        }
        page
    }

    pub fn set_environment(&mut self, tokens: ThemeTokens, i18n: I18n, cx: &mut Context<Self>) {
        self.tokens = tokens;
        self.i18n = i18n;
        cx.notify();
    }

    /// 拉取 Apple 渠道目录：商品键与发放规则来自后端，展示价与周期来自 StoreKit。
    ///
    /// 目录失败只记录提示：恢复购买与登录不依赖目录，页面不能被一处失败拖住。
    fn load_catalog(&mut self, cx: &mut Context<Self>) {
        let Some(pay) = self.pay.clone() else {
            return;
        };
        self.catalog_loading = true;
        self.catalog_error = None;
        self._task = Some(cx.spawn(async move |page, cx| {
            let client = process_runtime::api_client();
            let result = process_runtime::spawn(async move {
                AppleProvider::load_catalog(client, &pay).await
            })
            .await
            // 工作线程 panic 也不该拖垮页面：按平台错误处理，保留恢复购买入口。
            .unwrap_or_else(|error| Err(PayError::Platform(error.to_string())));
            page.update(cx, |page, cx| {
                page.catalog_loading = false;
                match result {
                    Ok(entries) => page.catalog = entries,
                    Err(PayError::SessionExpired) => {
                        page.signed_in = false;
                        page.catalog.clear();
                    }
                    Err(error) => {
                        page.catalog_error = Some(pay_error_text(&page.i18n, &error));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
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
                            page.load_catalog(cx);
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
        self.catalog.clear();
        self.catalog_error = None;
        self.status = (!cleared).then(|| self.i18n.t("settings_view.account.logout"));
        cx.notify();
    }

    /// 恢复购买是审核必查项：逐笔上报由 `taim-pay` 负责，成功后刷新权益。
    /// 购买入口：先弹系统确认，确认动作 id 才触发 StoreKit 面板，不改变支付流程本身。
    fn request_purchase(&mut self, offering: Offering, cx: &mut Context<Self>) {
        self.pending_confirm = Some(MembershipConfirm::Purchase(offering));
        cx.notify();
    }

    fn request_restore(&mut self, cx: &mut Context<Self>) {
        self.pending_confirm = Some(MembershipConfirm::Restore);
        cx.notify();
    }

    /// 系统动作表回写：只接受预定义确认 id；取消与系统关闭回到根分发统一清理。
    pub fn handle_system_confirm(&mut self, value: &str, cx: &mut Context<Self>) {
        self.confirm_presented = false;
        let pending = self.pending_confirm.take();
        cx.notify();
        match (value, pending) {
            ("membership:purchase", Some(MembershipConfirm::Purchase(offering))) => {
                self.purchase(offering, cx)
            }
            ("membership:restore", Some(MembershipConfirm::Restore)) => self.restore(cx),
            _ => {}
        }
    }

    pub fn cancel_system_confirm(&mut self, cx: &mut Context<Self>) {
        self.confirm_presented = false;
        if self.pending_confirm.take().is_some() {
            cx.notify();
        }
    }

    /// 外层确认呈现：与删除确认同一门禁，桥接未接受时保留待决状态等下帧重试。
    fn present_confirm_if_needed(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "ios")]
        {
            let _ = cx;
            let Some(pending) = &self.pending_confirm else {
                self.confirm_presented = false;
                return;
            };
            if self.confirm_presented {
                return;
            }
            let (title, confirm_id, confirm_label) = match pending {
                MembershipConfirm::Purchase(_) => (
                    self.i18n.t("settings_view.account.subscription_title"),
                    "membership:purchase",
                    self.i18n.t("settings_view.account.subscription_subscribe"),
                ),
                MembershipConfirm::Restore => (
                    self.i18n.t("settings_view.account.restore_purchases"),
                    "membership:restore",
                    self.i18n.t("common.actions.confirm"),
                ),
            };
            let presented = gpui_ios::present_action_sheet(
                Some(title),
                None,
                vec![gpui_ios::SystemAction {
                    id: confirm_id.to_string(),
                    label: confirm_label,
                    destructive: false,
                }],
                Some(self.i18n.t("common.actions.cancel")),
                None,
            );
            // 呈现已交给系统控制器；待决动作保持到回写才执行/清理，不在此清空。
            self.confirm_presented = presented;
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = cx;
        }
    }

    fn restore(&mut self, cx: &mut Context<Self>) {
        let Some(pay) = self.pay.clone() else {
            self.status = Some(self.i18n.t("settings_view.account.restore_failed"));
            cx.notify();
            return;
        };
        self.busy = true;
        self._task = Some(cx.spawn(async move |page, cx| {
            let client = process_runtime::api_client();
            // StoreKit 的异步操作必须跑在 Tokio 工作线程上：GPUI 主线程在等待期间
            // 不推进主 actor，直接 await 会让原生弹层永远出不来。
            let result: Result<RestoreSummary, PayError> = process_runtime::spawn(async move {
                let provider = AppleProvider::new(client, pay, Vec::new());
                provider.restore_summary().await
            })
            .await
            .unwrap_or_else(|error| Err(PayError::Platform(error.to_string())));
            page.update(cx, |page, cx| {
                page.busy = false;
                match result {
                    Ok(_) => {
                        page.status = None;
                        page.reload_subscription(cx);
                    }
                    Err(PayError::SessionExpired) => {
                        page.signed_in = false;
                        page.subscription = None;
                        page.catalog.clear();
                        page.status =
                            Some(page.i18n.t("settings_view.account.generic_sign_in_title"));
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

    /// 购买一个报价：StoreKit 原生面板负责收款，后端负责发放权益。
    ///
    /// 结局按可观察后果处理：已付款只刷新服务端权益；取消与待批准是正常分支，
    /// 只给提示；会话失效回到未登录态并引导登录。
    fn purchase(&mut self, offering: Offering, cx: &mut Context<Self>) {
        let Some(pay) = self.pay.clone() else {
            self.status = Some(self.i18n.t("settings_view.account.topup_failed"));
            cx.notify();
            return;
        };
        self.busy = true;
        self._task = Some(cx.spawn(async move |page, cx| {
            let client = process_runtime::api_client();
            // 同恢复购买：StoreKit 必须在 Tokio 工作线程上驱动，主线程只等待句柄。
            let result = process_runtime::spawn(async move {
                let provider = AppleProvider::new(client, pay, vec![offering.clone()]);
                provider.purchase(&offering).await
            })
            .await
            .unwrap_or_else(|error| Err(PayError::Platform(error.to_string())));
            page.update(cx, |page, cx| {
                page.busy = false;
                match result {
                    Ok(PurchaseOutcome::PlatformPaid { .. }) => {
                        page.status = None;
                        page.reload_subscription(cx);
                    }
                    Ok(PurchaseOutcome::Cancelled) => {
                        page.status =
                            Some(page.i18n.t("settings_view.account.purchase_cancelled"));
                    }
                    Ok(PurchaseOutcome::Pending) => {
                        page.status = Some(page.i18n.t("settings_view.account.purchase_pending"));
                    }
                    Ok(PurchaseOutcome::OrderCreated { .. }) => {
                        // 本期只有 Apple（A 类渠道），落到这里说明后端契约变了。
                        page.status = Some(page.i18n.t("settings_view.account.topup_failed"));
                    }
                    Err(PayError::SessionExpired) => {
                        page.signed_in = false;
                        page.subscription = None;
                        page.catalog.clear();
                        page.status =
                            Some(page.i18n.t("settings_view.account.generic_sign_in_title"));
                    }
                    Err(error) => page.status = Some(pay_error_text(&page.i18n, &error)),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn row(
        &self,
        id: impl Into<ElementId>,
        icon: LucideIcon,
        label: SharedString,
        detail: Option<SharedString>,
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
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(15.0)).child(label))
                    // 价格与周期是次要信息：不占主行，避免商品名被挤断。
                    .when_some(detail, |column, detail| {
                        column.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(tokens.ui.text_muted))
                                .child(detail),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for MembershipPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.present_confirm_if_needed(cx);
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
        // 商品行只收有本地化价格的报价：后端价格是参考值，
        // 展示它会让用户按错误的价格预期付款。
        let product_rows: Vec<AnyElement> = self
            .catalog
            .iter()
            .flat_map(|entry| {
                entry
                    .offerings
                    .iter()
                    .filter(|offering| !offering.display_price.is_empty())
                    .map(|offering| (entry.title.clone(), offering.clone()))
                    .collect::<Vec<_>>()
            })
            .map(|(title, offering)| {
                let period = match offering.billing_period {
                    Some(BillingPeriod::Monthly) => {
                        Some(self.i18n.t("settings_view.account.subscription_monthly_per"))
                    }
                    Some(BillingPeriod::Annual) => {
                        Some(self.i18n.t("settings_view.account.subscription_annual_per"))
                    }
                    None => None,
                };
                let detail = match period {
                    Some(period) => format!("{} · {period}", offering.display_price),
                    None => offering.display_price.clone(),
                };
                let id = format!("membership-product-{}", offering.channel_product_id);
                self.row(
                    id,
                    LucideIcon::Sparkles,
                    title.into(),
                    Some(detail.into()),
                    busy,
                    cx,
                    move |page, cx| page.request_purchase(offering.clone(), cx),
                )
            })
            .collect();
        // 空目录分两种：还在拉取时是加载态，拉取结束仍为空才是「没有可售商品」。
        let catalog_hint = if self.catalog_loading {
            Some(self.i18n.t("settings_view.account.subscription_loading"))
        } else if product_rows.is_empty() && signed_in {
            Some(self.i18n.t("settings_view.account.top_up_unavailable"))
        } else {
            None
        };
        let catalog_error = self.catalog_error.clone();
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
            // 商品多于一屏时可滚动：订阅档位与额度包共用这一处列表。
            .child(
                div()
                    .id("membership-products")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(product_rows)
                    .when_some(catalog_hint, |list, hint| {
                        list.child(
                            div()
                                .px(px(16.0))
                                .py(px(12.0))
                                .text_size(px(13.0))
                                .text_color(rgb(tokens.ui.text_muted))
                                .child(hint),
                        )
                    })
                    .when_some(catalog_error, |list, error| {
                        list.child(
                            div()
                                .px(px(16.0))
                                .py(px(12.0))
                                .text_size(px(13.0))
                                .text_color(rgb(tokens.ui.warning))
                                .child(error),
                        )
                    }),
            )
            .when(!signed_in, |page| {
                page.child(self.row(
                    "membership-sign-in",
                    LucideIcon::UserRound,
                    self.i18n.t("settings_view.account.sign_in_with_apple").into(),
                    None,
                    busy,
                    cx,
                    |page, cx| page.sign_in(cx),
                ))
            })
            .when(signed_in, |page| {
                page.child(self.row(
                    "membership-restore",
                    LucideIcon::RotateCcw,
                    self.i18n.t("settings_view.account.restore_purchases").into(),
                    None,
                    busy,
                    cx,
                    |page, cx| page.request_restore(cx),
                ))
                .child(self.row(
                    "membership-sign-out",
                    LucideIcon::Power,
                    self.i18n.t("settings_view.account.logout").into(),
                    None,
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
