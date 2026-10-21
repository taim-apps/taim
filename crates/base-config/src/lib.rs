//! Per-deployment configuration shared across the Taim crates.
//!
//! This crate owns the question "**which deployment is this binary?**"
//! and nothing else. [`TaimEnv`] is the single source of truth for that
//! answer, resolved once from the `TAIM_ENV` environment variable at
//! startup.
//!
//! Each domain derives its own profile from the same [`TaimEnv`]:
//!
//! * [`ApiProfile`] — backend base URL and tenant id, consumed by
//!   `handle-api-client` on every outbound request.
//! * [`Oauth2Profile`] — Apple-OAuth landing page and web-poll cadence,
//!   consumed by `taim-member`.
//!
//! ## Why a dedicated crate
//!
//! Both profiles are compile-time constants keyed by environment, not
//! runtime tunables. Neither belongs to the transport layer nor to any
//! single business domain, and today the only two consumers are
//! `handle-api-client` and `taim-member`. Putting them in either crate
//! would make the other depend on a domain it does not own — a third
//! domain would have to repeat the `TAIM_ENV` lookup.
//!
//! ## Deliberately absent
//!
//! This crate does **not** read arbitrary environment variables. Every
//! field is pinned at build time; there is no runtime override path.
//! That is deliberate: allowing runtime overrides for the tenant id
//! would mean a hijacked `TAIM_ENV` could silently point an
//! already-authorized session at a different application's backend.

#![deny(unsafe_code)]

mod api;
mod oauth2;

pub use api::ApiProfile;
pub use oauth2::Oauth2Profile;

/// Which deployment this binary talks to.
///
/// Resolved from the `TAIM_ENV` environment variable at startup.
/// Unknown values are rejected so a typo at deploy time fails loudly
/// instead of silently falling back to production.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaimEnv {
    Local,
    Prod,
}

/// Errors raised while resolving [`TaimEnv`] from the process
/// environment.
///
/// Kept narrow because the only failure mode is an unrecognised
/// `TAIM_ENV` value — the profile fields themselves are compile-time
/// constants and cannot fail to resolve.
#[derive(Debug, thiserror::Error)]
pub enum TaimEnvError {
    #[error("TAIM_ENV must be 'local' or 'prod', got {0:?}")]
    UnknownVariant(String),
}

impl TaimEnv {
    /// Parse a `TAIM_ENV` value. Whitespace-trimmed; unknown variants
    /// surface as [`TaimEnvError::UnknownVariant`] so the error
    /// message names the offending input verbatim.
    pub fn parse(raw: &str) -> Result<Self, TaimEnvError> {
        match raw.trim() {
            "local" => Ok(TaimEnv::Local),
            "prod" => Ok(TaimEnv::Prod),
            other => Err(TaimEnvError::UnknownVariant(other.to_owned())),
        }
    }

    /// Read `TAIM_ENV` and resolve. Missing or empty defaults to
    /// `Prod`, because an unconfigured release build is expected to be
    /// the production one and failing closed on the *local* profile
    /// would let a typo downgrade a release to `127.0.0.1`.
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
        // Whitespace around the value is tolerated so a `.env` file
        // with stray spaces does not brick startup.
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
