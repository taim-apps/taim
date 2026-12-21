// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 没有 GSSAPI 运行库的平台（如 iOS）上的占位实现。
//!
//! 这里不假装能认证：凭据一律报告为不可用，`advance` 直接返回「服务不可用」，
//! 由调用方按既有逻辑回退到配置的其它认证方式，而不是让整个 crate 无法编译。

use russh::GssapiStep;
use thiserror::Error;
use zeroize::Zeroizing;

/// 与 unix 实现同名的上下文类型；该平台永远不会真正构造出上下文。
pub(super) struct PlatformContext;

impl std::fmt::Debug for PlatformContext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("PlatformContext([no GSSAPI on this platform])")
    }
}

#[derive(Debug, Error)]
pub(crate) enum PlatformError {
    #[error("Kerberos authentication is not available on this platform")]
    ServiceUnavailable,
}

impl PlatformError {
    pub(crate) fn allows_authentication_fallback(&self) -> bool {
        matches!(self, Self::ServiceUnavailable)
    }
}

pub(super) fn credentials_available() -> bool {
    false
}

pub(super) fn advance(
    _context: Option<PlatformContext>,
    _server_identity: &str,
    _delegate_credentials: bool,
    _input_token: Option<Zeroizing<Vec<u8>>>,
    _mic_data: Zeroizing<Vec<u8>>,
) -> Result<(PlatformContext, GssapiStep), PlatformError> {
    Err(PlatformError::ServiceUnavailable)
}
