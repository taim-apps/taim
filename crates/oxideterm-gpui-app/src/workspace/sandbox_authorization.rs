// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! Mac App Store sandbox authorization for host directories the
//! process would otherwise be unable to read.
//!
//! The Mac App Store build runs under the App Sandbox, which refuses
//! to silently read user-owned paths like `~/.ssh/`. The user must
//! grant access via NSOpenPanel; we persist a security-scoped
//! bookmark inside the sandbox container so subsequent launches can
//! resolve the same path without re-prompting.
//!
//! The flow is split across three small files so each concern is
//! testable in isolation:
//!
//! - [`ssh_authorization_card`]: the settings UI card plus the
//!   click handlers that drive the flow.
//! - [`ssh_auth_picker`]: synchronous NSOpenPanel kick-off, the
//!   async wait for the user's pick, and `~/.ssh/` validation.
//! - [`ssh_bookmark`]: low-level bookmark persistence.
//!
//! Note: this module does not call
//! `startAccessingSecurityScopedResource`. The persisted bookmark
//! is the durable record; the path is consumed only as a display
//! string in the settings UI, which performs no IO against
//! `~/.ssh/`. If a future caller needs to read files inside the
//! authorized directory, it must wrap the IO in its own start/stop
//! pair so the resource scope is paired with the actual work.
//!
//! Other host directories (for example `~/.aws/`, `~/.kube/`) can
//! be added next to these three files using the same pattern
//! without changing call sites outside this module.

use super::*;
use gpui::prelude::*;

pub(crate) mod ssh_auth_picker;
pub(crate) mod ssh_authorization_card;
pub(crate) mod ssh_bookmark;
