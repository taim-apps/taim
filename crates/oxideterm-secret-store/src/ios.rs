use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD_NO_PAD};
use keyring::{Entry, Error as KeyringError};
use zeroize::Zeroizing;

const VERSIONED_ACCOUNT_PREFIX: &str = "taim-secret-v1:";

pub(super) fn store(service: &str, account: &str, secret: &str) -> Result<()> {
    let versioned_account = versioned_account(account);
    let encoded_secret = Zeroizing::new(STANDARD_NO_PAD.encode(secret.as_bytes()));
    store_password(service, &versioned_account, &encoded_secret)?;

    // 先写新项再删旧项，写入失败时旧凭据仍然可用。
    delete_password(service, account)
}

pub(super) fn get(service: &str, account: &str) -> Result<Option<Zeroizing<String>>> {
    if let Some(secret) = read_versioned_password(service, account)? {
        return Ok(Some(secret));
    }
    read_password(service, account)
}

pub(super) fn delete(service: &str, account: &str) -> Result<()> {
    let versioned_result = delete_password(service, &versioned_account(account));
    let legacy_result = delete_password(service, account);
    versioned_result.and(legacy_result)
}

pub(super) fn exists(service: &str, account: &str) -> Result<bool> {
    if password_exists(service, &versioned_account(account))? {
        return Ok(true);
    }
    password_exists(service, account)
}

fn store_password(service: &str, account: &str, secret: &str) -> Result<()> {
    // Entry 不指定 target，keyring 在 iOS 上只使用默认 keychain 与默认访问组。
    entry(service, account)?
        .set_password(secret)
        .context("failed to store a secret in the iOS keychain")
}

fn read_versioned_password(service: &str, account: &str) -> Result<Option<Zeroizing<String>>> {
    let Some(encoded_secret) = read_password(service, &versioned_account(account))? else {
        return Ok(None);
    };
    decode_versioned_secret(&encoded_secret).map(Some)
}

fn decode_versioned_secret(encoded_secret: &str) -> Result<Zeroizing<String>> {
    let decoded_bytes = Zeroizing::new(
        STANDARD_NO_PAD
            .decode(encoded_secret.as_bytes())
            .context("versioned iOS keychain secret is not valid Base64")?,
    );
    let secret = std::str::from_utf8(decoded_bytes.as_slice())
        .context("versioned iOS keychain secret is not valid UTF-8")?;
    Ok(Zeroizing::new(secret.to_owned()))
}

fn read_password(service: &str, account: &str) -> Result<Option<Zeroizing<String>>> {
    match entry(service, account)?.get_password() {
        Ok(secret) => Ok(Some(Zeroizing::new(secret))),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(error) => Err(error).context("failed to load a secret from the iOS keychain"),
    }
}

fn delete_password(service: &str, account: &str) -> Result<()> {
    match entry(service, account)?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(error) => Err(error).context("failed to delete a secret from the iOS keychain"),
    }
}

fn password_exists(service: &str, account: &str) -> Result<bool> {
    // keyring 的 get_credential 只返回属性引用，不验证项是否存在；读取密码才能判定。
    match entry(service, account)?.get_password() {
        Ok(_) => Ok(true),
        Err(KeyringError::NoEntry) => Ok(false),
        Err(error) => Err(error).context("failed to inspect an iOS keychain entry"),
    }
}

fn versioned_account(account: &str) -> String {
    format!("{VERSIONED_ACCOUNT_PREFIX}{account}")
}

fn entry(service: &str, account: &str) -> Result<Entry> {
    Entry::new(service, account).context("failed to open an iOS keychain entry")
}

#[cfg(test)]
mod tests {
    use super::{STANDARD_NO_PAD, decode_versioned_secret, versioned_account};
    use base64::Engine as _;

    #[test]
    fn versioned_payload_round_trips_unicode_and_multiline_text() {
        let account = versioned_account("connection-id");
        let secret = "line one\n密码";
        let encoded = STANDARD_NO_PAD.encode(secret.as_bytes());

        assert_eq!(account, "taim-secret-v1:connection-id");
        assert!(encoded.is_ascii());
        assert!(!encoded.contains('\n'));
        assert_eq!(decode_versioned_secret(&encoded).unwrap().as_str(), secret);
    }
}
