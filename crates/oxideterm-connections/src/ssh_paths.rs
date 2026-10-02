use std::path::PathBuf;

use app_store_distribution::dirs_compat as dirs;

pub(crate) fn default_ssh_dir() -> PathBuf {
    if let Ok(Some(ssh_dir)) = oxideterm_portable_runtime::portable_ssh_dir() {
        return ssh_dir;
    }

    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".ssh")
}

pub(crate) fn expand_home_path(value: &str) -> String {
    if let Some(rest) = value.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest).display().to_string();
    }
    value.to_string()
}
