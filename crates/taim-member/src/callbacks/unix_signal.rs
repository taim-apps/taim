//! Process-lifecycle callbacks that Apple sign-in can fire.
//!
//! Thin Unix-only entry point that the platform binaries wire in. The real
//! handler lives in `oxideterm-gpui-app`, which owns signal wiring.

#![cfg(unix)]

pub fn install() {}