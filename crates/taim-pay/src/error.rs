//! 支付域的对外错误类型。
//!
//! 错误只表达「调用方能据此决定什么」，不表达「发生了什么」的技术细节：
//! - 后端 `msg` 一律不外透，只保留错误码（与 `cloud-ai` 的错误码约定一致）；
//! - `StoreKitError` 的文本是英文平台原文，同样不外透，由 i18n 键翻译。

use thiserror::Error;

/// 支付流程的错误。
#[derive(Debug, Error)]
pub enum PayError {
    /// 未登录，无法取得 `appAccountToken`。
    ///
    /// 没有身份标识就发起购买会产出一笔无归属交易：后端无法定位会员，
    /// 余额只能等用户主动上报时才补发。因此这一步必须中止购买。
    #[error("not signed in")]
    NotSignedIn,

    /// 后端以 `CommonResult` 信封回了全局 401：会话已失效。
    ///
    /// 调用方不得把它降级成平台错误，应交由工作区的统一认证入口处理。
    #[error("session expired")]
    SessionExpired,

    /// StoreKit 不可用：未登录 App Store 账号、沙箱环境不可用等。
    #[error("store unavailable: {0}")]
    StoreUnavailable(String),

    /// 商品查询失败：商品 ID 在 StoreKit 侧不存在，或选项编码失败。
    #[error("product unavailable: {0}")]
    ProductUnavailable(String),

    /// 上报失败（网络 / 后端拒绝）。
    ///
    /// 携带的是**不透明的原因**，用于日志与内部区分，不用于展示。
    #[error("report failed: {0}")]
    ReportFailed(String),

    /// 上报已成功，但结束交易失败。
    ///
    /// 与 [`PayError::ReportFailed`] 的后果相反：账已经记上了，
    /// 但 StoreKit 不知道交易已处理，会继续投递同一笔交易。
    /// 上层据此仍然要刷新余额（余额确实变了），
    /// 并且不能把它当成「上报没成功」而放任重复投递。
    #[error("finish failed: {0}")]
    FinishFailed(String),

    /// 平台错误：桥接超时、JWS 验签失败等。
    #[error("platform error: {0}")]
    Platform(String),
}

/// 一次购买的结局。
///
/// 用户取消与待批准**不是错误**：它们是购买流程的正常分支。
/// 把它们塞进错误类型会让调用方弹出一堆无意义的错误提示。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PurchaseOutcome {
    /// A 类：平台内购已完成，凭证已上报后端，后端将发放余额。
    PlatformPaid {
        /// 后端认定的交易 ID。
        transaction_id: String,
    },
    /// B 类：服务端订单已创建，等待用户在外部渠道完成支付。
    ///
    /// 后端收到渠道 webhook 后发放余额。
    OrderCreated {
        /// 后端订单编号。
        order_no: String,
        /// 收银台地址；为空表示该渠道用扫码而非跳转。
        pay_url: Option<String>,
        /// 收银台二维码内容；为空表示该渠道不提供二维码。
        qr_code: Option<String>,
    },
    /// 用户主动取消。
    Cancelled,
    /// 等待平台批准（Ask to Buy / 家长控制 / 支付确认中）。
    Pending,
}

impl PurchaseOutcome {
    /// 是否是「本次购买已经完成」的结局。
    ///
    /// 上层据此决定要不要刷新余额：B 类渠道的 `OrderCreated` 还没付款，
    /// 此刻刷新余额拿到的是旧值。
    pub fn is_completed(&self) -> bool {
        matches!(self, PurchaseOutcome::PlatformPaid { .. })
    }
}
