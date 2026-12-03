use std::sync::OnceLock;

use base_config::ApiProfile;
use handle_api_client::{ApiClient, ApiError, ClientConfig, SharedSessionRenewer};

/// Single instance so every backend call in the process shares one
/// connection pool. `AuthHeaderMiddleware` reads the bearer from
/// `token-store` per request, so token rotation never rebuilds this client.
static API_CLIENT: OnceLock<ApiClient> = OnceLock::new();

/// Process-wide session renewer.
///
/// The renewer lives in `taim-member` (it owns the refresh endpoint and the
/// session domain), but crates that only issue backend requests need to reach
/// it — the managed cloud path uses a bare `reqwest_middleware` client that
/// cannot renew on its own. Holding the handle here keeps that wiring out of
/// every consumer: `taim-member` registers it once at startup, and the
/// request-issuing crates read it.
///
/// `None` until the sign-in domain installs it: a process that never signs in
/// has nothing to renew.
static SESSION_RENEWER: OnceLock<SharedSessionRenewer> = OnceLock::new();

/// Build the process-wide [`ApiClient`] for `profile`. A second call after a
/// successful install returns the same client without rebuilding it.
pub fn install_api_client(profile: &ApiProfile) -> Result<&'static ApiClient, ApiError> {
    if let Some(existing) = API_CLIENT.get() {
        return Ok(existing);
    }
    let client = ApiClient::new(&ClientConfig::from_profile(profile))?;
    // Re-check after the fallible build: racing threads would both construct
    // a client and one would be dropped, so the survivor is whichever
    // thread installed first.
    Ok(API_CLIENT.get_or_init(|| client))
}

/// Panics if startup has not installed a client: a missing client means
/// backend calls would spin up a fresh pool per request, which is exactly
/// the misuse this crate exists to prevent.
pub fn api_client() -> &'static ApiClient {
    API_CLIENT.get().expect(
        "process-runtime API client not installed. \
             Call `process_runtime::install_api_client` during app startup.",
    )
}

/// Register the process-wide session renewer.
///
/// Called once during startup by the sign-in domain, after the renewer that
/// backs it has been built. A second call is ignored: the first registration
/// wins, so the renewer a request path sees never changes underneath it.
pub fn install_session_renewer(renewer: SharedSessionRenewer) {
    let _ = SESSION_RENEWER.set(renewer);
}

/// The process-wide session renewer, if one has been installed.
///
/// `None` means the process has no renewer — either it never signed in, or
/// startup has not reached the registration yet. Callers treat that as
/// "cannot renew", not as "must fail": a request issued before sign-in is
/// legitimately anonymous.
pub fn session_renewer() -> Option<&'static SharedSessionRenewer> {
    SESSION_RENEWER.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base_config::TaimEnv;
    use std::time::Duration;

    #[test]
    fn api_client_carries_the_profile_timeouts() {
        // A client that ignores profile timeouts silently turns deployment
        // config into dead config; this defect class previously lived in a
        // since-removed `build_http_client`.
        let mut profile = ApiProfile::for_env(TaimEnv::Prod);
        profile.timeout = Duration::from_secs(42);
        profile.connect_timeout = Duration::from_secs(7);

        let client = ApiClient::new(&ClientConfig::from_profile(&profile)).expect("client builds");
        assert_eq!(client.config().timeout, Duration::from_secs(42));
        assert_eq!(client.config().connect_timeout, Duration::from_secs(7));
    }

    #[test]
    fn api_client_routes_the_profile_tenant_into_the_header_middleware() {
        // Same defect class: a client that lost the tenant would sign
        // requests as a different application than the profile was resolved
        // for.
        let mut profile = ApiProfile::for_env(TaimEnv::Local);
        profile.tenant_id = 9999;

        let client = ApiClient::new(&ClientConfig::from_profile(&profile)).expect("client builds");
        assert_eq!(client.config().tenant_id, 9999);
    }
}
