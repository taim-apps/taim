//! Process-wide runtime assembly.
//!
//! This crate owns the two resources that must exist exactly once per
//! process and be reachable from every crate, regardless of which
//! executor the caller is running on:
//!
//! * The Tokio runtime [`Handle`], installed by the application binary
//!   at startup.
//! * The [`ApiClient`] used for all yudao-java backend calls, built once
//!   from the deployment profile so the connection pool is shared.
//!
//! ## Why this exists separately from `taim-member`
//!
//! Both resources outlive `taim-member`'s own responsibilities. The
//! handle must be installed by the application binary (`oxideterm-gpui-app`)
//! before any sign-in attempt runs, because a library crate cannot pick a
//! safe place to create a Tokio runtime: doing so would tie the runtime's
//! lifetime to whichever call site happened to touch it first, and on
//! macOS that call site is a GPUI worker thread that must not block.
//!
//! `taim-member` was the first crate in the graph to need either resource,
//! so it used to host them. They do not belong to the sign-in domain:
//! keeping them here stops the next crate that needs a Tokio handle or a
//! backend HTTP client from having to depend on the sign-in crate.
//!
//! ## Ownership
//!
//! This crate never owns the `Runtime` itself. The application binary
//! builds it, leaks it via `Box::leak` (dropping a Tokio `Runtime` panics
//! worker threads that are mid-sleep, which is noisy for a process that
//! runs once and exits once), and hands us a cheap reference-counted
//! [`Handle`]. Everything else in the process borrows from that handle.
//!
//! The [`ApiClient`] here is a single process-wide instance for the same
//! reason a single connection pool is wanted: `handle-api-client` documents
//! that token rotation reads the bearer from `token-store` on every request,
//! so a rotated session never requires rebuilding the client.
//!
//! ## What this crate must not grow into
//!
//! Process-scoped *state* that is not an assembly-time resource — the
//! application proxy policy in `oxideterm-network-proxy`, for example —
//! stays with the crate that owns that domain. This crate holds only what
//! the application binary wires up once before the event loop starts.

use std::sync::OnceLock;

use base_config::ApiProfile;
use handle_api_client::{ApiClient, ApiError, ClientConfig};
use tokio::runtime::Handle;

/// Global Tokio runtime handle, installed once by the application binary
/// and never changed.
///
/// A `Handle` is stored rather than the owning `Runtime` because the
/// application leaks the `Runtime` for the process lifetime; a `Handle` is a
/// cheap reference-counted view that cannot trigger a double drop at exit.
static RUNTIME_HANDLE: OnceLock<Handle> = OnceLock::new();

/// Global API client for the yudao-java backend.
///
/// Built once from the deployment profile so every backend call in the
/// process shares one connection pool. `AuthHeaderMiddleware` reads the
/// bearer token from `token-store` on each request, so a sign-in or sign-out
/// rotates the token without rebuilding this client.
static API_CLIENT: OnceLock<ApiClient> = OnceLock::new();

/// Clone the global Tokio runtime handle.
///
/// Panics if the application binary has not installed a handle yet, which
/// means a caller reached for Tokio-backed work before startup wiring ran.
/// That is a misconfiguration rather than a runtime condition, so failing
/// loudly beats handing back a task that never runs.
pub fn handle() -> Handle {
    RUNTIME_HANDLE
        .get()
        .expect(
            "process-runtime handle not installed. \
             Call `process_runtime::install_handle` during app startup.",
        )
        .clone()
}

/// Install the global Tokio runtime handle.
///
/// Call this once early in `main`, before any code that calls [`spawn`] or
/// [`handle`]. The owning `Runtime` must outlive the process, typically by
/// being leaked in the application binary.
pub fn install_handle(handle: Handle) {
    RUNTIME_HANDLE
        .set(handle)
        .expect("process-runtime handle installed twice");
}

/// Spawn a future onto the global Tokio runtime.
///
/// This is the correct way to run Tokio-backed work (reqwest HTTP calls,
/// `tokio::time::sleep`, etc.) from an executor that does not itself own a
/// Tokio runtime — a GPUI `cx.spawn` callback, for example.
///
/// Panics if the handle has not been installed.
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    handle().spawn(fut)
}

/// Build the process-wide [`ApiClient`] for the given deployment profile.
///
/// Call this once during startup, before any backend call, so every
/// request in the process reuses one connection pool. The client holds no
/// secret material: the bearer token is read from `token-store` per
/// request, which is why rotating the session never rebuilds it.
///
/// Returns the shared client, or the transport error that prevented it from
/// being built. A second call after a successful install returns the same
/// client without rebuilding it.
pub fn install_api_client(profile: &ApiProfile) -> Result<&'static ApiClient, ApiError> {
    if let Some(existing) = API_CLIENT.get() {
        return Ok(existing);
    }
    let client = ApiClient::new(&ClientConfig::from_profile(profile))?;
    // Re-check after the fallible build: two threads racing at startup would
    // otherwise both construct a client and one would be dropped, so the
    // surviving instance is whichever thread installed first.
    Ok(API_CLIENT.get_or_init(|| client))
}

/// The process-wide [`ApiClient`].
///
/// Panics if startup has not installed a client yet, matching [`handle`]'s
/// contract: a missing client means backend calls would have to spin up a
/// fresh pool per request, which is exactly the misuse this crate exists to
/// prevent.
pub fn api_client() -> &'static ApiClient {
    API_CLIENT
        .get()
        .expect(
            "process-runtime API client not installed. \
             Call `process_runtime::install_api_client` during app startup.",
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use base_config::TaimEnv;
    use std::time::Duration;

    #[test]
    fn api_client_carries_the_profile_timeouts() {
        // Guards the same defect class as the removed `build_http_client`
        // tests: a client that ignores the profile's timeouts silently
        // turns deployment configuration into dead config.
        let mut profile = ApiProfile::for_env(TaimEnv::Prod);
        profile.timeout = Duration::from_secs(42);
        profile.connect_timeout = Duration::from_secs(7);

        let client = ApiClient::new(&ClientConfig::from_profile(&profile)).expect("client builds");
        assert_eq!(client.config().timeout, Duration::from_secs(42));
        assert_eq!(client.config().connect_timeout, Duration::from_secs(7));
    }

    #[test]
    fn api_client_routes_the_profile_tenant_into_the_header_middleware() {
        // Same defect class, other field: a client that lost the tenant would
        // sign requests as a different application than the profile was
        // resolved for.
        let mut profile = ApiProfile::for_env(TaimEnv::Local);
        profile.tenant_id = 9999;

        let client = ApiClient::new(&ClientConfig::from_profile(&profile)).expect("client builds");
        assert_eq!(client.config().tenant_id, 9999);
    }

    #[test]
    fn unset_handle_panics_with_the_install_instruction() {
        // The panic message is the only diagnostic a caller gets when
        // startup wiring is missing, so pin the instruction it carries
        // rather than just the fact that it panics.
        let panic = std::panic::catch_unwind(handle).expect_err("handle must panic before install");
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        assert!(
            message.contains("process_runtime::install_handle"),
            "panic message must name the install function, got: {message}"
        );
    }
}