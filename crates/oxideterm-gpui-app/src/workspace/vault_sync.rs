// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

//! vault 记录的云端同步编排（B6/B7）。
//!
//! 规划逻辑在 `oxideterm-connections::store::vault_sync`（纯函数，可单测）；
//! 这一层负责网络执行：把规划结果变成一串串行请求。
//!
//! 三条不变量与规划层一致：
//!
//! - **密文原样**：上传的是本地那份密文，不解密重加密。
//! - **版本跟内容走**：记录版本是客户端自管的合并依据。
//! - **串行上传**：服务端每次写都推进 `vault_version`，第 N 条的 `If-Match`
//!   必须用第 N-1 条返回的版本号，并行必然大面积版本冲突。
//!
//! 同步在后台任务里跑，界面不阻塞，本地读路径不受影响。拉取失败不阻塞
//! 进入应用：本地数据仍然可用，只是跨设备数据没到位。

use std::sync::Arc;

use anyhow::Result;
use e2ee_vault::error::VaultError;
use e2ee_vault::VaultClient;
use oxideterm_connections::{
    RemoteVaultRecord, VaultBackend, VaultUpload, kind_of, plan_pull, plan_upload,
};

/// 单条记录的同步重试上限。
///
/// 重试只针对版本冲突：那是并发写的正常结果，重拉版本后多半能成功。
/// 其它错误（网络、拒绝）重试没有意义，直接上报。
const VAULT_SYNC_MAX_ATTEMPTS: u32 = 3;

/// 云端同步器。
///
/// 持有 vault 后端（读本地密文与墓碑）与客户端（发请求）。
pub(in crate::workspace) struct VaultSyncRunner {
    /// 本地 vault 后端。
    vault: Arc<VaultBackend>,
    /// vault 协议客户端。
    ///
    /// 进程期唯一那份：同步要发 HTTP，必须在 Tokio 上驱动，而 Tokio 任务
    /// 要求 future 为 `Send + 'static`。
    client: &'static VaultClient,
}

/// 同步失败的原因分类。
///
/// 调用方要按这个分类决定给用户看什么：没有订阅资格与网络故障不是一回事，
/// 前者要引导付费，后者要重试。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::workspace) enum VaultSyncFailure {
    /// 该账号没有云端写入资格。
    SubscriptionRequired,
    /// 其它故障（网络、版本冲突耗尽、服务端拒绝等）。
    Other,
}

impl VaultSyncFailure {
    /// 从同步错误里判定失败分类。
    pub(in crate::workspace) fn classify(error: &anyhow::Error) -> Self {
        // 错误链上任意一层是无资格都算：同步器把下层错误包进 anyhow 时，
        // 分类不能只看最外层。
        if error
            .chain()
            .any(|cause| matches!(cause.downcast_ref::<VaultError>(), Some(VaultError::SubscriptionRequired(_))))
        {
            Self::SubscriptionRequired
        } else {
            Self::Other
        }
    }
}

impl VaultSyncRunner {
    /// 构造同步器。
    pub(in crate::workspace) fn new(
        vault: Arc<VaultBackend>,
        client: &'static VaultClient,
    ) -> Self {
        Self { vault, client }
    }

    /// 拉取远端记录并落到本地。
    ///
    /// 合并是**单向**的：拉取只补齐与覆盖本地，不把本地推回云端。
    /// 拉到的密文原样落盘——重新加密会换掉 nonce，让本地与云端的密文
    /// 不再逐字节一致。
    ///
    /// 返回落盘的条数。失败返回 `Err`：调用方要把它显示出来，不阻塞进入应用。
    pub(in crate::workspace) async fn pull(&self) -> Result<u32> {
        let remote = self
            .client
            .list_records()
            .await?
            .into_iter()
            .map(remote_of)
            .collect::<Result<Vec<_>>>()?;
        let local = self.vault.list_raw_records()?;
        let tombstones = self.vault.list_tombstones()?;
        let installs = plan_pull(&local, &remote, &tombstones);
        let mut installed = 0;
        for record in &installs {
            let kind = kind_of(&record.record_id)?;
            self.vault.write_raw_record(
                &record.record_id,
                kind,
                &record.ciphertext,
                &record.nonce,
                record.version,
            )?;
            installed += 1;
        }
        Ok(installed)
    }

    /// 把本地记录推到云端，并物理删除云端仍有的本地已删记录。
    ///
    /// 上传**串行**：每条用上一条返回的 `vault_version` 构造 `If-Match`。
    /// 遇版本冲突重拉版本后重试该条，不整批放弃。
    ///
    /// 墓碑对应的物理删除也在这一步做：删除走物理删除，云端不留行。
    pub(in crate::workspace) async fn upload(&self) -> Result<u32> {
        let local = self.vault.list_raw_records()?;
        let tombstones = self.vault.list_tombstones()?;
        let remote = self
            .client
            .list_records()
            .await?
            .into_iter()
            .map(remote_of)
            .collect::<Result<Vec<_>>>()?;
        let plan = plan_upload(&local, &remote, &tombstones);
        if plan.uploads.is_empty() && plan.deletes.is_empty() {
            return Ok(0);
        }
        let mut version = self.client.get_vault_status().await?.vault_version;
        let mut uploaded = 0;
        for upload in &plan.uploads {
            version = self.put_with_retry(upload, version).await?;
            uploaded += 1;
        }
        for record_id in &plan.deletes {
            version = self.delete_with_retry(record_id, version).await?;
        }
        // 删除已生效：墓碑不再需要留着挡下一次拉取。
        self.vault.clear_tombstones(&plan.deletes)?;
        Ok(uploaded)
    }

    /// 写一条记录，遇版本冲突重拉版本后重试。
    async fn put_with_retry(&self, upload: &VaultUpload, mut version: u32) -> Result<u32> {
        for attempt in 0..VAULT_SYNC_MAX_ATTEMPTS {
            match self
                .client
                .put_record(
                    &upload.record_id,
                    version,
                    &upload.ciphertext,
                    &upload.nonce,
                    upload.version,
                )
                .await
            {
                Ok(record) => return Ok(record.vault_version),
                Err(VaultError::VersionConflict(_)) if attempt + 1 < VAULT_SYNC_MAX_ATTEMPTS => {
                    // 冲突说明别的设备刚改过云端：重拉版本后重试这一条，
                    // 不整批放弃。
                    version = self.client.get_vault_status().await?.vault_version;
                }
                Err(error) => return Err(error.into()),
            }
        }
        anyhow::bail!("vault 记录 {} 上传重试次数耗尽", upload.record_id)
    }

    /// 删一条记录，遇版本冲突重拉版本后重试。
    async fn delete_with_retry(&self, record_id: &str, mut version: u32) -> Result<u32> {
        for attempt in 0..VAULT_SYNC_MAX_ATTEMPTS {
            match self.client.delete_record(record_id, version).await {
                Ok(result) => return Ok(result.vault_version),
                Err(VaultError::VersionConflict(_)) if attempt + 1 < VAULT_SYNC_MAX_ATTEMPTS => {
                    version = self.client.get_vault_status().await?.vault_version;
                }
                Err(error) => return Err(error.into()),
            }
        }
        anyhow::bail!("vault 记录 {record_id} 删除重试次数耗尽")
    }
}

/// 同步一次的结果。
///
/// 拉取与上传各自独立成败：拉取失败不影响上传（上传照样能把本地记录推上去），
/// 反之亦然。调用方据此分别上报，不因为一边失败就丢掉另一边的结果。
pub(in crate::workspace) struct VaultSyncOutcome {
    /// 拉取落盘的条数。失败时是 `Err`。
    pub pull: Result<u32>,
    /// 上传成功的条数。失败时是 `Err`。
    pub upload: Result<u32>,
    /// 同步结束时云端的 `vault_version`。
    ///
    /// 同步成功后用它更新本地基线：基线必须记「同步完成后的版本」，记更早的
    /// 版本会让下一次探测以为云端仍有未同步的变更。
    ///
    /// `None` 表示同步没成功（版本未知，不猜）。
    pub vault_version: Option<u32>,
}

impl VaultSyncOutcome {
    /// Tokio 任务自身没跑完时的结果：两步都算失败。
    ///
    /// 任务被取消或 panic 时同步状态不完整，报「拉取失败」比假装同步成功
    /// 要诚实。
    pub(in crate::workspace) fn task_failed(error: tokio::task::JoinError) -> Self {
        // 两步共用一条失败原因，但 `JoinError` 不是 `Clone`，所以按文本重建
        // 两条错误——失败原因本身才是要传递的信息。
        let reason = error.to_string();
        let pull = anyhow::anyhow!("vault 同步任务未能完成: {reason}");
        let upload = anyhow::anyhow!("vault 同步任务未能完成: {reason}");
        Self {
            pull: Err(pull),
            upload: Err(upload),
            vault_version: None,
        }
    }
}

/// 在进程期 Tokio 上跑一次完整的云端同步。
///
/// 拉取与上传都要发 HTTP，必须由 Tokio 驱动：`reqwest` 用 `tokio::time::sleep`
/// 算超时，在 GPUI 的 executor 上 await 会因没有 Tokio 上下文而 panic。
///
/// 拉取在上传之前：先把云端已有的记录拉下来，本地再决定要不要覆盖云端。
/// 顺序反了会把本地还没上传的旧版本先推上去。
pub(in crate::workspace) fn spawn_vault_sync(
    runner: VaultSyncRunner,
) -> tokio::task::JoinHandle<VaultSyncOutcome> {
    process_runtime::spawn(async move {
        let pull = runner.pull().await;
        let upload = runner.upload().await;
        // 基线只在同步成功后记：版本号要在同步**之后**读，读的是同步结束时
        // 云端的版本，读同步前的会漏掉本次同步推进的那几个版本。
        let vault_version = if pull.is_ok() && upload.is_ok() {
            runner.client.get_vault_status().await.ok().map(|status| status.vault_version)
        } else {
            None
        };
        VaultSyncOutcome {
            pull,
            upload,
            vault_version,
        }
    })
}

/// 把服务端返回的 nonce 字节转成定长数组。
///
/// 服务端只回字节，长度不对说明协议被破坏——必须报错，不能截断后当成
/// 另一条记录的 nonce。
fn nonce_of(nonce: Vec<u8>) -> Result<[u8; e2ee_vault::crypto::NONCE_LEN]> {
    nonce.try_into().map_err(|_| {
        anyhow::anyhow!("vault 记录返回的随机数长度非法,协议与客户端不一致")
    })
}

/// 把云端的一条记录转成规划层的形态。
fn remote_of(record: e2ee_vault::VaultRecord) -> Result<RemoteVaultRecord> {
    Ok(RemoteVaultRecord {
        record_id: record.record_id,
        ciphertext: record.ciphertext,
        nonce: nonce_of(record.nonce)?,
        version: record.version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subscription_rejection_is_not_classified_as_a_transient_failure() {
        // 无资格与网络故障的处置不同：前者要引导订阅，重试没有意义。
        let error = anyhow::Error::new(VaultError::SubscriptionRequired(1_004_003_105));
        assert_eq!(
            VaultSyncFailure::classify(&error),
            VaultSyncFailure::SubscriptionRequired
        );
    }

    #[test]
    fn a_wrapped_subscription_rejection_is_still_recognized() {
        // 同步器把下层错误包进 anyhow 时，分类不能只看最外层：
        // 包一层就认不出来，无资格会被当成普通故障静默重试。
        let error = anyhow::Error::new(VaultError::SubscriptionRequired(1_004_003_105))
            .context("上传 vault 记录失败");
        assert_eq!(
            VaultSyncFailure::classify(&error),
            VaultSyncFailure::SubscriptionRequired
        );
    }

    #[test]
    fn a_version_conflict_is_a_transient_failure() {
        // 版本冲突重拉版本后多半能成功：归入普通故障，重试路径照旧。
        let error = anyhow::Error::new(VaultError::VersionConflict(1_004_003_102));
        assert_eq!(VaultSyncFailure::classify(&error), VaultSyncFailure::Other);
    }

    #[test]
    fn a_transport_failure_is_a_transient_failure() {
        let error = anyhow::Error::new(VaultError::Transport(anyhow::anyhow!(
            "connection reset"
        )));
        assert_eq!(VaultSyncFailure::classify(&error), VaultSyncFailure::Other);
    }
}
