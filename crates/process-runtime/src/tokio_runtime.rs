use std::sync::OnceLock;

use tokio::runtime::Handle;

/// Stored rather than the owning `Runtime` because the application leaks
/// the runtime for the process lifetime; a `Handle` is a cheap refcounted
/// view and cannot trigger a double drop at exit.
static RUNTIME_HANDLE: OnceLock<Handle> = OnceLock::new();

/// Panics if the application binary has not installed a handle. Failing
/// loudly beats handing back a task that never runs — that would be a
/// startup-wiring bug, not a runtime condition.
pub fn handle() -> Handle {
    RUNTIME_HANDLE
        .get()
        .expect(
            "process-runtime handle not installed. \
             Call `process_runtime::install_handle` during app startup.",
        )
        .clone()
}

/// Panics on a second install: the startup wiring runs exactly once.
pub fn install_handle(handle: Handle) {
    RUNTIME_HANDLE
        .set(handle)
        .expect("process-runtime handle installed twice");
}

/// Spawns onto the process runtime, which is the correct executor from
/// non-Tokio callbacks such as a GPUI `cx.spawn`.
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    handle().spawn(fut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_handle_panics_with_the_install_instruction() {
        // The panic message is the only diagnostic a caller gets, so pin
        // the instruction it carries rather than just the fact that it
        // panics.
        let panic = std::panic::catch_unwind(handle).expect_err("handle must panic before install");
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        assert!(
            message.contains("process_runtime::install_handle"),
            "panic message must name the install function, got: {message}"
        );
    }
}
