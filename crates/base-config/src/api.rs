//! Transport-layer profile: which backend, and as which tenant.

use std::time::Duration;

use crate::TaimEnv;

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiProfile {
    pub backend_base_url: String,
    pub tenant_id: u64,
    pub timeout: Duration,
    pub connect_timeout: Duration,
}

struct ApiProfileDefaults {
    backend_base_url: &'static str,
    tenant_id: u64,
}

const PROFILE_DEFAULTS: &[(TaimEnv, ApiProfileDefaults)] = &[
    (
        TaimEnv::Local,
        ApiProfileDefaults {
            backend_base_url: "https://app-api.betop.vip",
            tenant_id: 162,
        },
    ),
    (
        TaimEnv::Prod,
        ApiProfileDefaults {
            backend_base_url: "https://app-api.betop.vip",
            tenant_id: 162,
        },
    ),
];

impl ApiProfile {
    /// Total lookup: every `TaimEnv` variant has a row in this compile-time
    /// table, so the `expect` can only fire if a variant was added without one.
    pub fn for_env(env: TaimEnv) -> Self {
        let defaults = PROFILE_DEFAULTS
            .iter()
            .find(|(variant, _)| *variant == env)
            .map(|(_, defaults)| defaults)
            .expect("PROFILE_DEFAULTS is missing a row for this TaimEnv variant");
        Self {
            backend_base_url: defaults.backend_base_url.to_owned(),
            tenant_id: defaults.tenant_id,
            timeout: DEFAULT_REQUEST_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_profile_targets_local_backend_and_tenant_162() {
        let profile = ApiProfile::for_env(TaimEnv::Local);
        assert_eq!(profile.backend_base_url, "http://127.0.0.1:48080");
        assert_eq!(profile.tenant_id, 162);
    }

    #[test]
    fn prod_profile_targets_prod_backend() {
        let profile = ApiProfile::for_env(TaimEnv::Prod);
        assert_eq!(profile.backend_base_url, "https://app-api.betop.vip");
        assert_eq!(profile.tenant_id, 162);
    }

    #[test]
    fn local_and_prod_hit_different_backends() {
        // A copy-paste pointing both environments at one host would let local
        // testing mutate production data.
        assert_ne!(
            ApiProfile::for_env(TaimEnv::Local).backend_base_url,
            ApiProfile::for_env(TaimEnv::Prod).backend_base_url,
        );
    }

    #[test]
    fn both_environments_pin_the_same_tenant() {
        // Local and Prod deliberately share tenant 162 today.
        assert_eq!(
            ApiProfile::for_env(TaimEnv::Local).tenant_id,
            ApiProfile::for_env(TaimEnv::Prod).tenant_id,
        );
    }

    #[test]
    fn timeouts_are_uniform_across_environments() {
        let local = ApiProfile::for_env(TaimEnv::Local);
        let prod = ApiProfile::for_env(TaimEnv::Prod);
        assert_eq!(local.timeout, Duration::from_secs(15));
        assert_eq!(local.connect_timeout, Duration::from_secs(5));
        assert_eq!(local.timeout, prod.timeout);
        assert_eq!(local.connect_timeout, prod.connect_timeout);
    }
}