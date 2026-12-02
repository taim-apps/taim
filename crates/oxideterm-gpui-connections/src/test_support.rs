// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! 测试夹具：生成一次性私钥文本，供认证路径的用例构造真实密钥文件。

use rand10::{rand_core::UnwrapErr, rngs::SysRng};
use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, PrivateKey};

/// 生成一把未加密的 Ed25519 私钥文本。
pub fn generated_private_key_text() -> String {
    let key_path = std::env::temp_dir().join(format!(
        "taim-connections-test-key-{}.key",
        uuid::Uuid::new_v4()
    ));
    let mut rng = UnwrapErr(SysRng);
    let key = PrivateKey::random(&mut rng, Algorithm::Ed25519).unwrap();
    key.write_openssh_file(&key_path, LineEnding::LF).unwrap();
    let private_key = std::fs::read_to_string(&key_path).unwrap();
    let _ = std::fs::remove_file(key_path);
    private_key
}
