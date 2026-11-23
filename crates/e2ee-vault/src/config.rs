//! 加密列端点的 URL 构造。
//!
//! 自持配置是硬要求:`e2ee-vault` 不依赖 `taim-member`,故不能从
//! `TaimMemberConfig` 派生 URL。它只依赖 `base-config` 的部署档位
//! ([`base_config::ApiProfile`]),那一份本来就与会员登录无关。

use base_config::ApiProfile;

/// 加密列端点的 URL 构造器。
///
/// 只持有部署档位,不持有会员登录配置:端点 URL 的唯一变量是后端地址与
/// 租户,后者由 `handle-api-client` 的中间件统一附加,不进 URL。
#[derive(Clone, Debug)]
pub struct VaultConfig {
    profile: ApiProfile,
}

impl VaultConfig {
    pub fn new(profile: ApiProfile) -> Self {
        Self { profile }
    }

    /// `GET /app-api/member/auth/vault-status`.
    ///
    /// 状态查询属于鉴权域(`/member/auth/**`),与加密列域(`/member/vault/**`)
    /// 分开,因为它的调用时机(每次启动问一次)与语义都不同。
    pub fn vault_status_url(&self) -> String {
        format!(
            "{}/app-api/member/auth/vault-status",
            self.profile.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET|PUT /app-api/member/vault/credentials`.
    pub fn vault_credentials_url(&self) -> String {
        format!(
            "{}/app-api/member/vault/credentials",
            self.profile.backend_base_url.trim_end_matches('/')
        )
    }

    /// `GET /app-api/member/vault/records`.
    pub fn vault_records_url(&self) -> String {
        format!(
            "{}/app-api/member/vault/records",
            self.profile.backend_base_url.trim_end_matches('/')
        )
    }

    /// `PUT|DELETE /app-api/member/vault/records/{recordId}`.
    ///
    /// `record_id` 会做百分号编码:客户端当前生成的 UUID v4 base64url 只含
    /// `A-Za-z0-9-_`,直接拼接也是安全的,但规则一旦变化就会出现路径注入。
    pub fn vault_record_url(&self, record_id: &str) -> String {
        format!(
            "{}/app-api/member/vault/records/{}",
            self.profile.backend_base_url.trim_end_matches('/'),
            encode_record_id(record_id)
        )
    }
}

/// 编码 URL 路径段里的非保留字符。
///
/// 用工作区已有的 `percent-encoding`,不自己实现字节级转义:后者需要自己维护
/// unreserved 字符集,漏一个字符就是一处静默的路径注入。
///
/// 路径段里需要转义的是路径分隔符 `/` 与分隔查询串的 `?`,以及非 ASCII 字节。
/// `percent-encoding` 的 `NON_ALPHANUMERIC` 会连 `-` `_` `.` `~` 一起转义,
/// 过于激进(会让 `record_id` 变得不可读),故按需组装字符集。
fn encode_record_id(record_id: &str) -> String {
    const PATH_SEGMENT: percent_encoding::AsciiSet = percent_encoding::CONTROLS
        .add(b' ')
        .add(b'/')
        .add(b'?')
        .add(b'#')
        .add(b'%');
    percent_encoding::utf8_percent_encode(record_id, &PATH_SEGMENT).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base_config::TaimEnv;

    fn config() -> VaultConfig {
        VaultConfig::new(ApiProfile::for_env(TaimEnv::Prod))
    }

    #[test]
    fn vault_urls_carry_the_app_api_prefix() {
        // 缺 `/app-api` 前缀时 nginx 会把请求路由进 admin-api 拦截器链,
        // 那条链会拒绝它——这是真实踩过的坑,故固化成断言。
        let cfg = config();
        assert_eq!(
            cfg.vault_status_url(),
            "https://app-api.betop.vip/app-api/member/auth/vault-status"
        );
        assert_eq!(
            cfg.vault_credentials_url(),
            "https://app-api.betop.vip/app-api/member/vault/credentials"
        );
        assert_eq!(
            cfg.vault_records_url(),
            "https://app-api.betop.vip/app-api/member/vault/records"
        );
    }

    #[test]
    fn vault_record_url_escapes_path_separators_in_the_record_id() {
        let cfg = config();
        assert_eq!(
            cfg.vault_record_url("a/b"),
            "https://app-api.betop.vip/app-api/member/vault/records/a%2Fb"
        );
        assert_eq!(
            cfg.vault_record_url("x?y=1"),
            "https://app-api.betop.vip/app-api/member/vault/records/x%3Fy=1"
        );
    }

    #[test]
    fn vault_record_url_keeps_unreserved_characters_readable() {
        let cfg = config();
        assert_eq!(
            cfg.vault_record_url("0YhE1sP3rQ8vX2zA-b_c"),
            "https://app-api.betop.vip/app-api/member/vault/records/0YhE1sP3rQ8vX2zA-b_c"
        );
    }

    #[test]
    fn trailing_slashes_in_the_base_url_do_not_double_up() {
        let mut profile = ApiProfile::for_env(TaimEnv::Prod);
        profile.backend_base_url = "https://example.test/".to_string();
        let cfg = VaultConfig::new(profile);
        assert_eq!(
            cfg.vault_status_url(),
            "https://example.test/app-api/member/auth/vault-status"
        );
    }
}
