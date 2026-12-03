//! 会话续期钩子：让 HTTP 客户端在令牌失效时能续期并重放请求。
//!
//! 续期的具体做法（用刷新令牌换新访问令牌）属于会员域的知识，因此这里只
//! 定义**契约**：一个能「把当前会话续上」的钩子。实现方由上层装配进来，
//! 本 crate 不认识刷新端点，也不认识刷新令牌。
//!
//! 判定依据是**业务码**而不是 HTTP 状态：后端的业务错误一律是 HTTP 200 +
//! 响应体里的业务码，安全链拦截才是真正的 401。两种形态都要认，缺一不可。
//!
//! 重放由 [`crate::client::ApiClient`] 统一做：请求的构造方式每个端点各不
//! 相同，让实现方各写一套重放必然走样。

use std::sync::Arc;

use async_trait::async_trait;

/// 续期失败。
///
/// 分两级是因为处置完全不同：不可重试意味着刷新令牌本身失效了，继续重试
/// 不会改变结果，调用方应当清会话走登录引导。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenewError {
    /// 刷新令牌无效或已过期：登录不可恢复，必须重新授权。
    Fatal,
    /// 网络失败、超时、服务端错误：可以退避后再试。
    Retryable,
}

impl RenewError {
    /// 是否值得重试。
    pub fn is_retryable(self) -> bool {
        matches!(self, RenewError::Retryable)
    }
}

/// 把当前会话续上的钩子。
///
/// 实现方负责：换到新访问令牌、把它写进会话存储。它**不**负责重放请求
/// ——重放由 [`crate::client::ApiClient`] 统一做。
#[async_trait]
pub trait SessionRenewer: Send + Sync {
    /// 续期当前会话。
    ///
    /// 返回 `Ok(())` 表示会话已经换成新的可用令牌，调用方可以重放请求。
    async fn renew(&self) -> Result<(), RenewError>;
}

/// 续期钩子的共享句柄。
pub type SharedSessionRenewer = Arc<dyn SessionRenewer>;

/// 裸中间件客户端上「续期失败但可重试」的标记。
///
/// 裸中间件客户端只能交回一个 `reqwest::Response`，没有错误类型可分流。
/// 它把标记挂在响应的扩展里：调用方读到 401 时据此知道这次失败是**可恢复**的
/// （网络抖动、超时、服务端 5xx），按可重试处理，不得引导登录——网络不通时
/// 重新登录依然失败，而真正的原因没有被处理。
///
/// 不可恢复的续期失败不挂这个标记：它仍是「必须重新登录」的会话失效，
/// 调用方按原有的未授权处理。
#[derive(Debug, Clone, Copy)]
pub struct RenewalRetryable;

impl RenewalRetryable {
    /// 响应是否带着「续期失败但可重试」的标记。
    pub fn is_marked(response: &reqwest::Response) -> bool {
        response.extensions().get::<Self>().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fatal_failure_is_not_retryable() {
        assert!(!RenewError::Fatal.is_retryable());
    }

    #[test]
    fn a_retryable_failure_is_retryable() {
        assert!(RenewError::Retryable.is_retryable());
    }
}
