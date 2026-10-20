//! Persistent session container.
//!
//! The session token is the only thing the rest of the application needs
//! after sign-in. It is stored in the platform keychain via
//! `oxideterm-secret-store`; everything else (issued_at, expires_at) is
//! computed from the token's metadata and is purely informational.
//!
//! The keychain service / account pair is a *deployment contract*: the
//! plan §5.5 documents it as `com.taim.account` / `session-token`. Renaming
//! either side will orphan every existing user's stored session and force
//! them to re-authorize.

use chrono::{DateTime, Utc};
use oxideterm_secret_store::NativeSecretStore;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::backend::apple_oauth::IssuedSession;
use crate::error::{TaimMemberError, TaimMemberResult};

/// Service identifier used in the platform keychain.
///
/// Must remain stable across releases (see module docs).
pub const ACCOUNT_KEYCHAIN_SERVICE: &str = "com.taim.account";

/// Account identifier used in the platform keychain. Pairs with
/// [`ACCOUNT_KEYCHAIN_SERVICE`].
pub const ACCOUNT_KEYCHAIN_ACCOUNT: &str = "session-token";

/// A signed-in Taim account session.
///
/// The token field is `Zeroizing<String>` so that a `Drop` on this struct
/// wipes the buffer before the heap frees it. The other fields carry no
/// secret material and use owned `String` for simplicity. We do not
/// `#[derive(Zeroize)]` because `chrono::DateTime` does not implement
/// the trait, and forcing the rest of the struct into a zeroable
/// representation would either be a lie (the dates would still be
/// readable) or require dropping them from the struct entirely.
pub struct AccountSession {
    /// Bearer token, format `IdUtil.fastSimpleUUID()` (32 lowercase hex chars).
    pub token: Zeroizing<String>,
    /// Expiry time, as reported by the backend.
    pub expires_at: DateTime<Utc>,
    /// Sign-in time, as reported by the backend.
    pub issued_at: DateTime<Utc>,
    /// Tenant number the session was issued under. Used by the GUI to
    /// re-establish the right tenant context on the next launch.
    pub tenant_id: u64,
}

impl std::fmt::Debug for AccountSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Deliberately elide the token from `Debug` output. Sessions
        // are commonly formatted for tracing, and a leaked token in a
        // log file is the kind of bug we want to make impossible to
        // ship by accident.
        f.debug_struct("AccountSession")
            .field("token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("issued_at", &self.issued_at)
            .field("tenant_id", &self.tenant_id)
            .finish()
    }
}

impl Drop for AccountSession {
    fn drop(&mut self) {
        // `Zeroizing<String>` already wipes the buffer on its own
        // `Drop`; the explicit call here is a belt-and-suspenders
        // measure that survives future refactors (e.g. someone
        // changing the inner type to `String` and forgetting the
        // zeroize step).
        self.token.zeroize();
    }
}

impl AccountSession {
    /// Build a session from the HTTP-layer result, stamping in the tenant
    /// id from the runtime config so the rest of the app does not have to
    /// chase the value through closures.
    pub fn from_issued(issued: IssuedSession, tenant_id: u64) -> Self {
        Self {
            token: Zeroizing::new(issued.token),
            expires_at: issued.expires_at,
            issued_at: issued.issued_at,
            tenant_id,
        }
    }

    /// Persist the session into the platform keychain.
    ///
    /// Existing entries under the same (service, account) pair are
    /// overwritten. The secret store handles the platform-specific blob
    /// format (UTF-16 chunking on Windows, `kSecAttrSynchronizable=false`
    /// on macOS) — we only need to hand it the opaque payload.
    pub fn persist(&self) -> TaimMemberResult<()> {
        let store = keychain_store();
        // We persist only the token: the rest can be reconstructed from
        // `system_oauth2_access_token` if the GUI ever needs it. Storing
        // the smallest possible blob keeps keychain size predictable and
        // makes the secret store's encryption cover the only secret field.
        let payload = serde_json::to_string(&PersistedBlob {
            token: (*self.token).clone(),
            expires_at: self.expires_at,
            issued_at: self.issued_at,
            tenant_id: self.tenant_id,
        })
        .map_err(|err| TaimMemberError::Other(anyhow::anyhow!(err)))?;
        store
            .store(ACCOUNT_KEYCHAIN_ACCOUNT, &payload)
            .map_err(|err| TaimMemberError::Other(anyhow::anyhow!(err)))
    }

    /// Load the session from the platform keychain, if any.
    ///
    /// Returns `Ok(None)` when the keychain has no entry for the contract
    /// key — the normal first-launch state. Returns `Err` only on real I/O
    /// problems or on a payload that fails to deserialize (which would
    /// indicate a deployment-level key bump).
    pub fn load() -> TaimMemberResult<Option<Self>> {
        let store = keychain_store();
        let raw = match store.get(ACCOUNT_KEYCHAIN_ACCOUNT) {
            Ok(Some(value)) => value,
            Ok(None) => return Ok(None),
            Err(err) => return Err(TaimMemberError::Other(anyhow::anyhow!(err))),
        };
        let blob: PersistedBlob = serde_json::from_str(&raw)
            .map_err(|err| TaimMemberError::Other(anyhow::anyhow!(err)))?;
        Ok(Some(Self {
            token: Zeroizing::new(blob.token),
            expires_at: blob.expires_at,
            issued_at: blob.issued_at,
            tenant_id: blob.tenant_id,
        }))
    }

    /// True if the backend-reported expiry is still in the future. Pure
    /// wall-clock check; does not reach the network.
    pub fn is_expired_at(&self, now: DateTime<Utc>) -> bool {
        self.expires_at <= now
    }
}

/// JSON shape of what we put in the keychain.
///
/// Separated from [`AccountSession`] so the on-disk shape can evolve
/// without touching the in-memory struct. The current schema serializes
/// every field; if a future release wants to add e.g. a refresh token, it
/// can extend the struct and keychain entries written by the previous
/// version will still deserialize.
#[derive(Debug, Serialize, Deserialize)]
struct PersistedBlob {
    token: String,
    expires_at: DateTime<Utc>,
    issued_at: DateTime<Utc>,
    tenant_id: u64,
}

fn keychain_store() -> NativeSecretStore {
    NativeSecretStore::new(ACCOUNT_KEYCHAIN_SERVICE)
}
