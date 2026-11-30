// Copyright (C) 2026 Taim contributors.
// SPDX-License-Identifier: GPL-3.0-only

//! 托管后端模型目录的状态与投递。
//!
//! 目录是托管路径发请求的前置条件：模型标识到后端模型编号的映射只在目录里。
//! 目录只在内存里，冷启动后必然缺失，因此启动时要预热，发请求前还要有闸门。
//!
//! 目录端点已免登录：失败只有网络失败与后端业务失败两档，不产出「会话失效」。

use std::collections::VecDeque;

use gpui::Context;

use crate::state::{AiWorkspaceEntity, AiWorkspaceEvent};

/// 托管目录的种类。
///
/// 对话目录与向量目录是后端的两个独立端点、两个独立模型集合，但共用同一条投递
/// 通道与同一套唤醒机制：两者的生命周期、失败语义与消费方完全一致。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AiBackendCatalogKind {
    /// 对话模型目录（`/ai/v1/models`）。
    Chat,
    /// 向量模型目录（`/ai/v1/embedding-models`）。
    Embedding,
}

/// 托管目录的失败分类；文案键由 `cloud-ai` 持有，客户端不解释后端错误原文。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AiBackendCatalogFailure {
    /// 目录不可达或响应不可解析：提示重试，不猜默认模型。
    Unavailable,
    /// 后端自身错误：按错误码映射到固定文案键。
    Backend(&'static str),
}

/// 托管目录拉取结果；失败只带错误码映射键，不带后端 `msg` 原文。
pub struct AiBackendCatalogDelivery {
    pub generation: u64,
    /// 该次拉取属于哪个目录；对话目录与向量目录共用同一条投递通道。
    pub kind: AiBackendCatalogKind,
    pub result: Result<cloud_ai::BackendModelCatalog, AiBackendCatalogFailure>,
}

/// 因托管目录尚未到手而挂起的动作。
///
/// 目录是发请求的前置条件：模型标识到后端模型编号的映射只在目录里。挂起时
/// 不保留输入内容，只记住要重放哪个动作：这些路径在解析模型归属之前都
/// 不改写用户输入，因此目录到手后重放该动作即可，等价于用户手动再按一次发送。
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AiPendingBackendAction {
    /// 重放发送草稿。
    SendDraft,
    /// 重放重新生成上一条回复。
    Regenerate,
    /// 重放编辑并重发。
    EditAndResend,
    /// 重放压缩指定会话。
    ///
    /// 保留触发方式：用户手动压缩与自动压缩的静默与强制语义不同，
    /// 重放时按原样恢复才会得到与触发时一致的结果。
    CompactConversation {
        conversation_id: String,
        silent: bool,
        force: bool,
    },
    /// 重放总结指定会话。
    SummarizeConversation { conversation_id: String },
}

impl AiPendingBackendAction {
    /// 同类动作只保留一条。
    ///
    /// 同一条输入挂起两次，目录到达后会被发两遍；不同类动作则各自成立，
    /// 一起挂起不能让其中一条被顶掉。压缩与总结按会话区分：不同会话的压缩
    /// 是两件独立的事，不能互相顶掉。
    fn same_kind(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::SendDraft, Self::SendDraft)
            | (Self::Regenerate, Self::Regenerate)
            | (Self::EditAndResend, Self::EditAndResend) => true,
            (
                Self::CompactConversation {
                    conversation_id: left, ..
                },
                Self::CompactConversation {
                    conversation_id: right, ..
                },
            )
            | (
                Self::SummarizeConversation {
                    conversation_id: left,
                },
                Self::SummarizeConversation {
                    conversation_id: right,
                },
            ) => left == right,
            _ => false,
        }
    }
}

/// 托管目录与挂起动作的状态。
///
/// 单独成块而不是散落在工作区状态里：目录的生命周期只与「托管后端」相关，
/// 与对话、工具、agent 运行记录都无关。
#[derive(Default)]
pub struct AiBackendCatalogState {
    pub catalog: Option<cloud_ai::BackendModelCatalog>,
    pub generation: u64,
    pub loading: bool,
    pub failure: Option<AiBackendCatalogFailure>,
    pub embedding_catalog: Option<cloud_ai::BackendModelCatalog>,
    pub embedding_generation: u64,
    pub embedding_loading: bool,
    pub embedding_failure: Option<AiBackendCatalogFailure>,
    /// 等待目录到手后重放的动作。
    pub pending_sends: VecDeque<AiPendingBackendAction>,
}

impl AiWorkspaceEntity {
    /// 拉取托管对话目录；结果通过 delivery 通道回到 UI 线程。
    ///
    /// 目录拉不到就没有可选模型，因此失败时不猜默认模型，只保留失败态让用户重试。
    #[cfg(not(target_family = "wasm"))]
    pub fn request_backend_catalog(
        &mut self,
        client: reqwest_middleware::ClientWithMiddleware,
        gateway_root: String,
    ) -> bool {
        if self.backend_catalog.loading {
            return false;
        }
        self.backend_catalog.generation = self.backend_catalog.generation.saturating_add(1);
        let generation = self.backend_catalog.generation;
        self.backend_catalog.loading = true;
        self.backend_catalog.failure = None;
        let worker_tx = self.backend_catalog_tx.clone();
        self.task_runtime().clone().spawn(async move {
            let result = cloud_ai::fetch_backend_catalog(&client, &gateway_root)
                .await
                .map_err(|error| match error {
                    // 目录已免登录：失败只有网络与业务两档，不产出会话失效。
                    cloud_ai::CloudAiError::Backend { .. } => AiBackendCatalogFailure::Backend(
                        error.label().unwrap_or(cloud_ai::GATEWAY_ERROR_FALLBACK_LABEL),
                    ),
                    _ => AiBackendCatalogFailure::Unavailable,
                });
            let _ = worker_tx.send(AiBackendCatalogDelivery {
                generation,
                kind: AiBackendCatalogKind::Chat,
                result,
            });
        });
        true
    }

    /// 拉取托管向量模型目录。
    ///
    /// 与对话目录分开拉取：两者是后端的独立端点，模型集合互不重叠，
    /// 混在一个目录里会让用户选到不能用于该用途的模型。
    #[cfg(not(target_family = "wasm"))]
    pub fn request_backend_embedding_catalog(
        &mut self,
        client: reqwest_middleware::ClientWithMiddleware,
        gateway_root: String,
    ) -> bool {
        if self.backend_catalog.embedding_loading {
            return false;
        }
        self.backend_catalog.embedding_generation =
            self.backend_catalog.embedding_generation.saturating_add(1);
        let generation = self.backend_catalog.embedding_generation;
        self.backend_catalog.embedding_loading = true;
        self.backend_catalog.embedding_failure = None;
        let worker_tx = self.backend_catalog_tx.clone();
        self.task_runtime().clone().spawn(async move {
            let result = cloud_ai::fetch_backend_embedding_catalog(&client, &gateway_root)
                .await
                .map_err(|error| match error {
                    // 目录已免登录：失败只有网络与业务两档，不产出会话失效。
                    cloud_ai::CloudAiError::Backend { .. } => AiBackendCatalogFailure::Backend(
                        error.label().unwrap_or(cloud_ai::GATEWAY_ERROR_FALLBACK_LABEL),
                    ),
                    _ => AiBackendCatalogFailure::Unavailable,
                });
            let _ = worker_tx.send(AiBackendCatalogDelivery {
                generation,
                kind: AiBackendCatalogKind::Embedding,
                result,
            });
        });
        true
    }

    pub fn backend_catalog(&self) -> Option<&cloud_ai::BackendModelCatalog> {
        self.backend_catalog.catalog.as_ref()
    }

    pub fn backend_catalog_is_loading(&self) -> bool {
        self.backend_catalog.loading
    }

    pub fn backend_catalog_failure(&self) -> Option<AiBackendCatalogFailure> {
        self.backend_catalog.failure
    }

    pub fn backend_embedding_catalog(&self) -> Option<&cloud_ai::BackendModelCatalog> {
        self.backend_catalog.embedding_catalog.as_ref()
    }

    pub fn backend_embedding_catalog_is_loading(&self) -> bool {
        self.backend_catalog.embedding_loading
    }

    pub fn backend_embedding_catalog_failure(&self) -> Option<AiBackendCatalogFailure> {
        self.backend_catalog.embedding_failure
    }

    /// 挂起一条等待托管目录的动作。
    ///
    /// 同类动作只保留最新的一条：目录到达后重放该动作，重复挂起会让同一条
    /// 输入被发两次。不同类动作各自成立，一起挂起不能让其中一条被顶掉。
    pub fn push_pending_backend_send(&mut self, action: AiPendingBackendAction) {
        self.backend_catalog
            .pending_sends
            .retain(|pending| !pending.same_kind(&action));
        self.backend_catalog.pending_sends.push_back(action);
    }

    pub fn take_pending_backend_sends(&mut self) -> Vec<AiPendingBackendAction> {
        self.backend_catalog.pending_sends.drain(..).collect()
    }

    pub(super) fn schedule_backend_catalog_delivery(&self, cx: &mut Context<Self>) {
        let delivery_wake = self.backend_catalog_tx.wake();
        let release_wake = delivery_wake.clone();
        cx.on_release(move |_, _| {
            release_wake.stop();
        })
        .detach();
        cx.spawn(async move |entity, cx| {
            loop {
                delivery_wake.wait().await;
                let should_drain = delivery_wake.take();
                let stopped = delivery_wake.is_stopped();
                if should_drain {
                    let backlog_remaining = entity
                        .update(cx, |entity, cx| entity.drain_backend_catalog_deliveries(cx))
                        .unwrap_or(false);
                    if backlog_remaining {
                        delivery_wake.mark();
                    }
                }
                if stopped {
                    break;
                }
            }
        })
        .detach();
    }

    fn drain_backend_catalog_deliveries(&mut self, cx: &mut Context<Self>) -> bool {
        let drain = oxideterm_workspace::delivery::drain_channel(
            &self.backend_catalog_rx,
            oxideterm_workspace::delivery::USER_ACTION_DELIVERY_BUDGET,
        );
        let delivered = drain.items.len();
        // 对话目录拉取结束时都要通知工作区：托管路径发请求前靠目录定位模型，
        // 冷启动时目录尚未在手，发起方靠这个事件恢复挂起的发送。
        let mut chat_catalog_settled = false;
        for delivery in drain.items {
            match delivery.kind {
                AiBackendCatalogKind::Chat => {
                    if delivery.generation != self.backend_catalog.generation {
                        continue;
                    }
                    self.backend_catalog.loading = false;
                    match delivery.result {
                        Ok(catalog) => {
                            self.backend_catalog.catalog = Some(catalog);
                            self.backend_catalog.failure = None;
                        }
                        Err(failure) => {
                            // 失败时保留上一次成功的目录，避免已选模型突然从列表消失。
                            self.backend_catalog.failure = Some(failure);
                        }
                    }
                    chat_catalog_settled = true;
                }
                AiBackendCatalogKind::Embedding => {
                    if delivery.generation != self.backend_catalog.embedding_generation {
                        continue;
                    }
                    self.backend_catalog.embedding_loading = false;
                    match delivery.result {
                        Ok(catalog) => {
                            self.backend_catalog.embedding_catalog = Some(catalog);
                            self.backend_catalog.embedding_failure = None;
                        }
                        Err(failure) => {
                            // 失败时保留上一次成功的目录，避免已选模型突然从列表消失。
                            self.backend_catalog.embedding_failure = Some(failure);
                        }
                    }
                }
            }
        }
        if delivered > 0 {
            cx.notify();
        }
        if chat_catalog_settled {
            cx.emit(AiWorkspaceEvent::BackendCatalogChanged);
        }
        drain.outcome.backlog_remaining
    }
}
