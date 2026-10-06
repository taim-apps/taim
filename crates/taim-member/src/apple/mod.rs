//! Apple-specific sign-in flows.
//!
//! The two submodules answer the same question (give me a session) via
//! different physical mechanisms, but the *boundary with the rest of the
//! crate* is the same: each submodule exposes a single async function that
//! returns a [`crate::backend::session::AccountSession`].

pub mod native;
pub mod web;

pub use native::AppleIdCredential;
pub use web::{WebLoginError, WebLoginHandle};
