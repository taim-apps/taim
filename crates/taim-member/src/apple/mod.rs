//! Apple-specific sign-in flows.
//!
//! Both submodules expose a single async function returning an
//! [`crate::backend::session::AccountSession`].

// 原生登录直连 AuthenticationServices / AppKit，只能在 macOS 编译；
// 其它平台（iOS、Windows、Linux）走下面的 Web OAuth2 桥接。
#[cfg(target_os = "macos")]
pub mod native;
pub mod web;

#[cfg(target_os = "macos")]
pub use native::AppleIdCredential;
pub use web::{WebLoginError, WebLoginHandle};
