// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! Adapters for the Mac App Store distribution of Taim.
//!
//! The Mac App Store build runs under the App Sandbox, which transparently
//! rewrites `$HOME` to point inside the app container
//! (`~/Library/Containers/<bundle>/Data/`). Code that needs to anchor
//! persisted state or functional paths in the user's real host home —
//! connections, secret stores, RAG index, autostart LaunchAgents,
//! environment variables inherited by external MCP servers, SSH
//! config / known_hosts, shell config / history, file sidebar Home,
//! `~` / `~/...` expansion, `git -C ~/project` probing, default
//! download directory — must not read `$HOME` directly, because that
//! would silently land writes inside the container and violate App
//! Store Guideline 2.4.5(i).
//!
//! [`dirs_compat`] is the single sanctioned way to obtain a
//! sandbox-aware home or its derived directories. With the
//! `app-store-distribution` feature enabled it reads the passwd
//! database via `getpwuid_r`, which the sandbox does not rewrite;
//! without the feature it delegates to the upstream `dirs` crate so
//! Windows's `USERPROFILE`-first ordering is preserved verbatim.
//!
//! Call sites should alias the module to `dirs` so the call surface
//! reads identically to upstream `dirs` code:
//!
//! ```ignore
//! use app_store_distribution::dirs_compat as dirs;
//! // ...then keep using `dirs::home_dir()` etc. verbatim.
//! ```
//!
//! `clippy.toml`'s `disallowed-methods` rule enforces this at compile
//! time. Future App Store helpers (e.g. entitlements-aware custom
//! Downloads resolution, container-path remapping) belong in this
//! crate.

#[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
pub mod authorized_ssh_dir;
pub mod dirs_compat;
pub mod private_ssh_dir;

#[cfg(all(feature = "app-store-distribution", target_os = "macos"))]
pub use authorized_ssh_dir::authorized_ssh_dir;
pub use dirs_compat::{desktop_dir, document_dir, download_dir, home_dir};
pub use private_ssh_dir::private_ssh_dir;
