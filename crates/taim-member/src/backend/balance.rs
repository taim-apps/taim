//! Adapter for the AI balance endpoints — the v1.2 Account page reads the
//! signed-in member's balance, grants and ledger through these.
//!
//! Like the other member endpoints they live behind the `/app-api` controller
//! prefix and are answered through yudao's standard `CommonResult<T>` envelope,
//! so we go through [`handle_api_client::ApiClient::get_json_with_decode`].
//!
//! ## 金额一律用字符串承载
//!
//! 后端余额是 `decimal(20,12)`，序列化成 JSON 数字会经过 Java 的
//! `BigDecimal` 再落到各端的浮点解析而丢掉有效位。Rust 的 `serde_json` 对
//! 无 `arbitrary_precision` 的 `f64` 同样会丢精度。因此这里只把金额当**字符串**
//! 搬运，客户端也只做展示：余额的比较与格式化口径全在服务端。
//!
//! 可用余额由服务端算好（未到期批次的剩余 - 欠费）后下发，客户端不自己减：
//! 两处各自算一遍必然出现「显示有余额、实际扣不动」。

use handle_api_client::ApiClient;
use serde::{Deserialize, Serialize};

use crate::config::TaimMemberConfig;
use crate::error::TaimMemberError;

/// 一个币种的余额账户。
///
/// 字段形状必须与 `ruoyi-pro` 的 `AppAiBalanceRespVO` 保持一致。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceAccountPayload {
    /// 币种（ISO 4217）。
    pub currency: String,
    /// 剩余余额。
    pub balance: String,
    /// 欠费金额。
    pub debt_amount: String,
    /// 可用余额 = 未到期批次的剩余 - 欠费，由服务端算。
    ///
    /// 不是 `balance - debtAmount`：账户余额里可能含已到期但尚未被作废的订阅批次，
    /// 那部分钱扣不动，展示时必须排除。
    pub available_balance: String,
    /// 累计发放。
    pub total_granted: String,
    /// 累计消耗。
    pub total_used: String,
}

/// 一笔余额发放批次。
///
/// 字段形状必须与 `ruoyi-pro` 的 `AppAiBalanceGrantRespVO` 保持一致。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceGrantPayload {
    /// 发放批次编号。
    pub id: i64,
    /// 币种（ISO 4217）。
    pub currency: String,
    /// 来源类型：`SUBSCRIPTION` / `PERMANENT`。
    pub source_type: String,
    /// 来源商品键（渠道无关）。
    #[serde(default)]
    pub product_key: String,
    /// 发放金额。
    pub grant_amount: String,
    /// 已消耗金额。
    pub used_amount: String,
    /// 剩余金额 = 发放金额 - 已消耗金额，由服务端算。
    pub remaining_amount: String,
    /// 已用百分比（0-100），按批次各算各的，由服务端算。
    ///
    /// 客户端不自己换算：各端实现不一致会出现「显示用了 10%、实际扣了 12%」。
    /// 老后端没有这个字段时为 `None`，此时不显示百分比而不是崩。
    #[serde(default)]
    pub used_percent: Option<i64>,
    /// 到期时间（UTC epoch 毫秒）；永不到期的批次为空。
    ///
    /// 后端的 `LocalDateTime` 由 `TimestampLocalDateTimeSerializer` 序列化成
    /// UTC epoch 毫秒，因此这里是数字而不是时间字符串。
    #[serde(default)]
    pub expires_at: Option<i64>,
    /// 批次状态：`ACTIVE` / `EXPIRED` / `REVOKED`。
    pub status: String,
    /// 发放时间（UTC epoch 毫秒）。
    #[serde(default)]
    pub create_time: Option<i64>,
}

/// 一条余额流水。
///
/// 字段形状必须与 `ruoyi-pro` 的 `AppAiBalanceTransactionRespVO` 保持一致。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceTransactionPayload {
    /// 流水编号。
    pub id: i64,
    /// 币种（ISO 4217）。
    pub currency: String,
    /// 业务类型。
    pub biz_type: String,
    /// 变动金额。
    pub amount: String,
    /// 变动后的余额。
    pub balance_after: String,
    /// 关联的发放批次。
    #[serde(default)]
    pub grant_id: Option<i64>,
    /// 关联的支付订单。
    #[serde(default)]
    pub pay_order_id: Option<i64>,
    /// 原币金额；本次没有换算时为空。
    #[serde(default)]
    pub original_amount: Option<String>,
    /// 原币币种。
    #[serde(default)]
    pub original_currency: Option<String>,
    /// 汇率快照；本次没有换算时为空。
    #[serde(default)]
    pub exchange_rate: Option<String>,
    /// 备注。
    #[serde(default)]
    pub remark: Option<String>,
    /// 发生时间（UTC epoch 毫秒）。
    #[serde(default)]
    pub create_time: Option<i64>,
}

/// 分页结果。
///
/// 后端用 yudao 的 `PageResult<T>`，字段是 `list` 与 `total`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalancePagePayload {
    /// 当前页数据。
    pub list: Vec<BalanceTransactionPayload>,
    /// 总条数。
    pub total: i64,
}

/// 查询我的余额（按币种）。
pub async fn fetch_balance(
    client: &ApiClient,
    config: &TaimMemberConfig,
) -> Result<Vec<BalanceAccountPayload>, TaimMemberError> {
    let url = config.balance_url();
    Ok(client
        .get_json_with_decode::<Vec<BalanceAccountPayload>>(&url, None, "fetch_balance")
        .await?)
}

/// 查询我的余额明细（发放批次）。
pub async fn fetch_balance_grants(
    client: &ApiClient,
    config: &TaimMemberConfig,
) -> Result<Vec<BalanceGrantPayload>, TaimMemberError> {
    let url = config.balance_grants_url();
    Ok(client
        .get_json_with_decode::<Vec<BalanceGrantPayload>>(&url, None, "fetch_balance_grants")
        .await?)
}

/// 查询我的余额流水（分页）。
///
/// 分页参数挂在查询串上：后端的 `AppAiBalanceTransactionReqVO` 继承 yudao 的
/// `PageParam`，字段名是 `pageNo` / `pageSize`。
/// `ApiClient::get_json_with_decode` 只接受一组查询参数，因此这里把两组装进 URL。
pub async fn fetch_balance_transactions(
    client: &ApiClient,
    config: &TaimMemberConfig,
    page_no: i32,
    page_size: i32,
) -> Result<BalancePagePayload, TaimMemberError> {
    // 页码与页长都是整数，不含需要转义的字符。
    let url = format!(
        "{}?pageNo={page_no}&pageSize={page_size}",
        config.balance_transactions_url()
    );
    Ok(client
        .get_json_with_decode::<BalancePagePayload>(&url, None, "fetch_balance_transactions")
        .await?)
}

/// 在进程期 Tokio 上驱动余额查询。
///
/// 余额查询要走 HTTP，而 GUI 的 `cx.spawn` 不是 Tokio 上下文：
/// `reqwest` 的超时经 `tokio::time::sleep` 走 `Handle::current()`，
/// 在非 Tokio 上下文里会 panic 并 abort 进程。`process_runtime::spawn`
/// 是既有的桥接方式。
pub fn spawn_balance_fetch(
    client: &'static ApiClient,
    config: TaimMemberConfig,
) -> tokio::task::JoinHandle<Result<Vec<BalanceAccountPayload>, TaimMemberError>> {
    process_runtime::spawn(async move { fetch_balance(client, &config).await })
}

/// 异步拉一次余额发放批次。
///
/// 发放批次是订阅资格的判定来源（vault 资格与 AI 余额共用同一批次），
/// 所以它与余额一并取，避免再发一次请求。
pub fn spawn_balance_grants_fetch(
    client: &'static ApiClient,
    config: TaimMemberConfig,
) -> tokio::task::JoinHandle<Result<Vec<BalanceGrantPayload>, TaimMemberError>> {
    process_runtime::spawn(async move { fetch_balance_grants(client, &config).await })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn balance_account_reads_camel_case_keys() {
        let payload: BalanceAccountPayload = serde_json::from_value(json!({
            "currency": "USD",
            "balance": "10.000000000000",
            "debtAmount": "1.000000000000",
            "availableBalance": "9.000000000000",
            "totalGranted": "20.000000000000",
            "totalUsed": "10.000000000000"
        }))
        .unwrap();
        assert_eq!(payload.currency, "USD");
        assert_eq!(payload.available_balance, "9.000000000000");
        assert_eq!(payload.total_granted, "20.000000000000");
    }

    #[test]
    fn balance_account_keeps_full_decimal_precision() {
        // 金额是字符串：12 位小数不能被浮点截断。
        let payload: BalanceAccountPayload = serde_json::from_value(json!({
            "currency": "USD",
            "balance": "0.000000000001",
            "debtAmount": "0.000000000000",
            "availableBalance": "0.000000000001",
            "totalGranted": "0.000000000001",
            "totalUsed": "0.000000000000"
        }))
        .unwrap();
        assert_eq!(payload.balance, "0.000000000001");
        assert_eq!(payload.available_balance, "0.000000000001");
    }

    #[test]
    fn balance_grant_tolerates_missing_optional_fields() {
        // 永不到期的批次没有到期时间，`expiresAt` 缺失必须能被解析。
        let payload: BalanceGrantPayload = serde_json::from_value(json!({
            "id": 1024,
            "currency": "USD",
            "sourceType": "PERMANENT",
            "grantAmount": "10.000000000000",
            "usedAmount": "0.000000000000",
            "remainingAmount": "10.000000000000",
            "status": "ACTIVE"
        }))
        .unwrap();
        assert_eq!(payload.id, 1024);
        assert_eq!(payload.source_type, "PERMANENT");
        assert_eq!(payload.expires_at, None);
        assert_eq!(payload.used_percent, None);
    }

    #[test]
    fn balance_grant_reads_used_percent() {
        let payload: BalanceGrantPayload = serde_json::from_value(json!({
            "id": 1024,
            "currency": "USD",
            "sourceType": "SUBSCRIPTION",
            "grantAmount": "10.000000000000",
            "usedAmount": "1.000000000000",
            "remainingAmount": "9.000000000000",
            "usedPercent": 10,
            "status": "ACTIVE"
        }))
        .unwrap();
        assert_eq!(payload.used_percent, Some(10));
    }

    #[test]
    fn balance_grant_reads_expiry_as_epoch_millis() {
        // 后端的 `LocalDateTime` 序列化成 UTC epoch 毫秒（数字），
        // 客户端必须按数字解析：按字符串解析会整条响应解析失败。
        let payload: BalanceGrantPayload = serde_json::from_value(json!({
            "id": 1024,
            "currency": "CNY",
            "sourceType": "PERMANENT",
            "grantAmount": "128.000000000000",
            "usedAmount": "0.000000000000",
            "remainingAmount": "128.000000000000",
            "usedPercent": 0,
            "expiresAt": 1790000000000_i64,
            "status": "ACTIVE",
            "createTime": 1760000000000_i64
        }))
        .unwrap();
        assert_eq!(payload.expires_at, Some(1790000000000_i64));
        assert_eq!(payload.create_time, Some(1760000000000_i64));
    }

    #[test]
    fn balance_transaction_reads_page_envelope() {
        let payload: BalancePagePayload = serde_json::from_value(json!({
            "list": [{
                "id": 7,
                "currency": "USD",
                "bizType": "CONSUME",
                "amount": "-1.000000000000",
                "balanceAfter": "9.000000000000"
            }],
            "total": 1
        }))
        .unwrap();
        assert_eq!(payload.total, 1);
        assert_eq!(payload.list.len(), 1);
        assert_eq!(payload.list[0].biz_type, "CONSUME");
        assert_eq!(payload.list[0].balance_after, "9.000000000000");
    }
}
