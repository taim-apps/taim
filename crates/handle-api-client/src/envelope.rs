//! Generic yudao `CommonResult<T>` envelope.

use serde::de::DeserializeOwned;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EnvelopeError {
    #[error("backend response was not valid JSON: {context}")]
    MalformedJson {
        context: String,
        #[source]
        source: serde_json::Error,
    },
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
    pub code: i32,
    pub data: Option<T>,
    /// Never trust this for user-visible rendering — route it through `tracing`
    /// and let the host application decide how to localize it.
    pub msg: Option<String>,
    /// Some endpoints omit `success`, so it is optional for old / partial
    /// deployments.
    #[serde(default)]
    pub success: Option<bool>,
}

impl<T> Envelope<T> {
    pub fn inner(&self) -> &Envelope<T> {
        self
    }
}

impl<T: DeserializeOwned> Envelope<T> {
    /// Pure deserializer: the caller does the `code` check in the typed
    /// [`crate::error::ApiError`] mapping.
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
        let raw = r#"{"code":1004003010,"msg":"invalid token"}"#;
        let env: Envelope<Payload> = Envelope::from_json_str(raw, "test").unwrap();
        assert_eq!(env.code, 1_004_003_010);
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
        // `serde_json` reports malformed JSON as a parse error, which lands in
        // InvalidShape because the shape check goes through the same path.
        assert!(matches!(
            err,
            EnvelopeError::InvalidShape { .. } | EnvelopeError::MalformedJson { .. }
        ));
    }
}