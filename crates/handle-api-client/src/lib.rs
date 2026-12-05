//! Outbound HTTP/JSON client for the yudao-java backend.
//!
//! Owns the yudao response envelope, the typed `(HTTP status, envelope.code)`
//! error mapping, and a `reqwest` client with `tenant-id` / `X-App-Version` /
//! `Authorization` header middleware. The bearer token is never held on the
//! client; it lives in `token-store` and `AuthHeaderMiddleware` reads it per
//! request.
//!
//! Error surfacing (toast, dialog, inline label, log entry) is the caller's
//! responsibility so this crate stays free of UI / i18n knowledge.

#![deny(unsafe_code)]

pub mod client;
pub mod envelope;
pub mod error;
pub mod renew;
pub mod renew_middleware;

pub use client::{ApiClient, AppVersionHeaderMiddleware, ClientConfig, OmitAuthorization};
pub use envelope::{Envelope, EnvelopeError};
pub use error::{ApiError, ApiResult, decode, map_envelope, map_http_status};
pub use renew::{RenewError, RenewalRetryable, SessionRenewer, SharedSessionRenewer};
pub use renew_middleware::SessionRenewMiddleware;
