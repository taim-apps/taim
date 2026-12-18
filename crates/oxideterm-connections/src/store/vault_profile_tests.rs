// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 各类配置进 vault 记录的往返测试。
//!
//! 覆盖范围对齐 Cloud Sync 的既有覆盖面：原先留在整文件的十类配置各自
//! 成一条记录。往返测试的核心断言是**信息量相等**——凭据值也要跟着走，
//! 凭据丢了就是数据丢了。
//!
//! 本机状态（`last_used_at`、`pre_connect_command`）留在整文件，不进记录：
//! 它们因机而异，跟着记录走会污染别的设备。

use super::*;

use std::collections::BTreeMap;

use crate::store::vault_payload::{FtpRecordValue, PluginRecordValue, RemoteDesktopRecordValue};

fn secret(value: &str) -> SecretString {
    SecretString::from(value.to_string())
}

/// 一份带凭据的认证：口令内联在记录明文里。
fn inline_password_auth(password: &str) -> SavedAuth {
    SavedAuth::Password {
        empty_password: false,
        keychain_id: None,
        plaintext_password: Some(secret(password)),
    }
}

fn sample_local_terminal() -> LocalTerminalProfile {
    let mut profile = LocalTerminalProfile {
        id: "lterm-1".to_string(),
        name: "Local shell".to_string(),
        group: Some("work".to_string()),
        icon: None,
        color: None,
        icon_background_color: None,
        shell_id: Some("bash".to_string()),
        cwd: Some("/tmp".to_string()),
        pre_connect_command: Some("echo ready".to_string()),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        last_used_at: Some(chrono::Utc::now()),
    };
    profile.id = "lterm-1".to_string();
    profile
}

fn sample_serial() -> SerialProfile {
    let mut profile = SerialProfile::new("COM3", "/dev/tty.usbserial");
    profile.id = "serial-1".to_string();
    profile.pre_connect_command = Some("stty -F /dev/tty.usbserial 115200".to_string());
    profile.last_used_at = Some(chrono::Utc::now());
    profile
}

fn sample_container() -> ContainerProfile {
    let mut profile = ContainerProfile::new(
        "API",
        oxideterm_docker::EngineTarget::DockerSocket {
            socket_path: "/var/run/docker.sock".to_string(),
        },
        "api-server",
        None,
        None,
        oxideterm_docker::ContainerLaunchMode::Shell { shell: None },
    );
    profile.id = "container-1".to_string();
    profile
}

fn sample_ble() -> BleProfile {
    let mut profile = BleProfile::new("Sensor", "180f");
    profile.id = "ble-1".to_string();
    profile.pre_connect_command = Some("hciconfig".to_string());
    profile.last_used_at = Some(chrono::Utc::now());
    profile
}

fn sample_telnet() -> TelnetProfile {
    let mut profile = TelnetProfile::new("Switch", "10.0.0.1", 23);
    profile.id = "telnet-1".to_string();
    profile.upstream_proxy = SavedUpstreamProxyPolicy::Custom {
        proxy: SavedUpstreamProxyConfig {
            protocol: SavedUpstreamProxyProtocol::Socks5,
            host: "proxy.test".to_string(),
            port: 1080,
            auth: SavedUpstreamProxyAuth::Password {
                username: "proxy-user".to_string(),
                keychain_id: None,
                plaintext_password: Some(secret("telnet-proxy-secret")),
            },
            remote_dns: true,
            no_proxy: String::new(),
        },
    };
    profile
}

fn sample_mosh() -> MoshProfile {
    let mut profile = MoshProfile {
        id: "mosh-1".to_string(),
        name: "Mosh host".to_string(),
        group: None,
        notes: None,
        icon: None,
        color: None,
        icon_background_color: None,
        host: "10.0.0.9".to_string(),
        ssh_port: 22,
        username: "me".to_string(),
        auth: inline_password_auth("mosh-secret"),
        proxy_chain: vec![SavedProxyHop {
            totp_credential_id: None,
            host: "jump.test".to_string(),
            port: 2222,
            username: "jump".to_string(),
            auth: inline_password_auth("mosh-hop-secret"),
            agent_forwarding: false,
            identity_agent: None,
            agent_forwarding_socket: None,
            legacy_ssh_compatibility: false,
            ssh_algorithms: SshAlgorithmPreferences::default(),
        }],
        server_executable: "mosh-server".to_string(),
        udp_host_override: None,
        udp_port: MoshUdpPortSelection::Automatic,
        ip_family: MoshIpFamily::Auto,
        prediction: MoshPredictionMode::Adaptive,
        locale: None,
        identity_agent: None,
        legacy_ssh_compatibility: false,
        ssh_algorithms: SshAlgorithmPreferences::default(),
        terminal: ConnectionTerminalOptions::default(),
        pre_connect_command: Some("true".to_string()),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        last_used_at: Some(chrono::Utc::now()),
    };
    profile.id = "mosh-1".to_string();
    profile
}

fn sample_standalone_sftp() -> StandaloneSftpProfile {
    StandaloneSftpProfile {
        id: "sftp-1".to_string(),
        version: CONFIG_VERSION,
        name: "Files".to_string(),
        group: None,
        notes: None,
        icon: None,
        color: None,
        icon_background_color: None,
        host: "files.test".to_string(),
        port: 22,
        username: "me".to_string(),
        auth: inline_password_auth("sftp-secret"),
        connect_timeout_seconds: 30,
        proxy_chain: vec![],
        upstream_proxy: SavedUpstreamProxyPolicy::Custom {
            proxy: SavedUpstreamProxyConfig {
                protocol: SavedUpstreamProxyProtocol::Socks5,
                host: "proxy.test".to_string(),
                port: 1080,
                auth: SavedUpstreamProxyAuth::Password {
                    username: "proxy-user".to_string(),
                    keychain_id: None,
                    plaintext_password: Some(secret("sftp-proxy-secret")),
                },
                remote_dns: true,
                no_proxy: String::new(),
            },
        },
        proxy_command: Some(SavedProxyCommand {
            keychain_id: None,
            plaintext_command: Some(secret("ssh -W %h:%p jump")),
        }),
        identity_agent: None,
        legacy_ssh_compatibility: false,
        ssh_algorithms: SshAlgorithmPreferences::default(),
        initial_remote_path: Some("/srv".to_string()),
        transfer_mode: StandaloneSftpTransferMode::LocalRemote,
        secondary_endpoint: None,
        pre_connect_command: Some("true".to_string()),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        last_used_at: Some(chrono::Utc::now()),
    }
}

fn sample_ftp() -> FtpProfile {
    FtpProfile {
        id: "ftp-1".to_string(),
        name: "Files".to_string(),
        host: "files.test".to_string(),
        port: 21,
        username: "me".to_string(),
        security: FtpSecurity::ExplicitTls,
        initial_path: String::new(),
        connect_timeout_seconds: 30,
        upstream_proxy: SavedUpstreamProxyPolicy::Direct,
        password_keychain_id: None,
        plaintext_password: Some(secret("ftp-secret")),
        group: None,
        notes: None,
        icon: None,
        color: None,
        icon_background_color: None,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        last_used_at: Some(chrono::Utc::now()),
    }
}

fn sample_remote_desktop() -> RemoteDesktopProfile {
    let mut profile = RemoteDesktopProfile::new(
        "Desktop",
        oxideterm_remote_desktop_model::RemoteDesktopProtocol::Rdp,
        "10.0.0.20",
        3389,
    );
    profile.id = "rdp-1".to_string();
    profile.username = Some("me".to_string());
    profile.credential_ref = None;
    profile.plaintext_password = Some(secret("rdp-secret"));
    profile.upstream_proxy = SavedUpstreamProxyPolicy::Custom {
        proxy: SavedUpstreamProxyConfig {
            protocol: SavedUpstreamProxyProtocol::Socks5,
            host: "proxy.test".to_string(),
            port: 1080,
            auth: SavedUpstreamProxyAuth::Password {
                username: "proxy-user".to_string(),
                keychain_id: None,
                plaintext_password: Some(secret("rdp-proxy-secret")),
            },
            remote_dns: true,
            no_proxy: String::new(),
        },
    };
    profile
}

fn sample_plugin() -> PluginConnectionProfile {
    PluginConnectionProfile {
        id: "plugin-1".to_string(),
        plugin_id: "plugin-1".to_string(),
        type_id: "type-1".to_string(),
        name: "Plugin host".to_string(),
        group: None,
        config: BTreeMap::from([(
            "host".to_string(),
            serde_json::json!("api.test"),
        )]),
        credential_refs: BTreeMap::from([("token".to_string(), Some("plugin-ref".to_string()))]),
        plaintext_credentials: BTreeMap::from([("token".to_string(), secret("plugin-secret"))]),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        last_used_at: Some(chrono::Utc::now()),
    }
}

#[test]
fn a_local_terminal_profile_survives_the_round_trip() {
    let entry = vault_codec::local_terminal_to_record(&sample_local_terminal()).unwrap();
    let restored = vault_codec::record_to_local_terminal(&entry).unwrap();

    assert_eq!(restored.id, "lterm-1");
    assert_eq!(restored.name, "Local shell");
    assert_eq!(restored.shell_id.as_deref(), Some("bash"));
    assert_eq!(restored.cwd.as_deref(), Some("/tmp"));
}

#[test]
fn a_serial_profile_survives_the_round_trip() {
    let entry = vault_codec::serial_to_record(&sample_serial()).unwrap();
    let restored = vault_codec::record_to_serial(&entry).unwrap();

    assert_eq!(restored.id, "serial-1");
    assert_eq!(restored.port_path, "/dev/tty.usbserial");
    assert_eq!(restored.baud_rate, 115_200);
}

#[test]
fn a_container_profile_survives_the_round_trip() {
    let entry = vault_codec::container_to_record(&sample_container()).unwrap();
    let restored = vault_codec::record_to_container(&entry).unwrap();

    assert_eq!(restored.id, "container-1");
    assert_eq!(restored.container_name, "api-server");
}

#[test]
fn a_ble_profile_survives_the_round_trip() {
    let entry = vault_codec::ble_to_record(&sample_ble()).unwrap();
    let restored = vault_codec::record_to_ble(&entry).unwrap();

    assert_eq!(restored.id, "ble-1");
    assert_eq!(restored.service_uuid, "180f");
}

#[test]
fn a_telnet_profile_keeps_its_upstream_proxy_password() {
    let entry = vault_codec::telnet_to_record(&sample_telnet()).unwrap();
    let restored = vault_codec::record_to_telnet(&entry).unwrap();

    assert_eq!(restored.id, "telnet-1");
    assert_eq!(restored.host, "10.0.0.1");
    assert_eq!(
        restored
            .upstream_proxy
            .custom_proxy()
            .and_then(|proxy| proxy.auth.plaintext_password().map(|p| p.expose_secret().to_string())),
        Some("telnet-proxy-secret".to_string()),
        "上游代理口令必须随记录走"
    );
}

#[test]
fn a_mosh_profile_keeps_its_own_and_hop_credentials() {
    let entry = vault_codec::mosh_to_record(&sample_mosh()).unwrap();
    let restored = vault_codec::record_to_mosh(&entry).unwrap();

    assert_eq!(restored.id, "mosh-1");
    assert_eq!(
        restored.auth.plaintext_password().map(|p| p.expose_secret().to_string()),
        Some("mosh-secret".to_string())
    );
    assert_eq!(
        restored.proxy_chain[0]
            .auth
            .plaintext_password()
            .map(|p| p.expose_secret().to_string()),
        Some("mosh-hop-secret".to_string()),
        "代理链逐跳凭据必须跟着主凭据一起走"
    );
}

#[test]
fn a_standalone_sftp_profile_keeps_its_credentials() {
    let entry = vault_codec::standalone_sftp_to_record(&sample_standalone_sftp()).unwrap();
    let restored = vault_codec::record_to_standalone_sftp(&entry).unwrap();

    assert_eq!(restored.id, "sftp-1");
    assert_eq!(
        restored.auth.plaintext_password().map(|p| p.expose_secret().to_string()),
        Some("sftp-secret".to_string())
    );
    assert_eq!(
        restored
            .upstream_proxy
            .custom_proxy()
            .and_then(|proxy| proxy.auth.plaintext_password().map(|p| p.expose_secret().to_string())),
        Some("sftp-proxy-secret".to_string())
    );
    assert_eq!(
        restored
            .proxy_command
            .as_ref()
            .and_then(|command| command.plaintext_command.as_ref())
            .map(|value| value.expose_secret().to_string()),
        Some("ssh -W %h:%p jump".to_string())
    );
}

#[test]
fn an_ftp_profile_keeps_its_password() {
    let entry = vault_codec::ftp_to_record(&sample_ftp()).unwrap();
    let restored = vault_codec::record_to_ftp(&entry).unwrap();

    assert_eq!(restored.id, "ftp-1");
    assert_eq!(
        restored
            .plaintext_password
            .as_ref()
            .map(|password| password.expose_secret().to_string()),
        Some("ftp-secret".to_string()),
        "FTP 口令必须随记录走——与主机密码同一套落点"
    );
    assert!(
        restored.password_keychain_id.is_none(),
        "钥匙串引用不应进 vault 记录"
    );
}

#[test]
fn a_remote_desktop_profile_keeps_its_password() {
    let entry = vault_codec::remote_desktop_to_record(&sample_remote_desktop()).unwrap();
    let restored = vault_codec::record_to_remote_desktop(&entry).unwrap();

    assert_eq!(restored.id, "rdp-1");
    assert_eq!(
        restored
            .plaintext_password
            .as_ref()
            .map(|password| password.expose_secret().to_string()),
        Some("rdp-secret".to_string())
    );
    assert!(
        restored.credential_ref.is_none(),
        "钥匙串引用不应进 vault 记录"
    );
    assert_eq!(
        restored
            .upstream_proxy
            .custom_proxy()
            .and_then(|proxy| proxy.auth.plaintext_password().map(|p| p.expose_secret().to_string())),
        Some("rdp-proxy-secret".to_string())
    );
}

#[test]
fn a_plugin_profile_keeps_its_credential_values() {
    let profile = sample_plugin();
    let credentials = BTreeMap::from([("token".to_string(), "plugin-secret".to_string())]);
    let entry = vault_codec::plugin_to_record(&profile, &credentials).unwrap();
    let (restored, restored_credentials) = vault_codec::record_to_plugin(&entry).unwrap();

    assert_eq!(restored.id, "plugin-1");
    assert_eq!(
        restored_credentials.get("token").map(String::as_str),
        Some("plugin-secret"),
        "插件凭据值必须随记录走"
    );
    assert_eq!(
        restored.config.get("host").and_then(|value| value.as_str()),
        Some("api.test"),
        "非凭据配置项仍随记录走"
    );
    assert!(
        restored
            .credential_refs
            .values()
            .all(|reference| reference.is_none()),
        "钥匙串引用不应进 vault 记录"
    );
}

#[test]
fn machine_local_state_stays_out_of_the_records() {
    // `last_used_at` 与 `pre_connect_command` 因机而异，留在整文件。
    let mut data = ConnectionStoreData::default();
    data.local_terminal_profiles.push(sample_local_terminal());
    data.serial_profiles.push(sample_serial());
    data.ble_profiles.push(sample_ble());
    data.mosh_profiles.push(sample_mosh());
    data.standalone_sftp_profiles.push(sample_standalone_sftp());
    data.ftp_profiles.push(sample_ftp());

    let records = vault_partition::partition_data(&data).unwrap();
    let merged = vault_partition::merge_records(&records).unwrap();

    assert!(
        merged.local_terminal_profiles[0].last_used_at.is_none(),
        "使用痕迹不进记录"
    );
    assert!(
        merged.local_terminal_profiles[0].pre_connect_command.is_none(),
        "本机命令不进记录"
    );
    assert!(merged.serial_profiles[0].pre_connect_command.is_none());
    assert!(merged.ble_profiles[0].last_used_at.is_none());
    assert!(merged.mosh_profiles[0].last_used_at.is_none());
    assert!(merged.standalone_sftp_profiles[0].pre_connect_command.is_none());
    assert!(merged.ftp_profiles[0].last_used_at.is_none());
}

#[test]
fn every_profile_type_gets_its_own_record() {
    let mut data = ConnectionStoreData::default();
    data.local_terminal_profiles.push(sample_local_terminal());
    data.serial_profiles.push(sample_serial());
    data.container_profiles.push(sample_container());
    data.ble_profiles.push(sample_ble());
    data.telnet_profiles.push(sample_telnet());
    data.mosh_profiles.push(sample_mosh());
    data.standalone_sftp_profiles.push(sample_standalone_sftp());
    data.ftp_profiles.push(sample_ftp());
    data.remote_desktop_profiles.push(sample_remote_desktop());
    data.plugin_profiles.push(sample_plugin());

    let records = vault_partition::partition_data(&data).unwrap();

    // 十类配置各占一条记录，不按种类聚合。
    assert_eq!(records.len(), 10);
    assert!(records.get("lterm:lterm-1").is_some());
    assert!(records.get("serial:serial-1").is_some());
    assert!(records.get("container:container-1").is_some());
    assert!(records.get("ble:ble-1").is_some());
    assert!(records.get("telnet:telnet-1").is_some());
    assert!(records.get("mosh:mosh-1").is_some());
    assert!(records.get("sftp:sftp-1").is_some());
    assert!(records.get("ftp:ftp-1").is_some());
    assert!(records.get("rdp:rdp-1").is_some());
    assert!(records.get("plugin:plugin-1").is_some());

    for entry in records.iter() {
        assert_eq!(
            VaultRecordKind::from_record_id(&entry.record_id),
            Some(entry.kind),
            "记录标识的前缀必须与种类一致"
        );
    }
}

#[test]
fn a_keychain_reference_never_leaks_into_a_profile_record() {
    // vault 模式下凭据不再存进钥匙串，引用字段必须被清空：
    // 留着引用会让读取路径去钥匙串找一条根本不存在的东西。
    let mut ftp = sample_ftp();
    ftp.password_keychain_id = Some("oxide_ftp_1234".to_string());
    ftp.plaintext_password = None;
    let entry = vault_codec::ftp_to_record(&ftp).unwrap();
    let value: FtpRecordValue = serde_json::from_value(entry.value.clone()).unwrap();
    let metadata: FtpProfile = serde_json::from_value(value.profile).unwrap();
    assert!(
        metadata.password_keychain_id.is_none(),
        "钥匙串引用不应进 vault 记录"
    );

    let mut desktop = sample_remote_desktop();
    desktop.credential_ref = Some("oxide_rdp_1234".to_string());
    desktop.plaintext_password = None;
    let entry = vault_codec::remote_desktop_to_record(&desktop).unwrap();
    let value: RemoteDesktopRecordValue = serde_json::from_value(entry.value.clone()).unwrap();
    let metadata: RemoteDesktopProfile = serde_json::from_value(value.profile).unwrap();
    assert!(
        metadata.credential_ref.is_none(),
        "钥匙串引用不应进 vault 记录"
    );

    let mut plugin = sample_plugin();
    plugin.plaintext_credentials.clear();
    let entry = vault_codec::plugin_to_record(&plugin, &BTreeMap::new()).unwrap();
    let value: PluginRecordValue = serde_json::from_value(entry.value.clone()).unwrap();
    let metadata: PluginConnectionProfile = serde_json::from_value(value.profile).unwrap();
    assert!(
        metadata.credential_refs.values().all(|reference| reference.is_none()),
        "钥匙串引用不应进 vault 记录"
    );
}

#[test]
fn profile_credentials_survive_the_partition_merge_round_trip() {
    let mut data = ConnectionStoreData::default();
    data.telnet_profiles.push(sample_telnet());
    data.mosh_profiles.push(sample_mosh());
    data.standalone_sftp_profiles.push(sample_standalone_sftp());
    data.ftp_profiles.push(sample_ftp());
    data.remote_desktop_profiles.push(sample_remote_desktop());
    data.plugin_profiles.push(sample_plugin());

    let records = vault_partition::partition_data(&data).unwrap();
    let merged = vault_partition::merge_records(&records).unwrap();

    assert_eq!(
        merged.telnet_profiles[0]
            .upstream_proxy
            .custom_proxy()
            .and_then(|proxy| proxy.auth.plaintext_password().map(|p| p.expose_secret().to_string())),
        Some("telnet-proxy-secret".to_string())
    );
    assert_eq!(
        merged.mosh_profiles[0]
            .auth
            .plaintext_password()
            .map(|p| p.expose_secret().to_string()),
        Some("mosh-secret".to_string())
    );
    assert_eq!(
        merged.standalone_sftp_profiles[0]
            .proxy_command
            .as_ref()
            .and_then(|command| command.plaintext_command.as_ref())
            .map(|value| value.expose_secret().to_string()),
        Some("ssh -W %h:%p jump".to_string())
    );
    assert_eq!(
        merged.ftp_profiles[0]
            .plaintext_password
            .as_ref()
            .map(|password| password.expose_secret().to_string()),
        Some("ftp-secret".to_string())
    );
    assert_eq!(
        merged.remote_desktop_profiles[0]
            .plaintext_password
            .as_ref()
            .map(|password| password.expose_secret().to_string()),
        Some("rdp-secret".to_string())
    );
    assert_eq!(
        merged.plugin_profiles[0]
            .plaintext_credentials
            .get("token")
            .map(|value| value.expose_secret().to_string()),
        Some("plugin-secret".to_string())
    );
}
