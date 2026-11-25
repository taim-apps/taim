//! E2EE 加密列承载层。
//!
//! 服务端只存密文:`pwd_key` / `private_key` / `encryption_key` 全部由客户端
//! 派生,服务端既不接收派生参数,也不解密任何一列。
//!
//! 依赖方向:`e2ee-vault` 只提供「加密/解密一条记录」的原语与云端 vault 协议,
//! 不认识任何业务领域类型,也不依赖会员登录模块。登录后「设口令页 vs 解锁页」
//! 的分流由 GUI 层编排。

pub mod client;
pub mod config;
pub mod crypto;
pub mod error;
pub mod keychain;
pub mod runtime;
pub mod status;
pub mod types;

use zeroize::Zeroizing;

use crate::crypto::{
    derive_encryption_key, derive_pwd_key, decrypt_private_key, encrypt_private_key,
    generate_x25519_keypair, random_user_salt, ENCRYPTED_PRIVATE_KEY_LEN, NONCE_LEN, USER_SALT_LEN,
};

pub use client::VaultClient;
pub use config::VaultConfig;
pub use crypto::{
    HKDF_INFO_VAULT_ENCRYPTION, HKDF_SALT, MAX_RECORD_PLAINTEXT_LEN, POLY1305_TAG_LEN,
    PRIVATE_KEY_LEN,
};
pub use error::VaultError;
pub use keychain::VaultKeychain;
pub use status::{VaultOp, VaultStatus};
pub use types::{
    VaultCredentials, VaultCredentialsReq, VaultRecord, VaultRecordReq, VaultVersion,
};

/// 解锁（或初始化）后得到的本机缓存内容。
///
/// 三项合起来是本机重新解锁所需的全部材料：数据密钥用于解密记录，
/// 根密钥密文与它的 nonce 用于「不解锁也能验证口令是否正确」的换密流程。
///
/// `encrypted_private_key` 与 `nonce` 必须成对使用：只拿密文本体做自检
/// 必然失败，因为 secretbox 的随机数单独存一列。
pub struct UnlockedVault {
    /// 数据密钥。用于解密每一条记录。
    pub encryption_key: Zeroizing<[u8; 32]>,
    /// 根密钥密文。
    pub encrypted_private_key: Vec<u8>,
    /// 根密钥密文的 nonce。
    pub nonce: Vec<u8>,
}

impl std::fmt::Debug for UnlockedVault {
    /// 只报长度，不报内容。
    ///
    /// 密钥与密文都是敏感值，`Debug` 会被测试断言与日志意外打出来，
    /// 所以这里只暴露长度——足够定位「长度不对」这类问题。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnlockedVault")
            .field("encryption_key_len", &self.encryption_key.len())
            .field("encrypted_private_key_len", &self.encrypted_private_key.len())
            .field("nonce_len", &self.nonce.len())
            .finish()
    }
}

/// 初始化 vault:登录后首次设置加密密码。
///
/// `pwd_key` / `private_key` 全程 `Zeroizing`,函数返回时内存被覆盖。
///
/// 返回值含本机要缓存的三项:数据密钥、根密钥密文、密文 nonce。调用方
/// 一次写齐,免得下次启动还要问服务端要密文。
pub async fn initialize_vault(
    client: &VaultClient,
    encryption_password: &str,
) -> Result<UnlockedVault, VaultError> {
    let user_salt = random_user_salt()?;

    let pwd_key = derive_pwd_key(encryption_password, &user_salt)?;
    let (private_key, public_key) = generate_x25519_keypair()?;
    // nonce 是 secretbox 的入参,必须与密文一起上传,否则服务端存的密文解不开。
    let (encrypted_private_key, nonce) = encrypt_private_key(&private_key, &pwd_key)?;
    let encryption_key = derive_encryption_key(&private_key)?;

    client
        .put_credentials(
            VaultOp::InitializeVault,
            None,
            &user_salt,
            Some(&public_key),
            &encrypted_private_key,
            &nonce,
        )
        .await?;

    Ok(UnlockedVault {
        encryption_key,
        encrypted_private_key: encrypted_private_key.to_vec(),
        nonce: nonce.to_vec(),
    })
}

/// 解锁 vault:用加密密码换出 `encryption_key`。
///
/// 长度校验在这里做:服务端已校验过,但客户端不信任网络。
///
/// 返回值含本机要缓存的三项,与 [`initialize_vault`] 一致：调用方一次写齐。
pub async fn unlock_vault(
    client: &VaultClient,
    encryption_password: &str,
) -> Result<UnlockedVault, VaultError> {
    let status = client.get_vault_status().await?;
    if status.vault_status != VaultStatus::Initialized {
        return Err(VaultError::NotInitialized);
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
    let encryption_key = derive_encryption_key(&private_key)?;

    Ok(UnlockedVault {
        encryption_key,
        encrypted_private_key: encrypted_private_key.to_vec(),
        nonce: nonce.to_vec(),
    })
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
) -> Result<VaultVersion, VaultError> {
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

fn length_error(field: &str, expected: usize) -> VaultError {
    VaultError::Transport(anyhow::anyhow!(
        "{field} 长度应为 {expected} 字节,服务端返回值的长度不合法"
    ))
}
