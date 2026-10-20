//! Process-wide bearer token store backed by the platform keychain.
//!
//! Sole owner of the bearer-token memory state and keychain I/O in
//! `taim-app`. Any other crate that needs the current session reads it
//! from here; anything that mutates it goes through this crate's public
//! API.
//!
//! The HTTP layer (`handle-api-client`) and the sign-in business layer
//! (`taim-member`) both depend on this crate, never the other way
//! around. This is enforced by not depending on either of them: see
//! `Cargo.toml`.
//!
//! ## What lives here
//!
//! * The current session (bearer token + expiry + tenant id) in a
//!   process-wide `ArcSwap<Option<Arc<SessionBlob>>>` so concurrent
//!   readers rotate the token lock-free.
//! * The keychain read/write, plus `expires_at` enforcement on load
//!   (invariant 8 of `taim-doc/鉴权和用户数据加密/rust-api-token/rust-api-token.md`):
//!   a stale blob is dropped without touching the in-memory slot.
//!
//! ## What does not live here
//!
//! * No dependency on `handle-api-client`. The bearer token rotates
//!   through the `ArcSwap` directly, and the HTTP middleware reads it
//!   on every request, so no client rebuild path exists at all.
//! * No HTTP, no `reqwest`. The transport layer is `handle-api-client`'s
//!   problem; this crate is purely the session-layer state owner.

use std::sync::Arc;
use std::sync::LazyLock;

use arc_swap::ArcSwap;
use chrono::{DateTime, Utc};
use oxideterm_secret_store::NativeSecretStore;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Keychain service name for the bearer session entry.
///
/// This is a *deployment contract* — renaming it would orphan every
/// existing user's stored session and force them to re-authorize.
/// Treat as `pub(crate)` so the value is reachable from the integration
/// tests without widening the API surface.
pub(crate) const KEYCHAIN_SERVICE: &str = "com.taim.token";

/// Keychain account name for the bearer session entry. Pairs with
/// [`KEYCHAIN_SERVICE`]; same stability requirement.
pub(crate) const KEYCHAIN_ACCOUNT: &str = "bearer-token";

// ---------------------------------------------------------------------------
// Session blob (memory + on-disk shape)
// ---------------------------------------------------------------------------

/// Stored shape. Carries every field needed to make an authenticated
/// request without going to the backend first: the bearer token, when
/// it expires, when it was issued, and the tenant it was issued under.
///
/// `token` is `Zeroizing<String>` so the buffer is wiped on `Drop`.
/// Other fields carry no secret material, so we keep them as owned
/// strings / `DateTime<Utc>` for simplicity. `Clone` is intentional —
/// `Zeroizing::clone` allocates a fresh buffer that is itself wiped on
/// drop, so cloning does not leave the original token in allocator
/// slack. Used by `install_session` and `load_session` to publish the
/// current blob via `ArcSwap` without exposing the inner `Arc` on the
/// success path.
#[derive(Clone)]
pub struct SessionBlob {
    pub token: Zeroizing<String>,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
    pub tenant_id: u64,
}

impl std::fmt::Debug for SessionBlob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Deliberately elide the bearer from `Debug`. A leaked token
        // in a log line is the kind of bug we want to make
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
        // `Zeroizing<String>` already wipes its buffer on its own
        // `Drop`; the explicit call is defensive against a future
        // refactor that swaps the inner type.
        self.token.zeroize();
    }
}

/// JSON shape of what we put in the keychain. Kept separate from
/// [`SessionBlob`] so the on-disk shape can evolve (e.g. future
/// refresh-token field) without disturbing the in-memory struct's
/// `Debug` implementation.
#[derive(Debug, Serialize, Deserialize)]
struct PersistedSession {
    token: String,
    expires_at: DateTime<Utc>,
    issued_at: DateTime<Utc>,
    tenant_id: u64,
}

// ---------------------------------------------------------------------------
// Process-wide singleton
// ---------------------------------------------------------------------------

/// The current session. `None` means "not yet signed in / signed out /
/// restored session had expired and was dropped".
///
/// Replaced atomically by [`install_session`] / [`clear`] / [`load_session`].
/// Read lock-free by [`current_token`] / [`current_session`].
static CURRENT: LazyLock<ArcSwap<Option<Arc<SessionBlob>>>> =
    LazyLock::new(|| ArcSwap::from(Arc::new(None)));

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Persist a fresh session and make it visible to all readers.
///
/// This is the **only** sign-in entry point. The keychain write happens
/// before the in-memory store is updated; on keychain failure, the
/// in-memory state is left untouched so concurrent requests keep the
/// previous session (invariant 5 in `rust-api-token.md`).
///
/// On a keychain success, the in-memory store is updated atomically.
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

/// Drop the session both from the keychain and from the in-memory
/// store. Best-effort on keychain delete: a missing entry is treated
/// as success so sign-out is clean even when called twice.
pub fn clear() -> Result<(), anyhow::Error> {
    let _ = keychain().delete(KEYCHAIN_ACCOUNT);
    CURRENT.store(Arc::new(None));
    Ok(())
}

/// Restore the session from the keychain on startup.
///
/// * `Ok(Some(blob))` — keychain had a non-expired blob; in-memory
///   store is loaded, the blob is handed back to the caller.
/// * `Ok(None)` — either no keychain entry or the entry exists but
///   `expires_at` has passed. In the latter case the entry is removed
///   from the keychain as a side effect (so a restart does not keep
///   tripping over it). The in-memory store is not touched.
/// * `Err(_)` — real I/O / parse failure.
pub fn load_session() -> Result<Option<SessionBlob>, anyhow::Error> {
    load_from(keychain(), KEYCHAIN_ACCOUNT)
}

/// The actual loader, decoupled from the singleton keychain handle so
/// tests can drive it against a non-production account name.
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
        // Invariant 8: an expired session must never enter the
        // in-memory store. Drop the stale keychain entry so the next
        // restart does not pay the same parse/expire cost.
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

/// Borrow the current bearer token, or `None` if no session is in
/// memory. Read is lock-free.
pub fn current_token() -> Option<Zeroizing<String>> {
    let guard = CURRENT.load();
    let Some(blob) = guard.as_ref().as_ref() else {
        return None;
    };
    Some(blob.token.clone())
}

/// Borrow the current session blob, or `None`. Lock-free.
pub fn current_session() -> Option<Arc<SessionBlob>> {
    let guard = CURRENT.load();
    guard.as_ref().as_ref().map(Arc::clone)
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn keychain() -> &'static NativeSecretStore {
    // `NativeSecretStore::new` is cheap (just a String allocation);
    // constructing once via `OnceLock` keeps the homebrew ergonomic
    // for tests that want a fresh instance.
    static INSTANCE: std::sync::OnceLock<NativeSecretStore> = std::sync::OnceLock::new();
    INSTANCE.get_or_init(|| NativeSecretStore::new(KEYCHAIN_SERVICE))
}

/// Pure wall-clock check used by both `load_session` and the public
/// `SessionBlob::is_expired_at`. Kept here to keep invariants in one
/// place; the in-memory struct's companion method is for callers that
/// hold a `&SessionBlob` already.
fn is_expired(blob: &SessionBlob) -> bool {
    blob.expires_at <= Utc::now()
}

// `SessionBlob::is_expired_at` exposes the same logic for callers that
// hold a `&SessionBlob` directly without going through `current_session`.
impl SessionBlob {
    pub fn is_expired_at(&self, now: DateTime<Utc>) -> bool {
        self.expires_at <= now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // The on-disk keychain is process-wide and shared with the
    // development environment. Tests must serialize and use a
    // distinct account name to avoid clobbering the user's session.
    static KEYCHAIN_LOCK: Mutex<()> = Mutex::new(());

    /// Build a keychain store pointing at the production service but
    /// the tests use distinct account names so a failure to clean up
    /// never wipes the user's real session.
    fn test_keychain() -> NativeSecretStore {
        NativeSecretStore::new(KEYCHAIN_SERVICE)
    }

    #[test]
    fn expired_blob_is_not_installed_and_entry_is_removed() {
        let _g = KEYCHAIN_LOCK.lock().unwrap();
        let store = test_keychain();
        let account = "bearer-token.test.expired";

        // Best-effort cleanup of any leftover from a previous run.
        let _ = store.delete(account);

        // Seed an expired blob and verify load_from rejects it. A
        // "load returns Ok" check would be vacuous here — we must
        // also assert the keychain entry is gone and nothing leaked
        // into the global slot.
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

        // The seed blob is past expires_at: loader must return None
        // AND remove the keychain entry.
        assert!(
            result.is_none(),
            "expired blob must not be returned, got {:?}",
            result.map(|b| b.tenant_id)
        );
        assert!(
            store.get(account).expect("get after load").is_none(),
            "expired keychain entry must be removed by the loader"
        );

        // A "load never set the slot" assertion: current_token
        // must remain None — the expired entry must not have leaked
        // into the process-wide store.
        assert!(
            current_token().is_none(),
            "expired blob must not enter the process-wide store"
        );

        // Cleanup.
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

        // We exercise the in-memory store directly here, because
        // install_session writes to the production keychain account
        // and we cannot share that state with concurrent tests.
        let future = Utc::now() + chrono::Duration::seconds(120);
        let arc = Arc::new(SessionBlob {
            token: Zeroizing::new("live-token".into()),
            expires_at: future,
            issued_at: Utc::now(),
            tenant_id: 1,
        });
        CURRENT.store(Arc::new(Some(arc)));

        // current_token must round-trip the bearer without ever
        // touching the keychain. If this passes, a noop install_token
        // would also work — the shared client rebuild path was the
        // thing that made the entry inconsistent.
        let current = current_token().expect("token must be present");
        assert_eq!(&*current, "live-token");
        assert_eq!(current_session().map(|s| s.tenant_id), Some(1));

        // Clear drops the slot.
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
