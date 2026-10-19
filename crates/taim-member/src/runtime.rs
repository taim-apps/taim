//! Shared Tokio runtime handle for HTTP-using crates.
//!
//! This module is kept in `taim-member` because `taim-member` is the first
//! crate in the dependency graph that needs Tokio (for reqwest / tokio time).
//! The application binary (`oxideterm-gpui-app`) initializes the handle at
//! startup via [`set_global_handle`], before any sign-in attempt runs.
//! Subsequent callers from any executor (GPUI scheduler, background threads,
//! etc.) use [`spawn`] or [`taim_runtime`] to dispatch Tokio-backed work
//! without needing a Tokio runtime of their own.
//!
//! ## Why not init from `taim-member`
//!
//! `taim-member` is a library crate; it cannot call `tokio::runtime::Builder`
//! from a `fn` because that would create a runtime whose lifetime is tied to
//! the first call site — potentially a `cx.spawn` future on a GPUI worker
//! thread that is not safe to block. By letting the application own the
//! initialization, the runtime is created on the main thread before the
//! application event loop starts, which is the correct placement.

use std::sync::OnceLock;
use tokio::runtime::Handle;

/// Lazily-set global Tokio runtime handle. Set once by the application binary
/// in `runtime::init` and never changed.
///
/// We store a `Handle` rather than the owning `Runtime` for two reasons:
///
/// 1. The runtime is intentionally leaked by the application (`Box::leak`), so
///    the owning `Runtime` itself is never dropped after `set_global_handle`
///    runs. A `Handle` is a cheap reference-counted view of the runtime; it
///    does not need to own the runtime, so we can store a clone here without
///    risking a double-drop at process exit.
/// 2. `Handle::current()` is a cheap thread-local lookup once the handle has
///    been installed via `Handle::enter()`; `tokio::task::spawn` then uses
///    that handle to schedule work on the runtime's worker threads.
pub(crate) static TAIM_RUNTIME: OnceLock<Handle> = OnceLock::new();

/// Clone the global Tokio runtime handle.
///
/// Panics if called before [`set_global_handle`] has run (i.e. before the app
/// event loop starts). This is intentional: a missing runtime is a
/// misconfiguration that should be caught at startup, not silently ignored.
pub(crate) fn taim_runtime() -> Handle {
    TAIM_RUNTIME
        .get()
        .expect(
            "taim-runtime not initialized. \
        Call `taim_member::runtime::set_global_handle` during app startup.",
        )
        .clone()
}

/// Set the global Tokio runtime handle.
///
/// Call this **once** early in `main`, before any code that calls
/// [`spawn`] or [`taim_runtime`]. The owning `Runtime` lives for the process
/// lifetime (typically kept alive by `Box::leak` in the application binary).
pub fn set_global_handle(handle: Handle) {
    TAIM_RUNTIME.set(handle).expect("taim-runtime handle set twice");
}

/// Spawn a future onto the global Tokio runtime.
///
/// This is the correct way to run a Tokio-backed future (reqwest HTTP calls,
/// `tokio::time::sleep`, etc.) from any executor that does not itself own a
/// Tokio runtime — for example, from a GPUI `cx.spawn` callback.
///
/// Panics if the global runtime has not been initialized.
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    taim_runtime().spawn(fut)
}
