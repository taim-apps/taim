//! Typed error mapping for the yudao-java API surface.

use serde::de::DeserializeOwned;
use thiserror::Error;
use tracing::warn;

use crate::envelope::{Envelope, EnvelopeError};

pub type ApiResult<T> = Result<T, ApiError>;

/// Variants are split by *what the caller can decide* rather than by *which
/// endpoint raised them*.
#[derive(Debug, Error)]
pub enum ApiError {
    /// Retry with the same token will keep failing; the caller must re-authorize.
    #[error("Apple identityToken rejected by backend (code {code})")]
    IdentityTokenRejected { code: i32 },

    #[error("Backend rejected the request (code {code})")]
    BackendRejected { code: i32 },

    #[error("Transport failed at {context}: {source}")]
    Transport {
        context: String,
        #[source]
        source: anyhow::Error,
    },

    #[error("Envelope parse failed at {context}")]
    EnvelopeParse {
        context: String,
        #[source]
        source: serde_json::Error,
    },
}

/// HTTP status code → transport classification for responses that did not carry a
/// parseable envelope.
pub fn map_http_status(status: u16, context: impl Into<String>) -> ApiError {
    let context = context.into();
    ApiError::Transport {
        context: context.clone(),
        source: anyhow::anyhow!("HTTP {}: {}", status, context),
    }
}

/// The `msg` is sent through `tracing::warn!` for operator-side debugging and
/// deliberately NOT stored on [`ApiError`]: sensitive data may travel in it and
/// the GUI must never render it verbatim.
pub fn map_envelope(http_status: u16, code: i32, msg: Option<&str>, context: &str) -> ApiError {
    // Apple-side validation codes. Enumerated rather than a range so a future
    // fourth code does not silently flip onto the identity-token path.
    #[allow(clippy::manual_range_patterns)]
    if matches!(code, 10010 | 10011 | 10012) {
        return ApiError::IdentityTokenRejected { code };
    }

    if code == 0 {
        warn!(
            http_status,
            code, context, "map_envelope called with code == 0; expected non-zero"
        );
    }

    if let Some(msg) = msg {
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

/// The single integration point every yudao call site should funnel through, so
/// the (`HTTP status`, `envelope.code`) mapping stays consistent.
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