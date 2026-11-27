//! Adapter for `GET /app-api/member/subscription/status` — the Account page
//! reads the signed-in member's subscription state through this.
//!
//! ## 订阅状态与额度状态分开
//!
//! 订阅决定 Pro 权益（端到端加密、多设备同步），额度决定云端 AI 可用性。
//! 两者不是一回事：单独买 AI 包的人能用云端 AI，但没有订阅。因此这里
//! 只取订阅这一路信号，不在客户端把两者合成一个「付费」状态。
//!
//! 接口挂在 `/app-api` 前缀下，理由与其他会员端点一致：nginx 按前缀把请求
//! 分流到 app-api 的拦截器链，缺了前缀会落进 admin-api 并被拒绝。

use handle_api_client::ApiClient;
use serde::{Deserialize, Serialize};

use crate::config::TaimMemberConfig;
use crate::error::TaimMemberError;

/// 会员订阅状态。
///
/// 字段形状必须与 `ruoyi-pro` 的 `AppMemberSubscriptionStatusRespVO` 保持一致。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionStatusPayload {
    /// 是否有有效订阅。
    pub active: bool,
    /// 当前周期开始时间（UTC epoch 毫秒）；无有效订阅时为空。
    ///
    /// 后端的 `LocalDateTime` 由 `TimestampLocalDateTimeSerializer` 序列化成
    /// UTC epoch 毫秒，因此这里是数字而不是时间字符串。
    #[serde(default)]
    pub start_at: Option<i64>,
    /// 当前周期结束时间（UTC epoch 毫秒）；无有效订阅时为空。
    #[serde(default)]
    pub end_at: Option<i64>,
}

/// 查询会员订阅状态。
pub async fn fetch_subscription_status(
    client: &ApiClient,
    config: &TaimMemberConfig,
) -> Result<SubscriptionStatusPayload, TaimMemberError> {
    let url = config.subscription_status_url();
    Ok(client
        .get_json_with_decode::<SubscriptionStatusPayload>(&url, None, "fetch_subscription_status")
        .await?)
}

/// 在进程期 Tokio 上驱动订阅状态查询。
///
/// HTTP 请求必须落在 Tokio 上下文里：GUI 的 `cx.spawn` 不是 Tokio 上下文，
/// `reqwest` 的超时会 panic 并 abort 进程。理由与余额查询相同。
pub fn spawn_subscription_status_fetch(
    client: &'static ApiClient,
    config: TaimMemberConfig,
) -> tokio::task::JoinHandle<Result<SubscriptionStatusPayload, TaimMemberError>> {
    process_runtime::spawn(async move { fetch_subscription_status(client, &config).await })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn subscription_status_reads_camel_case_keys() {
        let payload: SubscriptionStatusPayload = serde_json::from_value(json!({
            "active": true,
            "startAt": 1767225600000_i64,
            "endAt": 1769904000000_i64
        }))
        .unwrap();
        assert!(payload.active);
        assert_eq!(payload.end_at, Some(1769904000000_i64));
    }

    #[test]
    fn subscription_status_tolerates_missing_period() {
        // 没有有效订阅时后端只给 active=false，周期字段为空。
        let payload: SubscriptionStatusPayload =
            serde_json::from_value(json!({ "active": false })).unwrap();
        assert!(!payload.active);
        assert_eq!(payload.start_at, None);
        assert_eq!(payload.end_at, None);
    }
}
