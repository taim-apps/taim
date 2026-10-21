//! Apple-specific sign-in flows.
//!
//! Both submodules expose a single async function returning an
//! [`crate::backend::session::AccountSession`].

pub mod native;
pub mod web;

pub use native::AppleIdCredential;
pub use web::{WebLoginError, WebLoginHandle};