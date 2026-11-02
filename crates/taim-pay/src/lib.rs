//! 支付域：渠道抽象、商品目录、StoreKit 2 封装与交易上报。
//!
//! ## 边界
//!
//! - `taim-pay` **不认识余额**：它只产出「哪一笔交易」和「哪个商品」，余额由 `taim-member` 查询。
//! - `taim-pay` **不认识 i18n**：错误以枚举形式上抛，GUI 层翻译。
//! - `taim-pay` **不依赖 `taim-member`**：后者是身份域，支付上报是另一条业务链；
//!   认证由 `handle-api-client` 的 `AuthHeaderMiddleware` 从 `token-store` 读取。
//!
//! ## 渠道分类
//!
//! 渠道按「谁控制下单」分两类，两类在客户端是**两种形态**，
//! 但对上层（购买入口、余额展示、错误处理）**必须看起来一样**。
//! 本期只交付 Apple（A 类）；B 类渠道的接入位置已在 [`provider`] 预留。

pub mod apple;
pub mod catalog;
pub mod config;
pub mod error;
pub mod provider;
pub mod report;

pub use catalog::{CatalogEntry, Offering, ProductKind};
pub use config::PayConfig;
pub use error::{PayError, PurchaseOutcome};
pub use provider::{ChannelKind, PaymentChannel, PaymentProvider};
