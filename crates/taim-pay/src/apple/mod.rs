//! Apple 内购（A 类渠道）的实现。
//!
//! StoreKit 2 的调用全部带 `#[cfg(all(feature = "app-store-distribution",
//! any(target_os = "macos", target_os = "ios")))]`：既没有该 feature 的构建（开发者构建、
//! 其它分发渠道）解析不到 `storekit-rs` 依赖，也不是 Apple 平台的构建不会去解析它。
//! 非可用形态下的行为是「StoreKit 不可用」，而不是编译不过。
//!
//! ## 购买流程
//!
//! ```text
//! 取 appAccountToken（后端，登录态）
//!   → StoreKit 发起购买
//!   → 上报 JWS（后端）
//!   → finish()（仅在上报成功后）
//! ```
//!
//! `finish()` 的时序是本 crate 最重要的可靠性契约，理由见 [`crate::report`]。

use handle_api_client::ApiClient;

use crate::catalog::{CatalogEntry, Offering, fetch_catalog};
use crate::config::PayConfig;
use crate::error::{PayError, PurchaseOutcome};
use crate::provider::{PaymentChannel, PaymentProvider};
use crate::report::{
    AppleSyncResult, PendingTransaction, report_apple_transaction, report_then_finish,
};

#[cfg(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios")))]
pub mod storekit;

/// Apple 渠道编码，与后端 `ai_product_offering.channel_code` 对齐。
pub const APPLE_CHANNEL_CODE: &str = "apple_app";

/// 一次恢复购买的结果汇总。
///
/// 逐笔上报，一笔坏交易不能让整轮恢复失败，因此失败要单独计数，
/// 不能只用一个 `Result` 表达。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreSummary {
    /// 成功上报并结束的交易 ID。
    pub reported: Vec<String>,
    /// 上报失败的笔数。
    pub failed: usize,
}

impl RestoreSummary {
    /// 成功上报的交易对应的购买结局。
    pub fn reported_outcomes(&self) -> Vec<PurchaseOutcome> {
        self.reported
            .iter()
            .map(|transaction_id| PurchaseOutcome::PlatformPaid {
                transaction_id: transaction_id.clone(),
            })
            .collect()
    }
}

/// Apple 内购的 Provider。
///
/// 目录由上层注入：Provider 不自己拉后端目录，避免同一份目录被多处持有。
pub struct AppleProvider {
    /// 进程期共享的后端客户端。
    client: &'static ApiClient,
    /// 后端端点。
    config: PayConfig,
    /// 本渠道可售的报价。
    offerings: Vec<Offering>,
}

impl AppleProvider {
    /// 用一份已按渠道过滤的报价列表构造。
    pub fn new(client: &'static ApiClient, config: PayConfig, offerings: Vec<Offering>) -> Self {
        Self {
            client,
            config,
            offerings,
        }
    }

    /// 拉取 Apple 渠道的商品目录，并用 StoreKit 的本地化价格补齐。
    ///
    /// 展示价**只能**来自 StoreKit：它是用户所在地区、货币的真实定价。
    /// 后端不下发价格，商品目录只给商品键、类型与发放规则。
    pub async fn load_catalog(
        client: &'static ApiClient,
        config: &PayConfig,
    ) -> Result<Vec<CatalogEntry>, PayError> {
        let mut entries = fetch_catalog(client, config, APPLE_CHANNEL_CODE).await?;
        #[cfg(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios")))]
        {
            use crate::catalog::{apply_billing_periods, apply_localized_prices};

            let identifiers: Vec<String> = entries
                .iter()
                .flat_map(|entry| entry.offerings.iter())
                .map(|offering| offering.channel_product_id.clone())
                .collect();
            // 目录侧的对照：后端给了哪些商品、各自有几个渠道报价。
            // 这条必须打在 StoreKit 调用之前：StoreKit 那一步若失败或卡住，
            // 打印在它后面的日志就永远不会出现。
            for entry in &entries {
                eprintln!(
                    "[taim-pay] 后端目录商品: key={} kind={:?} title={} offerings={:?}",
                    entry.product_key,
                    entry.kind,
                    entry.title,
                    entry
                        .offerings
                        .iter()
                        .map(|offering| offering.channel_product_id.as_str())
                        .collect::<Vec<_>>()
                );
            }
            let products = storekit::fetch_products(&identifiers).await?;
            let localized: Vec<(String, String)> = products
                .iter()
                .map(|product| (product.id.clone(), product.display_price.clone()))
                .collect();
            // 数值价只用于比较档位之间的相对关系（如年付折扣），不用于展示。
            let numeric: Vec<(String, String)> = products
                .iter()
                .map(|product| (product.id.clone(), product.numeric_price.clone()))
                .collect();
            apply_localized_prices(&mut entries, &localized, &numeric);
            // 计费周期只能来自 StoreKit：后端目录不表达周期，
            // 同一分组里的月付与年付要靠它区分。
            let periods: Vec<(String, crate::catalog::BillingPeriod)> = products
                .into_iter()
                .filter_map(|product| {
                    let period = product.billing_period?;
                    Some((product.id, period))
                })
                .collect();
            apply_billing_periods(&mut entries, &periods);
            // 回填后的最终状态：display_price 为空的报价会被上层过滤掉，
            // 「暂无可购买的商品」就是这里全空导致的。这行日志直接对应用户看到的结果。
            // 必须打在两轮回填之后：计费周期此时才落到报价上，
            // 提前打印的话 billing_period 恒为 None，看不出月付与年付是否区分开了。
            for entry in &entries {
                for offering in &entry.offerings {
                    eprintln!(
                        "[taim-pay] 回填后报价: key={} channel_product_id={} display_price={} numeric_price={} billing_period={:?}",
                        entry.product_key,
                        offering.channel_product_id,
                        offering.display_price,
                        offering.numeric_price,
                        offering.billing_period
                    );
                }
            }
        }
        #[cfg(not(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios"))))]
        {
            // 没有 StoreKit 就没有本地化价格：目录仍然可用（商品名与商品 ID 是对的），
            // 但展示价缺失。调用方据此隐藏购买入口，而不是展示一个错误的参考价。
            let _ = &mut entries;
        }
        Ok(entries)
    }

    /// 上报一笔交易并在成功后结束它。
    ///
    /// 供交易监听器使用：监听器拿到的是「App 运行期间新出现的交易」，
    /// 它与购买走的是同一条上报路径，因此幂等行为完全一致。
    pub async fn report_transaction(
        &self,
        transaction: &impl PendingTransaction,
    ) -> Result<AppleSyncResult, PayError> {
        report_then_finish(transaction, |jws| {
            report_apple_transaction(self.client, &self.config, jws)
        })
        .await
    }

    /// 发起一次购买，并把原生购买面板锚定到指定窗口。
    ///
    /// `window_ptr` 是 `NSWindow *` 的地址（`0` 表示没有可用窗口）。
    /// 锚定让面板挂在用户正在看的那个窗口旁边，
    /// 不锚定时系统会自己挑一个窗口，面板可能被摆到屏幕边缘、
    /// 确认按钮被裁掉，用户看不到「购买」入口。
    ///
    /// 锚定能力要求 macOS 15.2+；低版本由 `storekit` 内部回退到不锚定路径。
    #[cfg(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios")))]
    pub async fn purchase_in_window(
        &self,
        offering: &Offering,
        window_ptr: usize,
    ) -> Result<PurchaseOutcome, PayError> {
        // 没有身份标识就没有归属：后端只能等用户主动上报时才补发余额。
        let token = crate::report::fetch_app_account_token(self.client, &self.config).await?;
        let purchase =
            storekit::buy_in_window(&offering.channel_product_id, &token, window_ptr).await?;
        self.settle_purchase(purchase).await
    }

    /// 非 StoreKit 分发形态没有原生购买面板可锚定。
    #[cfg(not(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios"))))]
    pub async fn purchase_in_window(
        &self,
        _offering: &Offering,
        _window_ptr: usize,
    ) -> Result<PurchaseOutcome, PayError> {
        Err(PayError::StoreUnavailable(
            "StoreKit is unavailable in this build".to_owned(),
        ))
    }

    /// 把一次购买的结果上报到后端并给出最终结论。
    ///
    /// 取消与待批准是正常分支，不是错误。
    #[cfg(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios")))]
    async fn settle_purchase(
        &self,
        purchase: storekit::StoreKitPurchase,
    ) -> Result<PurchaseOutcome, PayError> {
        match purchase {
            storekit::StoreKitPurchase::Cancelled => Ok(PurchaseOutcome::Cancelled),
            storekit::StoreKitPurchase::Pending => Ok(PurchaseOutcome::Pending),
            storekit::StoreKitPurchase::Paid(transaction) => {
                match self.report_transaction(&transaction).await {
                    Ok(result) => Ok(PurchaseOutcome::PlatformPaid {
                        transaction_id: transaction_id_of(&result, &transaction),
                    }),
                    // 上报已成功、只是没结束交易：付款确实完成了，
                    // 不能报失败——用户会看到「支付失败」而余额其实已经到账。
                    // StoreKit 会重复投递这笔交易，由监听器那条路径兜住。
                    Err(PayError::FinishFailed(error)) => {
                        eprintln!(
                            "[taim-pay] Apple 购买已上报但结束交易失败，StoreKit 可能重复投递: transaction_id={} error={error}",
                            transaction.transaction_id()
                        );
                        Ok(PurchaseOutcome::PlatformPaid {
                            transaction_id: transaction.transaction_id().to_owned(),
                        })
                    }
                    Err(error) => Err(error),
                }
            }
        }
    }

    /// 恢复历史购买：把当前权益里的每笔交易逐笔上报。
    ///
    /// 逐笔上报、不合并：后端按交易 ID 幂等，重复上报安全。
    /// 单笔失败不中断整轮，其余交易继续上报。
    pub async fn restore_summary(&self) -> Result<RestoreSummary, PayError> {
        #[cfg(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios")))]
        {
            let transactions = storekit::collect_current_entitlements().await?;
            let mut summary = RestoreSummary::default();
            for transaction in transactions {
                match self.report_transaction(&transaction).await {
                    Ok(result) => {
                        summary.reported.push(transaction_id_of(&result, &transaction));
                    }
                    // 会话失效不能计入失败笔数：调用方据此走统一清理与登录引导，
                    // 吞掉会让恢复静默失败而余额停在旧值。
                    Err(PayError::SessionExpired) => return Err(PayError::SessionExpired),
                    // 上报已成功、只是没结束交易：账记上了，要算作已恢复，
                    // 否则用户会看到「恢复失败」而余额其实已经到账。
                    Err(PayError::FinishFailed(error)) => {
                        eprintln!(
                            "[taim-pay] 恢复购买中一笔交易已上报但结束失败，StoreKit 可能重复投递: transaction_id={} error={error}",
                            transaction.transaction_id()
                        );
                        summary.reported.push(transaction.transaction_id().to_owned());
                    }
                    // 单笔失败不能让整轮恢复失败：其余交易仍然可以恢复。
                    Err(error) => {
                        eprintln!(
                            "[taim-pay] 恢复购买中有一笔交易上报失败: transaction_id={} error={error}",
                            transaction.transaction_id()
                        );
                        summary.failed += 1;
                    }
                }
            }
            eprintln!(
                "[taim-pay] 恢复购买上报完成: reported={} failed={}",
                summary.reported.len(),
                summary.failed
            );
            Ok(summary)
        }
        #[cfg(not(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios"))))]
        {
            Err(PayError::StoreUnavailable(
                "StoreKit is unavailable in this build".to_owned(),
            ))
        }
    }
}

/// 取上报结果里的交易 ID；后端没给就退回 StoreKit 的交易 ID。
#[cfg(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios")))]
fn transaction_id_of(
    result: &AppleSyncResult,
    transaction: &storekit::StoreKitTransaction,
) -> String {
    if result.transaction_id.is_empty() {
        transaction.transaction_id().to_owned()
    } else {
        result.transaction_id.clone()
    }
}

#[async_trait::async_trait]
impl PaymentProvider for AppleProvider {
    fn channel(&self) -> PaymentChannel {
        PaymentChannel::AppleApp
    }

    async fn offerings(&self) -> Result<Vec<Offering>, PayError> {
        Ok(self.offerings.clone())
    }

    async fn purchase(&self, offering: &Offering) -> Result<PurchaseOutcome, PayError> {
        #[cfg(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios")))]
        {
            // 没有身份标识就没有归属：后端只能等用户主动上报时才补发余额。
            let token = crate::report::fetch_app_account_token(self.client, &self.config).await?;
            let purchase = storekit::buy(&offering.channel_product_id, &token).await?;
            self.settle_purchase(purchase).await
        }
        #[cfg(not(all(feature = "app-store-distribution", any(target_os = "macos", target_os = "ios"))))]
        {
            let _ = offering;
            Err(PayError::StoreUnavailable(
                "StoreKit is unavailable in this build".to_owned(),
            ))
        }
    }

    async fn restore(&self) -> Result<Vec<PurchaseOutcome>, PayError> {
        Ok(self.restore_summary().await?.reported_outcomes())
    }
}

/// 目录里的报价集合。
///
/// 供上层直接构造 [`AppleProvider`]：目录拉取与 Provider 构造是两步，
/// 但它们总是成对出现，因此收一个便捷函数。
pub fn offerings_of(entries: &[CatalogEntry]) -> Vec<Offering> {
    entries
        .iter()
        .flat_map(|entry| entry.offerings.iter().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    #[test]
    fn offerings_of_flattens_every_entry() {
        let entries = vec![
            CatalogEntry {
                product_key: "a".to_owned(),
                title: "A".to_owned(),
                description: String::new(),
                kind: crate::catalog::ProductKind::Subscription,
                grant_ratio: Some(Decimal::new(38, 2)),
                validity_days: Some(30),
                offerings: vec![Offering {
                    product_key: "a".to_owned(),
                    channel_product_id: "com.a".to_owned(),
                    kind: crate::catalog::ProductKind::Subscription,
                    display_price: String::new(),
                    numeric_price: String::new(),
                    billing_period: None,
                }],
            },
            CatalogEntry {
                product_key: "b".to_owned(),
                title: "B".to_owned(),
                description: String::new(),
                kind: crate::catalog::ProductKind::OneTime,
                grant_ratio: Some(Decimal::ONE),
                validity_days: Some(365),
                offerings: vec![Offering {
                    product_key: "b".to_owned(),
                    channel_product_id: "com.b".to_owned(),
                    kind: crate::catalog::ProductKind::OneTime,
                    display_price: String::new(),
                    numeric_price: String::new(),
                    billing_period: None,
                }],
            },
        ];
        let offerings = offerings_of(&entries);
        assert_eq!(offerings.len(), 2);
        assert_eq!(offerings[0].channel_product_id, "com.a");
        assert_eq!(offerings[1].channel_product_id, "com.b");
    }

    #[test]
    fn restore_summary_reports_outcomes_only_for_successful_reports() {
        let summary = RestoreSummary {
            reported: vec!["1".to_owned()],
            failed: 2,
        };
        let outcomes = summary.reported_outcomes();
        assert_eq!(outcomes.len(), 1);
        assert!(matches!(
            outcomes[0],
            PurchaseOutcome::PlatformPaid { .. }
        ));
    }

    #[test]
    fn empty_restore_summary_produces_no_outcomes() {
        assert!(RestoreSummary::default().reported_outcomes().is_empty());
    }
}
