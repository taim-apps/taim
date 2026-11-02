//! 加密列的密钥派生与加解密封装。
//!
//! 派生链:`encryption_password → pwd_key → private_key → encryption_key`。
//! 每一层都用 `Zeroizing` 包裹,离开作用域时覆盖内存;`sodiumoxide` 自己的
//! 密钥类型(`secretbox::Key` / `Nonce` / `kx::SecretKey`)在 `Drop` 时也会
//! `memzero`,但 `derive_key` / HKDF 的输出是裸数组,不受那层保护。
//!
//! **字节数是跨端硬约定**:改一处必须同时改服务端 DDL 与本文件的常量。

use hkdf::Hkdf;
use sha2::Sha256;
use sodiumoxide::crypto::{kx, pwhash, secretbox};
use zeroize::Zeroizing;

use crate::error::TaimMemberError;

/// 派生 `pwd_key` 用的盐长度。与服务端 `member_user_vault.user_salt` 的
/// `varbinary(16)` 一致。
pub const USER_SALT_LEN: usize = 16;

/// X25519 公钥长度。与 `public_key` 的 `varbinary(32)` 一致。
pub const PUBLIC_KEY_LEN: usize = 32;

/// libsodium secretbox 的 nonce 长度。
pub const NONCE_LEN: usize = 24;

/// Poly1305 认证标签长度。
pub const POLY1305_TAG_LEN: usize = 16;

/// X25519 私钥长度。
pub const PRIVATE_KEY_LEN: usize = 32;

/// `encrypted_private_key` 的总长度:`mac(16B) || ciphertext(32B)` = 48B。
///
/// 这是 libsodium `crypto_secretbox_easy` 的**原始输出**,mac 在前。
/// 改成 `ct || mac` 的布局长度虽同为 48B,切分方式相反,两端会互相解不开。
pub const ENCRYPTED_PRIVATE_KEY_LEN: usize = POLY1305_TAG_LEN + PRIVATE_KEY_LEN;

/// 密文明文长度上限:服务端 `ciphertext` 列 `varbinary(4096)` 减去 16B 标签。
pub const MAX_RECORD_PLAINTEXT_LEN: usize = 4096 - POLY1305_TAG_LEN;

/// HKDF 盐。固定常量,不随 `user_salt` 或密码变化。
pub const HKDF_SALT: &[u8] = b"Taim-v1-kdf";

/// HKDF info 串,标记派生用途。命名空间不得与其它用途重叠。
pub const HKDF_INFO_VAULT_ENCRYPTION: &[u8] = b"vault-encryption-key-v1";

/// libsodium 的一次性初始化。
///
/// `init()` 是幂等的,但必须在任何 `crypto_*` 调用之前完成,否则 libsodium
/// 的函数会直接 `abort()` 整个进程。这里用 `OnceLock` 保证进程内只初始化一次,
/// 调用方不必记住这条约束。
///
/// 显式调用它是可选的:所有 `crypto_*` 函数内部都会先经过
/// [`ensure_sodium_initialized`]。
pub fn init_sodium() -> Result<(), TaimMemberError> {
    ensure_sodium_initialized()
}

/// 保证 libsodium 已初始化。
///
/// 放在每个对外的 `crypto_*` 函数入口,而不是依赖调用方记得调用
/// [`init_sodium`]:漏掉初始化会让 libsodium `abort()` 整个进程,这种失败
/// 模式必须在库内部堵死。
fn ensure_sodium_initialized() -> Result<(), TaimMemberError> {
    static INIT: std::sync::OnceLock<Result<(), ()>> = std::sync::OnceLock::new();
    match INIT.get_or_init(sodiumoxide::init) {
        Ok(()) => Ok(()),
        Err(()) => Err(TaimMemberError::Other(anyhow::anyhow!(
            "libsodium 初始化失败,加密列不可用"
        ))),
    }
}

/// 派生 `pwd_key` = Argon2id(`encryption_password`, `user_salt`),INTERACTIVE 档。
///
/// 参数用 libsodium 的 `OPSLIMIT_INTERACTIVE` / `MEMLIMIT_INTERACTIVE`,
/// 不写死数字——这两者就是"INTERACTIVE 档"的定义,写死会与 libsodium 的
/// 定义漂移。
pub fn derive_pwd_key(
    encryption_password: &str,
    user_salt: &[u8; USER_SALT_LEN],
) -> Result<Zeroizing<[u8; 32]>, TaimMemberError> {
    ensure_sodium_initialized()?;
    let salt = pwhash::argon2id13::Salt(*user_salt);
    let mut key = Zeroizing::new([0u8; 32]);
    pwhash::argon2id13::derive_key(
        key.as_mut(),
        encryption_password.as_bytes(),
        &salt,
        pwhash::argon2id13::OPSLIMIT_INTERACTIVE,
        pwhash::argon2id13::MEMLIMIT_INTERACTIVE,
    )
    .map_err(|()| {
        TaimMemberError::Other(anyhow::anyhow!("Argon2id 派生 pwd_key 失败"))
    })?;
    Ok(key)
}

/// 生成 X25519 keypair。
///
/// 输出:(32B private_key, 32B public_key)。个人 vault 场景下 `public_key`
/// 只入库不参与运算,为 team vault 预留;`private_key` 是 `encryption_key` 的
/// 派生源。
pub fn generate_x25519_keypair() -> Result<(Zeroizing<[u8; 32]>, [u8; PUBLIC_KEY_LEN]), TaimMemberError> {
    ensure_sodium_initialized()?;
    let (public_key, secret_key) = kx::gen_keypair();
    let mut private_key = Zeroizing::new([0u8; PRIVATE_KEY_LEN]);
    private_key.copy_from_slice(&secret_key.0);
    let mut public = [0u8; PUBLIC_KEY_LEN];
    public.copy_from_slice(&public_key.0);
    // `secret_key` / `public_key` 是 sodiumoxide 的类型,`Drop` 时会 memzero,
    // 但 `public_key` 不是秘密,单独复制出来是为了让它活过本函数。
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
) -> Result<([u8; ENCRYPTED_PRIVATE_KEY_LEN], [u8; NONCE_LEN]), TaimMemberError> {
    let key = secretbox::Key::from_slice(pwd_key).ok_or_else(|| {
        TaimMemberError::Other(anyhow::anyhow!("pwd_key 长度非法,无法用于 secretbox"))
    })?;
    let nonce_bytes = random_nonce()?;
    let nonce = secretbox::Nonce::from_slice(&nonce_bytes).ok_or_else(|| {
        TaimMemberError::Other(anyhow::anyhow!("nonce 长度非法,无法用于 secretbox"))
    })?;
    let sealed = secretbox::seal(private_key.as_slice(), &nonce, &key);
    if sealed.len() != ENCRYPTED_PRIVATE_KEY_LEN {
        // 布局变了就是跨端硬约定被破坏,必须在上传前失败而不是发出去让服务端解不开。
        return Err(TaimMemberError::Other(anyhow::anyhow!(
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
) -> Result<Zeroizing<[u8; PRIVATE_KEY_LEN]>, TaimMemberError> {
    let key = secretbox::Key::from_slice(pwd_key).ok_or_else(|| {
        TaimMemberError::Other(anyhow::anyhow!("pwd_key 长度非法,无法用于 secretbox"))
    })?;
    let nonce = secretbox::Nonce::from_slice(nonce).ok_or_else(|| {
        TaimMemberError::Other(anyhow::anyhow!("nonce 长度非法,无法用于 secretbox"))
    })?;
    let opened = secretbox::open(encrypted_private_key.as_slice(), &nonce, &key).map_err(|()| {
        TaimMemberError::Other(anyhow::anyhow!(
            "解密 private_key 失败:加密密码不正确或密文已损坏"
        ))
    })?;
    if opened.len() != PRIVATE_KEY_LEN {
        return Err(TaimMemberError::Other(anyhow::anyhow!(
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
) -> Result<Zeroizing<[u8; 32]>, TaimMemberError> {
    let hk = Hkdf::<Sha256>::new(Some(HKDF_SALT), private_key.as_slice());
    let mut key = Zeroizing::new([0u8; 32]);
    hk.expand(HKDF_INFO_VAULT_ENCRYPTION, key.as_mut())
        .map_err(|_| TaimMemberError::Other(anyhow::anyhow!("HKDF 派生 encryption_key 失败")))?;
    Ok(key)
}

/// 加密 record 明文 → (`ciphertext`, nonce)。
///
/// `ciphertext` 布局:`mac(16B) || 密文`;明文上限
/// [`MAX_RECORD_PLAINTEXT_LEN`] 字节。
pub fn encrypt_record(
    plaintext: &[u8],
    encryption_key: &[u8; 32],
) -> Result<(Vec<u8>, [u8; NONCE_LEN]), TaimMemberError> {
    if plaintext.len() > MAX_RECORD_PLAINTEXT_LEN {
        return Err(TaimMemberError::Other(anyhow::anyhow!(
            "record 明文超出上限 {MAX_RECORD_PLAINTEXT_LEN} 字节,实际 {} 字节",
            plaintext.len()
        )));
    }
    let key = secretbox::Key::from_slice(encryption_key).ok_or_else(|| {
        TaimMemberError::Other(anyhow::anyhow!("encryption_key 长度非法,无法用于 secretbox"))
    })?;
    let nonce_bytes = random_nonce()?;
    let nonce = secretbox::Nonce::from_slice(&nonce_bytes).ok_or_else(|| {
        TaimMemberError::Other(anyhow::anyhow!("nonce 长度非法,无法用于 secretbox"))
    })?;
    let sealed = secretbox::seal(plaintext, &nonce, &key);
    Ok((sealed, nonce_bytes))
}

/// 解密 record → 明文。
///
/// 输入:`ciphertext`(`mac(16) || ct`)+ 24B nonce + 32B `encryption_key`。
pub fn decrypt_record(
    ciphertext: &[u8],
    nonce: &[u8; NONCE_LEN],
    encryption_key: &[u8; 32],
) -> Result<Zeroizing<Vec<u8>>, TaimMemberError> {
    let key = secretbox::Key::from_slice(encryption_key).ok_or_else(|| {
        TaimMemberError::Other(anyhow::anyhow!("encryption_key 长度非法,无法用于 secretbox"))
    })?;
    let nonce = secretbox::Nonce::from_slice(nonce).ok_or_else(|| {
        TaimMemberError::Other(anyhow::anyhow!("nonce 长度非法,无法用于 secretbox"))
    })?;
    let opened = secretbox::open(ciphertext, &nonce, &key).map_err(|()| {
        TaimMemberError::Other(anyhow::anyhow!("解密 record 失败:密钥不匹配或密文已损坏"))
    })?;
    Ok(Zeroizing::new(opened))
}

/// 生成 24B nonce。用 libsodium 的 CSPRNG,不用 `rand`——
/// nonce 重复会直接摧毁 XSalsa20-Poly1305 的安全性。
fn random_nonce() -> Result<[u8; NONCE_LEN], TaimMemberError> {
    ensure_sodium_initialized()?;
    let mut nonce = [0u8; NONCE_LEN];
    sodiumoxide::randombytes::randombytes_into(&mut nonce);
    Ok(nonce)
}

/// 生成 16B 的 `user_salt`。
///
/// 用 libsodium 的 CSPRNG 而不是 `rand`:盐的可预测性会直接削弱
/// Argon2id 的抗离线爆破能力,而 `rand` 的用途声明并不覆盖这种场景。
pub fn random_user_salt() -> Result<[u8; USER_SALT_LEN], TaimMemberError> {
    ensure_sodium_initialized()?;
    let mut salt = [0u8; USER_SALT_LEN];
    sodiumoxide::randombytes::randombytes_into(&mut salt);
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

        // libsodium 的 `secretbox::open` 只认 mac 在前的布局。若本实现改成
        // `ct || mac`,这个 open 会失败 —— 因此该断言同时锁住了布局。
        let key = secretbox::Key::from_slice(pwd_key().as_slice()).unwrap();
        let nonce_obj = secretbox::Nonce::from_slice(&nonce).unwrap();
        let opened = secretbox::open(&encrypted, &nonce_obj, &key).unwrap();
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
