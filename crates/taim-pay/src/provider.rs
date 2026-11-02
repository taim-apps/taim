//! 支付渠道的抽象。
//!
//! 抽象的形状要同时容纳两类形态：
//! - **A 类**（Apple）：客户端下单，购买面板由系统提供，客户端拿到交易凭据后上报；
//! - **B 类**（微信 / 支付宝 / PayPal / Visa / Mastercard）：服务端下单，客户端拿收银台参数。
//!
//! 预留的是**接口形状与数据模型**，不是空实现：写一个只有 `todo!()` 的
//! `WeixinProvider` 不会让接入变快，只会让它看起来已经接入了。

use async_trait::async_trait;

use crate::catalog::Offering;
use crate::error::{PayError, PurchaseOutcome};

/// 支付渠道。
///
/// 取值与后端 `PayChannelEnum` 的 code 对齐。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentChannel {
    /// Apple 内购：A 类渠道，客户端下单。
    AppleApp,
    /// 微信支付：B 类渠道，服务端下单。
    WeixinApp,
    /// 支付宝：B 类渠道，服务端下单。
    AlipayApp,
    /// PayPal：B 类渠道，服务端下单。
    Paypal,
    /// Visa：B 类渠道，服务端下单。
    Visa,
    /// Mastercard：B 类渠道，服务端下单。
    Mastercard,
}

impl PaymentChannel {
    /// 渠道编码，与后端 `ai_product_offering.channel_code` 对齐。
    pub fn code(self) -> &'static str {
        match self {
            PaymentChannel::AppleApp => "apple_app",
            PaymentChannel::WeixinApp => "wx_app",
            PaymentChannel::AlipayApp => "alipay_app",
            PaymentChannel::Paypal => "paypal",
            PaymentChannel::Visa => "visa",
            PaymentChannel::Mastercard => "mastercard",
        }
    }

    /// 该渠道是「客户端下单」还是「服务端下单」。
    ///
    /// UI 据此决定是等待本地回调还是轮询订单。
    pub fn kind(self) -> ChannelKind {
        match self {
            PaymentChannel::AppleApp => ChannelKind::ClientCheckout,
            _ => ChannelKind::ServerCheckout,
        }
    }
}

/// 渠道形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelKind {
    /// A 类：客户端下单，购买面板由系统提供，客户端拿到交易凭据后上报。
    ClientCheckout,
    /// B 类：服务端下单，客户端拿收银台参数去引导用户完成支付。
    ServerCheckout,
}

/// 一个支付渠道的实现。A 类与 B 类的差异被封在实现内部。
///
/// 上层要做的事只有三件——展示可售商品、发起购买、购买完成后刷新余额。
/// 这三件事在两类渠道下的代码路径**完全相同**，差别只在「什么时候算完成」：
/// A 类 `purchase()` 返回即完成；B 类返回 `OrderCreated` 后由实现内部轮询订单，
/// 把「等待外部支付」收敛成一个 `await`，上层仍然只 await 一次。
#[async_trait]
pub trait PaymentProvider: Send + Sync {
    /// 本提供方负责的渠道。
    fn channel(&self) -> PaymentChannel;

    /// 该渠道可售的商品。
    async fn offerings(&self) -> Result<Vec<Offering>, PayError>;

    /// 发起一次购买。
    async fn purchase(&self, offering: &Offering) -> Result<PurchaseOutcome, PayError>;

    /// 恢复历史购买。
    ///
    /// **只有 A 类渠道有恢复购买的概念**；B 类返回空列表。
    async fn restore(&self) -> Result<Vec<PurchaseOutcome>, PayError>;
}
