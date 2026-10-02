use std::path::PathBuf;

use app_store_distribution::dirs_compat as dirs;

pub(crate) fn default_ssh_dir() -> Option<PathBuf> {
    if let Ok(Some(ssh_dir)) = oxideterm_portable_runtime::portable_ssh_dir() {
        return Some(ssh_dir);
    }

    dirs::home_dir().map(|home| home.join(".ssh"))
}

pub(crate) fn local_home_dir() -> Option<PathBuf> {
    // `dirs::home_dir` already prefers `%USERPROFILE%` over `$HOME` on
    // Windows. On the App Store build it resolves via the passwd
    // database so the App Sandbox does not rewrite it.
    dirs::home_dir()
}
