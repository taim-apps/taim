//! 商品目录：拉取后端下发的可售商品，并按渠道过滤。
//!
//! 后端目录给出「渠道无关的商品 + 各渠道的报价」；Apple 渠道的报价里
//! 只有 StoreKit 的商品 ID，**展示价必须由 StoreKit 给出**：
//! 它是用户所在地区、货币的真实定价。后端的 `price` 只用于校验与对账。

use handle_api_client::ApiClient;
use handle_api_client::ApiError;
use rust_decimal::Decimal;
use serde::de::Deserializer;
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::config::PayConfig;
use crate::error::PayError;

/// 商品类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductKind {
    /// 自动续期订阅。
    Subscription,
    /// 一次性商品（充值包）。
    OneTime,
}

impl ProductKind {
    /// 后端 `ai_product.product_type` 的取值。
    pub fn from_backend(product_type: &str) -> Option<ProductKind> {
        match product_type {
            "SUBSCRIPTION" => Some(ProductKind::Subscription),
            "ONE_TIME" => Some(ProductKind::OneTime),
            _ => None,
        }
    }
}

/// 订阅的计费周期。
///
/// 来源是 StoreKit 的 `SubscriptionPeriod`（`Month/1` 为月付，
/// `Year/1` 为年付）：只有它能区分同一分组里的月付与年付，
/// 后端目录不表达周期，商品键命名也不保证能解析。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BillingPeriod {
    /// 按月续订。
    Monthly,
    /// 按年续订。
    Annual,
}

impl BillingPeriod {
    /// StoreKit 周期是否对应月付。
    pub fn is_monthly(unit: &str, value: i64) -> bool {
        unit == "month" && value == 1
    }

    /// StoreKit 周期是否对应年付。
    pub fn is_annual(unit: &str, value: i64) -> bool {
        unit == "year" && value == 1
    }
}

/// 一个渠道下的可售报价。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offering {
    /// 渠道无关的商品键，与后端 `ai_product.product_key` 对齐。
    pub product_key: String,
    /// 本渠道内的商品 ID，与后端 `ai_product_offering.channel_product_id` 对齐。
    pub channel_product_id: String,
    /// 商品类型：订阅 / 一次性。
    pub kind: ProductKind,
    /// 本地货币的格式化价格（StoreKit 已按用户地区本地化）。
    ///
    /// 没有向 StoreKit 取到本地化价格时为空串：此时不展示价格，
    /// 而不是把空价格显示给用户。
    pub display_price: String,
    /// 本地货币的数值价格（StoreKit 的 `price`）。
    ///
    /// 只用于比较档位之间的相对关系（如年付折扣），不用于展示：
    /// 用户看到的价格必须是本地化后的 `display_price`。
    pub numeric_price: String,
    /// 订阅的计费周期（仅 StoreKit 可给出）。
    ///
    /// 后端目录不表达周期：同分组的月付与年付只能靠它区分，
    /// 取不到时为 `None`，弹窗里就不提供该周期的选项。
    pub billing_period: Option<BillingPeriod>,
}

/// 按 JSON 数字的原始文本收十进制，保留后端下发的标度。
///
/// 后端 `BigDecimal` 序列化成 `1.0000` 这样的 JSON 数字，标度本身有业务含义：
/// `decimal(5,4)` 配的是 4 位标度，1:1 判断必须按标度比，不能靠浮点容差。
///
/// 走 `serde_json::value::RawValue` 取原始文本再交给 `Decimal`，
/// 不依赖 `serde_json` 的 `arbitrary_precision`：那个 feature 会让
/// `serde_json::Number` 的序列化变成匿名结构体，经 `rmp_serde` 编码成
/// `["123"]` 这样的数组，把聊天记录里的整数字段一起写坏。
///
/// 数字与字符串两种形态都收：后端的 `BigDecimal` 既可能序列化成 JSON 数字，
/// 也可能像余额接口那样按字符串下发，标度在两种形态下都要保住。
mod decimal_scale_option {
    use super::{Decimal, Deserialize, Deserializer, RawValue, Serialize, Serializer};
    use std::str::FromStr;

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<Decimal>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Option::<Box<RawValue>>::deserialize(deserializer)?;
        match raw {
            None => Ok(None),
            Some(raw) => parse_decimal(raw.get())
                .map(Some)
                .map_err(serde::de::Error::custom),
        }
    }

    /// 按十进制原文解析，标度与尾随零都照原样保留。
    fn parse_decimal(text: &str) -> Result<Decimal, String> {
        // 字符串形态的原文带引号，先剥掉再按十进制原文收。
        let digits = if text.starts_with('"') {
            serde_json::from_str::<String>(text).map_err(|error| error.to_string())?
        } else {
            text.to_owned()
        };
        Decimal::from_str(&digits)
            .or_else(|_| Decimal::from_scientific(&digits))
            .map_err(|error| error.to_string())
    }

    pub fn serialize<S>(value: &Option<Decimal>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            None => serializer.serialize_none(),
            Some(decimal) => RawValue::from_string(decimal.to_string())
                .map_err(serde::ser::Error::custom)?
                .serialize(serializer),
        }
    }
}

/// 后端 `GET /app-api/ai/product/list` 的 `data` 载荷。
///
/// 字段形状必须与 `ruoyi-pro` 的 `AppAiProductRespVO` 保持一致；
/// 后端改字段名时这里要同步改。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductListPayload {
    /// 业务稳定键（渠道无关）。
    pub product_key: String,
    /// 商品类型：`SUBSCRIPTION` / `ONE_TIME`。
    pub product_type: String,
    /// 默认展示名。
    pub title: String,
    /// 商品描述。
    #[serde(default)]
    pub description: String,
    /// 发放比例：发放额 = 用户支付额 × 比例。
    ///
    /// 一次性额度包是 1:1 发放，订阅赠送额度低于 1：客户端据此判断
    /// 能否把「买到多少额度」直接告诉用户。
    ///
    /// 后端是 `BigDecimal`，序列化成 JSON 数字并带着标度（`0.3800`）：
    /// 按十进制收，标度与尾随零都不丢。Rust 标准库没有十进制类型，
    /// `f64` 会把 `0.3800` 归一化成 `0.38`，金额口径一旦分裂就难查。
    #[serde(default)]
    #[serde(with = "decimal_scale_option")]
    pub grant_ratio: Option<Decimal>,
    /// 有效天数：为空表示永不过期。
    #[serde(default)]
    pub validity_days: Option<i64>,
    /// 各渠道下的可售报价。
    #[serde(default)]
    pub offerings: Vec<ProductOfferingPayload>,
}

/// 后端目录里的一个渠道报价。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductOfferingPayload {
    /// 渠道编码：`apple_app` / `wx_app` / `alipay_app` / `paypal` 等。
    pub channel_code: String,
    /// 渠道侧商品 ID（Apple 的 StoreKit ID）。
    pub channel_product_id: String,
}

/// 一条可售商品：渠道无关的商品定义 + 各渠道报价。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    /// 渠道无关的商品键。
    pub product_key: String,
    /// 默认展示名（客户端可被渠道本地化名覆盖）。
    pub title: String,
    /// 商品描述。
    pub description: String,
    /// 商品类型：订阅 / 一次性。
    pub kind: ProductKind,
    /// 发放比例：发放额 = 用户支付额 × 比例。
    pub grant_ratio: Option<Decimal>,
    /// 有效天数：为空表示永不过期。
    pub validity_days: Option<i64>,
    /// 该商品在各个渠道下的报价。
    pub offerings: Vec<Offering>,
}

/// 拉取商品目录。
///
/// 客户端按渠道过滤：只需要当前可用渠道的报价，其余渠道的报价直接忽略。
/// 这样新增渠道时不需要改购买入口。
pub async fn fetch_catalog(
    client: &ApiClient,
    config: &PayConfig,
    channel_code: &str,
) -> Result<Vec<CatalogEntry>, PayError> {
    let url = config.product_list_url();
    let payload = client
        .get_json_with_decode::<Vec<ProductListPayload>>(&url, None, "fetch_product_catalog")
        .await
        .map_err(|e| {
            // 会话失效必须原样透出：调用方据此走统一清理与登录引导，
            // 降级成平台错误会让工作区只显示失败通知而不弹登录。
            if matches!(e, ApiError::SessionExpired { .. }) {
                PayError::SessionExpired
            } else {
                PayError::Platform(e.to_string())
            }
        })?;
    Ok(payload
        .into_iter()
        .filter_map(|item| to_catalog_entry(item, channel_code))
        .collect())
}

/// 把一条后端商品载荷转成客户端模型；类型不认识时丢弃该商品。
fn to_catalog_entry(payload: ProductListPayload, channel_code: &str) -> Option<CatalogEntry> {
    let kind = ProductKind::from_backend(&payload.product_type)?;
    let offerings = payload
        .offerings
        .into_iter()
        // 只保留当前渠道的报价：其它渠道的商品 ID 在本渠道不可用
        .filter(|offering| offering.channel_code == channel_code)
        .map(|offering| Offering {
            product_key: payload.product_key.clone(),
            channel_product_id: offering.channel_product_id,
            kind,
            display_price: String::new(),
            numeric_price: String::new(),
            // 周期只能由 StoreKit 回填：后端载荷不表达周期。
            billing_period: None,
        })
        .collect();
    Some(CatalogEntry {
        product_key: payload.product_key,
        title: payload.title,
        description: payload.description,
        kind,
        grant_ratio: payload.grant_ratio,
        validity_days: payload.validity_days,
        offerings,
    })
}

/// 用 StoreKit 取到的计费周期回填目录里的报价。
///
/// 只有 StoreKit 知道同一分组里的月付与年付：后端目录不表达周期，
/// 因此取不到周期的报价在弹窗里不提供该周期选项。
pub fn apply_billing_periods(entries: &mut [CatalogEntry], periods: &[(String, BillingPeriod)]) {
    for entry in entries.iter_mut() {
        for offering in entry.offerings.iter_mut() {
            if let Some((_, period)) = periods
                .iter()
                .find(|(id, _)| *id == offering.channel_product_id)
            {
                offering.billing_period = Some(*period);
            }
        }
    }
}

/// 用 StoreKit 取到的价格覆盖目录里的报价。
///
/// StoreKit 的 `display_price` 是用户所在地区、货币的真实定价，
/// 展示一律用它；`price` 是同一笔钱的数值形式，只用于比较档位之间的
/// 相对关系（如年付折扣），不用于展示。
pub fn apply_localized_prices(
    entries: &mut [CatalogEntry],
    localized: &[(String, String)],
    numeric: &[(String, String)],
) {
    for entry in entries.iter_mut() {
        for offering in entry.offerings.iter_mut() {
            if let Some((_, display_price)) = localized
                .iter()
                .find(|(id, _)| *id == offering.channel_product_id)
            {
                offering.display_price = display_price.clone();
            }
            if let Some((_, price)) = numeric
                .iter()
                .find(|(id, _)| *id == offering.channel_product_id)
            {
                offering.numeric_price = price.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn payload() -> ProductListPayload {
        serde_json::from_value(json!({
            "productKey": "ai_monthly_100",
            "productType": "SUBSCRIPTION",
            "title": "AI 订阅",
            "description": "每月 100 美元额度",
            "grantRatio": 0.3800,
            "validityDays": 30,
            "offerings": [
                {
                    "channelCode": "apple_app",
                    "channelProductId": "com.betop.taim.sub.monthly"
                },
                {
                    "channelCode": "paypal",
                    "channelProductId": "paypal_ai_monthly_100"
                }
            ]
        }))
        .unwrap()
    }

    #[test]
    fn catalog_keeps_only_requested_channel() {
        let entry = to_catalog_entry(payload(), "apple_app").unwrap();
        assert_eq!(entry.offerings.len(), 1);
        assert_eq!(
            entry.offerings[0].channel_product_id,
            "com.betop.taim.sub.monthly"
        );
        assert_eq!(entry.offerings[0].kind, ProductKind::Subscription);
    }

    #[test]
    fn catalog_carries_grant_ratio_and_validity_days() {
        // 客户端要告诉用户「买到多少额度、额度多久过期」，
        // 这两项只能来自商品定义：漏了下发就只剩价格。
        let entry = to_catalog_entry(payload(), "apple_app").unwrap();
        assert_eq!(entry.grant_ratio, Some(Decimal::new(38, 2)));
        assert_eq!(entry.validity_days, Some(30));
    }

    #[test]
    fn a_numeric_grant_ratio_does_not_break_the_whole_catalog() {
        // 后端字段是 BigDecimal，序列化成 JSON 数字。按字符串声明时
        // 整个目录数组解析失败，付费墙只剩「暂无可购买的商品」，
        // 而后端返回的 200 与商品内容都是对的——症状与「商品没配」完全一样。
        let raw = r#"[
            {"productKey":"taim_month_pro","productType":"SUBSCRIPTION",
             "title":"taim month pro","description":"","grantRatio":0.3800,
             "validityDays":null,
             "offerings":[{"channelCode":"apple_app","channelProductId":"taim_month_pro"}]},
            {"productKey":"taim_ai_pack_small","productType":"ONE_TIME",
             "title":"AI Pack Small","description":"","grantRatio":1.0000,
             "validityDays":365,
             "offerings":[{"channelCode":"apple_app","channelProductId":"taim_ai_pack_small"}]}
        ]"#;
        let parsed: Vec<ProductListPayload> = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].grant_ratio, Some(Decimal::new(38, 2)));
        assert_eq!(parsed[0].validity_days, None);
        assert_eq!(parsed[1].grant_ratio, Some(Decimal::new(10_000, 4)));
        assert_eq!(parsed[1].validity_days, Some(365));
    }

    #[test]
    fn a_missing_grant_ratio_stays_absent() {
        let mut value = serde_json::to_value(payload()).unwrap();
        value.as_object_mut().unwrap().remove("grantRatio");
        let parsed: ProductListPayload = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.grant_ratio, None);
    }

    #[test]
    fn the_grant_ratio_keeps_the_scale_the_backend_sent() {
        // 后端的 BigDecimal 带标度（decimal(5,4)），Jackson 原样输出 1.0000。
        // 走 f64 会把尾随零归一化掉：1.0000 变 1.0、0.3800 变 0.38，
        // 标度本身也一起丢了。十进制类型按原样收，标度不丢。
        let raw = r#"{"productKey":"p","productType":"ONE_TIME","title":"t",
            "description":"","grantRatio":1.0000,"validityDays":365,"offerings":[]}"#;
        let parsed: ProductListPayload = serde_json::from_str(raw).unwrap();
        let ratio = parsed.grant_ratio.expect("比例必须解出来");
        assert_eq!(ratio.scale(), 4);
        assert_eq!(ratio.to_string(), "1.0000");
    }

    #[test]
    fn the_grant_ratio_keeps_its_scale_when_the_backend_sends_a_string() {
        // 后端把 BigDecimal 按字符串下发时（余额接口就是这个形态），
        // 比例也得按十进制原文收：字符串形态标度同样不能丢，
        // 否则 1:1 的额度包会被当成非 1:1，付费墙少显示额度金额。
        let raw = r#"{"productKey":"p","productType":"ONE_TIME","title":"t",
            "description":"","grantRatio":"1.0000","validityDays":365,"offerings":[]}"#;
        let parsed: ProductListPayload = serde_json::from_str(raw).unwrap();
        let ratio = parsed.grant_ratio.expect("比例必须解出来");
        assert_eq!(ratio.scale(), 4);
        assert_eq!(ratio.to_string(), "1.0000");
    }

    #[test]
    fn catalog_keeps_product_without_matching_channel_offering() {
        // 商品本身存在，只是当前渠道没有报价。丢掉整个商品会让客户端
        // 看不到「这个商品存在但本渠道买不了」，不利于排查配置缺失。
        let entry = to_catalog_entry(payload(), "wx_app").unwrap();
        assert_eq!(entry.product_key, "ai_monthly_100");
        assert!(entry.offerings.is_empty());
    }

    #[test]
    fn unknown_product_type_is_dropped() {
        let mut value = serde_json::to_value(payload()).unwrap();
        value["productType"] = json!("MYSTERY");
        let parsed: ProductListPayload = serde_json::from_value(value).unwrap();
        assert!(to_catalog_entry(parsed, "apple_app").is_none());
    }

    #[test]
    fn localized_prices_are_applied_per_channel_product_id() {
        let mut entries = vec![to_catalog_entry(payload(), "apple_app").unwrap()];
        apply_localized_prices(
            &mut entries,
            &[("com.betop.taim.sub.monthly".to_owned(), "¥68.00".to_owned())],
            &[("com.betop.taim.sub.monthly".to_owned(), "9.99".to_owned())],
        );
        assert_eq!(entries[0].offerings[0].display_price, "¥68.00");
        // 数值价也一并回填：年付折扣靠它比较两个档位的相对关系。
        assert_eq!(entries[0].offerings[0].numeric_price, "9.99");
    }

    #[test]
    fn localized_prices_leave_unknown_product_id_untouched() {
        let mut entries = vec![to_catalog_entry(payload(), "apple_app").unwrap()];
        apply_localized_prices(
            &mut entries,
            &[("other".to_owned(), "1.00".to_owned())],
            &[("other".to_owned(), "1.00".to_owned())],
        );
        assert_eq!(entries[0].offerings[0].display_price, "");
        assert_eq!(entries[0].offerings[0].numeric_price, "");
    }

    #[test]
    fn billing_periods_are_applied_per_channel_product_id() {
        let mut entries = vec![to_catalog_entry(payload(), "apple_app").unwrap()];
        apply_billing_periods(
            &mut entries,
            &[(
                "com.betop.taim.sub.monthly".to_owned(),
                BillingPeriod::Monthly,
            )],
        );
        assert_eq!(
            entries[0].offerings[0].billing_period,
            Some(BillingPeriod::Monthly)
        );
    }

    #[test]
    fn billing_periods_leave_unknown_product_id_untouched() {
        let mut entries = vec![to_catalog_entry(payload(), "apple_app").unwrap()];
        apply_billing_periods(&mut entries, &[("other".to_owned(), BillingPeriod::Annual)]);
        assert_eq!(entries[0].offerings[0].billing_period, None);
    }

    #[test]
    fn only_single_month_and_single_year_periods_map_to_the_picker() {
        // 半年付、三月付不是本弹窗支持的档位：把它们塞进月付或年付会报错价。
        assert!(BillingPeriod::is_monthly("month", 1));
        assert!(!BillingPeriod::is_monthly("month", 3));
        assert!(!BillingPeriod::is_monthly("year", 1));
        assert!(BillingPeriod::is_annual("year", 1));
        assert!(!BillingPeriod::is_annual("year", 2));
        assert!(!BillingPeriod::is_annual("week", 1));
    }
}
