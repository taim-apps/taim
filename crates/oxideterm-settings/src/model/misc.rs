#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalTerminalSettings {
    pub default_shell_id: Option<String>,
    pub recent_shell_ids: Vec<String>,
    pub default_cwd: Option<String>,
    pub git_bash_path: Option<String>,
    // Executable locations belong to this device and are excluded from portable settings.
    #[serde(default)]
    pub shell_paths: std::collections::BTreeMap<String, String>,
    pub load_shell_profile: bool,
    pub oh_my_posh_enabled: bool,
    pub oh_my_posh_theme: Option<String>,
    pub custom_env_vars: Map<String, Value>,
    // Shell-specific selections inherit the application Scheme when absent.
    #[serde(default)]
    pub semantic_scheme_by_shell: std::collections::BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Default for LocalTerminalSettings {
    fn default() -> Self {
        Self {
            default_shell_id: None,
            recent_shell_ids: Vec::new(),
            default_cwd: None,
            git_bash_path: None,
            shell_paths: std::collections::BTreeMap::new(),
            load_shell_profile: true,
            oh_my_posh_enabled: false,
            oh_my_posh_theme: None,
            custom_env_vars: Map::new(),
            semantic_scheme_by_shell: std::collections::BTreeMap::new(),
            extra: ExtraFields::new(),
        }
    }
}

impl LocalTerminalSettings {
    pub fn semantic_scheme_for_shell(&self, shell_id: &str) -> Option<&str> {
        self.semantic_scheme_by_shell
            .get(shell_id)
            .map(String::as_str)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpSettings {
    // The default keeps existing installations neutral until the user chooses a surface.
    #[serde(default)]
    pub presentation: SftpPresentationPreference,
    // The sidebar keeps flat/tree as a user preference; tabs always stay flat.
    #[serde(default)]
    pub sidebar_view_mode: SftpSidebarViewMode,
    // Preserve the user's embedded sidebar split without exposing transient
    // drag state in settings.
    #[serde(default = "default_sftp_sidebar_session_fraction")]
    pub sidebar_session_fraction: f32,
    #[serde(default)]
    pub transfer_protocol: FileTransferProtocolPreference,
    pub max_concurrent_transfers: i64,
    pub directory_parallelism: i64,
    pub speed_limit_enabled: bool,
    #[serde(rename = "speedLimitKBps", alias = "speedLimitKbps")]
    pub speed_limit_kbps: i64,
    pub conflict_action: ConflictAction,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Default for SftpSettings {
    fn default() -> Self {
        Self {
            presentation: SftpPresentationPreference::Ask,
            sidebar_view_mode: SftpSidebarViewMode::Flat,
            sidebar_session_fraction: default_sftp_sidebar_session_fraction(),
            transfer_protocol: FileTransferProtocolPreference::Auto,
            max_concurrent_transfers: 3,
            directory_parallelism: 4,
            speed_limit_enabled: false,
            speed_limit_kbps: 0,
            conflict_action: ConflictAction::Ask,
            extra: ExtraFields::new(),
        }
    }
}

fn default_sftp_sidebar_session_fraction() -> f32 {
    0.4
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SftpPresentationPreference {
    #[default]
    Ask,
    Tab,
    Sidebar,
}

/// Remote list presentation for the embedded sidebar browser.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SftpSidebarViewMode {
    #[default]
    Flat,
    Tree,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileTransferProtocolPreference {
    #[default]
    Auto,
    Sftp,
    Scp,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeSettings {
    pub font_family: Option<FontFamily>,
    #[serde(default)]
    pub custom_font_family: String,
    pub cjk_font_family: Option<String>,
    pub font_weight: Option<i64>,
    pub auto_save: bool,
    pub font_size: Option<i64>,
    pub line_height: Option<f64>,
    pub agent_mode: IdeAgentMode,
    pub word_wrap: bool,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Default for IdeSettings {
    fn default() -> Self {
        Self {
            font_family: None,
            custom_font_family: String::new(),
            cjk_font_family: None,
            font_weight: None,
            auto_save: false,
            font_size: None,
            line_height: None,
            agent_mode: IdeAgentMode::Ask,
            word_wrap: false,
            extra: ExtraFields::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconnectSettings {
    pub enabled: bool,
    pub max_attempts: i64,
    pub base_delay_ms: i64,
    pub max_delay_ms: i64,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Default for ReconnectSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_attempts: 5,
            base_delay_ms: 1000,
            max_delay_ms: 15_000,
            extra: ExtraFields::new(),
        }
    }
}

pub const NO_TIMEOUT_SECS: i64 = -1;

pub fn configured_timeout(seconds: i64) -> Option<std::time::Duration> {
    u64::try_from(seconds)
        .ok()
        .map(std::time::Duration::from_secs)
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionPoolSettings {
    pub idle_timeout_secs: i64,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl ConnectionPoolSettings {
    pub const DISCONNECT_IMMEDIATELY_SECS: i64 = -1;

    pub fn idle_timeout(&self) -> Option<std::time::Duration> {
        match self.idle_timeout_secs {
            Self::DISCONNECT_IMMEDIATELY_SECS => Some(std::time::Duration::ZERO),
            seconds if seconds > 0 => configured_timeout(seconds),
            // Released settings use zero for "never", including exported snapshots.
            _ => None,
        }
    }
}

impl Default for ConnectionPoolSettings {
    fn default() -> Self {
        Self {
            idle_timeout_secs: 1800,
            extra: ExtraFields::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsUpstreamProxyProtocol {
    Socks5,
    HttpConnect,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[derive(Default)]
pub enum SettingsUpstreamProxyAuth {
    #[default]
    None,
    Password {
        username: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keychain_id: Option<String>,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsUpstreamProxyConfig {
    pub protocol: SettingsUpstreamProxyProtocol,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub auth: SettingsUpstreamProxyAuth,
    #[serde(default = "default_proxy_remote_dns")]
    pub remote_dns: bool,
    #[serde(default)]
    pub no_proxy: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingsApplicationProxyMode {
    #[default]
    System,
    Direct,
    Shared,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_proxy: Option<SettingsUpstreamProxyConfig>,
    #[serde(default)]
    pub upstream_proxy_disclaimer_accepted: bool,
    #[serde(default)]
    pub application_proxy_mode: SettingsApplicationProxyMode,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NetworkSettingsCompat {
    #[serde(default)]
    upstream_proxy: Option<SettingsUpstreamProxyConfig>,
    #[serde(default)]
    upstream_proxy_disclaimer_accepted: bool,
    #[serde(default)]
    application_proxy_mode: Option<SettingsApplicationProxyMode>,
    #[serde(default)]
    application_proxy_enabled: Option<bool>,
    #[serde(flatten)]
    extra: ExtraFields,
}

impl<'de> Deserialize<'de> for NetworkSettings {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let legacy = NetworkSettingsCompat::deserialize(deserializer)?;
        // Older settings stored only whether the shared proxy handled app traffic.
        let application_proxy_mode = legacy.application_proxy_mode.unwrap_or_else(|| {
            if legacy.application_proxy_enabled.unwrap_or(false) {
                SettingsApplicationProxyMode::Shared
            } else {
                SettingsApplicationProxyMode::System
            }
        });
        Ok(Self {
            upstream_proxy: legacy.upstream_proxy,
            upstream_proxy_disclaimer_accepted: legacy.upstream_proxy_disclaimer_accepted,
            application_proxy_mode,
            extra: legacy.extra,
        })
    }
}

fn default_proxy_remote_dns() -> bool {
    true
}

/// 加密口令门禁的用户偏好。
///
/// 记录哪些账号已经明确表示过「不要再主动弹设置提示」。
///
/// 按账号编号存，而不是单个布尔值：同一台机器上的多个账号必须互不影响——
/// 账号 A 勾过之后，账号 B 登录时仍该被提示，B 从没表达过这个意愿。
/// 这与加密密钥的隔离口径一致（见 `e2ee-vault` 的 `VaultKeychain`）。
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSettings {
    /// 已勾选「下次不再弹」的账号编号。
    #[serde(default)]
    pub setup_prompt_dismissed_users: Vec<i64>,
    /// 已开启云端同步的账号编号。
    ///
    /// 按账号编号存，与「下次不再弹」同一口径：同步开关绑的是某一个账号的
    /// 保险箱，账号 A 开了不该让账号 B 的数据上云。
    ///
    /// 默认关闭——启用 E2EE 与把数据上云是两个正交的选择（见
    /// `taim-doc/鉴权和用户数据加密/端到端加密/design.md` §4.13），
    /// 用户不主动开就不上云。
    #[serde(default)]
    pub cloud_sync_enabled_users: Vec<i64>,
    /// 各账号上次同步完成后的 `vault_version`（版本基线）。
    ///
    /// 通知与周期探测共用的判据：两者读回云端版本号，与这里的基线比对，
    /// 不同才发起同步。
    ///
    /// 按账号编号存，与同步开关同一口径：账号 A 的基线不该被账号 B 比对，
    /// 否则两个账号会互相触发同步。
    ///
    /// 跨进程存活是硬要求：否则每次冷启动都要先全量拉一次才能建立基线，
    /// 用户每次开应用都产生一批流量。
    #[serde(default)]
    pub vault_version_baselines: std::collections::BTreeMap<String, u64>,
}

impl VaultSettings {
    /// 该账号是否已被明确要求不要再弹设置提示。
    pub fn setup_prompt_dismissed(&self, user_id: i64) -> bool {
        self.setup_prompt_dismissed_users.contains(&user_id)
    }

    /// 记下该账号不要再弹设置提示。
    pub fn dismiss_setup_prompt(&mut self, user_id: i64) {
        if !self.setup_prompt_dismissed_users.contains(&user_id) {
            self.setup_prompt_dismissed_users.push(user_id);
        }
    }

    /// 清除该账号「不要再弹设置提示」的标记。
    ///
    /// 订阅生效后要调用：门禁遮罩的语义是「用户还没看见这个提示」，
    /// 不是「用户不许被提示」。用户先前勾掉的是登录时的安全提示，
    /// 订阅后关于已购权益的告知是另一件事，不该被同一个标记吞掉。
    ///
    /// 只清该账号：同一台机器上的其它账号各自表达过各自的意愿。
    pub fn clear_setup_prompt_dismissal(&mut self, user_id: i64) -> bool {
        let before = self.setup_prompt_dismissed_users.len();
        self.setup_prompt_dismissed_users.retain(|id| *id != user_id);
        before != self.setup_prompt_dismissed_users.len()
    }

    /// 该账号是否已开启云端同步。
    pub fn cloud_sync_enabled(&self, user_id: i64) -> bool {
        self.cloud_sync_enabled_users.contains(&user_id)
    }

    /// 帐号页云同步开关的**显示**状态。
    ///
    /// 与持久值分开：持久值记的是用户意图，订阅失效不是用户做出的选择，
    /// 因此不清它（续订后自动恢复为打开靠的就是它）。但显示层必须把
    /// 「已打开且置灰」的自相矛盾组合消掉——订阅失效时显示为关闭。
    ///
    /// 同步触发与通知通道的前置检查仍读 `cloud_sync_enabled`：同步是
    /// 「失败后重试」，失效期间留着即可，续订后自然恢复。
    pub fn cloud_sync_shown_enabled(persisted_enabled: bool, subscribed: bool) -> bool {
        subscribed && persisted_enabled
    }

    /// 开关该账号的云端同步。
    pub fn set_cloud_sync_enabled(&mut self, user_id: i64, enabled: bool) {
        let already_enabled = self.cloud_sync_enabled_users.contains(&user_id);
        if enabled && !already_enabled {
            self.cloud_sync_enabled_users.push(user_id);
        } else if !enabled && already_enabled {
            self.cloud_sync_enabled_users.retain(|id| *id != user_id);
        }
    }

    /// 该账号的版本基线。
    ///
    /// `None` 表示还没有基线：该账号从未同步成功过，或基线属于另一个账号。
    /// 这两种情况都按「云端有本机未同步的变更」处理——先同步一次再谈基线。
    pub fn vault_version_baseline(&self, user_id: i64) -> Option<u64> {
        self.vault_version_baselines.get(&user_id.to_string()).copied()
    }

    /// 记下该账号的版本基线。
    ///
    /// 只在一次同步成功后调用：同步失败时云端状态未知，不猜。
    pub fn set_vault_version_baseline(&mut self, user_id: i64, version: u64) {
        self.vault_version_baselines
            .insert(user_id.to_string(), version);
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentalSettings {
    pub virtual_session_proxy: bool,
    pub gpu_canvas: bool,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Default for ExperimentalSettings {
    fn default() -> Self {
        Self {
            virtual_session_proxy: false,
            gpu_canvas: false,
            extra: ExtraFields::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeybindingSettings {
    pub overrides: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewConnectionSettings {
    pub save_connection: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConfigSettings {
    pub auto_load_hosts: bool,
    #[serde(default)]
    pub auto_sync_hosts: bool,
    #[serde(default)]
    pub allow_proxy_command: bool,
}

impl Default for SshConfigSettings {
    fn default() -> Self {
        Self {
            auto_load_hosts: true,
            auto_sync_hosts: false,
            allow_proxy_command: false,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiscoverySshAuth {
    #[default]
    Password,
    DefaultKey,
    KeyFile(String),
    Certificate { key_path: String, cert_path: String },
    ManagedKey(String),
    Agent,
    TwoFactor,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DiscoverySshPreferences {
    pub auth: DiscoverySshAuth,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passphrase_revision: Option<uuid::Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity_agent: Option<String>,
    pub totp_credential_id: Option<String>,
    pub skip_connection_form: bool,
}

pub const DISCOVERY_SSH_PASSPHRASE_FIELD: &str = "ssh-passphrase";

impl DiscoverySshPreferences {
    pub fn passphrase_account(&self, source: &str) -> Option<String> {
        Some(Self::revision_account(source, self.active_passphrase_revision()?))
    }

    pub(crate) fn revision_account(source: &str, revision: uuid::Uuid) -> String {
        format!("discovery-ssh:{}:{source}:{revision}", source.len())
    }

    pub(crate) fn active_passphrase_revision(&self) -> Option<uuid::Uuid> {
        match self.auth {
            DiscoverySshAuth::DefaultKey | DiscoverySshAuth::KeyFile(_)
            | DiscoverySshAuth::ManagedKey(_) | DiscoverySshAuth::Certificate { .. } => {
                self.passphrase_revision
            }
            _ => None,
        }
    }

    fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiscoverySource {
    pub id: String,
    pub plugin_id: Option<String>,
    pub provider_id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub removal_pending: bool,
    // Rebuild keychain accounts from this source's ID; never persist a raw account to delete.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub retired_secret_revisions: Vec<(String, uuid::Uuid)>,
    pub refresh_minutes: Option<std::num::NonZeroU32>,
    // Manual refresh can retain the user's interval without arming a timer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_refresh_minutes: Option<std::num::NonZeroU32>,
    pub config: Value,
    #[serde(skip_serializing_if = "DiscoverySshPreferences::is_default")]
    pub ssh_preferences: DiscoverySshPreferences,
}

impl DiscoverySource {
    pub fn apply_ssh_policy(
        &mut self,
        provider: &oxideterm_plugin_manifest::discovery::NativePluginDiscoveryProviderDef,
    ) {
        use oxideterm_plugin_manifest::discovery::DiscoveryLaunchKind;
        if !provider.launch_kinds.contains(&DiscoveryLaunchKind::Ssh) {
            self.ssh_preferences = Default::default();
        }
    }
}

impl Default for DiscoverySource {
    fn default() -> Self {
        Self {
            id: String::new(),
            plugin_id: None,
            provider_id: String::new(),
            name: String::new(),
            enabled: true,
            removal_pending: false,
            retired_secret_revisions: Vec::new(),
            refresh_minutes: None,
            last_refresh_minutes: None,
            config: Value::Object(Map::new()),
            ssh_preferences: Default::default(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsSettings {
    pub debug_logging: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostToolsSettings {
    #[serde(default = "default_host_tool_enabled")]
    pub monitor_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub gpu_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub processes_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub services_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub logs_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub tmux_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub docker_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub redis_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub ports_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub schedules_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub filesystems_enabled: bool,
    #[serde(default = "default_host_tool_enabled")]
    pub packages_enabled: bool,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Default for HostToolsSettings {
    fn default() -> Self {
        Self {
            // Existing installations keep their current behavior until the user opts out.
            monitor_enabled: true,
            gpu_enabled: true,
            processes_enabled: true,
            services_enabled: true,
            logs_enabled: true,
            tmux_enabled: true,
            docker_enabled: true,
            redis_enabled: true,
            ports_enabled: true,
            schedules_enabled: true,
            filesystems_enabled: true,
            packages_enabled: true,
            extra: ExtraFields::new(),
        }
    }
}

fn default_host_tool_enabled() -> bool {
    true
}

/// Device-local placement for the main application window.
///
/// `.taim` export and cloud sync use explicit allowlists that intentionally
/// omit this state because monitor coordinates are not portable across devices.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowUiState {
    #[serde(default)]
    pub knowledge_editor: KnowledgeEditorUiState,
    #[serde(default)]
    pub normal_bounds: Option<WindowGeometry>,
    #[serde(default)]
    pub maximized: bool,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum KnowledgeEditorMode {
    #[default]
    Source,
    Preview,
    Split,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KnowledgeEditorUiState {
    pub mode: KnowledgeEditorMode,
    pub source_ratio: f32,
}

impl Default for KnowledgeEditorUiState {
    fn default() -> Self {
        Self {
            mode: KnowledgeEditorMode::Source,
            source_ratio: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowGeometry {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedSettings {
    pub version: u32,
    pub general: GeneralSettings,
    pub terminal: TerminalSettings,
    pub buffer: BufferSettings,
    pub appearance: AppearanceSettings,
    pub connection_defaults: ConnectionDefaults,
    #[serde(rename = "treeUI")]
    pub tree_ui: TreeUiState,
    #[serde(rename = "sidebarUI")]
    pub sidebar_ui: SidebarUiState,
    #[serde(rename = "windowUI", default)]
    pub window_ui: WindowUiState,
    #[serde(default)]
    pub settings_navigation: SettingsNavigationSettings,
    pub ai: AiSettings,
    pub local_terminal: LocalTerminalSettings,
    pub sftp: SftpSettings,
    pub ide: IdeSettings,
    pub reconnect: ReconnectSettings,
    pub connection_pool: ConnectionPoolSettings,
    #[serde(default)]
    pub network: NetworkSettings,
    pub experimental: ExperimentalSettings,
    // Legal acceptance is independent from whether the optional welcome flow is complete.
    #[serde(default)]
    pub onboarding_disclaimer_accepted: bool,
    pub onboarding_completed: bool,
    #[serde(default)]
    pub command_palette_mru: Vec<String>,
    #[serde(default)]
    pub plugin_marketplace_sort: PluginMarketplaceSort,
    #[serde(default)]
    pub keybindings: KeybindingSettings,
    #[serde(default)]
    pub custom_themes: Map<String, Value>,
    #[serde(default)]
    pub agent_roles: Option<Value>,
    #[serde(default)]
    pub new_connection: NewConnectionSettings,
    #[serde(default)]
    pub ssh_config: SshConfigSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discovery_sources: Vec<DiscoverySource>,
    #[serde(default)]
    pub diagnostics: DiagnosticsSettings,
    #[serde(default)]
    pub host_tools: HostToolsSettings,
    #[serde(default)]
    pub vault: VaultSettings,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            version: SETTINGS_SCHEMA_VERSION,
            general: GeneralSettings::default(),
            terminal: TerminalSettings::default(),
            buffer: BufferSettings::default(),
            appearance: AppearanceSettings::default(),
            connection_defaults: ConnectionDefaults::default(),
            tree_ui: TreeUiState::default(),
            sidebar_ui: SidebarUiState::default(),
            window_ui: WindowUiState::default(),
            settings_navigation: SettingsNavigationSettings::default(),
            ai: AiSettings::default(),
            local_terminal: LocalTerminalSettings::default(),
            sftp: SftpSettings::default(),
            ide: IdeSettings::default(),
            reconnect: ReconnectSettings::default(),
            connection_pool: ConnectionPoolSettings::default(),
            network: NetworkSettings::default(),
            experimental: ExperimentalSettings::default(),
            onboarding_disclaimer_accepted: false,
            onboarding_completed: false,
            command_palette_mru: Vec::new(),
            plugin_marketplace_sort: PluginMarketplaceSort::Name,
            keybindings: KeybindingSettings::default(),
            custom_themes: Map::new(),
            agent_roles: None,
            new_connection: NewConnectionSettings::default(),
            ssh_config: SshConfigSettings::default(),
            discovery_sources: Vec::new(),
            diagnostics: DiagnosticsSettings::default(),
            host_tools: HostToolsSettings::default(),
            vault: VaultSettings::default(),
            extra: ExtraFields::new(),
        }
    }
}

impl PersistedSettings {
    pub fn record_command_palette_use(&mut self, command_id: &str) {
        const MAX_COMMAND_PALETTE_MRU_ENTRIES: usize = 20;

        self.command_palette_mru
            .retain(|candidate| candidate != command_id);
        self.command_palette_mru.insert(0, command_id.to_string());
        self.command_palette_mru
            .truncate(MAX_COMMAND_PALETTE_MRU_ENTRIES);
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("settings should serialize")
    }
}

#[cfg(test)]
mod misc_tests {
    use super::{PersistedSettings, SettingsApplicationProxyMode, VaultSettings};
    use crate::DEFAULT_WINDOW_OPACITY;

    #[test]
    fn command_palette_mru_deduplicates_promotes_and_bounds_entries() {
        let mut settings = PersistedSettings::default();
        settings.command_palette_mru = (0..20).map(|index| format!("command-{index}")).collect();

        settings.record_command_palette_use("command-10");
        assert_eq!(settings.command_palette_mru[0], "command-10");
        assert_eq!(settings.command_palette_mru.len(), 20);
        assert_eq!(
            settings
                .command_palette_mru
                .iter()
                .filter(|command| command.as_str() == "command-10")
                .count(),
            1
        );

        settings.record_command_palette_use("new-command");
        assert_eq!(settings.command_palette_mru[0], "new-command");
        assert_eq!(settings.command_palette_mru.len(), 20);
    }

    #[test]
    fn the_vault_setup_prompt_dismissal_is_scoped_by_account() {
        // 同一台机器上的多个账号必须互不影响:账号 A 勾过之后,账号 B 登录时
        // 仍该被提示——B 从没表达过这个意愿。
        let mut settings = PersistedSettings::default();

        settings.vault.dismiss_setup_prompt(1);

        assert!(settings.vault.setup_prompt_dismissed(1));
        assert!(
            !settings.vault.setup_prompt_dismissed(2),
            "标记不得波及其它账号"
        );
    }

    #[test]
    fn dismissing_the_setup_prompt_twice_records_the_account_once() {
        let mut settings = PersistedSettings::default();

        settings.vault.dismiss_setup_prompt(7);
        settings.vault.dismiss_setup_prompt(7);

        assert_eq!(
            settings.vault.setup_prompt_dismissed_users,
            vec![7],
            "重复勾选不得让列表里出现重复项"
        );
    }

    #[test]
    fn the_vault_setup_prompt_dismissal_round_trips_through_the_settings_file() {
        let mut settings = PersistedSettings::default();
        settings.vault.dismiss_setup_prompt(42);

        let serialized = settings.to_value();
        let restored: PersistedSettings =
            serde_json::from_value(serialized).expect("settings should deserialize");

        assert!(
            restored.vault.setup_prompt_dismissed(42),
            "标记必须能跨会话保留,否则下次启动又弹一遍"
        );
        assert!(
            !restored.vault.setup_prompt_dismissed(43),
            "读回后不得凭空调出别的账号的标记"
        );
    }

    #[test]
    fn the_vault_cloud_sync_toggle_is_scoped_by_account() {
        // 同步开关绑的是某一个账号的保险箱:账号 A 开了不该让账号 B 上云。
        let mut settings = PersistedSettings::default();

        settings.vault.set_cloud_sync_enabled(1, true);

        assert!(settings.vault.cloud_sync_enabled(1));
        assert!(
            !settings.vault.cloud_sync_enabled(2),
            "云同步开关不得波及其它账号"
        );
    }

    #[test]
    fn the_vault_cloud_sync_toggle_defaults_to_off() {
        // 启用 E2EE 与数据上云是两个正交的选择:用户没主动开就不上云。
        let settings = PersistedSettings::default();
        assert!(!settings.vault.cloud_sync_enabled(1));
    }

    #[test]
    fn turning_the_vault_cloud_sync_toggle_off_removes_the_account() {
        let mut settings = PersistedSettings::default();
        settings.vault.set_cloud_sync_enabled(7, true);

        settings.vault.set_cloud_sync_enabled(7, false);

        assert!(!settings.vault.cloud_sync_enabled(7));
        assert!(
            settings.vault.cloud_sync_enabled_users.is_empty(),
            "关闭后不得把账号留在开启列表里"
        );
    }

    #[test]
    fn the_vault_cloud_sync_toggle_round_trips_through_the_settings_file() {
        let mut settings = PersistedSettings::default();
        settings.vault.set_cloud_sync_enabled(42, true);

        let serialized = settings.to_value();
        let restored: PersistedSettings =
            serde_json::from_value(serialized).expect("settings should deserialize");

        assert!(
            restored.vault.cloud_sync_enabled(42),
            "开关必须能跨会话保留,否则每次启动都要重开"
        );
        assert!(!restored.vault.cloud_sync_enabled(43));
    }

    #[test]
    fn the_cloud_sync_switch_shows_off_while_the_subscription_is_lapsed() {
        // 订阅失效后开关不能显示为"打开却置灰":那是自相矛盾的一组状态。
        // 持久值仍留着——续订后自动恢复为打开靠的就是它。
        let mut settings = PersistedSettings::default();
        settings.vault.set_cloud_sync_enabled(42, true);

        assert!(
            !VaultSettings::cloud_sync_shown_enabled(settings.vault.cloud_sync_enabled(42), false),
            "订阅失效时必须显示为关闭"
        );
        assert!(
            settings.vault.cloud_sync_enabled(42),
            "订阅失效不得清掉持久值,否则续订后要用户手动重开"
        );
    }

    #[test]
    fn the_cloud_sync_switch_returns_to_on_after_the_subscription_is_restored() {
        // 续订后显示必须自动恢复为打开:持久值没被清,续订时不该要求用户
        // 再点一次开关。
        let mut settings = PersistedSettings::default();
        settings.vault.set_cloud_sync_enabled(42, true);

        assert!(VaultSettings::cloud_sync_shown_enabled(
            settings.vault.cloud_sync_enabled(42),
            true
        ));
    }

    #[test]
    fn the_cloud_sync_switch_stays_off_when_the_user_never_enabled_it() {
        // 没开过的账号订阅生效后仍然显示为关闭:订阅给的是使用权,
        // 不是替用户做出"把数据上云"这个选择。
        let settings = PersistedSettings::default();

        assert!(!VaultSettings::cloud_sync_shown_enabled(
            settings.vault.cloud_sync_enabled(42),
            true
        ));
    }

    #[test]
    fn clearing_the_setup_prompt_dismissal_keeps_the_other_accounts() {
        // 订阅生效只清当前账号的"下次不再弹":同一台机器上的其它账号
        // 各自表达过各自的意愿。
        let mut settings = PersistedSettings::default();
        settings.vault.dismiss_setup_prompt(7);
        settings.vault.dismiss_setup_prompt(8);

        assert!(settings.vault.clear_setup_prompt_dismissal(7));

        assert!(!settings.vault.setup_prompt_dismissed(7));
        assert!(
            settings.vault.setup_prompt_dismissed(8),
            "不得波及其它账号的标记"
        );
    }

    #[test]
    fn clearing_an_absent_setup_prompt_dismissal_reports_no_change() {
        // 没有标记时清除是空操作:调用方靠返回值决定要不要落盘。
        let mut settings = PersistedSettings::default();

        assert!(!settings.vault.clear_setup_prompt_dismissal(7));
    }

    #[test]
    fn the_vault_version_baseline_is_scoped_by_account() {
        // 基线按账号维度隔离:账号 A 的基线不该被账号 B 拿去比对,
        // 否则两个账号会互相触发同步。
        let mut settings = PersistedSettings::default();

        settings.vault.set_vault_version_baseline(1, 42);

        assert_eq!(settings.vault.vault_version_baseline(1), Some(42));
        assert_eq!(
            settings.vault.vault_version_baseline(2),
            None,
            "基线不得波及其它账号"
        );
    }

    #[test]
    fn an_account_without_a_baseline_reads_none() {
        // 从未同步成功过的账号没有基线:通知与探测都要按「云端有未同步变更」
        // 处理,先同步一次再谈基线。
        let settings = PersistedSettings::default();
        assert_eq!(settings.vault.vault_version_baseline(1), None);
    }

    #[test]
    fn the_vault_version_baseline_round_trips_through_the_settings_file() {
        // 基线必须跨进程存活:否则每次冷启动都要先全量拉一次才能建立基线。
        let mut settings = PersistedSettings::default();
        settings.vault.set_vault_version_baseline(42, 7);

        let serialized = settings.to_value();
        let restored: PersistedSettings =
            serde_json::from_value(serialized).expect("settings should deserialize");

        assert_eq!(restored.vault.vault_version_baseline(42), Some(7));
        assert_eq!(restored.vault.vault_version_baseline(43), None);
    }

    #[test]
    fn settings_navigation_groups_round_trip_with_camel_case_key() {
        let mut settings = PersistedSettings::default();
        settings.settings_navigation.groups = vec![
            vec!["terminal".to_string(), "general".to_string()],
            vec!["appearance".to_string()],
        ];

        let serialized = settings.to_value();
        let restored: PersistedSettings =
            serde_json::from_value(serialized.clone()).expect("settings should deserialize");

        assert_eq!(serialized["settingsNavigation"]["groups"][0][0], "terminal");
        assert_eq!(restored.settings_navigation, settings.settings_navigation);
    }

    #[test]
    fn onboarding_disclaimer_acceptance_round_trips_independently() {
        let mut settings = PersistedSettings::default();
        settings.onboarding_disclaimer_accepted = true;

        let serialized = settings.to_value();
        let restored: PersistedSettings =
            serde_json::from_value(serialized.clone()).expect("settings should deserialize");

        assert_eq!(serialized["onboardingDisclaimerAccepted"], true);
        assert!(restored.onboarding_disclaimer_accepted);
        assert!(!restored.onboarding_completed);
    }

    #[test]
    fn missing_settings_fields_preserve_onboarding_appearance_and_ssh_defaults() {
        let mut serialized = PersistedSettings::default().to_value();
        let root = serialized.as_object_mut().unwrap();
        root.remove("onboardingDisclaimerAccepted");
        root.remove("sshConfig");
        serialized["appearance"]
            .as_object_mut()
            .unwrap()
            .remove("showWindowTitlebar");

        let restored: PersistedSettings = serde_json::from_value(serialized).unwrap();

        assert!(!restored.onboarding_disclaimer_accepted);
        assert!(restored.appearance.show_window_titlebar);
        assert_eq!(restored.appearance.window_opacity, DEFAULT_WINDOW_OPACITY);
        assert!(restored.ssh_config.auto_load_hosts);
        assert!(!restored.ssh_config.auto_sync_hosts);
        assert!(!restored.ssh_config.allow_proxy_command);
    }

    #[test]
    fn absent_host_tool_settings_enable_tools_without_overriding_explicit_flags() {
        for monitor_enabled in [None, Some(false)] {
            let mut value = PersistedSettings::default().to_value();
            value.as_object_mut().unwrap().remove("hostTools");
            if let Some(enabled) = monitor_enabled {
                value["hostTools"] = serde_json::json!({"monitorEnabled": enabled});
            }
            let restored: PersistedSettings = serde_json::from_value(value).unwrap();
            let tools = restored.host_tools;
            assert_eq!(tools.monitor_enabled, monitor_enabled.unwrap_or(true));
            assert_eq!(
                [
                    tools.gpu_enabled,
                    tools.processes_enabled,
                    tools.services_enabled,
                    tools.logs_enabled,
                    tools.tmux_enabled,
                    tools.docker_enabled,
                    tools.ports_enabled,
                    tools.schedules_enabled,
                    tools.filesystems_enabled,
                    tools.packages_enabled,
                ],
                [true; 10]
            );
        }
    }

    #[test]
    fn legacy_application_proxy_flag_migrates_to_explicit_routing_mode() {
        let mut serialized = PersistedSettings::default().to_value();
        let network = serialized["network"]
            .as_object_mut()
            .expect("network settings should be an object");
        network.remove("applicationProxyMode");
        network.insert("applicationProxyEnabled".to_string(), true.into());

        let restored: PersistedSettings =
            serde_json::from_value(serialized).expect("legacy settings should deserialize");

        assert_eq!(
            restored.network.application_proxy_mode,
            SettingsApplicationProxyMode::Shared
        );
    }

    #[test]
    fn application_proxy_mode_serializes_without_the_legacy_flag() {
        let mut settings = PersistedSettings::default();
        settings.network.application_proxy_mode = SettingsApplicationProxyMode::Direct;

        let serialized = settings.to_value();

        assert_eq!(serialized["network"]["applicationProxyMode"], "direct");
        assert!(
            serialized["network"]
                .get("applicationProxyEnabled")
                .is_none()
        );
    }
}
