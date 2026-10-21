//! Apple-OAuth profile: landing page host and web-poll cadence.

use std::time::Duration;

use crate::TaimEnv;

/// OAuth2 / Apple sign-in settings for the SPA bridge flow.
///
/// Lives next to [`crate::ApiProfile`] rather than inside `taim-member`
/// so every per-environment domain profile has the same shape and
/// resolution rule; `taim-member` is the only consumer today but the
/// next domain to need a `TaimEnv`-keyed profile should follow the
/// same pattern instead of inventing a second one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Oauth2Profile {
    /// Browser-facing landing page that starts the bridge flow.
    /// Always `https://` — the login id rides on the query string.
    pub landing_page_url: String,
    /// How long to keep polling `/apple/login-status` before giving up.
    pub web_poll_timeout: Duration,
    /// Interval between successive `/apple/login-status` polls.
    pub web_poll_interval: Duration,
}

struct Oauth2ProfileDefaults {
    landing_page_url: &'static str,
    web_poll_timeout_secs: u64,
    web_poll_interval_ms: u64,
}

const PROFILE_DEFAULTS: &[(TaimEnv, Oauth2ProfileDefaults)] = &[
    (
        TaimEnv::Local,
        Oauth2ProfileDefaults {
            landing_page_url: "https://taim-apple-sign.shiningapps.top",
            web_poll_timeout_secs: 120,
            web_poll_interval_ms: 1000,
        },
    ),
    (
        TaimEnv::Prod,
        Oauth2ProfileDefaults {
            landing_page_url: "https://taim-apple-sign.shiningapps.top",
            web_poll_timeout_secs: 120,
            web_poll_interval_ms: 1000,
        },
    ),
];

impl Oauth2Profile {
    /// Resolve the Apple-OAuth profile for a deployment.
    pub fn for_env(env: TaimEnv) -> Self {
        let defaults = PROFILE_DEFAULTS
            .iter()
            .find(|(variant, _)| *variant == env)
            .map(|(_, defaults)| defaults)
            .expect("PROFILE_DEFAULTS is missing a row for this TaimEnv variant");
        Self {
            landing_page_url: defaults.landing_page_url.to_owned(),
            web_poll_timeout: Duration::from_secs(defaults.web_poll_timeout_secs),
            web_poll_interval: Duration::from_millis(defaults.web_poll_interval_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prod_profile_uses_https_landing_page_and_one_second_polls() {
        let profile = Oauth2Profile::for_env(TaimEnv::Prod);
        assert_eq!(
            profile.landing_page_url,
            "https://taim-apple-sign.shiningapps.top"
        );
        assert_eq!(profile.web_poll_interval, Duration::from_millis(1000));
        assert_eq!(profile.web_poll_timeout, Duration::from_secs(120));
    }

    #[test]
    fn local_profile_pins_the_same_landing_page() {
        // The landing page is the deployed SPA and is shared between
        // environments; only the backend it hands the login id back to
        // differs, and that lives in ApiProfile. If a per-env landing
        // page is ever introduced, this is the assertion to change.
        assert_eq!(
            Oauth2Profile::for_env(TaimEnv::Local).landing_page_url,
            Oauth2Profile::for_env(TaimEnv::Prod).landing_page_url,
        );
    }

    #[test]
    fn landing_page_always_uses_https() {
        // The login id is carried on the query string of this URL, so a
        // plaintext scheme would leak it to the network. Enforced here
        // rather than only in taim-member so the invariant holds for
        // any future profile row.
        for env in [TaimEnv::Local, TaimEnv::Prod] {
            assert!(
                Oauth2Profile::for_env(env)
                    .landing_page_url
                    .starts_with("https://"),
                "{env:?} landing page must use https",
            );
        }
    }

    #[test]
    fn poll_timeout_exceeds_a_single_poll_interval() {
        // A timeout at or below the interval would reject the very first
        // poll without ever issuing a request.
        for env in [TaimEnv::Local, TaimEnv::Prod] {
            let profile = Oauth2Profile::for_env(env);
            assert!(
                profile.web_poll_timeout > profile.web_poll_interval,
                "{env:?} timeout {:?} must exceed interval {:?}",
                profile.web_poll_timeout,
                profile.web_poll_interval,
            );
        }
    }
}
