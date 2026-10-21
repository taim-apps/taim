//! Transport-layer profile: which backend, and as which tenant.

use std::time::Duration;

use crate::TaimEnv;

/// Connect-only timeout applied when no per-profile override exists.
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Backend identity shared by every crate that talks to yudao-java.
///
/// [`handle_api_client::ApiClient`] consumes this to build its
/// `tenant-id` header middleware and to resolve relative endpoint
/// paths, so the base URL and tenant id are process-wide constants:
/// switching tenant requires a different binary build. See
/// `taim-doc/鉴权和用户数据加密/rust-api-token/rust-api-token.md` for
/// why the tenant id is pinned at build time rather than read from a
/// config file at runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiProfile {
    /// Backend root, e.g. `https://app-api.betop.vip`. Always written
    /// without a trailing slash.
    pub backend_base_url: String,
    /// Tenant id routed into the `tenant-id` header on every request.
    pub tenant_id: u64,
    /// Total request timeout.
    pub timeout: Duration,
    /// Connect-only timeout.
    pub connect_timeout: Duration,
}

struct ApiProfileDefaults {
    backend_base_url: &'static str,
    tenant_id: u64,
}

/// Compile-time profile table. Only fields that actually differ between
/// environments live here; the timeouts are uniform so they stay on the
/// type.
const PROFILE_DEFAULTS: &[(TaimEnv, ApiProfileDefaults)] = &[
    (
        TaimEnv::Local,
        ApiProfileDefaults {
            backend_base_url: "http://127.0.0.1:48080",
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
    /// Resolve the transport profile for a deployment.
    ///
    /// Lookup is total: every `TaimEnv` variant has a row and the table
    /// is a compile-time constant, so the `expect` below can only fire
    /// if a maintainer adds a variant without a row.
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
        // Guards against a copy-paste that silently points both
        // environments at the same host — which would make local
        // testing mutate production data.
        assert_ne!(
            ApiProfile::for_env(TaimEnv::Local).backend_base_url,
            ApiProfile::for_env(TaimEnv::Prod).backend_base_url,
        );
    }

    #[test]
    fn both_environments_pin_the_same_tenant() {
        // If a staging tenant ever diverges from prod this becomes a
        // three-way comparison; keeping it explicit documents that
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
