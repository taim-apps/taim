// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(target_os = "macos")]

use anyhow::{Result, ensure};
use core_foundation::base::{TCFType, ToVoid};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFMutableDictionary;
use core_foundation::string::CFString;
use oxideterm_secret_store::{NativeSecretStore, stored_account_name};
use security_framework_sys::item::{
    kSecAttrAccount, kSecAttrService, kSecAttrSynchronizable, kSecAttrSynchronizableAny, kSecClass,
    kSecClassGenericPassword,
};
use security_framework_sys::keychain_item::SecItemCopyMatching;

/// 查询项在 iCloud 同步库中的归属。
///
/// `kSecAttrSynchronizable` 在查询里是三态的：缺省或 `false` 只匹配**不同步**的项，
/// `true` 只匹配**可同步**的项，`kSecAttrSynchronizableAny` 两者都匹配。
/// 这正是判定"该项会不会被 iCloud 同步"的唯一可靠方式——读回项上的属性字典
/// 并不能区分同步库与不同步库，file-based keychain 的项根本不带这个属性。
fn matches_synchronizable(service: &str, account: &str, synchronizable: bool) -> Result<bool> {
    let mut query = CFMutableDictionary::from_CFType_pairs(&[]);
    query.add(
        &unsafe { CFString::wrap_under_get_rule(kSecClass) }.to_void(),
        &unsafe { CFString::wrap_under_get_rule(kSecClassGenericPassword) }.to_void(),
    );
    query.add(
        &unsafe { CFString::wrap_under_get_rule(kSecAttrService) }.to_void(),
        &CFString::from(service).to_void(),
    );
    query.add(
        &unsafe { CFString::wrap_under_get_rule(kSecAttrAccount) }.to_void(),
        &CFString::from(account).to_void(),
    );
    query.add(
        &unsafe { CFString::wrap_under_get_rule(kSecAttrSynchronizable) }.to_void(),
        &CFBoolean::from(synchronizable).to_void(),
    );

    let mut result: core_foundation::base::CFTypeRef = std::ptr::null();
    // `errSecSuccess` 是 0，`errSecItemNotFound` 是 -25300。
    let status = unsafe {
        SecItemCopyMatching(
            query.to_immutable().as_concrete_TypeRef(),
            &mut result as *mut _,
        )
    };
    match status {
        0 => {
            unsafe { core_foundation::base::CFType::wrap_under_create_rule(result) };
            Ok(true)
        }
        -25300 => Ok(false),
        _ => anyhow::bail!("failed to query the keychain item, status {status}"),
    }
}

/// 确认写入的项存在，且能被 `kSecAttrSynchronizableAny` 命中。
fn exists_in_either_store(service: &str, account: &str) -> Result<bool> {
    let mut query = CFMutableDictionary::from_CFType_pairs(&[]);
    query.add(
        &unsafe { CFString::wrap_under_get_rule(kSecClass) }.to_void(),
        &unsafe { CFString::wrap_under_get_rule(kSecClassGenericPassword) }.to_void(),
    );
    query.add(
        &unsafe { CFString::wrap_under_get_rule(kSecAttrService) }.to_void(),
        &CFString::from(service).to_void(),
    );
    query.add(
        &unsafe { CFString::wrap_under_get_rule(kSecAttrAccount) }.to_void(),
        &CFString::from(account).to_void(),
    );
    query.add(
        &unsafe { CFString::wrap_under_get_rule(kSecAttrSynchronizableAny) }.to_void(),
        &CFBoolean::true_value().to_void(),
    );

    let mut result: core_foundation::base::CFTypeRef = std::ptr::null();
    let status = unsafe {
        SecItemCopyMatching(
            query.to_immutable().as_concrete_TypeRef(),
            &mut result as *mut _,
        )
    };
    match status {
        0 => {
            unsafe { core_foundation::base::CFType::wrap_under_create_rule(result) };
            Ok(true)
        }
        -25300 => Ok(false),
        _ => anyhow::bail!("failed to query the keychain item, status {status}"),
    }
}

/// 写入的 Keychain 项不得被 iCloud 同步走。
///
/// 本仓存的是 SSH 密码等凭据，同步出去等于把密钥送到 iCloud 服务器。
///
/// 这条断言查的是项在**同步库中的归属**而不是项上的属性：file-based keychain
/// (`login.keychain-db`) 的项不带 `kSecAttrSynchronizable` 属性，但归属查询能
/// 判定它确实在"不同步"库里——`kSecAttrSynchronizable=true` 查询不命中、
/// `false` 查询命中，就说明 iCloud Keychain 不会同步它。
///
/// 行为断言而非源码字符串检查：只有真实写进用户 Keychain 的项才能回答这个问题。
#[test]
#[ignore = "touches the current user's macOS keychain"]
fn real_keychain_item_is_not_synchronized_to_icloud() {
    let service = format!("com.oxideterm.test.sync.{}", std::process::id());
    let store = NativeSecretStore::new(service.clone());
    let account = "native-secret-store-sync-attribute";
    let secret = "deadbeef0123";

    let result = (|| -> Result<()> {
        store.store(account, secret)?;
        // 账户名带版本前缀:定位写入的项必须用同一个名字
        let stored_account = stored_account_name(account);
        ensure!(
            exists_in_either_store(&service, &stored_account)?,
            "写入的 Keychain 项必须存在"
        );
        ensure!(
            !matches_synchronizable(&service, &stored_account, true)?,
            "写入的 Keychain 项不能落在 iCloud 可同步库中"
        );
        ensure!(
            matches_synchronizable(&service, &stored_account, false)?,
            "写入的 Keychain 项必须落在非同步库中"
        );
        Ok(())
    })();
    let cleanup = store.delete(account);

    result.expect("real keychain sync attribute check succeeds");
    cleanup.expect("real keychain test entry is removed");
}
