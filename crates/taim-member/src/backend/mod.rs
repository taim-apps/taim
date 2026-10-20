//! Network adapters that talk to the yudao-java backend.
//!
//! Persistence (session keychain write / read) used to live here, but
//! after the `token-store` rewrite it migrated into the `token-store`
//! crate where it belongs. This module now only owns the network half
//! of the backend integration: posting the OAuth callback and parsing
//! the issued session, and the in-memory shape the GUI reads.
//!
//! These two responsibilities are kept together because they are the
//! only places where I/O happens after the platform-specific Apple
//! sign-in dance has produced its raw artifacts.

pub mod apple_oauth;
pub mod session;

pub use apple_oauth::IssuedSession;
pub use session::AccountSession;
