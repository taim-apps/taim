//! 加密列的本地缓存(平台 Keychain)。
//!
//! 只缓存两项:`encryption_key` 与 `encrypted_private_key`(及其配套 nonce)。
//! `encryption_password` / `pwd_key` / `private_key` **不入盘**——前两者由用户
//! 每次输入派生,后者是根密钥,加密后存服务端即可。
//!
//! 账户名带 `user_id`:同一台机器上的多个 Taim 账号必须互不可见,否则切换
//! 账号会读到上一个账号的密钥。
//!
//! 本模块只交付缓存能力,尚未接入 GUI:解锁流程拿到 `encryption_key` 后要不要
//! 落盘、由谁在登出时清理,属于账号页接线的一部分,接线时补上调用方。

use base64::Engine;
use oxideterm_secret_store::NativeSecretStore;
use zeroize::Zeroizing;

use crate::error::VaultError;

/// Keychain 的 service 名。与 `token-store` 的 `bearer-token` 项分开。
const VAULT_KEYCHAIN_SERVICE: &str = "com.taim.vault";

/// `encryption_key` 的账户名前缀。
const ENCRYPTION_KEY_ACCOUNT_PREFIX: &str = "vault-encryption-key";

/// `encrypted_private_key` 的账户名前缀。
const ENCRYPTED_PRIVATE_KEY_ACCOUNT_PREFIX: &str = "vault-encrypted-private-key";

/// `encrypted_private_key` 配套的 nonce 的账户名前缀。
///
/// nonce 与密文必须成对落库:只存其一会让缓存的密文解不开。
const ENCRYPTED_PRIVATE_KEY_NONCE_ACCOUNT_PREFIX: &str = "vault-encrypted-private-key-nonce";

/// 加密列的本地缓存。
pub struct VaultKeychain {
    store: NativeSecretStore,
    /// 测试用的内存后端。
    ///
    /// 平台钥匙串与开发环境共用,单元测试若真往里写条目,清理不干净就留在用户
    /// 自己的钥匙串上。内存后端让往返断言能观察到「写入后读回的是同一个值」。
    #[cfg(test)]
    test_store: Option<std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>>,
}

impl Default for VaultKeychain {
    fn default() -> Self {
        Self::new()
    }
}

impl VaultKeychain {
    pub fn new() -> Self {
        Self {
            store: NativeSecretStore::new(VAULT_KEYCHAIN_SERVICE),
            #[cfg(test)]
            test_store: Some(Default::default()),
        }
    }

    /// 缓存 `encryption_key`。
    ///
    /// `encryption_key` 是 32 字节二进制,`NativeSecretStore` 的接口收 `&str`,
    /// 故先 Base64 编码再存。
    pub fn store_encryption_key(
        &self,
        user_id: i64,
        encryption_key: &[u8; 32],
    ) -> Result<(), VaultError> {
        let encoded = base64::engine::general_purpose::STANDARD.encode(encryption_key);
        self.store_secret(&encryption_key_account(user_id), &encoded)
            .map_err(|err| {
                VaultError::Transport(anyhow::anyhow!(
                    "failed to cache the vault encryption key: {err:#}"
                ))
            })
    }

    /// 读取 `encryption_key`。
    pub fn load_encryption_key(
        &self,
        user_id: i64,
    ) -> Result<Option<Zeroizing<[u8; 32]>>, VaultError> {
        let Some(encoded) = self.load_secret(&encryption_key_account(user_id))? else {
            return Ok(None);
        };
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded.as_bytes())
            .map_err(|err| {
                VaultError::Transport(anyhow::anyhow!(
                    "the cached vault encryption key is not valid Base64: {err}"
                ))
            })?;
        let key: [u8; 32] = decoded.try_into().map_err(|_| {
            VaultError::Transport(anyhow::anyhow!(
                "the cached vault encryption key must be 32 bytes"
            ))
        })?;
        Ok(Some(Zeroizing::new(key)))
    }

    /// 缓存 `encrypted_private_key` 与它的 nonce。
    ///
    /// 两者成对写入:缺了 nonce,缓存的密文解不开。
    pub fn store_encrypted_private_key(
        &self,
        user_id: i64,
        encrypted_private_key: &[u8],
        nonce: &[u8],
    ) -> Result<(), VaultError> {
        let encoded = base64::engine::general_purpose::STANDARD.encode(encrypted_private_key);
        let encoded_nonce = base64::engine::general_purpose::STANDARD.encode(nonce);
        self.store_secret(&encrypted_private_key_account(user_id), &encoded)?;
        self.store_secret(&encrypted_private_key_nonce_account(user_id), &encoded_nonce)?;
        Ok(())
    }

    /// 读取 `encrypted_private_key` 与它的 nonce。
    ///
    /// 任一项缺失都返回 `None`:半个凭据对缓存没有意义。
    pub fn load_encrypted_private_key(
        &self,
        user_id: i64,
    ) -> Result<Option<(Vec<u8>, Vec<u8>)>, VaultError> {
        let Some(encoded) = self.load_secret(&encrypted_private_key_account(user_id))? else {
            return Ok(None);
        };
        let Some(encoded_nonce) = self.load_secret(&encrypted_private_key_nonce_account(user_id))?
        else {
            return Ok(None);
        };
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded.as_bytes())
            .map_err(|err| {
                VaultError::Transport(anyhow::anyhow!(
                    "the cached encrypted private key is not valid Base64: {err}"
                ))
            })?;
        let decoded_nonce = base64::engine::general_purpose::STANDARD
            .decode(encoded_nonce.as_bytes())
            .map_err(|err| {
                VaultError::Transport(anyhow::anyhow!(
                    "the cached encrypted private key nonce is not valid Base64: {err}"
                ))
            })?;
        Ok(Some((decoded, decoded_nonce)))
    }

    /// 删除该账号的全部缓存项。
    ///
    /// 登出或卸载时调用:缓存项留在盘上就等于把已解锁的凭据留在盘上。
    pub fn clear(&self, user_id: i64) -> Result<(), VaultError> {
        for account in [
            encryption_key_account(user_id),
            encrypted_private_key_account(user_id),
            encrypted_private_key_nonce_account(user_id),
        ] {
            self.delete_secret(&account)?;
        }
        Ok(())
    }

    /// 删除缓存的 `encrypted_private_key` 与它的 nonce，保留 `encryption_key`。
    ///
    /// 改密换掉了盐与口令密钥，服务端存的私钥密文与 nonce 随之换新，本机
    /// 缓存里那份用新口令解不开——留着是错的。但数据密钥没变，删掉它会让
    /// 用户被迫重新解锁，而重新解锁不是改密的后果。
    pub fn clear_encrypted_private_key(&self, user_id: i64) -> Result<(), VaultError> {
        for account in [
            encrypted_private_key_account(user_id),
            encrypted_private_key_nonce_account(user_id),
        ] {
            self.delete_secret(&account)?;
        }
        Ok(())
    }

    /// 写入一项缓存。
    ///
    /// 错误在调用点各自翻译成业务语义,因此这里只透传 `anyhow::Error`。
    fn store_secret(&self, account: &str, secret: &str) -> anyhow::Result<()> {
        #[cfg(test)]
        if let Some(store) = &self.test_store {
            store
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .insert(account.to_string(), secret.to_string());
            return Ok(());
        }
        self.store.store(account, secret)
    }

    /// 读取一项缓存,不存在时返回 `None`。
    fn load_secret(&self, account: &str) -> anyhow::Result<Option<Zeroizing<String>>> {
        #[cfg(test)]
        if let Some(store) = &self.test_store {
            let stored = store
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(account)
                .cloned();
            return Ok(stored.map(Zeroizing::new));
        }
        self.store.get(account)
    }

    /// 删除一项缓存,不存在也算成功。
    fn delete_secret(&self, account: &str) -> anyhow::Result<()> {
        #[cfg(test)]
        if let Some(store) = &self.test_store {
            store
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .remove(account);
            return Ok(());
        }
        self.store.delete(account)
    }
}

fn encryption_key_account(user_id: i64) -> String {
    format!("{ENCRYPTION_KEY_ACCOUNT_PREFIX}:{user_id}")
}

fn encrypted_private_key_account(user_id: i64) -> String {
    format!("{ENCRYPTED_PRIVATE_KEY_ACCOUNT_PREFIX}:{user_id}")
}

fn encrypted_private_key_nonce_account(user_id: i64) -> String {
    format!("{ENCRYPTED_PRIVATE_KEY_NONCE_ACCOUNT_PREFIX}:{user_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_names_are_scoped_by_user_id() {
        // 切换账号后必须读不到上一个账号的密钥:账户名不同是唯一的隔离手段。
        assert_ne!(encryption_key_account(1), encryption_key_account(2));
        assert!(encryption_key_account(1).contains("1"));
        assert!(encryption_key_account(1).ends_with(":1"));
    }

    #[test]
    fn the_three_cached_items_use_distinct_account_names() {
        // 三个前缀不同,否则一项会覆盖另一项。
        let names = [
            encryption_key_account(7),
            encrypted_private_key_account(7),
            encrypted_private_key_nonce_account(7),
        ];
        let mut sorted = names.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 3, "账户名必须互不相同,实际: {names:?}");
    }

    #[test]
    fn cached_encryption_key_round_trips_through_the_store() {
        let keychain = VaultKeychain::new();
        let user_id = 42;
        let expected_key = [0xA5u8; 32];

        keychain.store_encryption_key(user_id, &expected_key).unwrap();

        let loaded = keychain
            .load_encryption_key(user_id)
            .unwrap()
            .expect("写入后必须能读回缓存的密钥");
        assert_eq!(&*loaded, &expected_key);
    }

    #[test]
    fn cached_encrypted_private_key_round_trips_with_its_nonce() {
        let keychain = VaultKeychain::new();
        let user_id = 42;
        let ciphertext = vec![1u8, 2, 3, 250];
        let nonce = vec![9u8, 8, 7];

        keychain
            .store_encrypted_private_key(user_id, &ciphertext, &nonce)
            .unwrap();

        let (loaded_ciphertext, loaded_nonce) = keychain
            .load_encrypted_private_key(user_id)
            .unwrap()
            .expect("写入后必须能读回缓存的密文与 nonce");
        assert_eq!(loaded_ciphertext, ciphertext);
        assert_eq!(loaded_nonce, nonce);
    }

    #[test]
    fn encrypted_private_key_without_nonce_is_not_returned() {
        // 只落库了密文时半个凭据对解不开,必须当成没有缓存,而不是返回一半。
        let keychain = VaultKeychain::new();
        let user_id = 42;
        keychain
            .store_secret(
                &encrypted_private_key_account(user_id),
                &base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3]),
            )
            .unwrap();

        assert!(
            keychain.load_encrypted_private_key(user_id).unwrap().is_none(),
            "缺 nonce 时不得返回半个凭据对"
        );
    }

    #[test]
    fn cached_items_are_isolated_between_users() {
        let keychain = VaultKeychain::new();
        let owner = 1;
        let other = 2;

        keychain.store_encryption_key(owner, &[0x11u8; 32]).unwrap();

        assert!(
            keychain.load_encryption_key(other).unwrap().is_none(),
            "切换账号后不得读到上一个账号的密钥"
        );
    }

    #[test]
    fn clear_removes_only_the_target_account_items() {
        let keychain = VaultKeychain::new();
        let owner = 1;
        let other = 2;
        let key = [0x22u8; 32];

        keychain.store_encryption_key(owner, &key).unwrap();
        keychain
            .store_encrypted_private_key(owner, &[1u8], &[2u8])
            .unwrap();
        keychain.store_encryption_key(other, &key).unwrap();

        keychain.clear(owner).unwrap();

        assert!(
            keychain.load_encryption_key(owner).unwrap().is_none(),
            "清理后不得留下缓存的密钥"
        );
        assert!(
            keychain.load_encrypted_private_key(owner).unwrap().is_none(),
            "清理必须同时删掉密文与 nonce"
        );
        assert!(
            keychain.load_encryption_key(other).unwrap().is_some(),
            "清理不得影响其它账号的缓存"
        );
    }

    #[test]
    fn clearing_the_encrypted_private_key_keeps_the_encryption_key() {
        // 改密后私钥密文过期但数据密钥没变：只删前者，删掉后者会让用户
        // 被迫重新解锁，而重新解锁不是改密的后果。
        let keychain = VaultKeychain::new();
        let user_id = 42;
        let key = [0x33u8; 32];

        keychain.store_encryption_key(user_id, &key).unwrap();
        keychain
            .store_encrypted_private_key(user_id, &[1u8], &[2u8])
            .unwrap();

        keychain.clear_encrypted_private_key(user_id).unwrap();

        assert!(
            keychain.load_encrypted_private_key(user_id).unwrap().is_none(),
            "过期的私钥密文与 nonce 必须一起清掉"
        );
        assert!(
            keychain.load_encryption_key(user_id).unwrap().is_some(),
            "数据密钥没变，不该被改密清掉"
        );
    }

    #[test]
    fn corrupted_cached_encryption_key_is_rejected() {
        // 缓存被写坏时必须报错,而不是把错长度的密钥当成有效密钥交出去。
        let keychain = VaultKeychain::new();
        let user_id = 42;

        keychain
            .store_secret(&encryption_key_account(user_id), "not-base64!!")
            .unwrap();
        assert!(
            keychain.load_encryption_key(user_id).is_err(),
            "非法 Base64 必须报错"
        );

        let short_key = base64::engine::general_purpose::STANDARD.encode([0u8; 31]);
        keychain
            .store_secret(&encryption_key_account(user_id), &short_key)
            .unwrap();
        assert!(
            keychain.load_encryption_key(user_id).is_err(),
            "长度不是 32 字节必须报错"
        );
    }
}
