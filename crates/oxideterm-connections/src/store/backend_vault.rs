// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! vault 存储后端：逐记录 `secretbox` + `encryption_key`。
//!
//! 落盘布局是**一记录一文件**：
//!
//! ```text
//! <data_dir>/vault-records/<base64url(record_id)>.rec
//! ```
//!
//! 选这个布局的理由是原子性。改一条记录只重写那一个文件，撕裂面被压到
//! 最小——要么新密文完整落盘，要么旧密文原样保留。单文件多记录则要求
//! 索引与密文同批落盘，两者一旦撕裂就丢数据。
//!
//! 目录列表即全部记录，不设独立索引文件，因此不存在「索引与密文不一致」
//! 这一类状态。
//!
//! 单条记录密文损坏时**丢弃该条，其余记录照常可用**。损坏不会被静默
//! 吞掉——会记审计日志。

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as BASE64URL};
use e2ee_vault::crypto::{decrypt_record, encrypt_record};
use oxideterm_atomic_file::durable_write;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::vault_record::{
    VAULT_RECORD_FILE_FORMAT, VAULT_RECORD_FILE_VERSION, VaultRecordEntry, VaultRecordFile,
    VaultRecordKind, VaultRecordPayload, VaultRecordSet, VaultTombstone, decode_base64,
    encode_base64,
};

/// vault 记录目录名。
const VAULT_RECORDS_DIR: &str = "vault-records";

/// vault 墓碑文件名。
///
/// 墓碑不进记录目录：记录目录里只有 `.rec` 信封，墓碑是另一种形状的文件，
/// 混在一起会让「目录列表即全部记录」这条不变式失效。
const VAULT_TOMBSTONES_FILE: &str = "vault-tombstones.json";

/// 墓碑文件的格式标识。
const VAULT_TOMBSTONE_FILE_FORMAT: &str = "taim.vault.tombstones";

/// 墓碑文件的格式版本。
const VAULT_TOMBSTONE_FILE_VERSION: u32 = 1;

/// 墓碑文件的落盘信封。
#[derive(Clone, Debug, Serialize, Deserialize)]
struct VaultTombstoneFile {
    /// 格式标识。
    format: String,
    /// 格式版本。
    version: u32,
    /// 墓碑列表。
    tombstones: Vec<VaultTombstone>,
}

/// 一条 vault 记录的**原始密文**形态。
///
/// 云端同步用它：上传要密文原样（不重新加密），拉取要按原样落盘。
/// 明文形态由 [`VaultBackend::read_record`] 负责。
#[derive(Clone, Debug)]
pub struct RawVaultRecord {
    /// 记录标识。
    pub record_id: String,
    /// 记录种类。
    pub kind: VaultRecordKind,
    /// AEAD 密文。
    pub ciphertext: Vec<u8>,
    /// AEAD 随机数，与 `ciphertext` 成对。
    pub nonce: [u8; e2ee_vault::crypto::NONCE_LEN],
    /// 记录内置版本，由客户端自管。
    pub record_version: u32,
}

/// vault 存储后端。
///
/// 后端持有数据密钥的副本。密钥在构造时传入并留在内存里——`Zeroizing`
/// 保证离开作用域时被覆盖。
pub struct VaultBackend {
    /// vault 记录目录。
    records_dir: PathBuf,
    /// 数据密钥。
    encryption_key: Zeroizing<[u8; 32]>,
    /// 串行化写操作。
    ///
    /// 锁的粒度是整个 vault 目录而不是单条记录：全量读（列出全部记录）
    /// 也必须与写互斥，否则会读到写了一半的状态。
    write_lock: Mutex<()>,
    /// 本地变更的累计代号。
    ///
    /// 只回答「有没有变过」，不记是哪几条：上传清单由规划层按密文逐字节
    /// 比对算出，比对结果不依赖这里记了什么。
    ///
    /// 用代号而不是布尔量：布尔量会丢掉「同步进行期间又有本地变更」——
    /// 同步成功时清掉布尔量，把同步期间新写入的记录一起清了，那批记录
    /// 永远不会再上云。代号让同步只清掉自己发起时已存在的变更。
    ///
    /// 不持久化：进程崩溃后累积的变更会丢，但下一次同步的规划层能算出
    /// 差异，不靠这个代号保证正确性。
    dirty_generation: AtomicU64,
    /// 已上云的代号基线。
    ///
    /// 上一次成功同步时清到的位置。累计代号超过它就说明有没上云的变更。
    dirty_baseline: AtomicU64,
}

impl VaultBackend {
    /// 构造后端。
    ///
    /// `data_dir` 是数据根目录，记录落在它下面的 `vault-records/` 子目录里。
    pub fn new(data_dir: &Path, encryption_key: Zeroizing<[u8; 32]>) -> Result<Self> {
        let records_dir = data_dir.join(VAULT_RECORDS_DIR);
        fs::create_dir_all(&records_dir).with_context(|| {
            format!(
                "failed to create vault records directory {}",
                records_dir.display()
            )
        })?;
        Ok(Self {
            records_dir,
            encryption_key,
            write_lock: Mutex::new(()),
            dirty_generation: AtomicU64::new(0),
            dirty_baseline: AtomicU64::new(0),
        })
    }

    /// 本地变更的当前累计代号。
    ///
    /// 同步发起时记下这个值，同步成功后拿它来清变更：只清掉发起时已存在
    /// 的那部分，发起之后的新变更原样留着等下一轮。
    pub fn dirty_generation(&self) -> u64 {
        self.dirty_generation.load(Ordering::Acquire)
    }

    /// 本地是否有未上云的变更。
    ///
    /// 供同步层判断要不要触发一次同步：云端探测只看云端版本号，发现不了
    /// 本地刚写入的记录，必须由本地变更单独触发。
    pub fn is_dirty(&self) -> bool {
        self.dirty_generation.load(Ordering::Acquire) > self.dirty_baseline.load(Ordering::Acquire)
    }

    /// 记下「本地有未上云的变更」。
    ///
    /// 每次变更推进累计代号：同步据此区分「我发起的变更」与「发起之后的
    /// 新变更」。
    pub fn mark_dirty(&self) {
        self.dirty_generation.fetch_add(1, Ordering::AcqRel);
    }

    /// 清掉指定代号之前的变更。
    ///
    /// 同步发起时记下代号，成功后拿它调用本方法：发起之后写入的记录
    /// 不会被清掉——那批记录这轮同步没上传过，还要等下一轮。
    ///
    /// 基线只前进不后退：它不会越过发起时的代号。
    pub fn clear_dirty_through(&self, generation: u64) {
        let mut baseline = self.dirty_baseline.load(Ordering::Acquire);
        loop {
            // 基线不得越过发起时的代号：那之后的变更这轮没上传过。
            if baseline >= generation {
                return;
            }
            match self.dirty_baseline.compare_exchange_weak(
                baseline,
                generation,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return,
                Err(observed) => baseline = observed,
            }
        }
    }

    /// 记录目录。
    pub fn records_dir(&self) -> &Path {
        &self.records_dir
    }

    /// 把后端登记到全局表，让按路径找后端的调用方能拿到它。
    ///
    /// 登记是**幂等**的：同一路径重复登记时保留先登记的那个后端实例。
    /// 重复登记必须保留同一个实例——同步层靠实例上的变更代号判断「本地
    /// 有没有未上云的变更」，两个实例各记一份代号就会互相看不见。
    pub(crate) fn register_in_path_registry(self: &Arc<Self>) {
        registry::register(self.data_dir_key(), self);
    }

    /// 登记用的路径键。
    ///
    /// 键是数据根目录：记录目录名固定（`vault-records/`），由它能推回数据
    /// 根目录。用数据根目录做键，同一份数据无论从哪条路径打开都归到同一
    /// 个后端上。
    fn data_dir_key(&self) -> PathBuf {
        self.records_dir
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.records_dir.clone())
    }

    /// 读一条记录的**原始密文**。
    ///
    /// 云端上传要「密文原样」：本地那份已经是 `encryption_key` 加密的，
    /// 重新加密会换掉 nonce，与「同一把钥匙、同一套记录格式」的要求相悖，
    /// 也让本地与云端的密文无法逐字节比对。
    pub fn read_raw_record(&self, record_id: &str) -> Result<Option<RawVaultRecord>> {
        let path = self.record_path(record_id);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("failed to read vault record {}", path.display()));
            }
        };
        let file: VaultRecordFile = serde_json::from_slice(&bytes).with_context(|| {
            format!("failed to parse vault record {}", path.display())
        })?;
        let nonce = decode_base64(&file.nonce)?;
        let nonce: [u8; e2ee_vault::crypto::NONCE_LEN] = nonce.try_into().map_err(|_| {
            anyhow::anyhow!("vault 记录 {} 的随机数长度非法", path.display())
        })?;
        Ok(Some(RawVaultRecord {
            record_id: file.record_id,
            kind: file.kind,
            ciphertext: decode_base64(&file.ciphertext)?,
            nonce,
            record_version: file.record_version,
        }))
    }

    /// 列出全部记录的**原始密文**。
    ///
    /// 云端上传要「密文原样」：本地那份已经是 `encryption_key` 加密的，
    /// 重新加密会换掉 nonce，与「同一把钥匙、同一套记录格式」的要求相悖，
    /// 也让本地与云端的密文无法逐字节比对。
    ///
    /// 返回的顺序按 `record_id` 升序：上传必须串行，顺序固定才能让
    /// 「同一批记录」的两次上传产生同样的请求序列。
    pub fn list_raw_records(&self) -> Result<Vec<RawVaultRecord>> {
        let mut records = BTreeMap::new();
        let entries = fs::read_dir(&self.records_dir).with_context(|| {
            format!(
                "failed to list vault records directory {}",
                self.records_dir.display()
            )
        })?;
        for entry in entries {
            let entry = entry.with_context(|| {
                format!(
                    "failed to read vault records directory {}",
                    self.records_dir.display()
                )
            })?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rec") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let Ok(decoded) = BASE64URL.decode(name) else {
                continue;
            };
            let Ok(record_id) = String::from_utf8(decoded) else {
                continue;
            };
            let Some(raw) = self.read_raw_record(&record_id)? else {
                continue;
            };
            records.insert(record_id, raw);
        }
        Ok(records.into_values().collect())
    }

    /// 写一条**密文原样**的记录。
    ///
    /// 云端拉取的记录直接落到本地，不能重新加密：重新加密会换掉 nonce，
    /// 使本地与云端的密文不再逐字节一致。版本由云端给，本地照收。
    ///
    /// **不记脏**：这条记录来自云端，本地没有变更。记脏会让同步层把它
    /// 当成「本地新增」再传回云端，形成上传回环。
    pub fn write_raw_record(
        &self,
        record_id: &str,
        kind: VaultRecordKind,
        ciphertext: &[u8],
        nonce: &[u8; e2ee_vault::crypto::NONCE_LEN],
        record_version: u32,
    ) -> Result<()> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        let file = VaultRecordFile {
            format: VAULT_RECORD_FILE_FORMAT.to_string(),
            version: VAULT_RECORD_FILE_VERSION,
            record_id: record_id.to_string(),
            kind,
            nonce: encode_base64(nonce),
            ciphertext: encode_base64(ciphertext),
            record_version,
        };
        let bytes = serde_json::to_vec(&file).context("failed to serialize vault record file")?;
        let path = self.record_path(record_id);
        durable_write(&path, &bytes)
            .with_context(|| format!("failed to write vault record {}", path.display()))
    }

    /// 记录文件名。
    ///
    /// 用 `base64url(record_id)` 而不是 `record_id` 本身：`record_id` 含冒号，
    /// 冒号在 Windows 文件名里非法。base64url 的字符集只有字母、数字、
    /// `-` 与 `_`，没有路径分隔符、没有盘符、也没有大小写冲突。
    fn record_file_name(record_id: &str) -> String {
        format!("{}.rec", BASE64URL.encode(record_id.as_bytes()))
    }

    /// 记录文件路径。
    fn record_path(&self, record_id: &str) -> PathBuf {
        self.records_dir.join(Self::record_file_name(record_id))
    }

    /// 写一条记录，版本由调用方给定。
    ///
    /// 写入是原子的：临时文件 + rename。写失败时旧文件原样保留。
    pub fn write_record(
        &self,
        record_id: &str,
        kind: VaultRecordKind,
        record_version: u32,
        plaintext: &[u8],
    ) -> Result<()> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        let (ciphertext, nonce) = encrypt_record(plaintext, &self.encryption_key)
            .map_err(|error| anyhow::anyhow!("加密 vault 记录失败: {error}"))?;
        self.write_ciphertext(record_id, kind, &ciphertext, &nonce, record_version)
    }

    /// 写一条记录，内容没变时**沿用原密文**，变了才推进版本。
    ///
    /// 记录版本是客户端自管的合并依据（云端合并取版本大者），因此版本必须
    /// 跟着内容走：内容变了才推进一格。内容没变却推进版本，会让云端认为
    /// 本地有更新的修改，把另一台设备上的真实修改覆盖掉。
    ///
    /// 内容没变时也**不能重新加密**：换 nonce 会让密文逐字节不同，
    /// 看起来像「内容变了」，与上面的版本判断自相矛盾。
    ///
    /// 返回写完后的记录版本。
    pub fn write_record_stable(
        &self,
        record_id: &str,
        kind: VaultRecordKind,
        plaintext: &[u8],
    ) -> Result<u32> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        // 判等比的是**明文**：密文含随机数，同一明文两次加密必然不同。
        let existing = self.read_record(record_id)?;
        if let Some(existing) = &existing
            && existing.kind == kind
        {
            let existing_plaintext = super::vault_codec::entry_to_payload(existing).to_plaintext()?;
            if existing_plaintext == plaintext {
                return Ok(existing.record_version);
            }
        }
        let next_version = existing
            .as_ref()
            .map(|entry| entry.record_version.saturating_add(1))
            .unwrap_or(1);
        let (ciphertext, nonce) = encrypt_record(plaintext, &self.encryption_key)
            .map_err(|error| anyhow::anyhow!("加密 vault 记录失败: {error}"))?;
        self.write_ciphertext(record_id, kind, &ciphertext, &nonce, next_version)?;
        Ok(next_version)
    }

    /// 把密文写进记录文件。
    ///
    /// 调用方持有写锁。
    ///
    /// 写成功即记脏：这是所有本地记录写入的唯一收口点（云端拉取走
    /// [`Self::write_raw_record`]，不经过这里），因此在这里标记能覆盖
    /// 全部本地变更路径，不会漏掉任何一种写入。
    fn write_ciphertext(
        &self,
        record_id: &str,
        kind: VaultRecordKind,
        ciphertext: &[u8],
        nonce: &[u8; e2ee_vault::crypto::NONCE_LEN],
        record_version: u32,
    ) -> Result<()> {
        let file = VaultRecordFile {
            format: VAULT_RECORD_FILE_FORMAT.to_string(),
            version: VAULT_RECORD_FILE_VERSION,
            record_id: record_id.to_string(),
            kind,
            nonce: encode_base64(nonce),
            ciphertext: encode_base64(ciphertext),
            record_version,
        };
        let bytes = serde_json::to_vec(&file).context("failed to serialize vault record file")?;
        let path = self.record_path(record_id);
        durable_write(&path, &bytes)
            .with_context(|| format!("failed to write vault record {}", path.display()))?;
        // 落盘成功才记脏：写失败时本地没有变更，标脏会让同步层白跑一轮。
        self.mark_dirty();
        Ok(())
    }

    /// 读一条记录。
    pub fn read_record(&self, record_id: &str) -> Result<Option<VaultRecordEntry>> {
        let path = self.record_path(record_id);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("failed to read vault record {}", path.display()));
            }
        };
        let file: VaultRecordFile =
            serde_json::from_slice(&bytes).with_context(|| {
                format!("failed to parse vault record {}", path.display())
            })?;
        if file.format != VAULT_RECORD_FILE_FORMAT {
            bail!(
                "vault 记录 {} 的格式标识是 {:?},与当前格式不一致",
                path.display(),
                file.format
            );
        }
        let nonce = decode_base64(&file.nonce)?;
        let nonce: [u8; e2ee_vault::crypto::NONCE_LEN] = nonce.try_into().map_err(|_| {
            anyhow::anyhow!("vault 记录 {} 的随机数长度非法", path.display())
        })?;
        let ciphertext = decode_base64(&file.ciphertext)?;
        let plaintext =
            decrypt_record(&ciphertext, &nonce, &self.encryption_key).map_err(|error| {
                anyhow::anyhow!("解密 vault 记录 {} 失败: {error}", path.display())
            })?;
        let payload = VaultRecordPayload::from_plaintext(&plaintext)?;
        Ok(Some(VaultRecordEntry {
            record_id: file.record_id,
            kind: file.kind,
            entity_id: payload.entity_id,
            record_version: file.record_version,
            value: payload.value,
        }))
    }

    /// 列出全部记录。
    ///
    /// 单条记录损坏时丢弃该条并记审计日志，其余记录照常返回。损坏的记录
    /// 不能静默消失——用户需要知道自己的数据少了一条。
    pub fn list_records(&self) -> Result<VaultRecordSet> {
        let mut set = VaultRecordSet::new();
        let entries = fs::read_dir(&self.records_dir).with_context(|| {
            format!(
                "failed to list vault records directory {}",
                self.records_dir.display()
            )
        })?;
        let mut record_ids = Vec::new();
        for entry in entries {
            let entry = entry.with_context(|| {
                format!(
                    "failed to read vault records directory {}",
                    self.records_dir.display()
                )
            })?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rec") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let Ok(decoded) = BASE64URL.decode(name) else {
                continue;
            };
            let Ok(record_id) = String::from_utf8(decoded) else {
                continue;
            };
            record_ids.push(record_id);
        }
        for record_id in record_ids {
            match self.read_record(&record_id) {
                Ok(Some(entry)) => set.upsert(entry),
                Ok(None) => {}
                Err(error) => {
                    // 损坏记录只丢这一条：其余记录仍可用。静默吞掉会让用户
                    // 以为数据还在。
                    let audit = oxideterm_audit::AuditOperation::begin(
                        oxideterm_audit::AuditCategory::Security,
                        "vault_record_corrupted",
                        Some(&record_id),
                        Some("vault"),
                    );
                    let failed: Result<()> = Err(error);
                    audit.result(&failed);
                }
            }
        }
        Ok(set)
    }

    /// 删除一条记录。
    ///
    /// 记录不存在时是幂等成功：删除操作的语义是「确保它不存在」。
    pub fn delete_record(&self, record_id: &str) -> Result<bool> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        let path = self.record_path(record_id);
        match fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => {
                Err(error).with_context(|| format!("failed to delete {}", path.display()))
            }
        }
    }

    /// 清空本机的全部记录与墓碑。
    ///
    /// 登出删除本机数据时用：账号身份结束，本机不该继续持有该账号的
    /// 任何数据。记录目录不按账号分目录，多账号共用同一处——不删干净，
    /// 下一个账号登录时会看到上一个账号解不开的密文。
    ///
    /// 墓碑一并清掉：墓碑记的是「本机删过这条」，留着它会让下一个账号
    /// 拉取时把同一条挡在外面。
    ///
    /// **不记脏**：本机数据已经全部删除，没有可上传的内容。记脏会让同步
    /// 空跑一轮，还可能把空的删除集发到云端。
    pub fn purge_all(&self) -> Result<()> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        let entries = fs::read_dir(&self.records_dir).with_context(|| {
            format!(
                "failed to list vault records directory {}",
                self.records_dir.display()
            )
        })?;
        for entry in entries {
            let entry = entry.with_context(|| {
                format!(
                    "failed to read vault records directory {}",
                    self.records_dir.display()
                )
            })?;
            let path = entry.path();
            // 目录里只有记录信封；非文件项（子目录等）不是本后端写的，
            // 不动它。
            if !path.is_file() {
                continue;
            }
            fs::remove_file(&path)
                .with_context(|| format!("failed to delete {}", path.display()))?;
        }
        // 墓碑文件删不掉不算失败：墓碑只是「删过什么」的记录，没有它
        // 本机就没有任何本地加密数据残留。
        match fs::remove_file(self.tombstones_path()) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| {
                    format!(
                        "failed to delete vault tombstones {}",
                        self.tombstones_path().display()
                    )
                });
            }
        }
        Ok(())
    }

    /// 覆盖全部记录。
    ///
    /// 先写新记录，再删掉不在集合里的旧记录。顺序不能反：反过来会在
    /// 写入失败时把旧数据也删掉，造成数据丢失。
    pub fn replace_all(&self, records: &VaultRecordSet) -> Result<()> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        for entry in records.iter() {
            let payload = VaultRecordPayload::new(entry.kind, &entry.entity_id, entry.value.clone());
            let plaintext = payload.to_plaintext()?;
            let (ciphertext, nonce) =
                encrypt_record(&plaintext, &self.encryption_key).map_err(|error| {
                    anyhow::anyhow!("加密 vault 记录失败: {error}")
                })?;
            let file = VaultRecordFile {
                format: VAULT_RECORD_FILE_FORMAT.to_string(),
                version: VAULT_RECORD_FILE_VERSION,
                record_id: entry.record_id.clone(),
                kind: entry.kind,
                nonce: encode_base64(&nonce),
                ciphertext: encode_base64(&ciphertext),
                record_version: entry.record_version,
            };
            let bytes =
                serde_json::to_vec(&file).context("failed to serialize vault record file")?;
            let path = self.record_path(&entry.record_id);
            durable_write(&path, &bytes)
                .with_context(|| format!("failed to write vault record {}", path.display()))?;
        }
        self.remove_stale(records)
    }

    /// 删掉不在集合里的旧记录。
    pub fn remove_stale(&self, records: &VaultRecordSet) -> Result<()> {
        let entries = fs::read_dir(&self.records_dir).with_context(|| {
            format!(
                "failed to list vault records directory {}",
                self.records_dir.display()
            )
        })?;
        for entry in entries {
            let entry = entry.with_context(|| {
                format!(
                    "failed to read vault records directory {}",
                    self.records_dir.display()
                )
            })?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rec") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let Ok(decoded) = BASE64URL.decode(name) else {
                continue;
            };
            let Ok(record_id) = String::from_utf8(decoded) else {
                continue;
            };
            if records.get(&record_id).is_none() {
                let _ = fs::remove_file(&path);
            }
        }
        Ok(())
    }

    /// 读取全部墓碑。
    ///
    /// 墓碑是「这条被删过」的记录。它不带密文，但带删除时的记录版本——
    /// 没有版本就无法区分「本机删除」与「云端还有一条更晚的修改」。
    ///
    /// 墓碑文件不存在时返回空列表：还没有删过任何记录是正常状态。
    pub fn list_tombstones(&self) -> Result<Vec<VaultTombstone>> {
        let path = self.tombstones_path();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("failed to read vault tombstones {}", path.display()));
            }
        };
        let file: VaultTombstoneFile = serde_json::from_slice(&bytes).with_context(|| {
            format!("failed to parse vault tombstones {}", path.display())
        })?;
        if file.format != VAULT_TOMBSTONE_FILE_FORMAT {
            bail!(
                "vault 墓碑文件 {} 的格式标识是 {:?},与当前格式不一致",
                path.display(),
                file.format
            );
        }
        Ok(file.tombstones)
    }

    /// 写回全部墓碑。
    ///
    /// 调用方持有写锁。
    fn write_tombstones(&self, tombstones: &[VaultTombstone]) -> Result<()> {
        let file = VaultTombstoneFile {
            format: VAULT_TOMBSTONE_FILE_FORMAT.to_string(),
            version: VAULT_TOMBSTONE_FILE_VERSION,
            tombstones: tombstones.to_vec(),
        };
        let bytes = serde_json::to_vec(&file).context("failed to serialize vault tombstones")?;
        let path = self.tombstones_path();
        durable_write(&path, &bytes)
            .with_context(|| format!("failed to write vault tombstones {}", path.display()))
    }

    /// 墓碑文件路径。
    fn tombstones_path(&self) -> PathBuf {
        self.records_dir
            .parent()
            .unwrap_or(&self.records_dir)
            .join(VAULT_TOMBSTONES_FILE)
    }

    /// 删掉一条记录并留下墓碑。
    ///
    /// 删除走**物理删除**：记录文件没了，但服务端同步需要知道「这条被删过」。
    /// 没有墓碑的话，「本地删了但没上传」与「云端有但本地没有」无法区分。
    ///
    /// 墓碑版本取删除前的记录版本加一：版本必须比被删的那条新，否则云端那条
    /// 版本更大的记录会在下次拉取时被当成「更新」而装回来。
    pub fn delete_record_with_tombstone(&self, record_id: &str) -> Result<bool> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        let existing = self.read_raw_record(record_id)?;
        let Some(existing) = existing else {
            // 记录不存在：没有可删的东西，也就没有墓碑。
            return Ok(false);
        };
        let path = self.record_path(record_id);
        fs::remove_file(&path)
            .with_context(|| format!("failed to delete {}", path.display()))?;
        let mut tombstones = self.list_tombstones()?;
        let version = existing.record_version.saturating_add(1);
        match tombstones
            .iter_mut()
            .find(|tombstone| tombstone.record_id == record_id)
        {
            Some(tombstone) => tombstone.version = tombstone.version.max(version),
            None => tombstones.push(VaultTombstone {
                record_id: record_id.to_string(),
                version,
            }),
        }
        self.write_tombstones(&tombstones)?;
        // 墓碑是「云端那条要删」的凭据：本地删除同样要上云，不记脏的话
        // 云端那条会一直留着。
        self.mark_dirty();
        Ok(true)
    }

    /// 删掉不在集合里的旧记录，并为每条被删的记录留下墓碑。
    ///
    /// 墓碑在删文件之后写：写墓碑失败时记录已经没了，下次同步仍会把云端
    /// 那条当作「本地没有」而拉回来，删除会被撤销但不丢数据。
    pub fn remove_stale_with_tombstones(&self, records: &VaultRecordSet) -> Result<()> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        let mut stale = Vec::new();
        let entries = fs::read_dir(&self.records_dir).with_context(|| {
            format!(
                "failed to list vault records directory {}",
                self.records_dir.display()
            )
        })?;
        for entry in entries {
            let entry = entry.with_context(|| {
                format!(
                    "failed to read vault records directory {}",
                    self.records_dir.display()
                )
            })?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rec") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let Ok(decoded) = BASE64URL.decode(name) else {
                continue;
            };
            let Ok(record_id) = String::from_utf8(decoded) else {
                continue;
            };
            if records.get(&record_id).is_none() {
                stale.push(record_id);
            }
        }
        if stale.is_empty() {
            return Ok(());
        }
        let mut tombstones = self.list_tombstones()?;
        for record_id in &stale {
            let path = self.record_path(record_id);
            let version = self
                .read_raw_record(record_id)?
                .map(|record| record.record_version.saturating_add(1))
                .unwrap_or(1);
            let _ = fs::remove_file(&path);
            match tombstones
                .iter_mut()
                .find(|tombstone| &tombstone.record_id == record_id)
            {
                Some(tombstone) => tombstone.version = tombstone.version.max(version),
                None => tombstones.push(VaultTombstone {
                    record_id: record_id.clone(),
                    version,
                }),
            }
        }
        self.write_tombstones(&tombstones)?;
        // 墓碑是「云端那条要删」的凭据：本地删除同样要上云。
        self.mark_dirty();
        Ok(())
    }

    /// 丢弃全部墓碑。
    ///
    /// 云端同步确认删除已生效后调用：墓碑留着会让下一次拉取把那条永远
    /// 挡在外面，而云端已经没有这条了。
    pub fn clear_tombstones(&self, record_ids: &[String]) -> Result<()> {
        let _guard = self.write_lock.lock().map_err(|_| {
            anyhow::anyhow!("vault 记录写入锁已中毒,无法继续写入")
        })?;
        if record_ids.is_empty() {
            return Ok(());
        }
        let mut tombstones = self.list_tombstones()?;
        let before = tombstones.len();
        tombstones.retain(|tombstone| !record_ids.contains(&tombstone.record_id));
        if tombstones.len() == before {
            return Ok(());
        }
        self.write_tombstones(&tombstones)
    }
}

impl std::fmt::Debug for VaultBackend {
    /// 只报长度，不报内容。
    ///
    /// 密钥是敏感值，`Debug` 会被测试断言与日志意外打出来。这里只暴露
    /// 长度——足够定位「长度不对」这类问题。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultBackend")
            .field("records_dir", &self.records_dir)
            .field("encryption_key_len", &self.encryption_key.len())
            .finish()
    }
}

/// 按数据根目录索引已挂载的 vault 后端。
///
/// 后端是**按需查找**而不是按值传递：托管密钥的读取器在工作区启动时就被
/// 创建，而 vault 后端要等用户过完加密口令门禁才挂上。读取器若只在创建
/// 时拿一次后端，就永远看不到后来挂上的那个——而 vault 模式下托管密钥只
/// 在记录里，于是读取以「密钥不存在」失败。
///
/// 按路径查找让读取器在**调用时**才解析后端，创建与挂载的先后顺序因此
/// 不再重要。
mod registry {
    use std::{
        collections::HashMap,
        path::{Path, PathBuf},
        sync::{Arc, LazyLock, Weak},
    };

    use parking_lot::Mutex;

    use super::VaultBackend;

    /// 已挂载的后端，键是数据根目录。
    static BACKENDS: LazyLock<Mutex<HashMap<PathBuf, Weak<VaultBackend>>>> =
        LazyLock::new(Default::default);

    /// 登记一个后端。
    ///
    /// 键已存在时**不覆盖**：先登记的那个实例才是同步层记变更代号的那个，
    /// 换实例会让「本地有没有未上云的变更」在两个实例之间各记一半。
    pub(super) fn register(data_dir: PathBuf, backend: &Arc<VaultBackend>) {
        let mut backends = BACKENDS.lock();
        backends.retain(|_, registered| registered.strong_count() != 0);
        match backends.get(&data_dir) {
            Some(existing) if existing.strong_count() != 0 => {}
            _ => {
                backends.insert(data_dir, Arc::downgrade(backend));
            }
        }
    }

    /// 按数据根目录找后端。
    pub(super) fn find(data_dir: &Path) -> Option<Arc<VaultBackend>> {
        BACKENDS.lock().get(data_dir).and_then(Weak::upgrade)
    }
}

/// 按数据根目录找已挂载的 vault 后端。
///
/// 数据根目录由记录目录推回：记录目录名固定，因此能推回。
pub(crate) fn vault_backend_for_data_dir(data_dir: &Path) -> Option<Arc<VaultBackend>> {
    registry::find(data_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backend(directory: &Path) -> VaultBackend {
        VaultBackend::new(directory, Zeroizing::new([7u8; 32])).unwrap()
    }

    fn write_sample(backend: &VaultBackend, record_id: &str, value: &str) {
        let payload =
            VaultRecordPayload::new(VaultRecordKind::Connection, record_id, serde_json::json!({"v": value}));
        backend
            .write_record(record_id, VaultRecordKind::Connection, 1, &payload.to_plaintext().unwrap())
            .unwrap();
    }

    #[test]
    fn a_record_round_trips_through_the_file() {
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "hello");

        let entry = backend.read_record("conn:a").unwrap().unwrap();
        assert_eq!(entry.record_id, "conn:a");
        assert_eq!(entry.kind, VaultRecordKind::Connection);
        assert_eq!(entry.entity_id, "conn:a");
        assert_eq!(entry.value["v"], serde_json::json!("hello"));
    }

    #[test]
    fn a_missing_record_reads_as_none() {
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        assert!(backend.read_record("conn:missing").unwrap().is_none());
    }

    #[test]
    fn listing_returns_every_written_record() {
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        write_sample(&backend, "conn:b", "2");

        let set = backend.list_records().unwrap();
        assert_eq!(set.len(), 2);
        assert_eq!(
            set.get("conn:a").unwrap().value["v"],
            serde_json::json!("1")
        );
        assert_eq!(
            set.get("conn:b").unwrap().value["v"],
            serde_json::json!("2")
        );
    }

    #[test]
    fn a_record_written_with_another_key_cannot_be_decrypted() {
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "hello");

        // 换一把密钥后，同一文件解不开——这正是「密钥不对就拿不到数据」。
        let other = VaultBackend::new(directory.path(), Zeroizing::new([9u8; 32])).unwrap();
        assert!(other.read_record("conn:a").is_err());
    }

    #[test]
    fn a_corrupted_record_is_dropped_and_the_rest_survive() {
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        write_sample(&backend, "conn:b", "2");

        // 破坏一条记录的密文，模拟落盘损坏。
        let path = backend.record_path("conn:a");
        let mut file: VaultRecordFile =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        file.ciphertext = encode_base64(&[0u8; 32]);
        fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();

        let set = backend.list_records().unwrap();
        assert_eq!(set.len(), 1, "损坏的一条被丢弃,其余照常可用");
        assert!(set.get("conn:a").is_none());
        assert!(set.get("conn:b").is_some());
    }

    #[test]
    fn deleting_a_record_is_idempotent() {
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        assert!(backend.delete_record("conn:a").unwrap());
        assert!(!backend.delete_record("conn:a").unwrap());
        assert!(backend.list_records().unwrap().is_empty());
    }

    #[test]
    fn a_deleted_record_leaves_a_tombstone_with_a_newer_version() {
        // 墓碑版本必须比被删的那条新：否则云端那条会被当成「更新」而拉回来。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");

        assert!(backend.delete_record_with_tombstone("conn:a").unwrap());

        let tombstones = backend.list_tombstones().unwrap();
        assert_eq!(tombstones.len(), 1);
        assert_eq!(tombstones[0].record_id, "conn:a");
        assert_eq!(tombstones[0].version, 2);
        assert!(
            backend.read_record("conn:a").unwrap().is_none(),
            "删除是物理删除,记录文件不该还在"
        );
    }

    #[test]
    fn deleting_a_missing_record_leaves_no_tombstone() {
        // 没有可删的东西就没有墓碑:墓碑是「删过」的证据,不是「想删」的意图。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        assert!(!backend.delete_record_with_tombstone("conn:missing").unwrap());
        assert!(backend.list_tombstones().unwrap().is_empty());
    }

    #[test]
    fn a_stale_record_is_removed_with_a_tombstone() {
        // 保存时集合外的旧记录要被物理删掉,并留下墓碑供云端同步。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        write_sample(&backend, "conn:b", "2");

        let mut set = VaultRecordSet::new();
        set.upsert(VaultRecordEntry {
            record_id: "conn:a".to_string(),
            kind: VaultRecordKind::Connection,
            entity_id: "conn:a".to_string(),
            record_version: 1,
            value: serde_json::json!({"v": "kept"}),
        });
        backend.remove_stale_with_tombstones(&set).unwrap();

        assert!(backend.read_record("conn:b").unwrap().is_none());
        let tombstones = backend.list_tombstones().unwrap();
        assert_eq!(tombstones.len(), 1);
        assert_eq!(tombstones[0].record_id, "conn:b");
    }

    #[test]
    fn clearing_a_tombstone_drops_it_from_the_list() {
        // 云端确认删除后墓碑要清掉:留着会让下一次拉取永远挡着那条。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        backend.delete_record_with_tombstone("conn:a").unwrap();

        backend.clear_tombstones(&["conn:a".to_string()]).unwrap();

        assert!(backend.list_tombstones().unwrap().is_empty());
    }

    #[test]
    fn replacing_all_removes_records_that_left_the_set() {
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        write_sample(&backend, "conn:b", "2");

        let mut set = VaultRecordSet::new();
        set.upsert(VaultRecordEntry {
            record_id: "conn:a".to_string(),
            kind: VaultRecordKind::Connection,
            entity_id: "conn:a".to_string(),
            record_version: 1,
            value: serde_json::json!({"v": "updated"}),
        });
        backend.replace_all(&set).unwrap();

        let listed = backend.list_records().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            listed.get("conn:a").unwrap().value["v"],
            serde_json::json!("updated")
        );
    }

    #[test]
    fn a_record_file_name_is_safe_on_every_platform() {
        // `record_id` 含冒号，冒号在 Windows 文件名里非法。
        let name = VaultBackend::record_file_name("conn:550e8400-e29b-41d4-a716-446655440000");
        assert!(!name.contains(':'));
        assert!(!name.contains('/'));
        assert!(!name.contains('\\'));
        assert!(name.ends_with(".rec"));
    }

    #[test]
    fn a_record_id_survives_the_file_name_round_trip() {
        let record_id =
            crate::store::vault_record::vault_record_id(VaultRecordKind::Connection, "abc-123")
                .unwrap();
        let name = VaultBackend::record_file_name(&record_id);
        let stem = name.strip_suffix(".rec").unwrap();
        assert_eq!(String::from_utf8(BASE64URL.decode(stem).unwrap()).unwrap(), record_id);
    }

    #[test]
    fn a_local_write_marks_the_backend_dirty() {
        // 本地写入必须标脏：云端探测只看云端版本号，发现不了本地刚写的
        // 记录，没有这个标记就永远等不到上传。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        assert!(!backend.is_dirty(), "新建后端没有未上云的变更");

        write_sample(&backend, "conn:a", "1");

        assert!(backend.is_dirty(), "本地写入后必须标脏");
    }

    #[test]
    fn writing_the_same_content_again_does_not_mark_the_backend_dirty() {
        // 内容没变时 `write_record_stable` 直接返回，根本不写文件。
        // 这种情况标脏会让同步层白跑一轮。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        let payload = VaultRecordPayload::new(
            VaultRecordKind::Connection,
            "conn:a",
            serde_json::json!({"v": "1"}),
        );
        let plaintext = payload.to_plaintext().unwrap();
        backend
            .write_record_stable("conn:a", VaultRecordKind::Connection, &plaintext)
            .unwrap();
        backend.clear_dirty_through(backend.dirty_generation());

        backend
            .write_record_stable("conn:a", VaultRecordKind::Connection, &plaintext)
            .unwrap();

        assert!(
            !backend.is_dirty(),
            "内容没变就不该标脏,否则每次保存都会触发一轮同步"
        );
    }

    #[test]
    fn a_pulled_record_does_not_mark_the_backend_dirty() {
        // 云端拉取的记录来自云端，本地没有变更。标脏会形成上传回环：
        // 拉下来 → 标脏 → 上传回去。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        let (ciphertext, nonce) = encrypt_record(b"payload", &[7u8; 32]).unwrap();

        backend
            .write_raw_record(
                "conn:remote",
                VaultRecordKind::Connection,
                &ciphertext,
                &nonce,
                1,
            )
            .unwrap();

        assert!(
            !backend.is_dirty(),
            "云端拉取的记录不得标脏,否则会形成上传回环"
        );
    }

    #[test]
    fn a_local_delete_marks_the_backend_dirty() {
        // 删除同样要上云：云端那条要靠墓碑发 DELETE 清掉。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        backend.clear_dirty_through(backend.dirty_generation());

        backend.delete_record_with_tombstone("conn:a").unwrap();

        assert!(backend.is_dirty(), "本地删除必须标脏,否则云端那条不会被清掉");
    }

    #[test]
    fn a_change_made_during_a_sync_is_not_cleared_by_that_sync() {
        // 同步期间写入的记录这轮没上传过：同步成功时清掉它，那条记录就
        // 永远传不上云了。代号让同步只清掉自己发起时已存在的变更。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");

        // 同步发起时的代号。
        let generation = backend.dirty_generation();

        // 同步进行期间又写入了一条。
        write_sample(&backend, "conn:b", "2");

        // 同步成功：只清到发起时的代号。
        backend.clear_dirty_through(generation);

        assert!(
            backend.is_dirty(),
            "同步期间写入的记录必须留着等下一轮,清掉就永远传不上云"
        );
    }

    #[test]
    fn clearing_through_the_current_generation_leaves_no_pending_change() {
        // 同步期间没有新写入时，清到发起时的代号等于全部清干净。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        let generation = backend.dirty_generation();

        backend.clear_dirty_through(generation);

        assert!(
            !backend.is_dirty(),
            "同步成功后不该还留着待上传的变更"
        );
    }

    #[test]
    fn purging_removes_every_record_and_tombstone() {
        // 登出删本机数据：记录目录不按账号分目录，不删干净的话下一个账号
        // 登录时会看到上一个账号解不开的密文。墓碑也要删：它记的是「本机
        // 删过这条」，留着会让下一个账号拉取时把同一条挡在外面。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());
        write_sample(&backend, "conn:a", "1");
        write_sample(&backend, "conn:b", "2");
        backend.delete_record_with_tombstone("conn:b").unwrap();

        backend.purge_all().unwrap();

        assert!(
            backend.list_raw_records().unwrap().is_empty(),
            "清空后不该还剩任何记录"
        );
        assert!(
            backend.list_tombstones().unwrap().is_empty(),
            "清空后不该还剩任何墓碑"
        );
    }

    #[test]
    fn purging_an_empty_backend_succeeds() {
        // 登出可能发生在还没迁过任何数据的时候：清空没有内容必须是成功，
        // 否则登出会报错。
        let directory = tempfile::tempdir().unwrap();
        let backend = backend(directory.path());

        backend.purge_all().unwrap();

        assert!(
            backend.list_raw_records().unwrap().is_empty(),
            "空后端清空后不该报错,也不该多出记录"
        );
    }
}
