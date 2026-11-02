//! 加密列的枚举取值。
//!
//! 取值必须与后端 `VaultStatusEnum` / `VaultOpEnum` 的字符串完全一致:
//! 后端按字符串比对 `op`,status 是响应体里的裸字符串,两端不统一就会走到
//! "未知 op"分支或让客户端读不到状态。

use serde::{Deserialize, Serialize};

/// 加密列状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultStatus {
    /// 还没有建过 vault,客户端必须先走 `initialize_vault`。
    NotInitialized,
    /// vault 已存在,可以解锁并读写记录。
    Initialized,
}

impl VaultStatus {
    /// 后端返回的裸字符串。与 `serde` 的 `rename_all` 同源,避免两处各写一份
    /// 字面量后悄悄漂移。
    pub fn as_str(self) -> &'static str {
        match self {
            VaultStatus::NotInitialized => "not_initialized",
            VaultStatus::Initialized => "initialized",
        }
    }
}

/// 写凭据时声明的操作类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultOp {
    /// 首次设置加密密码,必须带 `public_key`。
    InitializeVault,
    /// 修改加密密码,不带 `public_key`(私钥不变则公钥不变)。
    ChangePassword,
    /// 轮换加密密钥的协议,由独立方案交付。
    ///
    /// 保留这个变体是为了让后端的 `1_004_003_103`(OP_UNSUPPORTED)**可达**:
    /// 若客户端不认这个字符串,serde 会在请求发出**之前**失败,后端永远收不到
    /// `op="rekey_vault"`,该错误码就成了客户端永远拿不到的死码。
    RekeyVault,
}

impl VaultOp {
    /// 后端比对的 `op` 字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            VaultOp::InitializeVault => "initialize_vault",
            VaultOp::ChangePassword => "change_password",
            VaultOp::RekeyVault => "rekey_vault",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_serializes_to_the_backend_literal() {
        assert_eq!(
            serde_json::to_string(&VaultStatus::NotInitialized).unwrap(),
            "\"not_initialized\""
        );
        assert_eq!(
            serde_json::to_string(&VaultStatus::Initialized).unwrap(),
            "\"initialized\""
        );
    }

    #[test]
    fn op_serializes_to_the_backend_literal() {
        assert_eq!(
            serde_json::to_string(&VaultOp::InitializeVault).unwrap(),
            "\"initialize_vault\""
        );
        assert_eq!(
            serde_json::to_string(&VaultOp::ChangePassword).unwrap(),
            "\"change_password\""
        );
        assert_eq!(
            serde_json::to_string(&VaultOp::RekeyVault).unwrap(),
            "\"rekey_vault\""
        );
    }

    #[test]
    fn op_deserializes_from_the_backend_literal() {
        // 覆盖请求方向的解析:值来自后端或本地存储,不能只保证序列化方向。
        let parsed: VaultOp = serde_json::from_str("\"change_password\"").unwrap();
        assert_eq!(parsed, VaultOp::ChangePassword);
        let parsed: VaultOp = serde_json::from_str("\"rekey_vault\"").unwrap();
        assert_eq!(parsed, VaultOp::RekeyVault);
    }

    #[test]
    fn as_str_agrees_with_serde() {
        // 两处字面量必须同源,否则 serde 的 rename 规则一改就会漂移。
        for status in [VaultStatus::NotInitialized, VaultStatus::Initialized] {
            assert_eq!(status.as_str(), serde_json::to_string(&status).unwrap().trim_matches('"'));
        }
        for op in [
            VaultOp::InitializeVault,
            VaultOp::ChangePassword,
            VaultOp::RekeyVault,
        ] {
            assert_eq!(op.as_str(), serde_json::to_string(&op).unwrap().trim_matches('"'));
        }
    }
}
