// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! App-private SSH directory used when the host `~/.ssh/` is unreachable.
//!
//! In the Mac App Store build the host `~/.ssh/` is unreadable until
//! the user authorizes it through the sandbox flow, so SSH related
//! state (the TOFU trust store, imported keys) needs a home of its
//! own. Anchoring that directory at the app's own data directory keeps
//! it writable under the sandbox and consistent with the other app
//! data files.
//!
//! The path must stay absolute. The trust store is written while a
//! host key is learned, and a relative path would resolve against the
//! process working directory, which is not writable in every launch
//! context (for example an app bundle started with `/` as its working
//! directory), producing a spurious EROFS failure.

use std::path::PathBuf;

use crate::dirs_compat;

/// Returns the app-private SSH directory.
///
/// In the App Store build this resolves inside the sandbox container
/// (`<container>/Data/.taim/.ssh`); elsewhere it resolves at
/// `<home>/.taim/.ssh`, matching the data directory convention used by
/// the settings store.
pub fn private_ssh_dir() -> Option<PathBuf> {
    let home = if cfg!(feature = "app-store-distribution") {
        dirs_compat::sandbox_writable_home()
    } else {
        dirs_compat::home_dir()
    }?;
    Some(home.join(".taim").join(".ssh"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ssh_dir_is_absolute_and_named_ssh() {
        let Some(path) = private_ssh_dir() else {
            return;
        };
        assert!(
            path.is_absolute(),
            "private SSH dir must be absolute: {}",
            path.display()
        );
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some(".ssh"),
            "private SSH dir must end with .ssh: {}",
            path.display()
        );
    }
}
