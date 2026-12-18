use std::path::PathBuf;

use app_store_distribution::dirs_compat as dirs;

pub(crate) fn default_ssh_dir() -> Option<PathBuf> {
    if let Ok(Some(ssh_dir)) = oxideterm_portable_detection::portable_ssh_dir() {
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

    // App Store build without an authorized `~/.ssh/`: fall back to
    // the app's own private SSH directory. The host `~/.ssh/` is
    // unreadable under the sandbox, and a literal `~/.ssh` path would
    // resolve against the process working directory, which may be a
    // read-only volume and would surface as EROFS on every host-key
    // write. The private directory lives beside the other app data,
    // so it is always writable.
    #[cfg(feature = "app-store-distribution")]
    {
        return private_ssh_dir();
    }

    #[cfg(not(feature = "app-store-distribution"))]
    dirs::home_dir().map(|home| home.join(".ssh"))
}

/// Returns the app-private SSH directory used when the host `~/.ssh/`
/// is unavailable.
///
/// The path is anchored at the app's own data directory. Anchoring
/// matters because the trust store is written during host-key learning:
/// a relative path would resolve against the process working directory.
#[cfg(feature = "app-store-distribution")]
fn private_ssh_dir() -> Option<PathBuf> {
    app_store_distribution::private_ssh_dir()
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
    fn default_ssh_dir_never_resolves_to_a_relative_path() {
        // The host trust store is written while a host key is learned.
        // A relative path would resolve against the process working
        // directory, which is not writable in every launch context and
        // surfaces as a spurious EROFS failure on read-only volumes.
        // Every branch of `default_ssh_dir` must therefore return an
        // absolute path.
        let Some(path) = default_ssh_dir() else {
            return;
        };
        assert!(
            path.is_absolute(),
            "default SSH dir must be absolute: {}",
            path.display()
        );
    }

    #[cfg(feature = "app-store-distribution")]
    #[test]
    fn default_ssh_dir_does_not_fall_back_to_host_home_in_app_store_build() {
        // Reproduces the App Store sandbox failure where
        // `KnownHostsStore::load` opens the host `~/.ssh/known_hosts`
        // and trips EPERM. When the build is sandboxed and the user
        // has not authorized `~/.ssh/`, `default_ssh_dir` must not
        // point at the host home.
        //
        // `authorized_ssh_dir()` is read from the on-disk bookmark
        // blob. The CI sandbox does not write that file, so the
        // function falls back to the app-private directory.
        let Some(path) = default_ssh_dir() else {
            return;
        };
        let home = dirs::home_dir();
        let host_ssh = home.as_ref().map(|home| home.join(".ssh"));
        if let Some(host_ssh) = host_ssh {
            assert_ne!(
                path, host_ssh,
                "App Store build without an authorized ~/.ssh/ must not use the host home"
            );
        }
    }
}
