//! Process-lifecycle callbacks that Apple sign-in can fire.
//!
//! The plan §5.1 lists `callbacks/unix_signal.rs` as a module the
//! crate owns. Its only current user is the already-running client
//! that gets pinged when a sibling process needs to surface a sign-in
//! prompt (e.g. CLI tools launching the GUI). The Apple sign-in flow
//! itself does not depend on it; it is a thin Unix-only entry point
//! that the platform binaries wire in.
//!
//! The file is currently a no-op skeleton because the wiring is owned
//! by the `oxideterm-gpui-app` crate, which already has its own
//! signal-handling infrastructure. Keeping the module visible here
//! avoids future "where do I add the Apple-flow signal hook?"
//! archaeology.

#![cfg(unix)]

/// Install the signal handlers that the running client uses to be
/// woken by a sibling process. No-op today; the real handler lives
/// in `oxideterm-gpui-app` and is registered at process start.
pub fn install() {
    // Intentionally empty. The placeholder is here so the public
    // surface remains stable when the wiring moves into this crate
    // in a follow-up commit.
}
