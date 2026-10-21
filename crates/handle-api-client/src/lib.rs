//! Outbound HTTP/JSON client for the yudao-java backend.
//!
//! The crate owns three responsibilities and nothing more:
//!
//! * [`envelope`] — the `{code, data, msg, success}` envelope that yudao
//!   returns on every JSON endpoint.
//! * [`error`] — a typed mapping from `(HTTP status, envelope.code)` to
//!   variants the caller can match on.
//! * [`client`] — a `reqwest`-based client with a `tenant-id` header
//!   middleware and tracing instrumentation.
//!
//! The bearer token never sits on the client — it lives in
//! `token-store`, and `AuthHeaderMiddleware` reads it on every request.
//! See `taim-doc/鉴权和用户数据加密/rust-api-token/rust-api-token.md` for the
//! full justification.
//!
//! The crate deliberately stops at the typed-error boundary. How a caller
//! surfaces each error variant (toast, dialog, inline label, log entry) is
//! the caller's responsibility — it lives outside this crate so that the
//! HTTP layer stays free of UI / i18n knowledge and so that the same
//! typed error can drive both a desktop GUI and a future headless CLI.

#![deny(unsafe_code)]

pub mod client;
pub mod envelope;
pub mod error;

pub use client::{ApiClient, ClientConfig};
pub use envelope::{Envelope, EnvelopeError};
pub use error::{ApiError, ApiResult, decode, map_envelope, map_http_status};
