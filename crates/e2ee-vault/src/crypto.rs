//! 加密列的密钥派生与加解密封装。
//!
//! 派生链:`encryption_password → pwd_key → private_key → encryption_key`。
//! 每一层都用 `Zeroizing` 包裹,离开作用域时覆盖内存;内部临时密钥由所用
//! 密码学 crate 在 `Drop` 时清零,但派生结果是裸数组,不受那层保护。
//!
//! **字节数是跨端硬约定**:改一处必须同时改服务端 DDL 与本文件的常量。

use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use sha2::Sha256;
use x25519_dalek::StaticSecret;
use xsalsa20poly1305::{
    aead::{Aead, KeyInit},
    XSalsa20Poly1305,
};
use zeroize::Zeroizing;

use crate::error::VaultError;

/// 派生 `pwd_key` 用的盐长度。与服务端 `member_user_vault.user_salt` 的
/// `varbinary(16)` 一致。
pub const USER_SALT_LEN: usize = 16;

/// X25519 公钥长度。与 `public_key` 的 `varbinary(32)` 一致。
pub const PUBLIC_KEY_LEN: usize = 32;

/// XSalsa20-Poly1305 的 nonce 长度。
pub const NONCE_LEN: usize = 24;

/// Poly1305 认证标签长度。
pub const POLY1305_TAG_LEN: usize = 16;

/// X25519 私钥长度。
pub const PRIVATE_KEY_LEN: usize = 32;

/// `encrypted_private_key` 的总长度:`mac(16B) || ciphertext(32B)` = 48B。
///
/// 这是 NaCl `crypto_secretbox_easy` 的**原始输出**,mac 在前。
/// 改成 `ct || mac` 的布局长度虽同为 48B,切分方式相反,两端会互相解不开。
pub const ENCRYPTED_PRIVATE_KEY_LEN: usize = POLY1305_TAG_LEN + PRIVATE_KEY_LEN;

/// 密文明文长度上限:服务端 `ciphertext` 列 `varbinary(4096)` 减去 16B 标签。
pub const MAX_RECORD_PLAINTEXT_LEN: usize = 4096 - POLY1305_TAG_LEN;

/// HKDF 盐。固定常量,不随 `user_salt` 或密码变化。
pub const HKDF_SALT: &[u8] = b"Taim-v1-kdf";

/// HKDF info 串,标记派生用途。命名空间不得与其它用途重叠。
pub const HKDF_INFO_VAULT_ENCRYPTION: &[u8] = b"vault-encryption-key-v1";

/// libsodium INTERACTIVE 档的 Argon2id 内存参数,单位为 KiB。
/// 数值来自 `crypto_pwhash_argon2id_MEMLIMIT_INTERACTIVE`;写成常量是为了
/// 在不引入 `libsodium-sys` 的前提下保持派生字节完全一致。
const ARGON2ID_M_COST: u32 = 64 * 1024;
/// libsodium INTERACTIVE 档的迭代次数 `OPSLIMIT_INTERACTIVE`。
const ARGON2ID_T_COST: u32 = 2;
/// libsodium `crypto_pwhash_argon2id` 固定使用单路并行。
const ARGON2ID_P_COST: u32 = 1;

/// 派生 `pwd_key` = Argon2id(`encryption_password`, `user_salt`),INTERACTIVE 档。
///
/// 参数逐项对齐 libsodium 的 `OPSLIMIT_INTERACTIVE` /
/// `MEMLIMIT_INTERACTIVE` 与 Argon2id v1.3;字节结果必须与原 libsodium
/// 实现一致,否则既有 vault 无法解锁。
pub fn derive_pwd_key(
    encryption_password: &str,
    user_salt: &[u8; USER_SALT_LEN],
) -> Result<Zeroizing<[u8; 32]>, VaultError> {
    let params = Params::new(
        ARGON2ID_M_COST,
        ARGON2ID_T_COST,
        ARGON2ID_P_COST,
        Some(32),
    )
    .map_err(|_| VaultError::Transport(anyhow::anyhow!("Argon2id 参数非法")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(encryption_password.as_bytes(), user_salt, key.as_mut())
        .map_err(|_| {
            VaultError::Transport(anyhow::anyhow!("Argon2id 派生 pwd_key 失败"))
        })?;
    Ok(key)
}

/// 生成 X25519 keypair。
///
/// 输出:(32B private_key, 32B public_key)。个人 vault 场景下 `public_key`
/// 只入库不参与运算,为 team vault 预留;`private_key` 是 `encryption_key` 的
/// 派生源。
pub fn generate_x25519_keypair() -> Result<(Zeroizing<[u8; 32]>, [u8; PUBLIC_KEY_LEN]), VaultError> {
    let mut private_key = Zeroizing::new([0u8; PRIVATE_KEY_LEN]);
    getrandom::fill(private_key.as_mut()).map_err(|_| {
        VaultError::Transport(anyhow::anyhow!("X25519 私钥随机数生成失败"))
    })?;
    // 私钥只在此处生成,不复用;`to_bytes()` 返回未 clamp 的原始随机字节,
    // 与 libsodium `randombytes_buf` 的生成方式一致。
    let secret = StaticSecret::from(*private_key);
    let public = x25519_dalek::PublicKey::from(&secret).to_bytes();
    Ok((private_key, public))
}

/// 加密 private_key → (`encrypted_private_key`, nonce)。
///
/// `encrypted_private_key` 布局:`mac(16B) || ciphertext(32B)` = 48B。
///
/// nonce 是 `secretbox::seal` 的**入参**,不在输出字节里,必须一并产出并
/// 落库——少了它,服务端存的密文**无法解开**。
pub fn encrypt_private_key(
    private_key: &[u8; PRIVATE_KEY_LEN],
    pwd_key: &[u8; 32],
) -> Result<([u8; ENCRYPTED_PRIVATE_KEY_LEN], [u8; NONCE_LEN]), VaultError> {
    let cipher = XSalsa20Poly1305::new(pwd_key.into());
    let nonce_bytes = random_nonce()?;
    let sealed = cipher
        .encrypt((&nonce_bytes).into(), private_key.as_slice())
        .map_err(|_| VaultError::Transport(anyhow::anyhow!("secretbox 加密失败")))?;
    if sealed.len() != ENCRYPTED_PRIVATE_KEY_LEN {
        // 布局变了就是跨端硬约定被破坏,必须在上传前失败而不是发出去让服务端解不开。
        return Err(VaultError::Transport(anyhow::anyhow!(
            "encrypted_private_key 长度应为 {ENCRYPTED_PRIVATE_KEY_LEN} 字节,实际 {} 字节",
            sealed.len()
        )));
    }
    let mut encrypted = [0u8; ENCRYPTED_PRIVATE_KEY_LEN];
    encrypted.copy_from_slice(&sealed);
    Ok((encrypted, nonce_bytes))
}

/// 解密 `encrypted_private_key` → private_key。
///
/// 输入:48B `encrypted_private_key` + 24B nonce + 32B `pwd_key`。
///
/// 解密失败只说明"密码不对或密文被改过",两种情况客户端的处置相同
/// (重新输入密码),故只回一个错误,不带区分二者的细节。
pub fn decrypt_private_key(
    encrypted_private_key: &[u8; ENCRYPTED_PRIVATE_KEY_LEN],
    nonce: &[u8; NONCE_LEN],
    pwd_key: &[u8; 32],
) -> Result<Zeroizing<[u8; PRIVATE_KEY_LEN]>, VaultError> {
    let cipher = XSalsa20Poly1305::new(pwd_key.into());
    let opened = cipher
        .decrypt(nonce.into(), encrypted_private_key.as_slice())
        .map_err(|_| {
            VaultError::Transport(anyhow::anyhow!(
                "解密 private_key 失败:加密密码不正确或密文已损坏"
            ))
        })?;
    if opened.len() != PRIVATE_KEY_LEN {
        return Err(VaultError::Transport(anyhow::anyhow!(
            "解密出的 private_key 长度应为 {PRIVATE_KEY_LEN} 字节,实际 {} 字节",
            opened.len()
        )));
    }
    let mut private_key = Zeroizing::new([0u8; PRIVATE_KEY_LEN]);
    private_key.copy_from_slice(&opened);
    Ok(private_key)
}

/// 派生 `encryption_key` = HKDF-SHA256(`private_key`, `HKDF_SALT`, `HKDF_INFO_VAULT_ENCRYPTION`)。
///
/// HKDF 是确定性函数:同一个 `private_key` 必然派生出同一个
/// `encryption_key`,这正是"改密码不需要重加密 records"的前提。
pub fn derive_encryption_key(
    private_key: &[u8; PRIVATE_KEY_LEN],
) -> Result<Zeroizing<[u8; 32]>, VaultError> {
    let hk = Hkdf::<Sha256>::new(Some(HKDF_SALT), private_key.as_slice());
    let mut key = Zeroizing::new([0u8; 32]);
    hk.expand(HKDF_INFO_VAULT_ENCRYPTION, key.as_mut())
        .map_err(|_| VaultError::Transport(anyhow::anyhow!("HKDF 派生 encryption_key 失败")))?;
    Ok(key)
}

/// 加密 record 明文 → (`ciphertext`, nonce)。
///
/// `ciphertext` 布局:`mac(16B) || 密文`;明文上限
/// [`MAX_RECORD_PLAINTEXT_LEN`] 字节。
pub fn encrypt_record(
    plaintext: &[u8],
    encryption_key: &[u8; 32],
) -> Result<(Vec<u8>, [u8; NONCE_LEN]), VaultError> {
    if plaintext.len() > MAX_RECORD_PLAINTEXT_LEN {
        return Err(VaultError::Transport(anyhow::anyhow!(
            "record 明文超出上限 {MAX_RECORD_PLAINTEXT_LEN} 字节,实际 {} 字节",
            plaintext.len()
        )));
    }
    let cipher = XSalsa20Poly1305::new(encryption_key.into());
    let nonce_bytes = random_nonce()?;
    let sealed = cipher
        .encrypt((&nonce_bytes).into(), plaintext)
        .map_err(|_| VaultError::Transport(anyhow::anyhow!("secretbox 加密失败")))?;
    Ok((sealed, nonce_bytes))
}

/// 解密 record → 明文。
///
/// 输入:`ciphertext`(`mac(16) || ct`)+ 24B nonce + 32B `encryption_key`。
pub fn decrypt_record(
    ciphertext: &[u8],
    nonce: &[u8; NONCE_LEN],
    encryption_key: &[u8; 32],
) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    let cipher = XSalsa20Poly1305::new(encryption_key.into());
    let opened = cipher
        .decrypt(nonce.into(), ciphertext)
        .map_err(|_| {
            VaultError::Transport(anyhow::anyhow!("解密 record 失败:密钥不匹配或密文已损坏"))
        })?;
    Ok(Zeroizing::new(opened))
}

/// 生成 24B nonce。nonce 重复会直接摧毁 XSalsa20-Poly1305 的安全性。
fn random_nonce() -> Result<[u8; NONCE_LEN], VaultError> {
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(|_| {
        VaultError::Transport(anyhow::anyhow!("nonce 随机数生成失败"))
    })?;
    Ok(nonce)
}

/// 生成 16B 的 `user_salt`。
///
/// 盐必须来自 CSPRNG:可预测的盐会直接削弱 Argon2id 的抗离线爆破能力。
pub fn random_user_salt() -> Result<[u8; USER_SALT_LEN], VaultError> {
    let mut salt = [0u8; USER_SALT_LEN];
    getrandom::fill(&mut salt).map_err(|_| {
        VaultError::Transport(anyhow::anyhow!("user_salt 随机数生成失败"))
    })?;
    Ok(salt)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn pwd_key() -> Zeroizing<[u8; 32]> {
        Zeroizing::new([7u8; 32])
    }

    #[test]
    fn encrypted_private_key_is_48_bytes_with_mac_in_front() {
        let (encrypted, nonce) = encrypt_private_key(&[1u8; PRIVATE_KEY_LEN], &pwd_key()).unwrap();
        assert_eq!(encrypted.len(), ENCRYPTED_PRIVATE_KEY_LEN);
        assert_eq!(encrypted.len(), 48);
        assert_eq!(nonce.len(), NONCE_LEN);

        // 把标签当成固定独立预期:libsodium/NaCl 的 `crypto_secretbox_easy`
        // 输出就是 mac 在前,若实现改成 `ct || mac`,这里会直接失败。
        let cipher = XSalsa20Poly1305::new(pwd_key().as_slice().into());
        let opened = cipher.decrypt((&nonce).into(), encrypted.as_slice()).unwrap();
        assert_eq!(opened, vec![1u8; PRIVATE_KEY_LEN]);
    }

    #[test]
    fn encrypt_private_key_round_trips() {
        let original = [3u8; PRIVATE_KEY_LEN];
        let (encrypted, nonce) = encrypt_private_key(&original, &pwd_key()).unwrap();
        let decrypted = decrypt_private_key(&encrypted, &nonce, &pwd_key()).unwrap();
        assert_eq!(*decrypted, original);
    }

    #[test]
    fn decrypt_private_key_rejects_a_wrong_password() {
        let (encrypted, nonce) = encrypt_private_key(&[3u8; PRIVATE_KEY_LEN], &pwd_key()).unwrap();
        let wrong = Zeroizing::new([8u8; 32]);
        assert!(
            decrypt_private_key(&encrypted, &nonce, &wrong).is_err(),
            "错误的 pwd_key 必须解不开"
        );
    }

    #[test]
    fn decrypt_private_key_rejects_a_tampered_ciphertext() {
        let (mut encrypted, nonce) = encrypt_private_key(&[3u8; PRIVATE_KEY_LEN], &pwd_key()).unwrap();
        encrypted[0] ^= 0xff;
        assert!(
            decrypt_private_key(&encrypted, &nonce, &pwd_key()).is_err(),
            "被改动的密文必须解不开"
        );
    }

    #[test]
    fn derive_encryption_key_is_deterministic() {
        let private_key = [5u8; PRIVATE_KEY_LEN];
        let first = derive_encryption_key(&private_key).unwrap();
        let second = derive_encryption_key(&private_key).unwrap();
        assert_eq!(*first, *second);
        assert_ne!(*first, [0u8; 32]);
    }

    #[test]
    fn derive_encryption_key_differs_for_different_private_keys() {
        let a = derive_encryption_key(&[5u8; PRIVATE_KEY_LEN]).unwrap();
        let b = derive_encryption_key(&[6u8; PRIVATE_KEY_LEN]).unwrap();
        assert_ne!(*a, *b);
    }

    #[test]
    fn record_round_trips_byte_for_byte() {
        let key = derive_encryption_key(&[5u8; PRIVATE_KEY_LEN]).unwrap();
        let plaintext = b"ssh host entry \xe4\xb8\xad\xe6\x96\x87";
        let (ciphertext, nonce) = encrypt_record(plaintext, &key).unwrap();
        assert_eq!(ciphertext.len(), plaintext.len() + POLY1305_TAG_LEN);
        let decrypted = decrypt_record(&ciphertext, &nonce, &key).unwrap();
        assert_eq!(*decrypted, plaintext);
    }

    #[test]
    fn record_nonce_is_fresh_for_each_encryption() {
        let key = derive_encryption_key(&[5u8; PRIVATE_KEY_LEN]).unwrap();
        let (_, first) = encrypt_record(b"same plaintext", &key).unwrap();
        let (_, second) = encrypt_record(b"same plaintext", &key).unwrap();
        assert_ne!(first, second, "nonce 重复会摧毁 AEAD 安全性");
    }

    #[test]
    fn encrypt_record_rejects_oversized_plaintext() {
        let key = derive_encryption_key(&[5u8; PRIVATE_KEY_LEN]).unwrap();
        let oversized = vec![0u8; MAX_RECORD_PLAINTEXT_LEN + 1];
        assert!(
            encrypt_record(&oversized, &key).is_err(),
            "超长明文必须在上传前被拦下"
        );
    }

    #[test]
    fn pwd_key_derivation_is_deterministic_for_the_same_salt() {
        let salt = [1u8; USER_SALT_LEN];
        let first = derive_pwd_key("correct horse", &salt).unwrap();
        let second = derive_pwd_key("correct horse", &salt).unwrap();
        assert_eq!(*first, *second);
    }

    #[test]
    fn pwd_key_derivation_depends_on_both_password_and_salt() {
        let salt = [1u8; USER_SALT_LEN];
        let other_salt = [2u8; USER_SALT_LEN];
        let base = derive_pwd_key("correct horse", &salt).unwrap();
        assert_ne!(*base, *derive_pwd_key("wrong horse", &salt).unwrap());
        assert_ne!(*base, *derive_pwd_key("correct horse", &other_salt).unwrap());
    }

    #[test]
    fn generated_keypair_has_the_expected_lengths() {
        let (private_key, public_key) = generate_x25519_keypair().unwrap();
        assert_eq!(private_key.len(), PRIVATE_KEY_LEN);
        assert_eq!(public_key.len(), PUBLIC_KEY_LEN);
    }

    #[test]
    fn generated_keypairs_differ() {
        let (_, first) = generate_x25519_keypair().unwrap();
        let (_, second) = generate_x25519_keypair().unwrap();
        assert_ne!(first, second);
    }
}
