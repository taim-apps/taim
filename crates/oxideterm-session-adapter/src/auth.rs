// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use oxideterm_connections::{ConnectionStore, SavedAuth, SecretString};
use oxideterm_ssh::{AuthMethod, ManagedKeyResolver, SshTransportError};

pub fn auth_method_from_saved_auth(
    store: &ConnectionStore,
    auth: &SavedAuth,
) -> Option<AuthMethod> {
    Some(match auth {
        SavedAuth::Password {
            empty_password: true,
            ..
        } => AuthMethod::password(""),
        SavedAuth::Password {
            plaintext_password: Some(password),
            ..
        } => AuthMethod::password_secret(password.clone().into_zeroizing()),
        SavedAuth::Password {
            keychain_id: Some(_),
            ..
        } => {
            // A retained reference does not prove the credential exists in this device's store.
            // Use the runtime password prompt so its consent and successful-auth save path apply.
            match store.get_saved_auth_password_optional(auth).ok()? {
                Some(password) => AuthMethod::password_secret(password.into_zeroizing()),
                None => AuthMethod::password_prompt(),
            }
        }
        SavedAuth::Password {
            keychain_id: None,
            plaintext_password: None,
            ..
        } => AuthMethod::password_prompt(),
        SavedAuth::Key {
            key_path,
            plaintext_passphrase,
            ..
        } => AuthMethod::key_secret(
            key_path.clone(),
            plaintext_passphrase
                .clone()
                .or_else(|| store.get_saved_auth_passphrase(auth).ok().flatten())
                .map(SecretString::into_zeroizing),
        ),
        SavedAuth::Certificate {
            key_path,
            cert_path,
            plaintext_passphrase,
            ..
        } => AuthMethod::certificate_secret(
            key_path.clone(),
            cert_path.clone(),
            plaintext_passphrase
                .clone()
                .or_else(|| store.get_saved_auth_passphrase(auth).ok().flatten())
                .map(SecretString::into_zeroizing),
        ),
        SavedAuth::ManagedKey {
            key_id,
            passphrase_keychain_id,
            ..
        } => AuthMethod::managed_key_secret(
            key_id.clone(),
            passphrase_keychain_id
                .as_ref()
                .and_then(|_| store.get_saved_auth_passphrase(auth).ok().flatten())
                .map(SecretString::into_zeroizing),
        ),
        // Keyboard-interactive prompts are collected by the runtime prompt handler.
        SavedAuth::KeyboardInteractive => AuthMethod::KeyboardInteractive,
        SavedAuth::Agent => AuthMethod::Agent,
        SavedAuth::KerberosPreferred {
            server_identity,
            delegate_credentials,
            fallback,
        } => AuthMethod::kerberos_preferred(
            auth_method_from_saved_auth(store, fallback)?,
            server_identity.clone(),
            *delegate_credentials,
        ),
    })
}

pub fn managed_key_resolver_from_store(store: &ConnectionStore) -> ManagedKeyResolver {
    // 读取器要带着 vault 后端走：vault 模式下托管密钥只在逐记录密文里，
    // 只带路径的读取路径只能看到整文件，而整文件里没有托管密钥——读取会
    // 以「密钥不存在」失败。
    let reader = store.managed_key_reader();
    Arc::new(move |key_id| {
        reader
            .resolve_material(key_id)
            .map(|(private_key, certificate)| oxideterm_ssh::ManagedKeyMaterial {
                private_key: private_key.into_zeroizing(),
                certificate,
            })
            .map_err(|error| SshTransportError::AuthenticationFailed(error.to_string()))
    })
}
