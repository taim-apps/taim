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

    dirs::home_dir().map(|home| home.join(".ssh"))
}

pub(crate) fn local_home_dir() -> Option<PathBuf> {
    // `dirs::home_dir` already prefers `%USERPROFILE%` over `$HOME` on
    // Windows. On the App Store build it resolves via the passwd
    // database so the App Sandbox does not rewrite it.
    dirs::home_dir()
}
