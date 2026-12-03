//! Process-wide runtime assembly.
//!
//! Owns the two resources the application binary wires up once, before the
//! event loop starts: a Tokio [`Handle`](tokio_runtime) and a backend
//! [`ApiClient`](api_client) pool.
//!
//! They live here rather than in `taim-member` because neither belongs to the
//! sign-in domain, and the next crate needing a Tokio handle or a backend
//! client should not have to depend on the sign-in crate to get one.
//!
//! This crate never owns the `Runtime`; the binary leaks it and hands us a
//! refcounted handle. It must not grow into a home for process-scoped *state*
//! such as the proxy policy in `taim-network-proxy` — that belongs to
//! the crate owning that domain.

mod api_client;
mod tokio_runtime;

pub use api_client::{
    api_client, install_api_client, install_session_renewer, session_renewer,
};
pub use tokio_runtime::{handle, install_handle, spawn};
