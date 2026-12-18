use std::path::PathBuf;

use app_store_distribution::dirs_compat as dirs;

pub(crate) fn default_ssh_dir() -> PathBuf {
    if let Ok(Some(ssh_dir)) = oxideterm_portable_detection::portable_ssh_dir() {
        return ssh_dir;
    }

    // In the App Store build the user must explicitly authorize
    // `~/.ssh/` via the sandbox authorization flow before the
    // process is allowed to read its files. When the user has
    // granted access, prefer the path they pointed Powerbox at so
    // `config` / `known_hosts` / identity files resolve inside
    // the authorized scope rather than the host home the sandbox
    // cannot read.
    #[cfg(feature = "app-store-distribution")]
    if let Some(authorized) = app_store_distribution::authorized_ssh_dir() {
        return authorized;
    }

    // The host `~/.ssh/` is unreadable under the sandbox, and a
    // literal `~/.ssh` fallback would resolve against the process
    // working directory, which is not writable in every launch
    // context. Use the app-private directory instead so imported
    // keys and the trust store always land on a writable path.
    #[cfg(feature = "app-store-distribution")]
    if let Some(private) = app_store_distribution::private_ssh_dir() {
        return private;
    }

    user_ssh_dir()
}

pub(crate) fn user_ssh_dir() -> PathBuf {
    local_home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".ssh")
}

pub(crate) fn expand_home_path(value: &str) -> String {
    if let Some(rest) = value.strip_prefix("~/")
        && let Some(home) = local_home_dir()
    {
        return home.join(rest).display().to_string();
    }
    value.to_string()
}

fn local_home_dir() -> Option<PathBuf> {
    // Prefer the platform profile directory so Windows is not steered by a
    // shell-provided HOME value from MSYS, Git Bash, or the packaging host.
    dirs::home_dir().or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}
