//! Typed error mapping for the yudao-java API surface.
//!
//! The mapping is split into two phases so each one stays small and testable:
//!
//! 1. [`map_http_status`] classifies transport-level outcomes (network, 5xx,
//!    malformed 4xx/5xx body) into the [`ApiError::Transport`] variant.
//! 2. [`map_envelope`] classifies the `(code, msg)` pair returned inside the
//!    `{code, data, msg}` envelope into the typed business variants.
//!
//! The split matters because a 200 response with a non-zero `code` is how
//! yudao-java reports business errors, and a 4xx response with no envelope is
//! a transport error in yudao-java regardless of `code`. Folding both into
//! one `match` makes it impossible to tell which side is the source of the
//! failure.

use serde::de::DeserializeOwned;
use thiserror::Error;
use tracing::warn;

use crate::envelope::{Envelope, EnvelopeError};

/// Convenience alias used throughout this crate.
pub type ApiResult<T> = Result<T, ApiError>;

/// All error categories the yudao-java HTTP/JSON surface can produce.
///
/// The variants are split by *what the caller can decide* rather than by
/// *which endpoint raised them*, mirroring the convention used elsewhere in
/// the codebase.
#[derive(Debug, Error)]
pub enum ApiError {
    /// The user-visible Apple `identityToken` was rejected by Apple's own
    /// validation chain (signature, claims, email_verified). The caller
    /// must drop the token and re-authorize the user; a retry with the
    /// same token will keep failing.
    #[error("Apple identityToken rejected by backend (code {code})")]
    IdentityTokenRejected { code: i32 },

    /// A business-level rejection with an arbitrary `code`. The caller can
    /// render the code, but the `msg` is preserved in logs only and never
    /// surfaced to the GUI verbatim.
    #[error("Backend rejected the request (code {code})")]
    BackendRejected { code: i32 },

    /// A transport-level error. The original error is attached for
    /// server-side logging; the user-facing layer must not let the
    /// `source`'s `Display` escape.
    #[error("Transport failed at {context}: {source}")]
    Transport {
        context: String,
        #[source]
        source: anyhow::Error,
    },

    /// The server returned a JSON envelope whose shape was unexpected.
    /// This is distinct from [`ApiError::Transport`] so an operator can
    /// tell the two apart.
    #[error("Envelope parse failed at {context}")]
    EnvelopeParse {
        context: String,
        #[source]
        source: serde_json::Error,
    },
}

/// HTTP status code → transport classification for responses that did
/// not carry a parseable envelope.
pub fn map_http_status(status: u16, context: impl Into<String>) -> ApiError {
    let context = context.into();
    ApiError::Transport {
        context: context.clone(),
        source: anyhow::anyhow!("HTTP {}: {}", status, context),
    }
}

/// Build an [`ApiError`] from a `(code, msg)` pair.
///
/// The `msg` is sent through `tracing::warn!` for operator-side debugging
/// and deliberately NOT stored on [`ApiError`]. Sensitive data may travel
/// in `msg` and the GUI must never render it verbatim.
pub fn map_envelope(http_status: u16, code: i32, msg: Option<&str>, context: &str) -> ApiError {
    // Apple-side validation codes documented in
    // `taim-doc/鉴权和用户数据加密/...` §3.4.4. Anything else surfaces as
    // a generic backend rejection. We deliberately enumerate the three
    // values rather than a range so a future fourth code (e.g. 10013)
    // does not silently flip onto the identity-token path.
    #[allow(clippy::manual_range_patterns)]
    if matches!(code, 10010 | 10011 | 10012) {
        return ApiError::IdentityTokenRejected { code };
    }

    if code == 0 {
        // Defensive: callers are expected to only invoke `map_envelope`
        // for code != 0. Logged for the operator; we still map the
        // request to a typed error so the GUI gets a value it can render.
        warn!(
            http_status,
            code, context, "map_envelope called with code == 0; expected non-zero"
        );
    }

    if let Some(msg) = msg {
        // Send the server message to the operator log only. The GUI must
        // not display this; localization is the host application's job.
        warn!(
            http_status,
            code,
            msg = %msg,
            context,
            "Backend returned a rejected envelope"
        );
    } else {
        warn!(
            http_status,
            code,
            context,
            "Backend returned a rejected envelope (no message)"
        );
    }

    ApiError::BackendRejected { code }
}

/// Parse a JSON body into an [`Envelope`] and classify any business error
/// it carries. On `code == 0`, returns the inner `data`.
///
/// This is the single integration point: every call site that speaks to a
/// yudao endpoint should funnel through this function so the
/// (`HTTP status`, `envelope.code`) mapping stays consistent.
pub fn decode<T: DeserializeOwned>(
    http_status: u16,
    body: &str,
    context: impl Into<String>,
) -> ApiResult<T> {
    let context = context.into();
    let envelope: Envelope<T> = match Envelope::from_json_str(body, &context) {
        Ok(env) => env,
        Err(EnvelopeError::InvalidShape { source, .. })
        | Err(EnvelopeError::MalformedJson { source, .. }) => {
            return Err(ApiError::EnvelopeParse { context, source });
        }
    };

    if envelope.code != 0 {
        return Err(map_envelope(
            http_status,
            envelope.code,
            envelope.msg.as_deref(),
            &context,
        ));
    }

    envelope
        .data
        .ok_or_else(|| ApiError::EnvelopeParse {
            context: context.clone(),
            source: serde_json::from_str::<()>("\"missing data\"").unwrap_err(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_token_codes_map_to_rejected_variant() {
        for code in [10010, 10011, 10012] {
            let err = map_envelope(401, code, Some("bad token"), "post_oauth_callback");
            assert!(matches!(err, ApiError::IdentityTokenRejected { code: c } if c == code));
        }
    }

    #[test]
    fn unknown_code_with_200_maps_to_backend_rejected() {
        let err = map_envelope(200, 9_999, Some("user not found"), "post_oauth_callback");
        assert!(matches!(
            err,
            ApiError::BackendRejected { code: 9_999 }
        ));
    }

    #[test]
    fn http_5xx_maps_to_transport() {
        let err = map_http_status(503, "post_oauth_callback");
        assert!(matches!(err, ApiError::Transport { .. }));
    }

    #[test]
    fn decode_surfaces_business_code() {
        let raw = r#"{"code":10010,"data":null,"msg":"invalid signature"}"#;
        let err: ApiResult<serde_json::Value> = decode(401, raw, "post_oauth_callback");
        assert!(matches!(
            err.unwrap_err(),
            ApiError::IdentityTokenRejected { code: 10010 }
        ));
    }

    #[test]
    fn decode_returns_data_on_success() {
        let raw = r#"{"code":0,"data":{"ok":true},"msg":null,"success":true}"#;
        let v: serde_json::Value = decode(200, raw, "test").unwrap();
        assert_eq!(v, serde_json::json!({"ok": true}));
    }

    #[test]
    fn decode_returns_envelope_parse_on_zero_code_no_data() {
        let raw = r#"{"code":0,"data":null,"msg":null,"success":true}"#;
        let err: ApiResult<serde_json::Value> = decode(200, raw, "test");
        assert!(matches!(err.unwrap_err(), ApiError::EnvelopeParse { .. }));
    }
}
