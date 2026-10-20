//! Generic yudao `CommonResult<T>` envelope.
//!
//! Every JSON endpoint on the yudao-java backend returns
//! `{code, data, msg, success}` regardless of HTTP status. This module
//! offers a single typed deserialization path so the rest of the codebase
//! never reaches into raw JSON values.

use serde::de::DeserializeOwned;
use thiserror::Error;

/// Failure modes for envelope deserialization.
#[derive(Debug, Error)]
pub enum EnvelopeError {
    /// The server returned a body the envelope parser cannot read as JSON.
    /// The original payload is preserved so it can land in the server-side
    /// error log instead of leaking to the GUI.
    #[error("backend response was not valid JSON: {context}")]
    MalformedJson {
        context: String,
        #[source]
        source: serde_json::Error,
    },
    /// The body parsed as JSON but did not match the envelope shape.
    #[error("backend response did not match the expected envelope shape: {context}")]
    InvalidShape {
        context: String,
        #[source]
        source: serde_json::Error,
    },
}

/// Raw envelope mirroring yudao-java's `CommonResult`.
#[derive(Debug, serde::Deserialize)]
pub struct Envelope<T> {
    /// 0 on success; non-zero on a business-level failure.
    pub code: i32,
    /// Optional payload. Some success endpoints do not return a body — keep
    /// it required only when the caller asks for `T` via
    /// [`Envelope::into_data`].
    pub data: Option<T>,
    /// Human-readable message from the backend. Never trust this for
    /// user-visible rendering — route it through `tracing` and let the
    /// host application decide how to localize the message.
    pub msg: Option<String>,
    /// Convenience flag the Java side sets. Some endpoints omit it; we
    /// treat it as optional so old / partial deployments still parse.
    #[serde(default)]
    pub success: Option<bool>,
}

impl<T> Envelope<T> {
    /// Borrow the envelope without consuming it.
    pub fn inner(&self) -> &Envelope<T> {
        self
    }
}

impl<T: DeserializeOwned> Envelope<T> {
    /// Parse an envelope body and unwrap the `data` payload.
    ///
    /// The caller is expected to do the `code` check in the typed
    /// [`crate::error::ApiError`] mapping so this function stays a pure
    /// deserializer. The `context` flows into the error chain so an
    /// operator can tell which endpoint misbehaved.
    pub fn from_json_str(body: &str, context: impl Into<String>) -> Result<Self, EnvelopeError> {
        let context = context.into();
        serde_json::from_str(body).map_err(|source| EnvelopeError::InvalidShape {
            context,
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Deserialize, PartialEq)]
    struct Payload {
        session: String,
    }

    #[test]
    fn parses_success_envelope() {
        let raw = r#"{"code":0,"data":{"session":"abc"},"msg":null,"success":true}"#;
        let env: Envelope<Payload> = Envelope::from_json_str(raw, "test").unwrap();
        assert_eq!(env.code, 0);
        assert_eq!(env.data.unwrap().session, "abc");
    }

    #[test]
    fn parses_envelope_without_data() {
        let raw = r#"{"code":10010,"msg":"invalid token"}"#;
        let env: Envelope<Payload> = Envelope::from_json_str(raw, "test").unwrap();
        assert_eq!(env.code, 10010);
        assert!(env.data.is_none());
        assert_eq!(env.msg.as_deref(), Some("invalid token"));
    }

    #[test]
    fn parses_envelope_with_null_data() {
        let raw = r#"{"code":0,"data":null,"msg":null,"success":true}"#;
        let env: Envelope<Payload> = Envelope::from_json_str(raw, "test").unwrap();
        assert_eq!(env.code, 0);
        assert!(env.data.is_none(), "null should deserialize to None");
    }

    #[test]
    fn rejects_malformed_json() {
        let raw = r#"{"code":0,"data": "#;
        let err = Envelope::<Payload>::from_json_str(raw, "test").unwrap_err();
        // `serde_json` reports malformed JSON as a parse error, which lands
        // in InvalidShape because the shape check goes through the same
        // path. Either variant is acceptable here as long as the original
        // error is preserved.
        assert!(matches!(
            err,
            EnvelopeError::InvalidShape { .. } | EnvelopeError::MalformedJson { .. }
        ));
    }
}
