#![deny(unsafe_code)]

mod api;
mod oauth2;

pub use api::ApiProfile;
pub use oauth2::Oauth2Profile;

/// Which deployment this binary talks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaimEnv {
    Local,
    Prod,
}

#[derive(Debug, thiserror::Error)]
pub enum TaimEnvError {
    #[error("TAIM_ENV must be 'local' or 'prod', got {0:?}")]
    UnknownVariant(String),
}

impl TaimEnv {
    pub fn parse(raw: &str) -> Result<Self, TaimEnvError> {
        match raw.trim() {
            "local" => Ok(TaimEnv::Local),
            "prod" => Ok(TaimEnv::Prod),
            other => Err(TaimEnvError::UnknownVariant(other.to_owned())),
        }
    }

    /// An unset `TAIM_ENV` resolves to Prod: defaulting to Local would let a typo
    /// downgrade a release build to `127.0.0.1`.
    pub fn from_env() -> Result<Self, TaimEnvError> {
        match std::env::var("TAIM_ENV") {
            Err(_) => Ok(TaimEnv::Prod),
            Ok(raw) => Self::parse(&raw),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_local_and_prod() {
        assert_eq!(TaimEnv::parse("local").unwrap(), TaimEnv::Local);
        assert_eq!(TaimEnv::parse("prod").unwrap(), TaimEnv::Prod);
        assert_eq!(TaimEnv::parse("  prod  ").unwrap(), TaimEnv::Prod);
    }

    #[test]
    fn parse_rejects_unknown_variant_with_message_naming_the_input() {
        let err = TaimEnv::parse("staging").unwrap_err();
        match err {
            TaimEnvError::UnknownVariant(value) => {
                assert_eq!(
                    value, "staging",
                    "error must carry the offending value verbatim so an \
                     operator can spot the typo in their deploy config"
                );
            }
        }
    }
}