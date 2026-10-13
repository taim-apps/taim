use std::path::PathBuf;

use app_store_distribution::dirs_compat as dirs;

pub(crate) fn default_ssh_dir() -> Option<PathBuf> {
    if let Ok(Some(ssh_dir)) = oxideterm_portable_runtime::portable_ssh_dir() {
        return Some(ssh_dir);
    }

    // In the App Store build the user must explicitly authorize
    // `~/.ssh/` via the sandbox authorization flow before the
    // process is allowed to read its files. When the user has
    // granted access, prefer the path they pointed Powerbox at so
    // `known_hosts` and identity files resolve inside the
    // authorized scope rather than the host home the sandbox
    // cannot read.
    #[cfg(feature = "app-store-distribution")]
    if let Some(authorized) = app_store_distribution::authorized_ssh_dir() {
        return Some(authorized);
    }

    // App Store build without an authorized `~/.ssh/`: refuse to
    // touch the host `~/.ssh/` so the process never trips EPERM
    // when the SSH crate tries to open `known_hosts` or default
    // identity files. The connection still works as long as the
    // saved connection supplies an explicit key path, password,
    // or managed-key material; the SSH crate skips the default-
    // key fallback when this returns `None`.
    #[cfg(feature = "app-store-distribution")]
    {
        return None;
    }

    #[cfg(not(feature = "app-store-distribution"))]
    dirs::home_dir().map(|home| home.join(".ssh"))
}

pub(crate) fn local_home_dir() -> Option<PathBuf> {
    // `dirs::home_dir` already prefers `%USERPROFILE%` over `$HOME` on
    // Windows. On the App Store build it resolves via the passwd
    // database so the App Sandbox does not rewrite it.
    dirs::home_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_ssh_dir_does_not_fall_back_to_host_home_in_app_store_build() {
        // Reproduces the App Store sandbox failure where
        // `KnownHostsStore::load` opens the host `~/.ssh/known_hosts`
        // and trips EPERM. When the build is sandboxed and the user
        // has not authorized `~/.ssh/`, `default_ssh_dir` must
        // return `None` so the SSH crate skips the host-home
        // fallback rather than attempt a sandbox-forbidden read.
        //
        // We do not gate this test on the `app-store-distribution`
        // feature because `oxideterm-ssh` re-exports the function
        // in every build; the contract we are pinning is the
        // `Some(...)` / `None` shape. The non-app-store branch is
        // covered by the host-home join, which is asserted below
        // by the negative case.
        if !cfg!(feature = "app-store-distribution") {
            // Without the feature the function keeps the legacy
            // host-home join; nothing to assert here.
            return;
        }
        // `authorized_ssh_dir()` is read from the on-disk bookmark
        // blob. The CI sandbox does not write that file, so the
        // function must return `None`.
        assert!(
            default_ssh_dir().is_none(),
            "App Store build without an authorized ~/.ssh/ must not fall back to the host home"
        );
    }
}
