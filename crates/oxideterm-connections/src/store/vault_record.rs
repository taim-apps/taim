// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! vault 记录的业务模型：记录种类、`record_id` 命名规则与本地落盘信封。
//!
//! 这一层只定义**形状**，不做加密也不做落盘。加密由 `e2ee-vault` 提供，
//! 落盘由 [`super::backend_vault`] 提供。
//!
//! 依赖方向：`e2ee-vault` 不认识这些类型，本模块也不认识 `e2ee-vault` 的
//! 内部结构——它只依赖 `e2ee-vault` 暴露的加解密原语。

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};

/// 一条 vault 记录的业务种类。
///
/// 种类决定 `record_id` 前缀与明文的反序列化目标。种类**只由客户端
/// 承载**——服务端表里没有种类列，`record_id` 的前缀是判种类的唯一依据。
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultRecordKind {
    /// 主机连接记录。
    Connection,
    /// TOTP 种子记录。
    Totp,
    /// 托管 SSH 密钥记录。
    ManagedKey,
    /// 提权凭据记录。
    PrivilegeCredential,
    /// 本地终端配置记录。
    LocalTerminal,
    /// 串口配置记录。
    Serial,
    /// 容器配置记录。
    Container,
    /// BLE 配置记录。
    Ble,
    /// Telnet 配置记录。
    Telnet,
    /// Mosh 配置记录。
    Mosh,
    /// 独立 SFTP 配置记录。
    StandaloneSftp,
    /// FTP 配置记录。
    Ftp,
    /// 远程桌面配置记录。
    RemoteDesktop,
    /// 插件连接配置记录。
    Plugin,
}

impl VaultRecordKind {
    /// `record_id` 的前缀。
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Connection => "conn",
            Self::Totp => "totp",
            Self::ManagedKey => "key",
            Self::PrivilegeCredential => "priv",
            Self::LocalTerminal => "lterm",
            Self::Serial => "serial",
            Self::Container => "container",
            Self::Ble => "ble",
            Self::Telnet => "telnet",
            Self::Mosh => "mosh",
            Self::StandaloneSftp => "sftp",
            Self::Ftp => "ftp",
            Self::RemoteDesktop => "rdp",
            Self::Plugin => "plugin",
        }
    }

    /// 从 `record_id` 前缀反推种类。
    ///
    /// 前缀是判定种类的唯一依据：`record_id` 的其余部分是业务标识，
    /// 业务标识的形状各实体不同（UUID、远程桌面标识等），靠它反推不可靠。
    pub fn from_record_id(record_id: &str) -> Option<Self> {
        let (prefix, _) = record_id.split_once(':')?;
        match prefix {
            "conn" => Some(Self::Connection),
            "totp" => Some(Self::Totp),
            "key" => Some(Self::ManagedKey),
            "priv" => Some(Self::PrivilegeCredential),
            "lterm" => Some(Self::LocalTerminal),
            "serial" => Some(Self::Serial),
            "container" => Some(Self::Container),
            "ble" => Some(Self::Ble),
            "telnet" => Some(Self::Telnet),
            "mosh" => Some(Self::Mosh),
            "sftp" => Some(Self::StandaloneSftp),
            "ftp" => Some(Self::Ftp),
            "rdp" => Some(Self::RemoteDesktop),
            "plugin" => Some(Self::Plugin),
            _ => None,
        }
    }
}

/// 记录标识的最大长度。
///
/// 服务端 `record_id` 列是 `varchar(64)`，超长会被截断或报错。
pub const VAULT_RECORD_ID_MAX_LEN: usize = 64;

/// 构造 `record_id`。
///
/// 形状是 `种类前缀:业务标识`。用冒号不用斜杠：斜杠在 URL 路径段里有
/// 分隔语义，而 `record_id` 会直接进 `PUT /records/{recordId}` 的路径。
/// 冒号在路径段内是普通字符，且 base64url 不含冒号，解析无歧义。
///
/// 业务标识**允许含冒号**：提权凭据的标识是「作用域 + 凭据编号」，而
/// 作用域本身可能是 `ssh:common` 这类带冒号的常量。种类只由**第一个**
/// 冒号前的前缀决定（见 [`VaultRecordKind::from_record_id`]），后面的冒号
/// 都在业务标识内部，不影响种类判定。
pub fn vault_record_id(kind: VaultRecordKind, entity_id: &str) -> Result<String> {
    if entity_id.is_empty() {
        bail!("vault 记录的业务标识不能为空");
    }
    let record_id = format!("{}:{}", kind.prefix(), entity_id);
    if record_id.len() > VAULT_RECORD_ID_MAX_LEN {
        bail!(
            "vault 记录标识长度 {} 超过上限 {VAULT_RECORD_ID_MAX_LEN}",
            record_id.len()
        );
    }
    Ok(record_id)
}

/// 一条本地 vault 记录的落盘信封。
///
/// 信封是自包含的：文件里带着 `record_id`、种类与密文，读回时不需要
/// 外部索引。目录列表即全部记录——不设独立索引文件，因此不存在
/// 「索引与密文不一致」这一类状态。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultRecordFile {
    /// 信封格式标识。用于将来格式演进时识别旧文件。
    pub format: String,
    /// 信封格式版本。
    pub version: u32,
    /// 记录标识。
    pub record_id: String,
    /// 记录种类。
    pub kind: VaultRecordKind,
    /// AEAD 随机数，与 `ciphertext` 成对。
    pub nonce: String,
    /// AEAD 密文，libsodium secretbox 原始输出。
    pub ciphertext: String,
    /// 记录内置版本，由客户端自管。
    pub record_version: u32,
}

/// 本地 vault 记录的落盘格式标识。
pub const VAULT_RECORD_FILE_FORMAT: &str = "taim.vault.record";
/// 本地 vault 记录的落盘格式版本。
pub const VAULT_RECORD_FILE_VERSION: u32 = 1;

/// 一条 vault 记录的明文载荷。
///
/// 明文是**自描述**的：它带上种类，业务层据此反序列化成对应的领域类型。
/// 这样云端拉来的记录不需要额外上下文就能判断该解成什么。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultRecordPayload {
    /// 记录种类。
    pub kind: VaultRecordKind,
    /// 业务实体的稳定标识。
    pub entity_id: String,
    /// 业务对象本身。各领域类型的 JSON 形态。
    pub value: serde_json::Value,
}

impl VaultRecordPayload {
    /// 构造载荷。
    pub fn new(
        kind: VaultRecordKind,
        entity_id: impl Into<String>,
        value: serde_json::Value,
    ) -> Self {
        Self {
            kind,
            entity_id: entity_id.into(),
            value,
        }
    }

    /// 序列化成明文字节。
    ///
    /// 明文长度受服务端密文列上限约束，超限在**加密前**拦截，
    /// 让用户看到可操作的提示，而不是让服务端返回长度错误。
    pub fn to_plaintext(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).context("failed to serialize vault record payload")
    }

    /// 从明文字节解析载荷。
    pub fn from_plaintext(bytes: &[u8]) -> Result<Self> {
        serde_json::from_slice(bytes).context("failed to parse vault record payload")
    }
}

/// 一条已被删除的 vault 记录。
///
/// 删除是**物理删除**：记录文件没了，但服务端同步需要知道「这条被删过」。
/// 没有墓碑的话，「本地删了但没上传」与「云端有但本地没有」无法区分——
/// 后者在新设备首次拉取时是常态，前者才是删除。
///
/// 墓碑带记录版本：删除时把版本推进一格，这样远端那次更晚的修改
/// （版本更大）仍然能覆盖删除，避免两台设备来回拉锯。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultTombstone {
    /// 记录标识。
    pub record_id: String,
    /// 删除时的记录版本。
    pub version: u32,
}

/// 一批 vault 记录按键值对索引。
///
/// 按 `record_id` 排序，使序列化结果确定——同一批记录两次导出的字节
/// 必须一致，否则「记录有没有变」的判断会被无意义的顺序抖动干扰。
#[derive(Clone, Debug, Default)]
pub struct VaultRecordSet {
    records: BTreeMap<String, VaultRecordEntry>,
}

/// 一条已解密的 vault 记录。
#[derive(Clone, Debug)]
pub struct VaultRecordEntry {
    /// 记录标识。
    pub record_id: String,
    /// 记录种类。
    pub kind: VaultRecordKind,
    /// 业务实体的稳定标识。
    pub entity_id: String,
    /// 记录内置版本。
    pub record_version: u32,
    /// 业务对象本身。
    pub value: serde_json::Value,
}

impl VaultRecordSet {
    /// 新建空集合。
    pub fn new() -> Self {
        Self::default()
    }

    /// 插入或覆盖一条记录。
    pub fn upsert(&mut self, entry: VaultRecordEntry) {
        self.records.insert(entry.record_id.clone(), entry);
    }

    /// 移除一条记录，返回它是否原本存在。
    pub fn remove(&mut self, record_id: &str) -> bool {
        self.records.remove(record_id).is_some()
    }

    /// 取一条记录。
    pub fn get(&self, record_id: &str) -> Option<&VaultRecordEntry> {
        self.records.get(record_id)
    }

    /// 记录总数。
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// 集合是否为空。
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// 列出全部记录，按 `record_id` 升序。
    pub fn iter(&self) -> impl Iterator<Item = &VaultRecordEntry> {
        self.records.values()
    }

    /// 取出某一种类的全部记录。
    pub fn of_kind(&self, kind: VaultRecordKind) -> Vec<&VaultRecordEntry> {
        self.records
            .values()
            .filter(|entry| entry.kind == kind)
            .collect()
    }

    /// 把集合编码成落盘信封。
    pub fn to_files(&self) -> Vec<VaultRecordFile> {
        self.records
            .values()
            .map(|entry| VaultRecordFile {
                format: VAULT_RECORD_FILE_FORMAT.to_string(),
                version: VAULT_RECORD_FILE_VERSION,
                record_id: entry.record_id.clone(),
                kind: entry.kind,
                nonce: String::new(),
                ciphertext: String::new(),
                record_version: entry.record_version,
            })
            .collect()
    }
}

/// 把字节编码成 Base64 字符串。
pub fn encode_base64(bytes: &[u8]) -> String {
    BASE64.encode(bytes)
}

/// 把 Base64 字符串解码成字节。
pub fn decode_base64(text: &str) -> Result<Vec<u8>> {
    BASE64
        .decode(text)
        .context("vault 记录的 Base64 载荷非法")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_id_round_trips_its_kind() {
        for kind in [
            VaultRecordKind::Connection,
            VaultRecordKind::Totp,
            VaultRecordKind::ManagedKey,
            VaultRecordKind::PrivilegeCredential,
            VaultRecordKind::LocalTerminal,
            VaultRecordKind::Serial,
            VaultRecordKind::Container,
            VaultRecordKind::Ble,
            VaultRecordKind::Telnet,
            VaultRecordKind::Mosh,
            VaultRecordKind::StandaloneSftp,
            VaultRecordKind::Ftp,
            VaultRecordKind::RemoteDesktop,
            VaultRecordKind::Plugin,
        ] {
            let record_id = vault_record_id(kind, "550e8400-e29b-41d4-a716-446655440000").unwrap();
            assert_eq!(VaultRecordKind::from_record_id(&record_id), Some(kind));
        }
    }

    #[test]
    fn every_kind_has_a_distinct_prefix() {
        // 前缀是判种类的唯一依据：两个种类共用前缀会让先匹配的那个吞掉
        // 另一个的记录，服务端拉回来的记录会被解成错的业务对象。
        let kinds = [
            VaultRecordKind::Connection,
            VaultRecordKind::Totp,
            VaultRecordKind::ManagedKey,
            VaultRecordKind::PrivilegeCredential,
            VaultRecordKind::LocalTerminal,
            VaultRecordKind::Serial,
            VaultRecordKind::Container,
            VaultRecordKind::Ble,
            VaultRecordKind::Telnet,
            VaultRecordKind::Mosh,
            VaultRecordKind::StandaloneSftp,
            VaultRecordKind::Ftp,
            VaultRecordKind::RemoteDesktop,
            VaultRecordKind::Plugin,
        ];
        let mut prefixes: Vec<&str> = kinds.iter().map(|kind| kind.prefix()).collect();
        prefixes.sort_unstable();
        let before = prefixes.len();
        prefixes.dedup();
        assert_eq!(prefixes.len(), before, "记录种类的前缀必须互不相同");
    }

    #[test]
    fn record_id_uses_a_colon_separator() {
        // 冒号进 URL 路径段是普通字符；斜杠会被当成路径分隔符。
        let record_id = vault_record_id(VaultRecordKind::Connection, "abc").unwrap();
        assert_eq!(record_id, "conn:abc");
        assert!(!record_id.contains('/'));
    }

    #[test]
    fn a_business_id_containing_a_colon_keeps_the_kind_resolvable() {
        // 提权凭据的标识是「作用域 + 编号」，作用域本身可能带冒号。
        // 种类只由第一个冒号前的前缀决定，后面的冒号属于业务标识内部。
        let record_id = vault_record_id(VaultRecordKind::PrivilegeCredential, "ssh:common:cred-1")
            .unwrap();
        assert_eq!(record_id, "priv:ssh:common:cred-1");
        assert_eq!(
            VaultRecordKind::from_record_id(&record_id),
            Some(VaultRecordKind::PrivilegeCredential)
        );
    }

    #[test]
    fn an_empty_business_id_is_rejected() {
        assert!(vault_record_id(VaultRecordKind::Totp, "").is_err());
    }

    #[test]
    fn an_overlong_record_id_is_rejected() {
        // 服务端列是 varchar(64)，超长必须本地挡住而不是让服务端报错。
        let long = "x".repeat(VAULT_RECORD_ID_MAX_LEN);
        assert!(vault_record_id(VaultRecordKind::Connection, &long).is_err());
    }

    #[test]
    fn an_unknown_prefix_has_no_kind() {
        assert_eq!(VaultRecordKind::from_record_id("unknown:abc"), None);
        assert_eq!(VaultRecordKind::from_record_id("no-separator"), None);
    }

    #[test]
    fn payload_round_trips_through_plaintext() {
        let payload = VaultRecordPayload::new(
            VaultRecordKind::Totp,
            "totp-1",
            serde_json::json!({"name": "JumpServer", "enabled": true}),
        );
        let bytes = payload.to_plaintext().unwrap();
        let parsed = VaultRecordPayload::from_plaintext(&bytes).unwrap();
        assert_eq!(parsed.kind, VaultRecordKind::Totp);
        assert_eq!(parsed.entity_id, "totp-1");
        assert_eq!(parsed.value["name"], serde_json::json!("JumpServer"));
        assert_eq!(parsed.value["enabled"], serde_json::json!(true));
    }

    #[test]
    fn a_record_set_iterates_in_record_id_order() {
        // 顺序必须确定，否则「记录有没有变」的判断会被顺序抖动干扰。
        let mut set = VaultRecordSet::new();
        for id in ["conn:c", "conn:a", "conn:b"] {
            set.upsert(VaultRecordEntry {
                record_id: id.to_string(),
                kind: VaultRecordKind::Connection,
                entity_id: id.to_string(),
                record_version: 1,
                value: serde_json::Value::Null,
            });
        }
        let ids: Vec<_> = set.iter().map(|entry| entry.record_id.as_str()).collect();
        assert_eq!(ids, vec!["conn:a", "conn:b", "conn:c"]);
    }

    #[test]
    fn a_record_set_filters_by_kind() {
        let mut set = VaultRecordSet::new();
        set.upsert(VaultRecordEntry {
            record_id: "conn:a".to_string(),
            kind: VaultRecordKind::Connection,
            entity_id: "a".to_string(),
            record_version: 1,
            value: serde_json::Value::Null,
        });
        set.upsert(VaultRecordEntry {
            record_id: "totp:b".to_string(),
            kind: VaultRecordKind::Totp,
            entity_id: "b".to_string(),
            record_version: 1,
            value: serde_json::Value::Null,
        });
        assert_eq!(set.of_kind(VaultRecordKind::Connection).len(), 1);
        assert_eq!(set.of_kind(VaultRecordKind::Totp).len(), 1);
        assert_eq!(set.of_kind(VaultRecordKind::ManagedKey).len(), 0);
    }

    #[test]
    fn removing_a_record_reports_whether_it_existed() {
        let mut set = VaultRecordSet::new();
        set.upsert(VaultRecordEntry {
            record_id: "conn:a".to_string(),
            kind: VaultRecordKind::Connection,
            entity_id: "a".to_string(),
            record_version: 1,
            value: serde_json::Value::Null,
        });
        assert!(set.remove("conn:a"));
        assert!(!set.remove("conn:a"));
        assert!(set.is_empty());
    }
}
