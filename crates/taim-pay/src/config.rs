//! 支付域的后端端点地址。
//!
//! `taim-pay` 不依赖 `taim-member`：后者是身份域，支付上报是另一条业务链。
//! 认证由 `handle-api-client` 的 `AuthHeaderMiddleware` 从 `token-store` 读取，
//! 不需要 `taim-member` 参与，因此这里自带一份 URL 拼装，
//! 与 `taim-member` 的 `TaimMemberConfig` 是同一种分层。

use base_config::{ApiProfile, TaimEnv};

use crate::error::PayError;

/// 支付域的后端端点。
#[derive(Clone, Debug)]
pub struct PayConfig {
    api: ApiProfile,
}

impl std::ops::Deref for PayConfig {
    type Target = ApiProfile;

    /// 透传到 API profile，让调用方直接读 `config.tenant_id` /
    /// `config.backend_base_url`。
    fn deref(&self) -> &Self::Target {
        &self.api
    }
}

impl PayConfig {
    /// 读取 `TAIM_ENV`（默认 `Prod`）并解析出部署画像。
    pub fn from_env() -> Result<Self, PayError> {
        let env = TaimEnv::from_env().map_err(|e| PayError::Platform(e.to_string()))?;
        Ok(Self::for_env(env))
    }

    /// 按环境解析画像的接缝：`from_env` 依赖环境变量，
    /// 直接用它断言某个环境的画像会在开发者导出 `TAIM_ENV=local` 的机器上失败。
    pub fn for_env(env: TaimEnv) -> Self {
        Self {
            api: ApiProfile::for_env(env),
        }
    }

    /// `GET /app-api/ai/product/list`：商品目录。
    ///
    /// `/app-api` 前缀不可省：yudao 把应用端挂在 `app-api` 控制器前缀下，
    /// 缺了它 nginx 会把请求路由进 admin-api 拦截器链并拒绝。
    pub fn product_list_url(&self) -> String {
        format!(
            "{}/app-api/ai/product/list",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/pay/apple/app-account-token`：购买身份标识。
    pub fn apple_app_account_token_url(&self) -> String {
        format!(
            "{}/app-api/pay/apple/app-account-token",
            self.backend_base_url.trim_end_matches('/')
        )
    }

    /// `POST /app-api/pay/apple/sync`：上报交易。
    pub fn apple_sync_url(&self) -> String {
        format!(
            "{}/app-api/pay/apple/sync",
            self.backend_base_url.trim_end_matches('/')
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_list_url_targets_app_api_prefix() {
        let config = PayConfig::for_env(TaimEnv::Prod);
        assert_eq!(
            config.product_list_url(),
            "https://app-api.betop.vip/app-api/ai/product/list"
        );
    }

    #[test]
    fn apple_urls_target_app_api_prefix() {
        let config = PayConfig::for_env(TaimEnv::Prod);
        assert_eq!(
            config.apple_app_account_token_url(),
            "https://app-api.betop.vip/app-api/pay/apple/app-account-token"
        );
        assert_eq!(
            config.apple_sync_url(),
            "https://app-api.betop.vip/app-api/pay/apple/sync"
        );
    }

    #[test]
    fn trailing_slash_in_base_url_does_not_double_up() {
        let mut config = PayConfig::for_env(TaimEnv::Prod);
        config.api.backend_base_url = "https://example.test/".to_owned();
        assert_eq!(
            config.product_list_url(),
            "https://example.test/app-api/ai/product/list"
        );
    }
}
