// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 远程桌面的持久化与配置数据模型，不承载协议或运行时依赖。

use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopVncSecurityPolicy {
    /// Rejects sessions unless transport encryption and peer identity are verified.
    #[default]
    RequireVerifiedEncryption,
    /// Allows encrypted VeNCrypt sessions whose anonymous TLS certificate is not an identity.
    AllowUnverifiedEncryption,
    /// Allows classic VNC security when the user accepts its weaker guarantees.
    AllowLegacy,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopVncSessionMode {
    #[default]
    Shared,
    Exclusive,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopVncImageQuality {
    Performance,
    #[default]
    Balanced,
    BestQuality,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopVncCompression {
    Low,
    #[default]
    Balanced,
    High,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopVncOptions {
    #[serde(default)]
    pub security_policy: RemoteDesktopVncSecurityPolicy,
    #[serde(default)]
    pub session_mode: RemoteDesktopVncSessionMode,
    #[serde(default)]
    pub image_quality: RemoteDesktopVncImageQuality,
    #[serde(default)]
    pub compression: RemoteDesktopVncCompression,
}

/// Describes the capabilities reported by a server after protocol negotiation.
///
/// RFB extensions are often discovered by observation instead of an exhaustive
/// server declaration, so absence must remain distinct from explicit rejection.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NegotiatedCapabilityStatus {
    #[default]
    Unknown,
    Supported,
    Unsupported,
}

impl NegotiatedCapabilityStatus {
    pub const fn is_supported(self) -> bool {
        matches!(self, Self::Supported)
    }
}

/// Describes the cumulative capability evidence reported by a server session.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NegotiatedCapabilities {
    #[serde(default)]
    pub security_methods: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_security_method: Option<String>,
    #[serde(default)]
    pub encrypted: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub peer_identity_verified: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub resize: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub multi_monitor: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub extended_clipboard: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub extended_clipboard_formats: Vec<String>,
    #[serde(default)]
    pub tight: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub jpeg: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub continuous_updates: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub fence: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub last_rect: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub h264: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub qemu_audio: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub vendor_files: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub vendor_file_list: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub vendor_file_download: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub vendor_file_upload: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub extended_key_events: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub extended_mouse_buttons: NegotiatedCapabilityStatus,
    #[serde(default)]
    pub lock_key_sync: NegotiatedCapabilityStatus,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopFileConflictPolicy {
    Overwrite,
    Skip,
    // Keep both files rather than destroying or omitting a selected file.
    #[default]
    Rename,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopRemoteFileKind {
    File,
    Directory,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopRemoteFileEntry {
    pub name: String,
    pub path: String,
    pub kind: RemoteDesktopRemoteFileKind,
    pub size: Option<u64>,
    pub modified_seconds: Option<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopFileTransferFailureKind {
    Remote,
    Local,
    Protocol,
    Canceled,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopClipboardOptions {
    pub text: bool,
    pub images: bool,
    pub files: bool,
}

impl Default for RemoteDesktopClipboardOptions {
    fn default() -> Self {
        Self {
            // Text and image clipboard redirection preserve the existing RDP behavior.
            text: true,
            images: true,
            files: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopAudioOptions {
    pub playback: bool,
    pub capture: bool,
}

impl Default for RemoteDesktopAudioOptions {
    fn default() -> Self {
        Self {
            playback: true,
            // Microphone access must always be an explicit user choice.
            capture: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopDisplayOptions {
    pub use_all_monitors: bool,
}

/// RDP network and visual quality policy persisted with a connection profile.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopRdpNetworkProfile {
    /// Lets the RDP peer negotiate the effective network characteristics.
    #[default]
    Automatic,
    /// Preserves all supported visual effects on a local network.
    Lan,
    /// Retains text quality while reducing expensive desktop effects.
    Broadband,
    /// Disables nonessential visual effects for constrained links.
    LowBandwidth,
}

/// RDP-specific controls persisted with a connection profile.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopRdpOptions {
    #[serde(default)]
    pub network_profile: RemoteDesktopRdpNetworkProfile,
    /// Disables the EGFX dynamic channel so the server falls back to bitmap updates.
    #[serde(default)]
    pub disable_graphics_pipeline: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopSessionOptions {
    #[serde(default)]
    pub clipboard: RemoteDesktopClipboardOptions,
    #[serde(default)]
    pub audio: RemoteDesktopAudioOptions,
    #[serde(default)]
    pub display: RemoteDesktopDisplayOptions,
    #[serde(default)]
    pub rdp: RemoteDesktopRdpOptions,
    #[serde(default)]
    pub vnc: RemoteDesktopVncOptions,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopMonitorOrientation {
    Landscape,
    Portrait,
    LandscapeFlipped,
    PortraitFlipped,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopMonitor {
    pub stable_id: String,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    pub desktop_scale_factor: u32,
    pub device_scale_factor: u32,
    pub physical_width_mm: Option<u32>,
    pub physical_height_mm: Option<u32>,
    pub orientation: RemoteDesktopMonitorOrientation,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopMonitorLayout {
    #[serde(default)]
    pub monitors: Vec<RemoteDesktopMonitor>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteDesktopProtocol {
    #[default]
    Rdp,
    Vnc,
}

impl RemoteDesktopProtocol {
    /// Maps a quick-connect URI scheme to a supported protocol.
    pub fn from_scheme(scheme: &str) -> Option<Self> {
        match scheme.to_ascii_lowercase().as_str() {
            "rdp" => Some(Self::Rdp),
            "vnc" => Some(Self::Vnc),
            _ => None,
        }
    }

    pub const fn provider_id(self) -> &'static str {
        match self {
            Self::Rdp => "rdp",
            Self::Vnc => "vnc",
        }
    }

    pub const fn default_port(self) -> u16 {
        match self {
            Self::Rdp => 3389,
            Self::Vnc => 5900,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopEndpoint {
    pub host: String,
    pub port: u16,
}

impl RemoteDesktopEndpoint {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
        }
    }

    pub fn for_protocol(host: impl Into<String>, protocol: RemoteDesktopProtocol) -> Self {
        Self::new(host, protocol.default_port())
    }

    /// Parses a host authority without accepting paths, credentials, or fragments.
    pub fn parse_authority(authority: &str, default_port: u16) -> Option<Self> {
        if authority.is_empty()
            || authority.chars().any(|ch| {
                ch.is_whitespace() || ch.is_control() || matches!(ch, '/' | '?' | '#' | '@')
            })
        {
            return None;
        }

        let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
            let end = rest.find(']')?;
            let host = &rest[..end];
            let suffix = &rest[end + 1..];
            let port = if suffix.is_empty() {
                default_port
            } else {
                suffix.strip_prefix(':')?.parse::<u16>().ok()?
            };
            (host, port)
        } else if authority.matches(':').count() > 1 {
            // An unbracketed IPv6 address cannot carry an unambiguous port.
            (authority, default_port)
        } else if let Some((host, port)) = authority.rsplit_once(':') {
            (host, port.parse::<u16>().ok()?)
        } else {
            (authority, default_port)
        };
        if host.is_empty() || port == 0 {
            return None;
        }
        Some(Self::new(host, port))
    }

    /// Formats a host and port with brackets where IPv6 requires them.
    pub fn format_authority(&self) -> String {
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            // Brackets preserve an IPv6 host/port boundary when rendered as a URI.
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!("{host}:{}", self.port)
    }
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopSocksProxy {
    pub host: String,
    pub port: u16,
    pub remote_dns: bool,
    pub no_proxy: String,
    pub auth: Option<RemoteDesktopProxyAuth>,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RemoteDesktopProxyAuth {
    pub username: String,
    pub password: RemoteDesktopSecret,
}

impl RemoteDesktopSocksProxy {
    pub fn duplicate_for_connect(&self) -> Self {
        Self {
            host: self.host.clone(),
            port: self.port,
            remote_dns: self.remote_dns,
            no_proxy: self.no_proxy.clone(),
            auth: self.auth.as_ref().map(|auth| RemoteDesktopProxyAuth {
                username: auth.username.clone(),
                password: auth.password.duplicate_for_reauthentication(),
            }),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopConnectionProfile {
    pub id: String,
    pub label: String,
    pub protocol: RemoteDesktopProtocol,
    pub endpoint: RemoteDesktopEndpoint,
    /// Optional loopback tunnel endpoint; the public endpoint remains the server identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport_endpoint: Option<RemoteDesktopEndpoint>,
    /// Runtime-only proxy credentials belong to the session, never to profile exports.
    #[serde(skip)]
    pub socks_proxy: Option<std::sync::Arc<RemoteDesktopSocksProxy>>,
    pub username: Option<String>,
    pub domain: Option<String>,
    pub credential_ref: Option<String>,
    pub read_only: bool,
    #[serde(default)]
    pub session_options: RemoteDesktopSessionOptions,
    /// Local gate that must succeed before the provider opens this desktop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_connect_command: Option<String>,
}

impl RemoteDesktopConnectionProfile {
    /// Builds an ephemeral connection profile from an RDP or VNC URI.
    pub fn parse_quick_connect(query: &str) -> Option<Self> {
        let (scheme, authority) = query.split_once("://")?;
        let protocol = RemoteDesktopProtocol::from_scheme(scheme)?;
        let endpoint = RemoteDesktopEndpoint::parse_authority(authority, protocol.default_port())?;
        let label = format!(
            "{}://{}",
            protocol.provider_id(),
            endpoint.format_authority()
        );

        Some(Self {
            id: format!(
                "quick-{}-{}-{}",
                protocol.provider_id(),
                endpoint.host,
                endpoint.port
            ),
            label,
            protocol,
            endpoint,
            transport_endpoint: None,
            socks_proxy: None,
            username: None,
            domain: None,
            credential_ref: None,
            read_only: false,
            session_options: RemoteDesktopSessionOptions::default(),
            pre_connect_command: None,
        })
    }

    /// Formats the canonical quick-connect URI shown by UI adapters.
    pub fn quick_connect_target(&self) -> String {
        format!(
            "{}://{}",
            self.protocol.provider_id(),
            self.endpoint.format_authority()
        )
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopSize {
    pub width: u32,
    pub height: u32,
}

impl RemoteDesktopSize {
    pub const MIN_WIDTH: u32 = 200;
    pub const MIN_HEIGHT: u32 = 120;
    pub const MAX_DIMENSION: u32 = 8192;

    pub fn clamped(width: u32, height: u32) -> Self {
        Self {
            width: width.clamp(Self::MIN_WIDTH, Self::MAX_DIMENSION),
            height: height.clamp(Self::MIN_HEIGHT, Self::MAX_DIMENSION),
        }
    }
}


#[derive(Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RemoteDesktopSecret(Zeroizing<String>);

impl RemoteDesktopSecret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(Zeroizing::new(value.into()))
    }

    pub fn expose_secret(&self) -> &str {
        self.0.as_str()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn duplicate_for_reauthentication(&self) -> Self {
        // Both copies remain zeroizing and the session retains the original
        // only so a reconnect can cross a fresh certificate boundary.
        Self(Zeroizing::new(self.0.to_string()))
    }
}

impl From<String> for RemoteDesktopSecret {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl From<&str> for RemoteDesktopSecret {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<Zeroizing<String>> for RemoteDesktopSecret {
    fn from(value: Zeroizing<String>) -> Self {
        Self(value)
    }
}

impl fmt::Debug for RemoteDesktopSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[redacted remote desktop secret]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_secret_value() {
        let secret = RemoteDesktopSecret::from("rdp-password");

        let debug = format!("{secret:?}");

        assert!(debug.contains("redacted"));
        assert!(!debug.contains("rdp-password"));
    }

    #[test]
    fn zeroizing_secret_handoff_reuses_the_original_buffer() {
        let source = Zeroizing::new("rdp-password".to_string());
        let source_buffer = source.as_ptr();
        let secret = RemoteDesktopSecret::from(source);

        assert_eq!(source_buffer, secret.0.as_ptr());
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDesktopProviderCapabilities {
    #[serde(default)]
    pub clipboard_text: bool,
    #[serde(default)]
    pub clipboard_data: bool,
    #[serde(default)]
    pub clipboard_files: bool,
    #[serde(default)]
    pub audio_playback: bool,
    #[serde(default)]
    pub audio_capture: bool,
    #[serde(default)]
    pub multi_monitor: bool,
    #[serde(default)]
    pub resize: bool,
    #[serde(default)]
    pub cursor: bool,
    #[serde(default)]
    pub binary_frames: bool,
}
