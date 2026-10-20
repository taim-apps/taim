//! Network and persistence adapters that talk to the yudao-java backend
//! and the platform keychain.
//!
//! These two responsibilities are kept together because they are the only
//! places where I/O happens after the platform-specific Apple sign-in dance
//! has produced its raw artifacts.

pub mod apple_oauth;
pub mod session;

pub use apple_oauth::IssuedSession;
pub use session::{AccountSession, ACCOUNT_KEYCHAIN_ACCOUNT, ACCOUNT_KEYCHAIN_SERVICE};
