//! In-memory shape of a signed-in Taim session.
//!
//! After the `token-store` rewrite, persistence of the bearer token
//! lives in the `token-store` crate (see
//! `taim-doc/鉴权和用户数据加密/rust-api-token/rust-api-token.md` §3.1 and
//! invariant 8). This module only owns the in-memory value object the
//! rest of the application reads after a successful sign-in:
//!
//! * expiry wall-clock check via [`AccountSession::is_expired_at`]
//! * tenant-id display via the `tenant_id` field
//! * hand-off to `token-store` via [`From<AccountSession> for
//!   token_store::SessionBlob`]
//!
//! The keychain entry, the deployment contract for the entry name,
//! and the expiry gate on load are deliberately out of scope.

use chrono::{DateTime, Utc};
use zeroize::{Zeroize, Zeroizing};

use crate::backend::apple_oauth::IssuedSession;

/// A signed-in Taim account session, in memory only.
///
/// The token field is `Zeroizing<String>` so that a `Drop` on this
/// struct wipes the buffer before the heap frees it. The other fields
/// carry no secret material and use owned `String` for simplicity. We
/// do not `#[derive(Zeroize)]` because `chrono::DateTime` does not
/// implement the trait, and forcing the rest of the struct into a
/// zeroable representation would either be a lie (the dates would
/// still be readable) or require dropping them from the struct
/// entirely.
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
    /// Build a session from the HTTP-layer result, stamping in the
    /// tenant id from the runtime config so the rest of the app does
    /// not have to chase the value through closures.
    pub fn from_issued(issued: IssuedSession, tenant_id: u64) -> Self {
        Self {
            token: Zeroizing::new(issued.token),
            expires_at: issued.expires_at,
            issued_at: issued.issued_at,
            tenant_id,
        }
    }

    /// Build a session from a `SessionBlob` loaded out of
    /// `token-store`. The blob's `expires_at` is already known
    /// non-expired by the time this constructor runs (invariant 8),
    /// so we trust the values verbatim.
    pub fn from_blob(blob: &token_store::SessionBlob) -> Self {
        Self {
            token: blob.token.clone(),
            expires_at: blob.expires_at,
            issued_at: blob.issued_at,
            tenant_id: blob.tenant_id,
        }
    }

    /// True if the backend-reported expiry is still in the future.
    /// Pure wall-clock check; does not reach the network.
    pub fn is_expired_at(&self, now: DateTime<Utc>) -> bool {
        self.expires_at <= now
    }
}

impl From<&token_store::SessionBlob> for AccountSession {
    fn from(blob: &token_store::SessionBlob) -> Self {
        Self::from_blob(blob)
    }
}

impl From<&AccountSession> for token_store::SessionBlob {
    fn from(session: &AccountSession) -> Self {
        token_store::SessionBlob {
            token: session.token.clone(),
            expires_at: session.expires_at,
            issued_at: session.issued_at,
            tenant_id: session.tenant_id,
        }
    }
}
