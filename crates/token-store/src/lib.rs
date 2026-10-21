//! Process-wide bearer token store backed by the platform keychain.
//!
//! Sole owner of the bearer-token memory state and keychain I/O. No HTTP and no
//! dependency on `handle-api-client` / `taim-member`.

use std::sync::Arc;
use std::sync::LazyLock;

use arc_swap::ArcSwap;
use chrono::{DateTime, Utc};
use oxideterm_secret_store::NativeSecretStore;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

/// Renaming either value would orphan every existing user's stored session and
/// force them to re-authorize, so they are a deployment contract. `pub(crate)`
/// keeps them reachable from the integration tests without widening the API.
pub(crate) const KEYCHAIN_SERVICE: &str = "com.taim.token";
pub(crate) const KEYCHAIN_ACCOUNT: &str = "bearer-token";

/// `token` is `Zeroizing<String>` so the buffer is wiped on `Drop`. `Clone`
/// allocates a fresh buffer that is itself wiped, so it does not leave the
/// original token in allocator slack.
#[derive(Clone)]
pub struct SessionBlob {
    pub token: Zeroizing<String>,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
    pub tenant_id: u64,
}

impl std::fmt::Debug for SessionBlob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A leaked token in a log line is the kind of bug we want to make
        // impossible to ship by accident.
        f.debug_struct("SessionBlob")
            .field("token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("issued_at", &self.issued_at)
            .field("tenant_id", &self.tenant_id)
            .finish()
    }
}

impl Drop for SessionBlob {
    fn drop(&mut self) {
        // Defensive against a future refactor that swaps the inner type.
        self.token.zeroize();
    }
}

/// Kept separate from [`SessionBlob`] so the on-disk shape can evolve (e.g. a
/// future refresh-token field) without touching the in-memory struct.
#[derive(Debug, Serialize, Deserialize)]
struct PersistedSession {
    token: String,
    expires_at: DateTime<Utc>,
    issued_at: DateTime<Utc>,
    tenant_id: u64,
}

/// `None` means not yet signed in / signed out / restored session had expired and
/// was dropped.
static CURRENT: LazyLock<ArcSwap<Option<Arc<SessionBlob>>>> =
    LazyLock::new(|| ArcSwap::from(Arc::new(None)));

/// This is the **only** sign-in entry point. The keychain write happens before
/// the in-memory store is updated; on keychain failure the in-memory state is
/// left untouched so concurrent requests keep the previous session.
pub fn install_session(session: &SessionBlob) -> Result<(), anyhow::Error> {
    let payload = serde_json::to_string(&PersistedSession {
        token: (*session.token).clone(),
        expires_at: session.expires_at,
        issued_at: session.issued_at,
        tenant_id: session.tenant_id,
    })
    .map_err(|err| anyhow::anyhow!("serialize session: {err}"))?;
    keychain()
        .store(KEYCHAIN_ACCOUNT, &payload)
        .map_err(|err| anyhow::anyhow!("keychain store: {err}"))?;
    CURRENT.store(Arc::new(Some(Arc::new(SessionBlob {
        token: session.token.clone(),
        expires_at: session.expires_at,
        issued_at: session.issued_at,
        tenant_id: session.tenant_id,
    }))));
    Ok(())
}

/// Best-effort on keychain delete: a missing entry counts as success so sign-out
/// is clean when called twice.
pub fn clear() -> Result<(), anyhow::Error> {
    let _ = keychain().delete(KEYCHAIN_ACCOUNT);
    CURRENT.store(Arc::new(None));
    Ok(())
}

/// * `Ok(Some(blob))` — keychain had a non-expired blob; in-memory store is loaded.
/// * `Ok(None)` — no keychain entry, or the entry is past `expires_at` in which
///   case it is removed as a side effect. The in-memory store is not touched.
/// * `Err(_)` — real I/O / parse failure.
pub fn load_session() -> Result<Option<SessionBlob>, anyhow::Error> {
    load_from(keychain(), KEYCHAIN_ACCOUNT)
}

/// Decoupled from the singleton keychain handle so tests can drive it against a
/// non-production account name.
fn load_from(
    store: &NativeSecretStore,
    account: &str,
) -> Result<Option<SessionBlob>, anyhow::Error> {
    let Some(raw) = store
        .get(account)
        .map_err(|err| anyhow::anyhow!("keychain get: {err}"))?
    else {
        return Ok(None);
    };

    let blob: SessionBlob = match serde_json::from_str::<PersistedSession>(&raw)
        .map_err(|err| anyhow::anyhow!("parse session: {err}"))
    {
        Ok(persisted) => SessionBlob {
            token: Zeroizing::new(persisted.token),
            expires_at: persisted.expires_at,
            issued_at: persisted.issued_at,
            tenant_id: persisted.tenant_id,
        },
        Err(err) => return Err(err),
    };

    if is_expired(&blob) {
        // An expired session must never enter the in-memory store. Drop the stale
        // entry so the next restart does not pay the same parse/expire cost.
        let _ = store.delete(account);
        return Ok(None);
    }

    let arc = Arc::new(SessionBlob {
        token: blob.token.clone(),
        expires_at: blob.expires_at,
        issued_at: blob.issued_at,
        tenant_id: blob.tenant_id,
    });
    CURRENT.store(Arc::new(Some(arc.clone())));
    Ok(Some((*arc).clone()))
}

pub fn current_token() -> Option<Zeroizing<String>> {
    let guard = CURRENT.load();
    let Some(blob) = guard.as_ref().as_ref() else {
        return None;
    };
    Some(blob.token.clone())
}

pub fn current_session() -> Option<Arc<SessionBlob>> {
    let guard = CURRENT.load();
    guard.as_ref().as_ref().map(Arc::clone)
}

fn keychain() -> &'static NativeSecretStore {
    static INSTANCE: std::sync::OnceLock<NativeSecretStore> = std::sync::OnceLock::new();
    INSTANCE.get_or_init(|| NativeSecretStore::new(KEYCHAIN_SERVICE))
}

fn is_expired(blob: &SessionBlob) -> bool {
    blob.expires_at <= Utc::now()
}

impl SessionBlob {
    pub fn is_expired_at(&self, now: DateTime<Utc>) -> bool {
        self.expires_at <= now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // The on-disk keychain is shared with the development environment, so tests
    // must serialize and use distinct account names to avoid clobbering the
    // user's session.
    static KEYCHAIN_LOCK: Mutex<()> = Mutex::new(());

    fn test_keychain() -> NativeSecretStore {
        NativeSecretStore::new(KEYCHAIN_SERVICE)
    }

    #[test]
    fn expired_blob_is_not_installed_and_entry_is_removed() {
        let _g = KEYCHAIN_LOCK.lock().unwrap();
        let store = test_keychain();
        let account = "bearer-token.test.expired";

        let _ = store.delete(account);

        let past = Utc::now() - chrono::Duration::seconds(1);
        let payload = serde_json::to_string(&PersistedSession {
            token: "expired-token".into(),
            expires_at: past,
            issued_at: past - chrono::Duration::seconds(120),
            tenant_id: 7,
        })
        .unwrap();
        store
            .store(account, &payload)
            .expect("storing the seed blob must succeed");

        CURRENT.store(Arc::new(None));

        let result = load_from(&store, account)
            .expect("loader must surface no I/O error on a parseable blob");

        assert!(
            result.is_none(),
            "expired blob must not be returned, got {:?}",
            result.map(|b| b.tenant_id)
        );
        assert!(
            store.get(account).expect("get after load").is_none(),
            "expired keychain entry must be removed by the loader"
        );
        assert!(
            current_token().is_none(),
            "expired blob must not enter the process-wide store"
        );

        let _ = store.delete(account);
    }

    #[test]
    fn live_blob_is_published_into_the_store() {
        let _g = KEYCHAIN_LOCK.lock().unwrap();
        let store = test_keychain();
        let account = "bearer-token.test.live";

        let _ = store.delete(account);

        let future = Utc::now() + chrono::Duration::seconds(120);
        let payload = serde_json::to_string(&PersistedSession {
            token: "live-token".into(),
            expires_at: future,
            issued_at: Utc::now(),
            tenant_id: 3,
        })
        .unwrap();
        store
            .store(account, &payload)
            .expect("storing the seed blob must succeed");

        CURRENT.store(Arc::new(None));

        let blob = load_from(&store, account)
            .expect("loader must surface no I/O error on a parseable blob")
            .expect("future-dated blob must be returned");

        assert_eq!(blob.tenant_id, 3);
        assert_eq!(&*blob.token, "live-token");
        assert_eq!(
            current_token().as_deref(),
            Some("live-token".to_string()).as_ref()
        );
        assert_eq!(
            current_session().map(|s| s.tenant_id),
            Some(3),
            "loader must publish into the process-wide store"
        );

        let _ = store.delete(account);
    }

    #[test]
    fn install_then_clear_round_trips_through_current_token() {
        let _g = KEYCHAIN_LOCK.lock().unwrap();
        CURRENT.store(Arc::new(None));

        // Exercises the in-memory store directly because `install_session` writes
        // to the production keychain account, which we cannot share with
        // concurrent tests.
        let future = Utc::now() + chrono::Duration::seconds(120);
        let arc = Arc::new(SessionBlob {
            token: Zeroizing::new("live-token".into()),
            expires_at: future,
            issued_at: Utc::now(),
            tenant_id: 1,
        });
        CURRENT.store(Arc::new(Some(arc)));

        // `current_token` must round-trip the bearer without touching the keychain.
        let current = current_token().expect("token must be present");
        assert_eq!(&*current, "live-token");
        assert_eq!(current_session().map(|s| s.tenant_id), Some(1));

        CURRENT.store(Arc::new(None));
        assert!(current_token().is_none());
        assert!(current_session().is_none());
    }

    #[test]
    fn debug_redacts_token_in_memory() {
        let future = Utc::now() + chrono::Duration::seconds(120);
        let blob = SessionBlob {
            token: Zeroizing::new("live-token".into()),
            expires_at: future,
            issued_at: Utc::now(),
            tenant_id: 1,
        };
        let rendered = format!("{blob:?}");
        assert!(
            !rendered.contains("live-token"),
            "Debug output must not leak the token: {rendered}"
        );
        assert!(
            rendered.contains("redacted"),
            "Debug output must mark the token redacted: {rendered}"
        );
    }
}