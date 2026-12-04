// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! vault 分区与合并的往返测试。
//!
//! 往返测试的核心断言是**信息量相等**：一份领域数据拆成记录再合回来，
//! 得到的必须与原样等价。凭据值也要跟着走——凭据丢了就是数据丢了。

use super::*;
use crate::totp::TotpCredential;

fn sample_connection(id: &str, password: &str) -> SavedConnection {
    SavedConnection {
        id: id.to_string(),
        version: CONFIG_VERSION,
        name: format!("Host {id}"),
        group: Some("prod".to_string()),
        notes: Some("multi\nline".to_string()),
        host: "192.168.1.2".to_string(),
        port: 22,
        username: "me".to_string(),
        auth: SavedAuth::Password {
            empty_password: false,
            keychain_id: None,
            plaintext_password: Some(SecretString::from(password)),
        },
        proxy_chain: vec![SavedProxyHop {
            totp_credential_id: None,
            host: "jump.test".to_string(),
            port: 2222,
            username: "jump".to_string(),
            auth: SavedAuth::Password {
                empty_password: false,
                keychain_id: None,
                plaintext_password: Some(SecretString::from("hop-secret")),
            },
            agent_forwarding: false,
            identity_agent: None,
            agent_forwarding_socket: None,
            legacy_ssh_compatibility: false,
            ssh_algorithms: SshAlgorithmPreferences::default(),
        }],
        upstream_proxy: SavedUpstreamProxyPolicy::Custom {
            proxy: SavedUpstreamProxyConfig {
                protocol: SavedUpstreamProxyProtocol::Socks5,
                host: "proxy.test".to_string(),
                port: 1080,
                auth: SavedUpstreamProxyAuth::Password {
                    username: "proxy-user".to_string(),
                    keychain_id: None,
                    plaintext_password: Some(SecretString::from("proxy-secret")),
                },
                remote_dns: true,
                no_proxy: "localhost".to_string(),
            },
        },
        proxy_command: Some(SavedProxyCommand {
            keychain_id: None,
            plaintext_command: Some(SecretString::from("ssh -W %h:%p jump")),
        }),
        options: ConnectionOptions::default(),
        created_at: chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc),
        last_used_at: None,
        updated_at: None,
        color: Some("#ff0000".to_string()),
        icon_background_color: None,
        icon: None,
        tags: vec!["a".to_string(), "b".to_string()],
        post_connect_command: None,
        privilege_credentials: Vec::new(),
    }
}

fn sample_data() -> ConnectionStoreData {
    let mut data = ConnectionStoreData::default();
    data.connections.push(sample_connection("conn-1", "primary-secret"));
    data.totp_credentials.push(TotpCredential {
        id: "totp-1".to_string(),
        name: "MFA".to_string(),
        parameters: crate::totp::TotpParameters::default(),
        prompt_pattern: "password".to_string(),
        enabled: true,
        updated_at: chrono::Utc::now(),
        secret_revision: "rev-1".to_string(),
        secret_reference: String::new(),
        plaintext_secret: None,
    });
    data.managed_ssh_keys.push(ManagedSshKey {
        certificate: None,
        id: "key-1".to_string(),
        secret_id: String::new(),
        name: "Deploy key".to_string(),
        fingerprint: "SHA256:abc".to_string(),
        public_key: "ssh-ed25519 AAAA".to_string(),
        requires_passphrase: false,
        origin: ManagedSshKeyOrigin::OxideImport,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        plaintext_private_key: None,
    });
    data
}

#[test]
fn a_connection_survives_the_partition_merge_round_trip() {
    let data = sample_data();
    let records = vault_partition::partition_data(&data).unwrap();
    let merged = vault_partition::merge_records(&records).unwrap();

    assert_eq!(merged.connections.len(), 1);
    let connection = &merged.connections[0];
    assert_eq!(connection.id, "conn-1");
    assert_eq!(connection.name, "Host conn-1");
    assert_eq!(connection.host, "192.168.1.2");
    assert_eq!(connection.username, "me");
    assert_eq!(connection.group.as_deref(), Some("prod"));
    assert_eq!(connection.notes.as_deref(), Some("multi\nline"));
    assert_eq!(connection.tags, vec!["a".to_string(), "b".to_string()]);
    assert_eq!(connection.color.as_deref(), Some("#ff0000"));
}

#[test]
fn connection_credentials_survive_the_round_trip() {
    let data = sample_data();
    let records = vault_partition::partition_data(&data).unwrap();
    let merged = vault_partition::merge_records(&records).unwrap();

    let connection = &merged.connections[0];
    assert_eq!(
        connection.auth.plaintext_password().map(|p| p.expose_secret().to_string()),
        Some("primary-secret".to_string())
    );
    assert_eq!(
        connection.proxy_chain[0]
            .auth
            .plaintext_password()
            .map(|p| p.expose_secret().to_string()),
        Some("hop-secret".to_string())
    );
    assert_eq!(
        connection
            .upstream_proxy
            .custom_proxy()
            .and_then(|proxy| proxy.auth.plaintext_password().map(|p| p.expose_secret().to_string())),
        Some("proxy-secret".to_string())
    );
    assert_eq!(
        connection
            .proxy_command
            .as_ref()
            .and_then(|command| command.plaintext_command.as_ref())
            .map(|secret| secret.expose_secret().to_string()),
        Some("ssh -W %h:%p jump".to_string())
    );
}

#[test]
fn totp_and_managed_key_records_survive_the_round_trip() {
    let data = sample_data();
    let records = vault_partition::partition_data(&data).unwrap();
    let merged = vault_partition::merge_records(&records).unwrap();

    assert_eq!(merged.totp_credentials.len(), 1);
    assert_eq!(merged.totp_credentials[0].id, "totp-1");
    assert_eq!(merged.totp_credentials[0].name, "MFA");
    assert!(merged.totp_credentials[0].enabled);

    assert_eq!(merged.managed_ssh_keys.len(), 1);
    assert_eq!(merged.managed_ssh_keys[0].id, "key-1");
    assert_eq!(merged.managed_ssh_keys[0].fingerprint, "SHA256:abc");
}

#[test]
fn managed_key_private_key_and_totp_seed_are_written_back_to_the_objects() {
    // 私钥与种子随 vault 记录走：合并时值被取出、对象上只剩引用，不放回
    // 明文字段，重启后就取不到私钥。断言完整原文而不是「非空」——
    // 空字符串也能通过非空断言。
    const PRIVATE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----\n";
    const TOTP_SEED: &str = "JBSWY3DPEHPK3PXP";

    let mut data = sample_data();
    data.managed_ssh_keys[0].plaintext_private_key = Some(SecretString::from(PRIVATE_KEY));
    data.totp_credentials[0].plaintext_secret = Some(SecretString::from(TOTP_SEED));

    let records = vault_partition::partition_data(&data).unwrap();
    let merged = vault_partition::merge_records(&records).unwrap();

    assert_eq!(
        merged.managed_ssh_keys[0]
            .plaintext_private_key
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        Some(PRIVATE_KEY.to_string()),
        "托管私钥必须完整回到对象上"
    );
    assert_eq!(
        merged.totp_credentials[0]
            .plaintext_secret
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        Some(TOTP_SEED.to_string()),
        "TOTP 种子必须完整回到对象上"
    );
}

#[test]
fn a_source_without_an_entry_leaves_the_object_value_untouched() {
    // 来源里没有该实体的条目时保留对象自带的值：空来源不是「没有
    // 凭据」，而是「没有额外来源」。清空会让本机自带的值凭空消失。
    const PRIVATE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nlocal-only\n-----END OPENSSH PRIVATE KEY-----\n";
    const TOTP_SEED: &str = "GEZDGNBVGY3TQOJQ";

    let mut data = sample_data();
    data.managed_ssh_keys[0].plaintext_private_key = Some(SecretString::from(PRIVATE_KEY));
    data.totp_credentials[0].plaintext_secret = Some(SecretString::from(TOTP_SEED));

    let sources = vault_partition::CredentialSources::default();
    vault_partition::apply_secrets(&mut data, &sources);

    assert_eq!(
        data.managed_ssh_keys[0]
            .plaintext_private_key
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        Some(PRIVATE_KEY.to_string()),
        "来源没有该密钥的条目时，自带的私钥不能被清空"
    );
    assert_eq!(
        data.totp_credentials[0]
            .plaintext_secret
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        Some(TOTP_SEED.to_string()),
        "来源没有该凭据的条目时，自带的种子不能被清空"
    );
}

#[test]
fn a_source_entry_without_a_value_leaves_the_object_value_untouched() {
    // 来源里有该实体的条目、但条目里没有值时，仍要保留对象自带的值。
    //
    // 这与「来源里没有该实体的条目」是同一件事：这一路没有额外来源。
    // 迁移时快照凭据来源，对象上已带着私钥的条目也会在来源里留下一个
    // 空值——把这种空来源当成「明确无值」，记录就会被写成没有私钥的样子，
    // 而 vault 模式下受保护存储里并没有这份密钥可读，重启后这把密钥彻底
    // 读不出来。
    const PRIVATE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\ninline-only\n-----END OPENSSH PRIVATE KEY-----\n";
    const TOTP_SEED: &str = "GEZDGNBVGY3TQOJQ";

    let mut data = sample_data();
    data.managed_ssh_keys[0].plaintext_private_key = Some(SecretString::from(PRIVATE_KEY));
    data.totp_credentials[0].plaintext_secret = Some(SecretString::from(TOTP_SEED));

    let mut sources = vault_partition::CredentialSources::default();
    sources
        .managed_key_secrets
        .insert("key-1".to_string(), None);
    sources.totp_secrets.insert("totp-1".to_string(), None);

    let records = vault_partition::partition(&data, &sources).unwrap();

    let key_entry = records.get("key:key-1").expect("托管密钥必须有自己的记录");
    let (key, private_key) = vault_codec::record_to_managed_key(key_entry).unwrap();
    assert_eq!(
        private_key.as_deref(),
        Some(PRIVATE_KEY),
        "来源条目为空时，记录里仍必须带着对象自带的私钥"
    );
    assert_eq!(
        key.id, "key-1",
        "记录里的密钥编号不能因为私钥取值而错位"
    );

    let totp_entry = records.get("totp:totp-1").expect("TOTP 必须有自己的记录");
    let (_totp, seed) = vault_codec::record_to_totp(totp_entry).unwrap();
    assert_eq!(
        seed.as_deref(),
        Some(TOTP_SEED),
        "来源条目为空时，记录里仍必须带着对象自带的种子"
    );
}

#[test]
fn each_business_entity_gets_its_own_record() {
    let data = sample_data();
    let records = vault_partition::partition_data(&data).unwrap();

    // 一条连接 + 一条 TOTP + 一把密钥 = 三条记录，不按种类聚合。
    assert_eq!(records.len(), 3);
    assert!(records.get("conn:conn-1").is_some());
    assert!(records.get("totp:totp-1").is_some());
    assert!(records.get("key:key-1").is_some());
}

#[test]
fn the_record_id_prefix_matches_the_record_kind() {
    let data = sample_data();
    let records = vault_partition::partition_data(&data).unwrap();

    for entry in records.iter() {
        assert_eq!(
            VaultRecordKind::from_record_id(&entry.record_id),
            Some(entry.kind),
            "记录标识的前缀必须与种类一致"
        );
    }
}

#[test]
fn a_keychain_reference_never_leaks_into_a_record() {
    // vault 模式下凭据不再存进钥匙串，引用字段必须被清空：
    // 留着引用会让读取路径去钥匙串找一条根本不存在的东西。
    let mut data = sample_data();
    data.connections[0].auth = SavedAuth::Password {
        empty_password: false,
        keychain_id: Some("oxide_conn_1234".to_string()),
        plaintext_password: None,
    };
    let records = vault_partition::partition_data(&data).unwrap();
    let entry = records.get("conn:conn-1").unwrap();
    let value: super::vault_payload::ConnectionRecordValue =
        serde_json::from_value(entry.value.clone()).unwrap();
    let metadata: SavedConnection = serde_json::from_value(value.connection).unwrap();
    assert!(
        metadata.auth.keychain_id().is_none(),
        "钥匙串引用不应进 vault 记录"
    );
}

#[test]
fn privilege_credentials_land_in_their_own_records() {
    let mut data = sample_data();
    data.connections[0].privilege_credentials.push(SavedPrivilegeCredential {
        id: "priv-1".to_string(),
        connection_id: "conn-1".to_string(),
        label: "sudo".to_string(),
        prompt_type: PrivilegePromptType::Sudo,
        response_mode: PrivilegeResponseMode::PasswordOnly,
        username_hint: None,
        prompt_patterns: Vec::new(),
        host_patterns: Vec::new(),
        second_factor_patterns: Vec::new(),
        second_factor_user_hint: None,
        totp_credential_id: None,
        keychain_id: None,
        plaintext_secret: Some(SecretString::from("sudo-secret")),
        enabled: true,
        require_click_to_send: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    });

    let records = vault_partition::partition_data(&data).unwrap();
    assert!(records.get("priv:conn-1:priv-1").is_some());

    let merged = vault_partition::merge_records(&records).unwrap();
    assert_eq!(merged.connections[0].privilege_credentials.len(), 1);
    assert_eq!(
        merged.connections[0].privilege_credentials[0]
            .plaintext_secret
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        Some("sudo-secret".to_string())
    );
}

#[test]
fn a_ssh_common_privilege_credential_survives_the_round_trip() {
    // SSH 通用作用域的提权凭据不属于任何一条连接，它必须能单独成活。
    let mut data = sample_data();
    data.ssh_common_privilege_credentials.push(SavedPrivilegeCredential {
        id: "common-1".to_string(),
        connection_id: SSH_COMMON_PRIVILEGE_SCOPE_ID.to_string(),
        label: "common".to_string(),
        prompt_type: PrivilegePromptType::Sudo,
        response_mode: PrivilegeResponseMode::PasswordOnly,
        username_hint: None,
        prompt_patterns: Vec::new(),
        host_patterns: Vec::new(),
        second_factor_patterns: Vec::new(),
        second_factor_user_hint: None,
        totp_credential_id: None,
        keychain_id: None,
        plaintext_secret: Some(SecretString::from("common-secret")),
        enabled: true,
        require_click_to_send: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    });

    let records = vault_partition::partition_data(&data).unwrap();
    let merged = vault_partition::merge_records(&records).unwrap();

    assert_eq!(merged.ssh_common_privilege_credentials.len(), 1);
    assert_eq!(
        merged.ssh_common_privilege_credentials[0]
            .plaintext_secret
            .as_ref()
            .map(|secret| secret.expose_secret().to_string()),
        Some("common-secret".to_string())
    );
}

#[test]
fn an_empty_store_partitions_into_no_records() {
    let records = vault_partition::partition_data(&ConnectionStoreData::default()).unwrap();
    assert!(records.is_empty());
}

#[test]
fn merging_records_replaces_rather_than_appends() {
    // 同名的实体以记录为准：合并的结果不是叠在旧数据上。
    let data = sample_data();
    let records = vault_partition::partition_data(&data).unwrap();
    let (merged, _) = vault_partition::merge(&records, &data).unwrap();
    assert_eq!(merged.connections.len(), 1);
    assert_eq!(merged.totp_credentials.len(), 1);
    assert_eq!(merged.managed_ssh_keys.len(), 1);
}

#[test]
fn merging_records_keeps_the_local_entities_the_records_do_not_have() {
    // 本地独有的实体要留下：门禁未通过时用户可能已经在本地建好连接，
    // 直接丢弃等于让用户白建一次。
    let mut data = sample_data();
    data.connections.push(sample_connection("conn-local-only", "local-secret"));
    data.totp_credentials.push(TotpCredential {
        id: "totp-local-only".to_string(),
        name: "Local MFA".to_string(),
        parameters: crate::totp::TotpParameters::default(),
        prompt_pattern: "password".to_string(),
        enabled: true,
        updated_at: chrono::Utc::now(),
        secret_revision: "rev-local".to_string(),
        secret_reference: String::new(),
        plaintext_secret: None,
    });

    // 记录集只含第一条连接与那条 TOTP，第二条只在本地。
    let records = vault_partition::partition_data(&sample_data()).unwrap();
    let (merged, _) = vault_partition::merge(&records, &data).unwrap();

    assert_eq!(merged.connections.len(), 2);
    assert!(
        merged.connections.iter().any(|c| c.id == "conn-local-only"),
        "记录里没有的本地连接必须保留"
    );
    assert_eq!(merged.totp_credentials.len(), 2);
    assert!(
        merged
            .totp_credentials
            .iter()
            .any(|c| c.id == "totp-local-only"),
        "记录里没有的本地 TOTP 必须保留"
    );
}

#[test]
fn merging_records_prefers_the_record_over_the_local_entity_of_the_same_name() {
    // 同名以记录为准：记录是云端同步来的权威版本。
    let mut local = sample_data();
    local.connections[0].name = "Local stale name".to_string();

    let records = vault_partition::partition_data(&sample_data()).unwrap();
    let (merged, _) = vault_partition::merge(&records, &local).unwrap();

    assert_eq!(merged.connections.len(), 1);
    assert_eq!(
        merged.connections[0].name, "Host conn-1",
        "同名实体必须取记录里的那份"
    );
}
