// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 账号页的余额与购买状态。
//!
//! 这里只放**状态**与**工作区动作**，不承担渲染：渲染在
//! `settings/pages/account.rs` 的余额卡片里。
//!
//! ## 状态归属
//!
//! - 余额由 `taim-member` 查询（`/app-api/ai/balance`），它只给数字，
//!   口径（可用余额 = 余额 - 欠费）在服务端算。
//! - 商品目录与购买由 `taim-pay` 负责（StoreKit 2），它不认识余额。
//! - 余额金额是**十进制**（`rust_decimal::Decimal`）：后端是 `decimal(20,12)`，
//!   按字符串下发；客户端按十进制收，标度与有效位都不丢，零值判断直接用
//!   `Decimal::is_zero`，不必再自己写一遍字符串解析。
//!
//! ## 线程归属
//!
//! StoreKit 的异步操作要跑在 Tokio 工作线程上：StoreKit 2 的购买面板
//! 挂在主 actor 上，而 GPUI 主线程在等待期间不会推进主 actor，
//! 在主线程上驱动 StoreKit future 会让购买面板永远弹不出来。
//! 因此所有 StoreKit 调用都经 `process_runtime::spawn` 起，
//! GUI 侧只 await 返回的 `JoinHandle`（普通 waker，不依赖 Tokio 上下文）。

use gpui::{Context, Window};

use taim_member::BalanceAccountPayload;
use taim_member::SubscriptionStatusPayload;
use taim_pay::apple::AppleProvider;
use taim_pay::catalog::{BillingPeriod, CatalogEntry, Offering};
use taim_pay::config::PayConfig;
use taim_pay::error::PurchaseOutcome;

use super::WorkspaceApp;

pub(in crate::workspace) mod topup_prompt;

/// 正在进行的支付相关操作。
///
/// 用它做互斥：商品目录、购买、恢复购买不并发，
/// 否则同一份余额会被两次响应先后覆盖，最终显示旧值。
/// 余额取数有自己的在途标志（`balance_fetch_in_flight`），不占用本枚举。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentOperation {
    /// 正在拉取商品目录。
    Catalog,
    /// 正在购买。
    Purchase,
    /// 正在恢复购买。
    Restore,
}

/// 付费墙当前展示的产品线。
///
/// 订阅与 AI 额度包是两条独立的产品线，各自有入口：订阅卡上的「订阅」
/// 只该看到订阅档位，用量卡上的「购买」只该看到额度包。把两条线混在一个
/// 弹窗里，用户在额度不足时点进来却先看到订阅档位，会以为必须续订才能用 AI。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaywallProductLine {
    /// 订阅档位：自动续期商品，按月付或年付展示。
    Subscription,
    /// AI 额度包：一次性商品，按买到多少额度展示。
    AiPack,
}

/// 账号页的支付状态。
pub struct PaymentState {
    /// 后端下发的余额账户（按币种）。
    pub balances: Vec<BalanceAccountPayload>,
    /// 后端下发的余额发放批次。
    ///
    /// 它是订阅资格的判定来源：vault 资格与 AI 余额共用同一批次，
    /// 登出确认要靠它区分「云端有副本」与「云端没有副本」。
    pub grants: Vec<taim_member::BalanceGrantPayload>,
    /// 商品目录（已按 Apple 渠道过滤）。
    pub catalog: Vec<CatalogEntry>,
    /// 付费墙是否打开。
    ///
    /// 购买引导是 App Store 审核要求的购买入口：它必须是独立的弹窗，
    /// 账号页的可滚动列表无法承载「周期选择 + 权益 + 合规链接」这组结构。
    pub subscription_dialog_open: bool,
    /// 付费墙当前展示哪条产品线。
    ///
    /// 与 `subscription_dialog_open` 分开：前者只回答「弹窗开没开」，
    /// 这里回答「弹窗里该有哪些商品」。两条线各有入口，混在一处会让用户
    /// 在额度不足时先看到订阅档位，误以为必须续订才能用 AI。
    pub paywall_product_line: PaywallProductLine,
    /// 订阅弹窗里当前悬停的价格卡；`None` 表示都没有悬停。
    ///
    /// 兄弟卡联动淡化不能用 `group_hover`：组悬停只对父子层级有效，
    /// 同行兄弟卡绘制时对方命中区已出栈，淡化从不触发。
    /// 这里记显式悬停态，由卡的 `on_hover` 直驱，对方卡直接降不透明度。
    pub subscription_hovered_period: Option<BillingPeriod>,
    /// 当前正在进行的操作；`None` 表示空闲。
    pub operation: Option<PaymentOperation>,
    /// 正在购买的渠道商品 ID；只有被点的那张卡转圈，对方卡只禁用。
    ///
    /// 购买要等 Apple 原生面板弹起，按钮只变灰看起来像卡死：
    /// 转圈必须落在被点的卡上，而不是整个弹窗切 loading（那会藏起价格与权益）。
    pub purchasing_channel_product_id: Option<String>,
    /// 支付域的端点配置；`None` 表示环境配置不可用。
    pub pay_config: Option<PayConfig>,
    /// 余额取数是否在途。
    ///
    /// 交易监听与用户操作都可能触发刷新：取数在途时后来的刷新请求
    /// 记为 pending，落地后补跑一次，避免余额停在旧值。
    pub balance_fetch_in_flight: bool,
    /// 是否有一次余额刷新被合并等待。
    pub balance_refresh_pending: bool,
    /// 商品目录取数是否在途。
    ///
    /// 目录取数不能复用 `operation`：`operation` 会被会话失效清理路径
    /// 复位，而目录请求在 401 后仍需知道自己「已经发起过」，否则每次重渲染
    /// 都会重新发起一次注定失败的请求，形成请求风暴。
    pub catalog_fetch_in_flight: bool,
    /// StoreKit `Transaction.updates` 监听是否在跑。
    ///
    /// 真正的监听任务句柄在 `WorkspaceApp` 上：它要被登出时直接取消。
    /// 这里只记「是否在跑」，用来避免重复启动。
    pub listener_running: bool,
    /// 登录完成后要打开付费墙。
    ///
    /// 余额不足时若用户未登录，充值路径要先登录：会员身份既决定商品目录能不能取到，
    /// 也决定购买交易归属谁。把「登录后开付费墙」记成待办，而不是让登录回调去猜
    /// 上一次的意图——意图只有一个来源时，猜错就会在无关的登录后弹出付费墙。
    pub open_paywall_after_sign_in: bool,
    /// 会员订阅状态。
    ///
    /// 订阅与额度是两路独立信号：订阅管 Pro 权益（端到端加密、云同步），
    /// 额度管云端 AI 可用性。单独买 AI 包的人额度充足但没有订阅，
    /// 因此这里不能拿额度状态反推订阅状态。
    ///
    /// `None` 表示还没查到：此时按「未订阅」呈现会让订阅用户误以为订阅失效。
    pub subscription_status: Option<SubscriptionStatusPayload>,
}

impl Default for PaymentState {
    fn default() -> Self {
        Self {
            balances: Vec::new(),
            grants: Vec::new(),
            catalog: Vec::new(),
            subscription_dialog_open: false,
            paywall_product_line: PaywallProductLine::Subscription,
            operation: None,
            purchasing_channel_product_id: None,
            pay_config: None,
            balance_fetch_in_flight: false,
            balance_refresh_pending: false,
            catalog_fetch_in_flight: false,
            listener_running: false,
            subscription_hovered_period: None,
            open_paywall_after_sign_in: false,
            subscription_status: None,
        }
    }
}

impl PaymentState {
    /// 目录里当前渠道可购买的报价，连同它的展示名。
    ///
    /// 只有拿到 StoreKit 本地化价格的报价才可购买：后端价格是参考值，
    /// 与用户所在地区的真实定价可能不同，展示它会让用户误判价格。
    ///
    /// 展示名取自渠道无关的商品定义（`ai_product.title`）：
    /// 它是运营配置的默认名，而 `product_key` 是业务键（`ai_monthly_100`），
    /// 拿业务键当商品名展示给用户是不合适的。
    pub fn purchasable_products(&self) -> Vec<(String, &Offering)> {
        self.catalog
            .iter()
            .flat_map(|entry| {
                let title = entry.title.clone();
                entry
                    .offerings
                    .iter()
                    .filter(|offering| !offering.display_price.is_empty())
                    .map(move |offering| (title.clone(), offering))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// 某个币种账户是否有欠费。
    pub fn has_debt(account: &BalanceAccountPayload) -> bool {
        !account.debt_amount.is_zero()
    }

    /// 清空账号级的余额与额度数据。
    ///
    /// 登出与会话失效都要走这里：余额、额度批次、订阅状态都是上一个账号的
    /// 事实，留在内存里会让登出后的账号页仍显示旧账号的额度，
    /// 也可能在新账号登录但取数尚未落地时串号。
    pub(in crate::workspace) fn clear_account_data(&mut self) {
        self.balances.clear();
        self.grants.clear();
        self.subscription_status = None;
    }

    /// 一次性商品（AI 额度包）的可售条目。
    ///
    /// 与订阅分开：一次性商品不是订阅档位，混进周期选择会让用户以为买的是订阅。
    /// AI 包按消耗型申报，额度在服务端记账，这里只负责给出可购买的入口。
    ///
    /// 返回整个商品条目而不是裸报价：额度包卡要显示「买到多少额度、
    /// 额度多久过期」，这两项是商品属性（发放比例与有效天数），不在报价上。
    pub fn one_time_products(&self) -> Vec<&CatalogEntry> {
        self.catalog
            .iter()
            .filter(|entry| {
                entry.kind == taim_pay::catalog::ProductKind::OneTime
                    && entry
                        .offerings
                        .iter()
                        .any(|offering| !offering.display_price.is_empty())
            })
            .collect()
    }

    /// 付费墙当前产品线该展示的订阅报价。
    ///
    /// 额度包入口不展示订阅档位：用户从额度不足的引导点进来，
    /// 看到订阅档位会以为必须续订才能用 AI，而额度包同样能解决。
    pub fn paywall_subscription_offerings(&self) -> Vec<(String, &Offering)> {
        if self.paywall_product_line != PaywallProductLine::Subscription {
            return Vec::new();
        }
        self.subscription_offerings()
    }

    /// 付费墙当前产品线该展示的额度包条目。
    ///
    /// 订阅入口不展示额度包：订阅卡与周期选择同属一条产品线，
    /// 混进一次性商品会让用户以为买包也是在选订阅周期。
    pub fn paywall_ai_pack_entries(&self) -> Vec<&CatalogEntry> {
        if self.paywall_product_line != PaywallProductLine::AiPack {
            return Vec::new();
        }
        self.one_time_products()
    }

    /// 是否有有效订阅。
    ///
    /// 查不到订阅状态时按「未订阅」处理：未订阅的用户看到「需订阅」是正确的默认，
    /// 而查不到状态就显示「已订阅」会让免费用户以为自己有 Pro 权益。
    /// 订阅状态还没查到时界面另有加载态，不靠这里区分。
    pub fn has_active_subscription(&self) -> bool {
        self.subscription_status
            .as_ref()
            .is_some_and(|status| status.active)
    }

    /// 订阅弹窗里可选的订阅报价。
    ///
    /// 只取自动续期订阅：一次性商品不是订阅档位，
    /// 混进周期选择会让用户以为买的是订阅。
    pub fn subscription_offerings(&self) -> Vec<(String, &Offering)> {
        self.catalog
            .iter()
            .flat_map(|entry| {
                let title = entry.title.clone();
                entry
                    .offerings
                    .iter()
                    .filter(|offering| {
                        offering.kind == taim_pay::catalog::ProductKind::Subscription
                            && offering.billing_period.is_some()
                            && !offering.display_price.is_empty()
                    })
                    .map(move |offering| (title.clone(), offering))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// 某个周期对应的订阅报价。
    ///
    /// 额度包入口不返回订阅报价：那条产品线里没有周期选择。
    pub fn subscription_offering_for(
        &self,
        period: BillingPeriod,
    ) -> Option<(String, &Offering)> {
        self.paywall_subscription_offerings()
            .into_iter()
            .find(|(_, offering)| offering.billing_period == Some(period))
    }

    /// 指定渠道商品是否正在购买：只有被点的那张卡转圈。
    pub fn is_purchasing_channel(&self, channel_product_id: &str) -> bool {
        self.operation == Some(PaymentOperation::Purchase)
            && self.purchasing_channel_product_id.as_deref() == Some(channel_product_id)
    }

    /// 付费墙的商品目录是否正在加载：目录取数在途且当前产品线尚无可展示的商品。
    ///
    /// 弹窗据此区分「加载中」与「真的无商品」：加载中显示定高占位，
    /// 避免空态小高度与双卡大高度之间跳变；只有加载完仍无报价，
    /// 才显示「暂无可购买的商品」。
    ///
    /// 判据按当前产品线取：额度包入口的「正在加载」不能靠订阅报价是否为空判断，
    /// 否则目录里只有订阅档位时会把额度包入口判成加载中并一直转下去。
    pub fn subscription_catalog_loading(&self) -> bool {
        if self.operation != Some(PaymentOperation::Catalog) {
            return false;
        }
        match self.paywall_product_line {
            PaywallProductLine::Subscription => self.subscription_offerings().is_empty(),
            PaywallProductLine::AiPack => self.one_time_products().is_empty(),
        }
    }

    /// 年付相对月付的折扣百分比。
    ///
    /// 用 StoreKit 的数值价算而不是解析本地化价格：本地化价格带货币符号与
    /// 分隔符，解析它必须重新实现一遍数字格式化规则。
    /// 数值价只用于比较两个档位的相对关系，不用于展示。
    pub fn annual_discount_percent(&self) -> Option<u32> {
        let monthly = self.subscription_offering_for(BillingPeriod::Monthly)?;
        let annual = self.subscription_offering_for(BillingPeriod::Annual)?;
        let monthly_price = parse_numeric_price(&monthly.1.numeric_price)?;
        let annual_price = parse_numeric_price(&annual.1.numeric_price)?;
        if monthly_price <= 0.0 || annual_price <= 0.0 {
            return None;
        }
        // 年付相当于多少个月的月付：低于 12 个月才有折扣。
        let monthly_equivalent = annual_price / monthly_price;
        if monthly_equivalent >= 12.0 {
            return None;
        }
        let discount = ((12.0 - monthly_equivalent) / 12.0 * 100.0).round();
        if discount <= 0.0 {
            return None;
        }
        Some(discount.clamp(1.0, 99.0) as u32)
    }
}

/// 解析 StoreKit 的数值价格，用于比较两个档位的相对关系。
///
/// 数值价只参与折扣计算，不用于展示：展示一律用 StoreKit 的本地化价格。
/// 解析失败时返回 `None`：宁可不算折扣，也不给出一个错误的百分比。
fn parse_numeric_price(amount: &str) -> Option<f64> {
    let trimmed = amount.trim();
    if trimmed.is_empty() {
        return None;
    }
    let value: f64 = trimmed.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some(value)
}

/// 现在是否可以发起一次商品目录取数。
///
/// 三个判据缺一不可：
/// - 没有在途取数：重复发起只会让同一个请求打多次；
/// - 没有其它支付操作在途：购买与恢复购买共用 StoreKit 面板，
///   与目录取数并发会让付费墙显示的状态前后不一致；
/// - 已登录：商品目录需要会员身份，未登录时接口必定回 401，
///   打过去只会产生一条注定失败的请求。
///
/// 提成纯函数是为了能真正测到「哪种组合走哪条路」，
/// 而不是只能验证构造器赋值回读。
pub(in crate::workspace) fn can_fetch_catalog(
    catalog_fetch_in_flight: bool,
    operation: Option<PaymentOperation>,
    signed_in: bool,
) -> bool {
    !catalog_fetch_in_flight && operation.is_none() && signed_in
}

impl WorkspaceApp {
    /// 打开付费墙，并按需拉一次商品目录。
    ///
    /// `line` 决定弹窗里展示哪条产品线：订阅入口只列订阅档位，
    /// 额度包入口只列额度包。两条线混排会让用户在额度不足时先看到
    /// 订阅档位，误以为必须续订才能用 AI。
    ///
    /// 目录取数在途时弹窗显示定高加载占位，而不是「暂无可购买的商品」：
    /// 加载态与真正无商品是两个分支，由 `subscription_catalog_loading` 区分。
    ///
    /// 未登录时不打开付费墙：商品目录接口需要会员身份，没有会话时弹窗只能
    /// 显示「暂无可购买的商品」，而购买会产生无归属的交易。
    /// 这种场景走登录引导，由 `prompt_top_up_for_insufficient_balance` 决定。
    pub(in crate::workspace) fn open_payment_panel(
        &mut self,
        line: PaywallProductLine,
        cx: &mut Context<Self>,
    ) {
        if !self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in())
        {
            // 登录后要开的是同一个产品线：登录引导不改变用户想买什么。
            self.payment.paywall_product_line = line;
            self.prompt_sign_in(
                crate::workspace::sign_in_prompt::SignInPromptReason::TopUp,
                cx,
            );
            return;
        }
        self.payment.subscription_dialog_open = true;
        self.payment.paywall_product_line = line;
        self.payment.subscription_hovered_period = None;
        if self.payment.catalog.is_empty() {
            self.refresh_payment_catalog(cx);
        } else {
            cx.notify();
        }
    }

    /// 关闭订阅弹窗。
    pub(in crate::workspace) fn close_payment_panel(&mut self, cx: &mut Context<Self>) {
        self.payment.subscription_dialog_open = false;
        self.payment.subscription_hovered_period = None;
        cx.notify();
    }

    /// 启动 StoreKit `Transaction.updates` 监听。
    ///
    /// 监听覆盖「App 运行期间的任何交易状态变化」，包括**另一台设备上的购买**：
    /// 这是客户端唯一能把跨设备购买闭环的路径（服务端补捞只捞漏收的通知，
    /// App 上报要用户主动触发）。
    ///
    /// 所有权：任务是工作区级的，登录后启动、登出时取消。
    /// 取消方式是 drop 掉任务句柄 —— 任务持有的监听器被 drop 时置位取消标记，
    /// 专用线程在下一轮轮询时退出。
    pub(in crate::workspace) fn start_payment_listener(&mut self, cx: &mut Context<Self>) {
        if self.payment.listener_running {
            return;
        }
        let Some(config) = self.payment.pay_config.clone() else {
            return;
        };
        #[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
        {
            let mut listener = taim_pay::apple::storekit::spawn_update_listener();
            self.payment.listener_running = true;
            // 监听带着启动时的认证头：期间换过会话时，它的 401 属于旧会话。
            let request_generation = self
                .account
                .as_ref()
                .map(|account| account.session_generation());
            let task = cx.spawn(async move |weak, cx| {
                while let Some(transaction) = listener.next().await {
                    // 上报要走 HTTP：它必须在 Tokio 上驱动，不能占着 GUI 线程。
                    let client = process_runtime::api_client();
                    let report_config = config.clone();
                    let handle = process_runtime::spawn(async move {
                        let provider = AppleProvider::new(client, report_config, Vec::new());
                        provider.report_transaction(&transaction).await
                    });
                    let result = handle.await;
                    let expired = weak
                        .update(cx, |workspace, cx| {
                            // 会话失效走统一入口：监听带着旧认证头会持续 401，
                            // 退出循环避免旧认证头继续上报。
                            if matches!(
                                &result,
                                Ok(Err(taim_pay::error::PayError::SessionExpired))
                            ) {
                                workspace.handle_session_expired(
                                    crate::workspace::sign_in_prompt::SignInPromptReason::Generic,
                                    request_generation,
                                    cx,
                                );
                                return true;
                            }
                            // 上报失败时不 finish：StoreKit 会重新投递这笔交易，
                            // 下次监听时再报一次。此时余额还没变，不刷新。
                            // 上报成功但 finish 失败时余额**已经变了**（账记上了），
                            // 必须刷新：把它当成上报失败会漏掉余额更新。
                            match result {
                                Ok(Ok(_)) => {
                                    workspace.refresh_account_balance(cx);
                                }
                                Ok(Err(taim_pay::error::PayError::FinishFailed(error))) => {
                                    eprintln!(
                                        "[taim-app] Apple 交易已上报但结束失败，余额仍需刷新，StoreKit 可能重复投递: {error}"
                                    );
                                    workspace.refresh_account_balance(cx);
                                }
                                Ok(Err(_)) | Err(_) => {}
                            }
                            cx.notify();
                            false
                        })
                        .unwrap_or(true);
                    if expired {
                        break;
                    }
                }
                let _ = weak.update(cx, |workspace, _cx| {
                    workspace.payment.listener_running = false;
                });
            });
            self.payment_listener_task = Some(task);
        }
        #[cfg(not(all(feature = "app-store-distribution", target_os = "macos")))]
        {
            // 非 App Store 分发形态没有 StoreKit：没有交易可监听。
            let _ = (config, cx);
        }
    }

    /// 启动时引导交易监听。
    ///
    /// 启动时钥匙串里若已有会话，用户就是登录态：交易监听要立刻起来，
    /// 否则「在另一台设备上购买」要等用户先登录一次才闭环。
    pub(crate) fn bootstrap_payment_listener(&mut self, cx: &mut Context<Self>) {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in());
        if !signed_in {
            return;
        }
        self.start_payment_listener(cx);
        // 启动即预取目录：用户点充值时数据多半已在，弹窗内 loading 只是兜底。
        self.prefetch_payment_catalog(cx);
        // 订阅状态同样要预取：账号页的 Pro 权益呈现依赖它，
        // 启动后第一次进账号页就能拿到，不必等用户点开。
        self.refresh_subscription_status(cx);
        // 余额与发放批次同样要预取：冷启动走的是会话恢复，不经过登录流程，
        // 不拉的话账号页的 AI 用量卡片会一直显示「暂无用量记录」。
        self.refresh_account_balance(cx);
    }

    /// 停止交易监听并清空余额状态。
    ///
    /// 登出时调用：监听器带着上一个账号的认证头继续跑会持续 401，
    /// 余额状态也不能跨账号残留。
    pub(in crate::workspace) fn stop_payment_listener(&mut self) {
        self.payment_listener_task = None;
        self.payment.listener_running = false;
        // 账号级数据（余额、额度批次、订阅状态）一起清：额度批次是账号级
        // 数据，留在内存里会让登出后的账号页仍显示上一个账号的额度，
        // 也会在新账号登录但取数未落地时串号。
        self.payment.clear_account_data();
        self.payment.catalog.clear();
        self.payment.subscription_dialog_open = false;
        self.payment.subscription_hovered_period = None;
        self.payment.operation = None;
        self.payment.purchasing_channel_product_id = None;
        // 目录取数在途标志随会话一起复位：旧会话的目录请求属于旧账号，
        // 它回来时不能再写回，也不能让它挡住新会话的取数。
        self.payment.catalog_fetch_in_flight = false;
        // 待开付费墙的意图属于上一个会话：留着会让用户下次正常登录时
        // 莫名弹出付费墙。
        self.payment.open_paywall_after_sign_in = false;
        // 付费墙产品线也是上一次购买的意图：与待办一起清掉，
        // 免得下一个会话继承上一条线的展示目标。
        self.payment.paywall_product_line = PaywallProductLine::Subscription;
        self.balance_fetch_task = None;
        self.payment.balance_fetch_in_flight = false;
        self.payment.balance_refresh_pending = false;
        self.subscription_status_task = None;
    }

    /// 拉一次余额并写回状态。
    ///
    /// 未登录时直接跳过：接口会 401，且空态本来就该显示「暂无余额记录」。
    /// 取数在途时把请求合并成一次 pending，避免余额停在旧值。
    pub(in crate::workspace) fn refresh_account_balance(&mut self, cx: &mut Context<Self>) {
        if self.payment.balance_fetch_in_flight {
            self.payment.balance_refresh_pending = true;
            return;
        }
        let Some(config) = self.account.as_ref().map(|account| account.config()) else {
            return;
        };
        if !self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in())
        {
            return;
        }
        // 记下发起时会话的代次：响应回来时若代次已变，说明期间换过会话，
        // 这份 401 属于旧会话，不能拿它去清掉新会话。
        let request_generation = self
            .account
            .as_ref()
            .map(|account| account.session_generation());
        self.payment.balance_fetch_in_flight = true;
        let task = cx.spawn(async move |weak, cx| {
            // 余额与发放批次一并取：批次是订阅资格的判定来源，
            // 分成两次请求会让登出确认读到空批次而误判成免费用户。
            let client = process_runtime::api_client();
            let grants_config = config.clone();
            let balance_handle = taim_member::spawn_balance_fetch(client, config);
            let grants_handle = taim_member::spawn_balance_grants_fetch(client, grants_config);
            let result = balance_handle.await;
            let grants_result = grants_handle.await;
            let _ = weak.update(cx, |workspace, cx| {
                // 会话失效走统一入口：清理无条件先行，保证余额不残留旧账号数据。
                if matches!(
                    result,
                    Ok(Err(taim_member::TaimMemberError::SessionExpired(_)))
                ) {
                    workspace.handle_session_expired(
                        crate::workspace::sign_in_prompt::SignInPromptReason::Generic,
                        request_generation,
                        cx,
                    );
                    return;
                }
                let fetched = result.ok().and_then(|inner| inner.ok());
                // 写回前复查登录态：登出会取消本任务，但取消与完成可能同帧竞态。
                let still_signed_in = workspace
                    .account
                    .as_ref()
                    .is_some_and(|account| account.is_signed_in());
                if still_signed_in && let Some(accounts) = fetched {
                    workspace.payment.balances = accounts;
                }
                // 批次取数失败时保留旧值：确认文案按"有云端副本"处理更安全，
                // 而空批次会让订阅用户被告知数据永久丢失。
                if still_signed_in {
                    if let Ok(Ok(grants)) = grants_result {
                        workspace.payment.grants = grants;
                    }
                }
                workspace.payment.balance_fetch_in_flight = false;
                // 合并等待的那次刷新在这里补跑。
                if workspace.payment.balance_refresh_pending {
                    workspace.payment.balance_refresh_pending = false;
                    workspace.refresh_account_balance(cx);
                }
                cx.notify();
            });
        });
        self.balance_fetch_task = Some(task);
    }

    /// 拉一次会员订阅状态并写回状态。
    ///
    /// 订阅状态与额度状态是两路独立信号：订阅管 Pro 权益（端到端加密、云同步），
    /// 额度管云端 AI 可用性。单独买 AI 包的人额度充足但没有订阅，
    /// 因此这里不能拿额度批次反推订阅。
    ///
    /// 未登录时跳过：接口会 401，而且未登录本来就没有订阅。
    pub(in crate::workspace) fn refresh_subscription_status(&mut self, cx: &mut Context<Self>) {
        if self.subscription_status_task.is_some() {
            return;
        }
        let Some(config) = self.account.as_ref().map(|account| account.config()) else {
            return;
        };
        if !self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in())
        {
            return;
        }
        // 记下发起时会话的代次：期间换过会话时，这份 401 属于旧会话。
        let request_generation = self
            .account
            .as_ref()
            .map(|account| account.session_generation());
        let task = cx.spawn(async move |weak, cx| {
            let client = process_runtime::api_client();
            let handle = taim_member::spawn_subscription_status_fetch(client, config);
            let result = handle.await;
            let _ = weak.update(cx, |workspace, cx| {
                // 会话失效走统一入口：旧订阅状态不能继续展示，清理无条件先行。
                if matches!(
                    result,
                    Ok(Err(taim_member::TaimMemberError::SessionExpired(_)))
                ) {
                    workspace.handle_session_expired(
                        crate::workspace::sign_in_prompt::SignInPromptReason::Generic,
                        request_generation,
                        cx,
                    );
                    return;
                }
                // 写回前复查登录态：登出会取消本任务，但取消与完成可能同帧竞态。
                let still_signed_in = workspace
                    .account
                    .as_ref()
                    .is_some_and(|account| account.is_signed_in());
                if still_signed_in && let Ok(Ok(status)) = result {
                    // 订阅状态全仓只在这一处写入，因此「订阅变活」与
                    // 「订阅失效」都要在这里观察：比较刷新前后两态，
                    // 而不是读旧值先改显示再改回来。
                    //
                    // 「还没查到过」与「查到过且当时是失效的」必须分开：前者
                    // 是首次取数，不是状态变化。重新登录后订阅本来就是有
                    // 效的，首次取数拿到 active 若当成「订阅刚变活」，就会
                    // 对一个几天前就订过的用户谎称「你刚开通了 Pro」。
                    let had_status = workspace.payment.subscription_status.is_some();
                    let was_active = workspace.payment.has_active_subscription();
                    workspace.payment.subscription_status = Some(status);
                    let is_active = workspace.payment.has_active_subscription();
                    workspace.react_to_subscription_change(had_status, was_active, is_active, cx);
                }
                workspace.subscription_status_task = None;
                cx.notify();
            });
        });
        self.subscription_status_task = Some(task);
    }

    /// 拉一次商品目录并写回状态。
    ///
    /// 目录为空时购买入口不可用：账号页据此显示「暂无可购买的商品」，
    /// 而不是让点击落进一次注定失败的请求。
    ///
    /// 未登录时不发请求：商品目录需要会员身份，未登录时接口必定回 401，
    /// 打过去只会产生一条永远失败、还可能触发登录引导的请求。
    ///
    /// 在途标志独立于 `operation`：`operation` 会被会话失效清理路径复位，
    /// 而目录请求在 401 后仍需记得「已经发起过」，否则每次重渲染都会
    /// 重新发起一次注定失败的请求。
    pub(in crate::workspace) fn refresh_payment_catalog(&mut self, cx: &mut Context<Self>) {
        let signed_in = self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in());
        if !can_fetch_catalog(
            self.payment.catalog_fetch_in_flight,
            self.payment.operation,
            signed_in,
        ) {
            return;
        }
        let Some(config) = self.payment.pay_config.clone() else {
            return;
        };
        // 记下发起时会话的代次：期间换过会话时，这份 401 属于旧会话，
        // 不能拿它去清掉刚建立的新会话。
        let request_generation = self
            .account
            .as_ref()
            .map(|account| account.session_generation());
        self.payment.catalog_fetch_in_flight = true;
        self.payment.operation = Some(PaymentOperation::Catalog);
        let task = cx.spawn(async move |weak, cx| {
            let client = process_runtime::api_client();
            let handle =
                process_runtime::spawn(async move { AppleProvider::load_catalog(client, &config).await });
            let result = handle.await;
            let _ = weak.update(cx, |workspace, cx| {
                workspace.payment.catalog_fetch_in_flight = false;
                // 操作槽属于本次请求：无论后续走不走会话失效清理，都要先释放，
                // 否则槽位卡在 `Catalog` 上会挡住后续所有支付操作。
                workspace.payment.operation = None;
                // 会话失效走统一入口：旧目录不能继续展示，清理无条件先行。
                if matches!(
                    &result,
                    Ok(Err(taim_pay::error::PayError::SessionExpired))
                ) {
                    workspace.handle_session_expired(
                        crate::workspace::sign_in_prompt::SignInPromptReason::Generic,
                        request_generation,
                        cx,
                    );
                    return;
                }
                match result {
                    Ok(Ok(entries)) => workspace.payment.catalog = entries,
                    // 目录取数失败此前完全静默：付费墙只显示「暂无可购买的商品」，
                    // 用户与排查者都看不到原因。失败原因只写日志，不弹提示。
                    Ok(Err(error)) => {
                        eprintln!("[taim-pay] 商品目录取数失败: {error:?}");
                    }
                    Err(error) => {
                        eprintln!("[taim-pay] 商品目录取数任务异常: {error:?}");
                    }
                }
                cx.notify();
            });
        });
        self.payment_task = Some(task);
    }

    /// 后台预取商品目录：已有数据、已有在途取数或未登录时直接跳过。
    ///
    /// 预取失败静默：目录拉取的失败不在这里提示，用户点充值时
    /// 弹窗内 loading 会转成「暂无可购买的商品」，购买入口本身也不可用。
    /// 未登录时同样跳过：商品目录接口需要会员身份，会 401。
    pub(in crate::workspace) fn prefetch_payment_catalog(&mut self, cx: &mut Context<Self>) {
        if !self.payment.catalog.is_empty() {
            return;
        }
        // 已有目录数据或在途取数时不再预取：重复发起只会让同一个请求打多次。
        if self.payment.catalog_fetch_in_flight {
            return;
        }
        if !self
            .account
            .as_ref()
            .is_some_and(|account| account.is_signed_in())
        {
            return;
        }
        self.refresh_payment_catalog(cx);
    }

    /// 购买一个商品。
    ///
    /// 目录为空时不发起购买：没有商品 ID 就无法向 StoreKit 提问。
    pub(in crate::workspace) fn purchase_offering(
        &mut self,
        channel_product_id: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.payment.operation.is_some() {
            return;
        }
        let Some(config) = self.payment.pay_config.clone() else {
            return;
        };
        let Some(offering) = self
            .payment
            .purchasable_products()
            .into_iter()
            .find(|(_, offering)| offering.channel_product_id == channel_product_id)
            .map(|(_, offering)| offering.clone())
        else {
            return;
        };
        // 原生购买面板锚定到当前窗口：不锚定时系统自己挑窗口，
        // 面板可能被摆到屏幕边缘，确认按钮被裁掉。
        // 拿不到窗口时传 0，由 `taim-pay` 走不锚定路径。
        let window_ptr = oxideterm_gpui_platform::native_window::native_window_ptr(window)
            .as_usize();
        // 锚定是否生效决定了面板位置：日志要能区分「窗口句柄没取到」
        // 与「锚定成功但 Apple 侧仍把确认按钮裁掉」（已知 Apple Bug FB24205748）。
        eprintln!(
            "[taim-pay] 发起购买: channel_product_id={channel_product_id} window_ptr=0x{window_ptr:x} window_size={:?}",
            window.viewport_size()
        );
        self.payment.operation = Some(PaymentOperation::Purchase);
        self.payment.purchasing_channel_product_id = Some(channel_product_id.clone());
        cx.notify();
        // 记下发起时会话的代次：期间换过会话时，这份 401 属于旧会话。
        let request_generation = self
            .account
            .as_ref()
            .map(|account| account.session_generation());
        let task = cx.spawn(async move |weak, cx| {
            let client = process_runtime::api_client();
            let handle = process_runtime::spawn(async move {
                let provider = AppleProvider::new(client, config, vec![offering.clone()]);
                provider.purchase_in_window(&offering, window_ptr).await
            });
            let result = handle.await;
            let _ = weak.update(cx, |workspace, cx| {
                // 操作槽属于本次请求：无论后续走不走会话失效清理，都要先释放，
                // 否则槽位卡在 `Purchase` 上会挡住后续所有支付操作。
                workspace.payment.operation = None;
                workspace.payment.purchasing_channel_product_id = None;
                // 会话失效走统一入口：在途购买属于旧账号，清理无条件先行。
                if matches!(
                    &result,
                    Ok(Err(taim_pay::error::PayError::SessionExpired))
                ) {
                    workspace.handle_session_expired(
                        crate::workspace::sign_in_prompt::SignInPromptReason::Generic,
                        request_generation,
                        cx,
                    );
                    return;
                }
                match result.ok().and_then(|inner| inner.ok()) {
                    Some(PurchaseOutcome::PlatformPaid { .. }) => {
                        // 已完成：后端已受理上报，余额随后到位。
                        workspace.payment.subscription_dialog_open = false;
                        workspace.refresh_account_balance(cx);
                        // 订阅商品买完 Pro 权益就变了：订阅状态要重拉一次，
                        // 否则账号页仍按「未订阅」呈现云同步入口。
                        workspace.refresh_subscription_status(cx);
                    }
                    Some(PurchaseOutcome::Cancelled) => {
                        workspace.push_payment_notification(
                            "settings_view.account.purchase_cancelled",
                            oxideterm_notification_center::NotificationSeverity::Info,
                        );
                    }
                    Some(PurchaseOutcome::Pending) => {
                        // 等待平台批准：此时还没有余额变化，也不该算失败。
                    }
                    Some(PurchaseOutcome::OrderCreated { .. }) => {
                        // B 类渠道的形态：本期只有 Apple，落到这里说明后端契约变了。
                        workspace.push_payment_notification(
                            "settings_view.account.topup_failed",
                            oxideterm_notification_center::NotificationSeverity::Error,
                        );
                    }
                    None => {
                        workspace.push_payment_notification(
                            "settings_view.account.topup_failed",
                            oxideterm_notification_center::NotificationSeverity::Error,
                        );
                    }
                }
                cx.notify();
            });
        });
        self.payment_task = Some(task);
    }

    /// 恢复历史购买。
    pub(in crate::workspace) fn restore_purchases(&mut self, cx: &mut Context<Self>) {
        if self.payment.operation.is_some() {
            return;
        }
        let Some(config) = self.payment.pay_config.clone() else {
            return;
        };
        self.payment.operation = Some(PaymentOperation::Restore);
        // 记下发起时会话的代次：期间换过会话时，这份 401 属于旧会话。
        let request_generation = self
            .account
            .as_ref()
            .map(|account| account.session_generation());
        let task = cx.spawn(async move |weak, cx| {
            let client = process_runtime::api_client();
            let handle = process_runtime::spawn(async move {
                let provider = AppleProvider::new(client, config, Vec::new());
                provider.restore_summary().await
            });
            let result = handle.await;
            let _ = weak.update(cx, |workspace, cx| {
                // 操作槽属于本次请求：无论后续走不走会话失效清理，都要先释放，
                // 否则槽位卡在 `Restore` 上会挡住后续所有支付操作。
                workspace.payment.operation = None;
                // 会话失效走统一入口：在途恢复属于旧账号，清理无条件先行。
                if matches!(
                    &result,
                    Ok(Err(taim_pay::error::PayError::SessionExpired))
                ) {
                    workspace.handle_session_expired(
                        crate::workspace::sign_in_prompt::SignInPromptReason::Generic,
                        request_generation,
                        cx,
                    );
                    return;
                }
                match result.ok().and_then(|inner| inner.ok()) {
                    Some(summary) if summary.failed > 0 => {
                        // 部分交易上报失败：其余交易已经补上了，
                        // 但这一轮不算完全成功，要让用户知道还有没补齐的。
                        workspace.push_payment_notification(
                            "settings_view.account.restore_failed",
                            oxideterm_notification_center::NotificationSeverity::Error,
                        );
                        workspace.refresh_account_balance(cx);
                    }
                    Some(summary) if !summary.reported.is_empty() => {
                        workspace.payment.subscription_dialog_open = false;
                        workspace.refresh_account_balance(cx);
                    }
                    Some(_) => {
                        // 权益为空：没有可恢复的历史购买，不算失败。
                    }
                    None => {
                        workspace.push_payment_notification(
                            "settings_view.account.restore_failed",
                            oxideterm_notification_center::NotificationSeverity::Error,
                        );
                    }
                }
                cx.notify();
            });
        });
        self.payment_task = Some(task);
    }

    /// 推一条支付相关的通知。
    ///
    /// 错误不弹本卡内模态：账号页的既有约定是失败走通知中心。
    pub(in crate::workspace) fn push_payment_notification(
        &mut self,
        body_key: &str,
        severity: oxideterm_notification_center::NotificationSeverity,
    ) {
        let title = self.i18n.t("settings_view.account.balance_title").to_string();
        let body = self.i18n.t(body_key).to_string();
        self.notification_center.notifications.push(
            oxideterm_notification_center::NotificationKind::Transfer,
            severity,
            title,
            Some(body),
            oxideterm_notification_center::NotificationScope::Global,
            Some(format!("taim-pay:{body_key}")),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn account(debt: &str, available: &str) -> BalanceAccountPayload {
        BalanceAccountPayload {
            currency: "USD".to_owned(),
            balance: Decimal::from_str(available).unwrap(),
            debt_amount: Decimal::from_str(debt).unwrap(),
            available_balance: Decimal::from_str(available).unwrap(),
            total_granted: Decimal::from_str(available).unwrap(),
            total_used: Decimal::ZERO,
        }
    }

    fn grant(source_type: &str) -> taim_member::BalanceGrantPayload {
        taim_member::BalanceGrantPayload {
            id: 1,
            currency: "CNY".to_owned(),
            source_type: source_type.to_owned(),
            product_key: "ai_monthly_100".to_owned(),
            grant_amount: Decimal::from_str("100").unwrap(),
            used_amount: Decimal::ZERO,
            remaining_amount: Decimal::from_str("100").unwrap(),
            used_percent: Some(0),
            expires_at: None,
            status: "ACTIVE".to_owned(),
            create_time: None,
        }
    }

    #[test]
    fn a_zero_debt_is_not_a_debt_in_any_scale() {
        // 后端的 `toPlainString` 可能给「0.000000000000」，也可能给「0」：
        // 标度不同不该让零值判断分裂成两个结论。
        assert!(!PaymentState::has_debt(&account("0.000000000000", "9")));
        assert!(!PaymentState::has_debt(&account("0", "9")));
    }

    #[test]
    fn any_non_zero_debt_counts_as_a_debt() {
        // 欠费可能比展示精度更细：只要不是零就存在欠费。
        assert!(PaymentState::has_debt(&account("0.000000000001", "9")));
        assert!(PaymentState::has_debt(&account("1.000000000000", "9")));
    }

    /// 登出后不得残留上一个账号的额度批次。
    ///
    /// 回归测试:额度批次原先只在取数失败时保留旧值,登出路径却只清了余额
    /// 账户而漏了批次,账号页在未登录态仍显示旧账号的「订阅额度」,
    /// 新账号登录后、取数尚未落地时也会串号。
    #[test]
    fn signing_out_clears_the_account_quota_grants() {
        let mut state = PaymentState::default();
        state.balances = vec![account("0", "100")];
        state.grants = vec![grant("SUBSCRIPTION"), grant("PERMANENT")];
        state.subscription_status = Some(SubscriptionStatusPayload {
            active: true,
            start_at: Some(0),
            end_at: Some(1),
        });

        state.clear_account_data();

        assert!(state.balances.is_empty(), "登出后不得残留余额账户");
        assert!(
            state.grants.is_empty(),
            "登出后不得残留额度批次: {:?}",
            state.grants
        );
        assert!(
            state.subscription_status.is_none(),
            "登出后不得残留订阅状态"
        );
    }

    #[test]
    fn offerings_without_a_localized_price_are_not_purchasable() {
        // 没有 StoreKit 本地化价格就没有真实定价：展示参考价会让用户误判，
        // 因此拿不到本地化价格的报价不可购买。
        let mut state = PaymentState::default();
        state.catalog = vec![CatalogEntry {
            product_key: "a".to_owned(),
            title: "A".to_owned(),
            description: String::new(),
            kind: taim_pay::catalog::ProductKind::Subscription,
            grant_ratio: Some(Decimal::new(38, 2)),
            validity_days: Some(30),
            offerings: vec![Offering {
                product_key: "a".to_owned(),
                channel_product_id: "com.a".to_owned(),
                kind: taim_pay::catalog::ProductKind::Subscription,
                display_price: String::new(),
                numeric_price: "9.99".to_owned(),
                billing_period: Some(BillingPeriod::Monthly),
            }],
        }];
        assert!(state.purchasable_products().is_empty());
    }

    #[test]
    fn purchasable_products_carry_the_catalog_title() {
        // 展示名来自商品定义，不是业务键：`ai_monthly_100` 是内部键，
        // 拿它当商品名展示给用户是不合适的。
        let mut state = PaymentState::default();
        state.catalog = vec![CatalogEntry {
            product_key: "ai_monthly_100".to_owned(),
            title: "AI 订阅".to_owned(),
            description: String::new(),
            kind: taim_pay::catalog::ProductKind::Subscription,
            grant_ratio: Some(Decimal::new(38, 2)),
            validity_days: Some(30),
            offerings: vec![Offering {
                product_key: "ai_monthly_100".to_owned(),
                channel_product_id: "com.a".to_owned(),
                kind: taim_pay::catalog::ProductKind::Subscription,
                display_price: "¥68.00".to_owned(),
                numeric_price: "9.99".to_owned(),
                billing_period: Some(BillingPeriod::Monthly),
            }],
        }];
        let products = state.purchasable_products();
        assert_eq!(products.len(), 1);
        assert_eq!(products[0].0, "AI 订阅");
        assert_eq!(products[0].1.display_price, "¥68.00");
    }

    #[test]
    fn ai_packs_are_listed_apart_from_subscriptions() {
        // 额度包与订阅是两条产品线：混进周期选择会让用户以为买包是在选订阅周期。
        // 付费墙因此按两类商品分别渲染。
        let mut state = PaymentState::default();
        state.catalog = vec![subscription_catalog_entry(), ai_pack_catalog_entry()];
        let packs = state.one_time_products();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].product_key, "taim_ai_pack_small");
        // 订阅不进额度包列表。
        assert!(!packs.iter().any(|entry| entry.product_key == "ai_monthly_100"));
    }

    #[test]
    fn an_ai_pack_without_a_localized_price_is_not_offered() {
        // 拿不到 StoreKit 本地化价格就没有真实定价：额度包卡不展示这个商品。
        let mut state = PaymentState::default();
        let mut entry = ai_pack_catalog_entry();
        entry.offerings[0].display_price = String::new();
        state.catalog = vec![entry];
        assert!(state.one_time_products().is_empty());
    }

    fn subscription_catalog_entry() -> CatalogEntry {
        CatalogEntry {
            product_key: "ai_monthly_100".to_owned(),
            title: "AI 订阅".to_owned(),
            description: String::new(),
            kind: taim_pay::catalog::ProductKind::Subscription,
            grant_ratio: Some(Decimal::new(38, 2)),
            validity_days: Some(30),
            offerings: vec![Offering {
                product_key: "ai_monthly_100".to_owned(),
                channel_product_id: "com.a".to_owned(),
                kind: taim_pay::catalog::ProductKind::Subscription,
                display_price: "¥68.00".to_owned(),
                numeric_price: "9.99".to_owned(),
                billing_period: Some(BillingPeriod::Monthly),
            }],
        }
    }

    fn ai_pack_catalog_entry() -> CatalogEntry {
        CatalogEntry {
            product_key: "taim_ai_pack_small".to_owned(),
            title: "小额包".to_owned(),
            description: String::new(),
            kind: taim_pay::catalog::ProductKind::OneTime,
            grant_ratio: Some(Decimal::ONE),
            validity_days: Some(365),
            offerings: vec![Offering {
                product_key: "taim_ai_pack_small".to_owned(),
                channel_product_id: "com.b".to_owned(),
                kind: taim_pay::catalog::ProductKind::OneTime,
                display_price: "$50.00".to_owned(),
                numeric_price: "50.00".to_owned(),
                billing_period: None,
            }],
        }
    }

    #[test]
    fn the_subscription_paywall_lists_only_subscription_products() {
        // 订阅入口只列订阅档位：额度包混进来会让用户以为买包也是在选订阅周期。
        let mut state = PaymentState::default();
        state.catalog = vec![subscription_catalog_entry(), ai_pack_catalog_entry()];
        state.paywall_product_line = PaywallProductLine::Subscription;

        let offerings = state.paywall_subscription_offerings();
        assert_eq!(offerings.len(), 1);
        assert_eq!(offerings[0].0, "AI 订阅");
        // 额度包不在订阅弹窗里。
        assert!(state.paywall_ai_pack_entries().is_empty());
    }

    #[test]
    fn the_ai_pack_paywall_lists_only_ai_pack_products() {
        // 额度包入口只列额度包：用户从额度不足的点进来，先看到订阅档位
        // 会以为必须续订才能用 AI，而额度包同样能解决。
        let mut state = PaymentState::default();
        state.catalog = vec![subscription_catalog_entry(), ai_pack_catalog_entry()];
        state.paywall_product_line = PaywallProductLine::AiPack;

        let packs = state.paywall_ai_pack_entries();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].product_key, "taim_ai_pack_small");
        // 订阅档位不在额度包弹窗里。
        assert!(state.paywall_subscription_offerings().is_empty());
        assert!(state.subscription_offering_for(BillingPeriod::Monthly).is_none());
    }

    #[test]
    fn the_ai_pack_paywall_does_not_claim_the_catalog_is_loading_when_a_subscription_exists() {
        // 加载判据必须按当前产品线取：目录里只有订阅档位时，
        // 额度包入口若靠「订阅报价为空」判断，会一直显示加载中而永不出空态。
        let mut state = PaymentState::default();
        state.catalog = vec![subscription_catalog_entry()];
        state.paywall_product_line = PaywallProductLine::AiPack;
        state.operation = Some(PaymentOperation::Catalog);
        assert!(state.subscription_catalog_loading());

        // 额度包到位后不再显示加载中。
        state.catalog.push(ai_pack_catalog_entry());
        assert!(!state.subscription_catalog_loading());
    }

    #[test]
    fn catalog_fetch_without_offerings_is_loading_not_empty() {
        // 加载中误显示「暂无可购买的商品」是本次要拦截的错误：
        // 取数在途且无报价时必须走 loading 分支，取数结束仍无报价才走空态。
        let mut state = PaymentState::default();
        state.operation = Some(PaymentOperation::Catalog);
        assert!(state.subscription_catalog_loading());

        state.catalog = vec![subscription_catalog_entry()];
        assert!(!state.subscription_catalog_loading());

        state.operation = None;
        state.catalog = Vec::new();
        assert!(!state.subscription_catalog_loading());
    }

    #[test]
    fn purchasing_spinner_only_marks_the_clicked_card() {
        // 转圈落在被点的卡上是本次要保证的行为：对方卡只禁用不转，
        // 否则两张卡同时转会让用户分不清点的哪张。
        let mut state = PaymentState::default();
        state.operation = Some(PaymentOperation::Purchase);
        state.purchasing_channel_product_id = Some("com.a".to_owned());
        assert!(state.is_purchasing_channel("com.a"));
        assert!(!state.is_purchasing_channel("com.b"));

        // 目录拉取等非购买操作不该让任何购买按钮转圈。
        state.operation = Some(PaymentOperation::Catalog);
        assert!(!state.is_purchasing_channel("com.a"));
    }

    #[test]
    fn an_in_flight_catalog_fetch_blocks_a_second_one() {
        // 请求风暴的根因：目录请求在途时又发起一次。同一个请求打多次，
        // 每次 401 都会触发一轮清理与重渲染，把风暴放大。
        assert!(!can_fetch_catalog(true, None, true));
    }

    #[test]
    fn a_signed_out_member_never_fetches_the_catalog() {
        // 商品目录需要会员身份：未登录时接口必定回 401，
        // 打过去只会产生一条注定失败、还可能触发登录引导的请求。
        assert!(!can_fetch_catalog(false, None, false));
    }

    #[test]
    fn another_payment_operation_blocks_the_catalog_fetch() {
        // 购买与恢复购买共用 StoreKit 面板：与目录取数并发会让付费墙
        // 显示的前后状态不一致。
        assert!(!can_fetch_catalog(
            false,
            Some(PaymentOperation::Purchase),
            true
        ));
        assert!(!can_fetch_catalog(
            false,
            Some(PaymentOperation::Restore),
            true
        ));
    }

    #[test]
    fn a_signed_in_member_without_a_conflict_fetches_the_catalog() {
        // 正向路径必须成立：上面的判据都排除后，目录取数要能真正发起。
        assert!(can_fetch_catalog(false, None, true));
    }
}
