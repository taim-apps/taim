// Copyright (C) 2026 Taim contributors.
// SPDX-License-Identifier: GPL-3.0-only

//! 托管向量计算所需的运行时依赖。
//!
//! 类型本体在 `oxideterm-ai`：向量计算由那个 crate 执行，运行时依赖要跟着
//! `AiModelBackendServices` 一起下沉到后台模型循环。

pub use oxideterm_ai::ManagedEmbeddingRuntime;
