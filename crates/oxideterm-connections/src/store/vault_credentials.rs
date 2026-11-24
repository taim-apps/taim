// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! vault 模式下的凭据落点。
//!
//! 本地模式下凭据值进 OS 钥匙串，业务对象上留一个引用 id；vault 模式下
//! 凭据值随业务对象一起进密文，业务对象上没有引用。
//!
//! 两种模式**领域模型是同一份**，差别只在凭据值的落点。因此这一层提供
//! 两组对照的函数：
//!
//! - 写入侧：[`store_auth_secret`] / [`store_upstream_proxy_secret`] /
//!   [`store_proxy_command_secret`] / [`store_privilege_secret`] —— 把值
//!   放到该模式该去的地方。
//! - 读取侧：领域对象自带 `plaintext_*` 字段，读取路径本来就优先读它；
//!   vault 模式下引用字段恒为 `None`，因此读路径自然落到明文字段上。
//!
//! **引用字段在 vault 模式必须清空**：留着引用会让读取路径去钥匙串找一条
//! 根本不存在的东西，表现为「凭据丢失」。

use crate::SecretString;
use crate::totp::TotpCredential;

use super::{
    ManagedSshKey, SavedAuth, SavedPrivilegeCredential, SavedProxyCommand,
    SavedUpstreamProxyAuth,
};

/// 凭据值的落点模式。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CredentialPlacement {
    /// 值进 OS 钥匙串，业务对象留引用 id。
    ///
    /// 非登录用户走这条。
    Keychain,
    /// 值随业务对象走，业务对象上没有引用。
    ///
    /// 登录用户走这条：值与元数据一起进 vault 密文。
    Inline,
}

/// 把主认证凭据的值放到该模式该去的地方。
///
/// 返回落定后的 `SavedAuth`：本地模式引用字段指向钥匙串、明文字段清空；
/// vault 模式引用字段清空、明文字段带值。
pub fn store_auth_secret(
    placement: CredentialPlacement,
    auth: SavedAuth,
    secret: Option<&SecretString>,
) -> SavedAuth {
    match placement {
        CredentialPlacement::Keychain => auth,
        CredentialPlacement::Inline => match auth {
            SavedAuth::Password {
                empty_password,
                ..
            } => SavedAuth::Password {
                empty_password,
                keychain_id: None,
                plaintext_password: secret.cloned(),
            },
            SavedAuth::Key {
                key_path,
                has_passphrase,
                ..
            } => SavedAuth::Key {
                key_path,
                has_passphrase: has_passphrase || secret.is_some(),
                passphrase_keychain_id: None,
                plaintext_passphrase: secret.cloned(),
            },
            SavedAuth::Certificate {
                key_path,
                cert_path,
                has_passphrase,
                ..
            } => SavedAuth::Certificate {
                key_path,
                cert_path,
                has_passphrase: has_passphrase || secret.is_some(),
                passphrase_keychain_id: None,
                plaintext_passphrase: secret.cloned(),
            },
            SavedAuth::ManagedKey { key_id, .. } => SavedAuth::ManagedKey {
                key_id,
                passphrase_keychain_id: None,
                plaintext_passphrase: secret.cloned(),
            },
            other => other,
        },
    }
}

/// 把上游代理凭据的值放到该模式该去的地方。
pub fn store_upstream_proxy_secret(
    placement: CredentialPlacement,
    auth: SavedUpstreamProxyAuth,
    secret: Option<&SecretString>,
) -> SavedUpstreamProxyAuth {
    match placement {
        CredentialPlacement::Keychain => auth,
        CredentialPlacement::Inline => match auth {
            SavedUpstreamProxyAuth::Password { username, .. } => SavedUpstreamProxyAuth::Password {
                username,
                keychain_id: None,
                plaintext_password: secret.cloned(),
            },
            SavedUpstreamProxyAuth::None => SavedUpstreamProxyAuth::None,
        },
    }
}

/// 把 ProxyCommand 的值放到该模式该去的地方。
pub fn store_proxy_command_secret(
    placement: CredentialPlacement,
    command: Option<SavedProxyCommand>,
    secret: Option<&SecretString>,
) -> Option<SavedProxyCommand> {
    let Some(command) = command else {
        return None;
    };
    match placement {
        CredentialPlacement::Keychain => Some(command),
        CredentialPlacement::Inline => Some(SavedProxyCommand {
            keychain_id: None,
            plaintext_command: secret.cloned(),
        }),
    }
}

/// 把提权凭据的值放到该模式该去的地方。
pub fn store_privilege_secret(
    placement: CredentialPlacement,
    credential: SavedPrivilegeCredential,
    secret: Option<&SecretString>,
) -> SavedPrivilegeCredential {
    match placement {
        CredentialPlacement::Keychain => credential,
        CredentialPlacement::Inline => SavedPrivilegeCredential {
            keychain_id: None,
            plaintext_secret: secret.cloned(),
            ..credential
        },
    }
}

/// 把 TOTP 种子的落点定下来。
///
/// TOTP 的种子不进 `plaintext_*` 字段——`TotpCredential` 没有这个字段。
/// vault 模式下种子随记录走，因此落点由**记录**承担，而凭据对象上的
/// 引用字段恒为空。
pub fn store_totp_secret(
    placement: CredentialPlacement,
    credential: &TotpCredential,
    secret: Option<&SecretString>,
) -> TotpCredential {
    match placement {
        CredentialPlacement::Keychain => credential.clone(),
        CredentialPlacement::Inline => TotpCredential {
            secret_reference: String::new(),
            plaintext_secret: secret.cloned().or_else(|| credential.plaintext_secret.clone()),
            ..credential.clone()
        },
    }
}

/// 把托管 SSH 密钥私钥的落点定下来。
///
/// vault 模式下私钥随记录走，对象上的 `plaintext_private_key` 带值，
/// `secret_id` 引用恒为空。本地模式保持原样。
pub fn store_managed_key_secret(
    placement: CredentialPlacement,
    key: &ManagedSshKey,
    secret: Option<&SecretString>,
) -> ManagedSshKey {
    match placement {
        CredentialPlacement::Keychain => key.clone(),
        CredentialPlacement::Inline => ManagedSshKey {
            secret_id: String::new(),
            plaintext_private_key: secret
                .cloned()
                .or_else(|| key.plaintext_private_key.clone()),
            ..key.clone()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn password_auth() -> SavedAuth {
        SavedAuth::Password {
            empty_password: false,
            keychain_id: Some("keychain-1".into()),
            plaintext_password: None,
        }
    }

    #[test]
    fn vault_mode_keeps_the_value_inline_and_clears_the_reference() {
        let secret = SecretString::from("hunter2");
        let auth = store_auth_secret(CredentialPlacement::Inline, password_auth(), Some(&secret));
        match auth {
            SavedAuth::Password {
                keychain_id,
                plaintext_password,
                ..
            } => {
                // 引用必须清空：留着会让读取路径去钥匙串找不存在的东西。
                assert!(keychain_id.is_none());
                assert_eq!(
                    plaintext_password.map(|s| s.expose_secret().to_string()),
                    Some("hunter2".to_string())
                );
            }
            other => panic!("unexpected auth shape: {other:?}"),
        }
    }

    #[test]
    fn keychain_mode_leaves_the_shape_untouched() {
        // 本地模式的落定由钥匙串写入方完成，这里不做形状改动。
        let auth = store_auth_secret(
            CredentialPlacement::Keychain,
            password_auth(),
            Some(&SecretString::from("hunter2")),
        );
        match auth {
            SavedAuth::Password { keychain_id, .. } => {
                assert_eq!(keychain_id.as_deref(), Some("keychain-1"));
            }
            other => panic!("unexpected auth shape: {other:?}"),
        }
    }

    #[test]
    fn vault_mode_marks_a_key_as_having_a_passphrase() {
        let auth = SavedAuth::Key {
            key_path: "/tmp/id_ed25519".into(),
            has_passphrase: false,
            passphrase_keychain_id: Some("keychain-2".into()),
            plaintext_passphrase: None,
        };
        let auth = store_auth_secret(
            CredentialPlacement::Inline,
            auth,
            Some(&SecretString::from("phrase")),
        );
        match auth {
            SavedAuth::Key {
                has_passphrase,
                passphrase_keychain_id,
                plaintext_passphrase,
                ..
            } => {
                assert!(has_passphrase);
                assert!(passphrase_keychain_id.is_none());
                assert!(plaintext_passphrase.is_some());
            }
            other => panic!("unexpected auth shape: {other:?}"),
        }
    }

    #[test]
    fn vault_mode_clears_the_privilege_reference_and_keeps_the_value() {
        let credential = SavedPrivilegeCredential {
            id: "c1".into(),
            connection_id: "conn-1".into(),
            label: "sudo".into(),
            prompt_type: super::super::PrivilegePromptType::Sudo,
            response_mode: super::super::PrivilegeResponseMode::PasswordOnly,
            username_hint: None,
            prompt_patterns: Vec::new(),
            host_patterns: Vec::new(),
            second_factor_patterns: Vec::new(),
            second_factor_user_hint: None,
            totp_credential_id: None,
            keychain_id: Some("privilege-1".into()),
            plaintext_secret: None,
            enabled: true,
            require_click_to_send: false,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        let credential = store_privilege_secret(
            CredentialPlacement::Inline,
            credential,
            Some(&SecretString::from("sudo-pass")),
        );
        assert!(credential.keychain_id.is_none());
        assert_eq!(
            credential
                .plaintext_secret
                .map(|s| s.expose_secret().to_string()),
            Some("sudo-pass".to_string())
        );
    }
}
