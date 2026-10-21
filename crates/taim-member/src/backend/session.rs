//! In-memory shape of a signed-in Taim session.
//!
//! Persistence belongs to `token-store`; this module owns only the value object
//! the application reads after a successful sign-in.

use chrono::{DateTime, Utc};
use zeroize::{Zeroize, Zeroizing};

use crate::backend::apple_oauth::IssuedSession;

pub struct AccountSession {
    pub token: Zeroizing<String>,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
    pub tenant_id: u64,
}

impl std::fmt::Debug for AccountSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A leaked token in a log line is the kind of bug we want to make
        // impossible to ship by accident.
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
        // `Zeroizing<String>` already wipes the buffer on its own `Drop`; the
        // explicit call survives a refactor that swaps the inner type to `String`.
        self.token.zeroize();
    }
}

impl AccountSession {
    pub fn from_issued(issued: IssuedSession, tenant_id: u64) -> Self {
        Self {
            token: Zeroizing::new(issued.token),
            expires_at: issued.expires_at,
            issued_at: issued.issued_at,
            tenant_id,
        }
    }

    /// The blob's `expires_at` is already known non-expired by the time this runs
    /// (the loader gates on it), so the values are trusted verbatim.
    pub fn from_blob(blob: &token_store::SessionBlob) -> Self {
        Self {
            token: blob.token.clone(),
            expires_at: blob.expires_at,
            issued_at: blob.issued_at,
            tenant_id: blob.tenant_id,
        }
    }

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