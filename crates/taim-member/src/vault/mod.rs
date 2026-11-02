//! E2EE 加密列承载层。
//!
//! 服务端只存密文:`pwd_key` / `private_key` / `encryption_key` 全部由客户端
//! 派生,服务端既不接收派生参数,也不解密任何一列。

pub mod client;
pub mod crypto;
pub mod keychain;
pub mod status;
pub mod types;

use zeroize::Zeroizing;

use crate::error::TaimMemberError;
use crate::vault::crypto::{
    derive_encryption_key, derive_pwd_key, decrypt_private_key, encrypt_private_key,
    generate_x25519_keypair, random_user_salt, ENCRYPTED_PRIVATE_KEY_LEN, NONCE_LEN, USER_SALT_LEN,
};

pub use client::VaultClient;
pub use crypto::{
    HKDF_INFO_VAULT_ENCRYPTION, HKDF_SALT, MAX_RECORD_PLAINTEXT_LEN, POLY1305_TAG_LEN,
    PRIVATE_KEY_LEN,
};
pub use keychain::VaultKeychain;
pub use status::{VaultOp, VaultStatus};
pub use types::{
    VaultCredentials, VaultCredentialsReq, VaultRecord, VaultRecordReq, VaultVersion,
};

/// 初始化 vault:登录后首次设置加密密码。
///
/// `pwd_key` / `private_key` 全程 `Zeroizing`,函数返回时内存被覆盖。
pub async fn initialize_vault(
    client: &VaultClient,
    encryption_password: &str,
) -> Result<VaultVersion, TaimMemberError> {
    let user_salt = random_user_salt()?;

    let pwd_key = derive_pwd_key(encryption_password, &user_salt)?;
    let (private_key, public_key) = generate_x25519_keypair()?;
    // nonce 是 secretbox 的入参,必须与密文一起上传,否则服务端存的密文解不开。
    let (encrypted_private_key, nonce) = encrypt_private_key(&private_key, &pwd_key)?;

    client
        .put_credentials(
            VaultOp::InitializeVault,
            None,
            &user_salt,
            Some(&public_key),
            &encrypted_private_key,
            &nonce,
        )
        .await
}

/// 解锁 vault:用加密密码换出 `encryption_key`。
///
/// 长度校验在这里做:服务端已校验过,但客户端不信任网络。
pub async fn unlock_vault(
    client: &VaultClient,
    encryption_password: &str,
) -> Result<Zeroizing<[u8; 32]>, TaimMemberError> {
    let status = client.get_vault_status().await?;
    if status.vault_status != VaultStatus::Initialized {
        return Err(TaimMemberError::VaultNotInitialized);
    }
    let creds = client.get_credentials().await?;

    let user_salt: [u8; USER_SALT_LEN] = creds
        .user_salt
        .try_into()
        .map_err(|_| length_error("user_salt", USER_SALT_LEN))?;
    let encrypted_private_key: [u8; ENCRYPTED_PRIVATE_KEY_LEN] = creds
        .encrypted_private_key
        .try_into()
        .map_err(|_| length_error("encrypted_private_key", ENCRYPTED_PRIVATE_KEY_LEN))?;
    let nonce: [u8; NONCE_LEN] = creds
        .nonce
        .try_into()
        .map_err(|_| length_error("nonce", NONCE_LEN))?;

    let pwd_key = derive_pwd_key(encryption_password, &user_salt)?;
    let private_key = decrypt_private_key(&encrypted_private_key, &nonce, &pwd_key)?;
    derive_encryption_key(&private_key)
}

/// 换加密密码:用旧密码解开私钥,再用新密码重新封装。
///
/// `private_key` 不变故 `encryption_key` 不变,故 records **不需要**重加密。
/// 改密**不吊销** OAuth token,当前设备的会话继续有效;其它设备靠
/// `vault_version` 递增 + 旧密码解密失败感知"密已改"。
///
/// `if_match` 必须是调用方持有的当前 `vault_version`;服务端用它做 CAS,
/// 版本落后时返回 `1_004_003_102`。
pub async fn change_password(
    client: &VaultClient,
    old_password: &str,
    new_password: &str,
    if_match: u32,
) -> Result<VaultVersion, TaimMemberError> {
    let creds = client.get_credentials().await?;
    let old_salt: [u8; USER_SALT_LEN] = creds
        .user_salt
        .try_into()
        .map_err(|_| length_error("user_salt", USER_SALT_LEN))?;
    let old_epk: [u8; ENCRYPTED_PRIVATE_KEY_LEN] = creds
        .encrypted_private_key
        .try_into()
        .map_err(|_| length_error("encrypted_private_key", ENCRYPTED_PRIVATE_KEY_LEN))?;
    let old_nonce: [u8; NONCE_LEN] = creds
        .nonce
        .try_into()
        .map_err(|_| length_error("nonce", NONCE_LEN))?;

    // 旧密码才能解开旧的私钥;新密码只用于重新派生 pwd_key 与重新封装。
    let old_pwd_key = derive_pwd_key(old_password, &old_salt)?;
    let private_key = decrypt_private_key(&old_epk, &old_nonce, &old_pwd_key)?;

    let new_salt = random_user_salt()?;
    let new_pwd_key = derive_pwd_key(new_password, &new_salt)?;
    let (new_epk, new_nonce) = encrypt_private_key(&private_key, &new_pwd_key)?;

    // public_key 不变故不更新:private_key 不变 → public_key 不变 → encryption_key
    // 不变 → records 不需重加密。
    client
        .put_credentials(
            VaultOp::ChangePassword,
            Some(if_match),
            &new_salt,
            None,
            &new_epk,
            &new_nonce,
        )
        .await
}

fn length_error(field: &str, expected: usize) -> TaimMemberError {
    TaimMemberError::Other(anyhow::anyhow!(
        "{field} 长度应为 {expected} 字节,服务端返回值的长度不合法"
    ))
}
