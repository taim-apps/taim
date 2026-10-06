//! Process-lifecycle callbacks.
//!
//! Currently just hosts the Unix signal shim; other platforms have
//! no callback surface to expose.

#[cfg(unix)]
pub mod unix_signal;
