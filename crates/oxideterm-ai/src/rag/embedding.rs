// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

use crate::rag::error::RagError;
use crate::rag::store::RagStore;
use crate::rag::types::EmbeddingRecord;
use std::collections::HashSet;
use tracing::{debug, warn};

// ═══════════════════════════════════════════════════════════════════════════
// Vector Search
// ═══════════════════════════════════════════════════════════════════════════

/// A scored chunk from vector similarity search.
#[derive(Debug, Clone)]
pub struct VectorHit {
    pub chunk_id: String,
    pub score: f64,
}

/// Search by cosine similarity against stored embeddings.
/// `query_vector` comes from the provider's embedding API.
/// `query_space` is the vector space identity of that query vector: only vectors
/// produced by the same model are comparable, so records from other spaces are
/// excluded rather than scored.
/// Only chunks within `collection_ids` are considered.
///
/// If an HNSW index is provided and it matches the query space, uses approximate
/// nearest neighbor search (O(log n)). Otherwise falls back to brute-force
/// cosine scan (O(n)).
pub fn search_vector(
    store: &RagStore,
    query_vector: &[f32],
    query_space: &str,
    collection_ids: &[String],
    top_k: usize,
) -> Result<Vec<VectorHit>, RagError> {
    if query_vector.is_empty() {
        return Ok(Vec::new());
    }

    // Match BM25 semantics: an empty collection filter means search across all collections.
    let chunk_ids = if collection_ids.is_empty() {
        let all_collection_ids = store.get_all_collection_ids()?;
        store.get_chunk_ids_in_collections(&all_collection_ids)?
    } else {
        store.get_chunk_ids_in_collections(collection_ids)?
    };
    if chunk_ids.is_empty() {
        return Ok(Vec::new());
    }

    // Try HNSW path first
    if let Some(index) = store.ensure_hnsw_loaded()? {
        if index.is_compatible(query_vector.len(), query_space) {
            let allowed: HashSet<String> = chunk_ids.iter().cloned().collect();
            let results = index.search(query_vector, top_k, Some(&allowed));
            debug!(
                "HNSW search returned {} results (allowed set: {}, top_k: {})",
                results.len(),
                allowed.len(),
                top_k
            );
            if !results.is_empty() {
                return Ok(results);
            }
            // If HNSW returned nothing (all filtered out), fall through to brute-force
        }
    }

    // Brute-force fallback
    search_vector_bruteforce(store, query_vector, query_space, &chunk_ids, top_k)
}

/// Brute-force cosine similarity scan (original O(n) path).
fn search_vector_bruteforce(
    store: &RagStore,
    query_vector: &[f32],
    query_space: &str,
    chunk_ids: &[String],
    top_k: usize,
) -> Result<Vec<VectorHit>, RagError> {
    // Fetch embeddings for these chunks
    let embeddings = store.get_embeddings_for_chunks(chunk_ids)?;
    if embeddings.is_empty() {
        return Ok(Vec::new());
    }

    // Pre-compute query norm
    let query_norm = l2_norm(query_vector);
    if query_norm == 0.0 {
        return Ok(Vec::new());
    }

    // Score each embedding
    let mut hits: Vec<VectorHit> = embeddings
        .iter()
        .filter_map(|emb| {
            if emb.space_id != query_space {
                return None; // 其他向量空间的向量不可比
            }
            if emb.vector.len() != query_vector.len() {
                return None; // dimension mismatch
            }
            let score = cosine_similarity(query_vector, &emb.vector, query_norm);
            Some(VectorHit {
                chunk_id: emb.chunk_id.clone(),
                score,
            })
        })
        .collect();

    // Sort descending by score
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    hits.truncate(top_k);

    Ok(hits)
}

/// Get chunk IDs that need embedding.
///
/// `space_id` is the target vector space: chunks whose stored vector belongs to a
/// different space count as pending, because a vector from another model cannot
/// serve the current space even though a vector row exists.
pub fn get_pending_embeddings(
    store: &RagStore,
    collection_id: &str,
    space_id: &str,
    limit: usize,
) -> Result<Vec<(String, String)>, RagError> {
    store.get_unembedded_chunk_ids(collection_id, space_id, limit)
}

/// Store embedding results from the provider.
/// Invalidates the HNSW index since the embedding set has changed.
pub fn store_embeddings(
    store: &RagStore,
    embeddings: Vec<EmbeddingRecord>,
) -> Result<usize, RagError> {
    let count = embeddings.len();
    store.store_embeddings_batch(&embeddings)?;
    // Mark HNSW index as stale — will be rebuilt asynchronously
    if let Err(e) = store.invalidate_hnsw_index() {
        warn!("Embeddings stored but HNSW invalidation failed: {}", e);
    }
    Ok(count)
}

// ═══════════════════════════════════════════════════════════════════════════
// Math Utilities
// ═══════════════════════════════════════════════════════════════════════════

/// Cosine similarity with pre-computed query norm.
fn cosine_similarity(a: &[f32], b: &[f32], a_norm: f32) -> f64 {
    let b_norm = l2_norm(b);
    if b_norm == 0.0 {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    (dot / (a_norm * b_norm)) as f64
}

/// L2 (Euclidean) norm of a vector.
fn l2_norm(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

// ═══════════════════════════════════════════════════════════════════════════
// Tests
// ═══════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rag::hnsw::hnsw_index_path;
    use crate::rag::store::HnswIndexStatus;
    use crate::rag::store::RagStore;
    use crate::rag::types::{DocCollection, DocFormat, DocMetadata, DocScope};
    use tempfile::tempdir;

    const TEST_SPACE: &str = "test-space";

    fn add_chunk_with_embedding(
        store: &RagStore,
        collection_id: &str,
        doc_id: &str,
        chunk_id: &str,
        content: &str,
        vector: Vec<f32>,
    ) {
        add_chunk_with_embedding_in_space(store, collection_id, doc_id, chunk_id, content, vector, TEST_SPACE);
    }

    fn add_chunk_with_embedding_in_space(
        store: &RagStore,
        collection_id: &str,
        doc_id: &str,
        chunk_id: &str,
        content: &str,
        vector: Vec<f32>,
        space_id: &str,
    ) {
        let now = chrono::Utc::now().timestamp_millis();
        store
            .create_collection(&DocCollection {
                id: collection_id.to_string(),
                name: collection_id.to_string(),
                scope: DocScope::Global,
                created_at: now,
                updated_at: now,
            })
            .unwrap();

        let metadata = DocMetadata {
            id: doc_id.to_string(),
            collection_id: collection_id.to_string(),
            title: doc_id.to_string(),
            source_path: None,
            format: DocFormat::PlainText,
            content_hash: format!("hash-{doc_id}"),
            indexed_at: now,
            chunk_count: 1,
            version: 0,
        };
        let chunk = crate::rag::types::DocChunk {
            id: chunk_id.to_string(),
            doc_id: doc_id.to_string(),
            section_path: None,
            content: content.to_string(),
            tokens_estimate: 1,
            offset: 0,
            length: content.len(),
            context_prefix: None,
        };
        store
            .add_document(&metadata, &[chunk], Some(content))
            .unwrap();
        store
            .store_embeddings_batch(&[EmbeddingRecord {
                chunk_id: chunk_id.to_string(),
                dimensions: vector.len(),
                space_id: space_id.to_string(),
                vector,
            }])
            .unwrap();
    }

    #[test]
    fn vector_search_preserves_filtering_and_ranking_across_index_lifecycle() {
        let dir = tempdir().unwrap();
        let store = RagStore::new(dir.path()).unwrap();
        add_chunk_with_embedding(&store, "col-a", "doc-a", "chunk-a", "alpha", vec![1.0, 0.0]);
        add_chunk_with_embedding(&store, "col-b", "doc-b", "chunk-b", "beta", vec![0.0, 1.0]);
        let results = search_vector(&store, &[0.9, 0.1], TEST_SPACE, &[], 2).unwrap();
        assert_eq!(
            results
                .iter()
                .map(|hit| hit.chunk_id.as_str())
                .collect::<Vec<_>>(),
            vec!["chunk-a", "chunk-b"]
        );
        store.rebuild_hnsw_index(TEST_SPACE).unwrap();
        drop(store);

        let reopened = RagStore::new(dir.path()).unwrap();
        assert_eq!(reopened.hnsw_status(), HnswIndexStatus::Unloaded);
        let results = search_vector(&reopened, &[0.9, 0.1], TEST_SPACE, &[], 2).unwrap();
        assert_eq!(
            results
                .iter()
                .map(|hit| hit.chunk_id.as_str())
                .collect::<Vec<_>>(),
            vec!["chunk-a", "chunk-b"]
        );
        assert!(matches!(
            reopened.hnsw_status(),
            HnswIndexStatus::Ready { .. }
        ));
        let active_query = reopened.ensure_hnsw_loaded().unwrap().unwrap();
        assert!(
            !reopened
                .release_idle_hnsw(std::time::Duration::ZERO)
                .unwrap()
        );
        drop(active_query);
        assert!(
            reopened
                .release_idle_hnsw(std::time::Duration::ZERO)
                .unwrap()
        );
        assert_eq!(reopened.hnsw_status(), HnswIndexStatus::Unloaded);
        let filtered = search_vector(&reopened, &[0.9, 0.1], TEST_SPACE, &["col-b".to_string()], 2)
            .unwrap();
        assert_eq!(
            filtered
                .iter()
                .map(|hit| hit.chunk_id.as_str())
                .collect::<Vec<_>>(),
            vec!["chunk-b"]
        );

        store_embeddings(
            &reopened,
            vec![EmbeddingRecord {
                chunk_id: "chunk-a".to_string(),
                dimensions: 2,
                space_id: TEST_SPACE.to_string(),
                vector: vec![-1.0, 0.0],
            }],
        )
        .unwrap();
        assert_eq!(reopened.hnsw_status(), HnswIndexStatus::Stale);
        assert!(!hnsw_index_path(dir.path()).exists());
        let results = search_vector(&reopened, &[0.9, 0.1], TEST_SPACE, &[], 2).unwrap();
        assert_eq!(
            results
                .iter()
                .map(|hit| hit.chunk_id.as_str())
                .collect::<Vec<_>>(),
            vec!["chunk-b", "chunk-a"]
        );
        assert_eq!(reopened.hnsw_status(), HnswIndexStatus::Stale);
    }

    #[test]
    fn vector_search_excludes_vectors_from_another_space() {
        let dir = tempdir().unwrap();
        let store = RagStore::new(dir.path()).unwrap();
        // 两条向量维度相同但来自不同空间：维度检查无法把它们区分开。
        add_chunk_with_embedding_in_space(
            &store,
            "col-a",
            "doc-a",
            "chunk-a",
            "alpha",
            vec![1.0, 0.0],
            TEST_SPACE,
        );
        add_chunk_with_embedding_in_space(
            &store,
            "col-b",
            "doc-b",
            "chunk-b",
            "beta",
            vec![1.0, 0.0],
            "other-space",
        );

        // 落在另一个空间的向量不得参与比较：跨空间的相似度没有语义。
        let results = search_vector(&store, &[0.9, 0.1], TEST_SPACE, &[], 2).unwrap();
        assert_eq!(
            results
                .iter()
                .map(|hit| hit.chunk_id.as_str())
                .collect::<Vec<_>>(),
            vec!["chunk-a"]
        );

        // 反向查询同样只认自己的空间。
        let results = search_vector(&store, &[0.9, 0.1], "other-space", &[], 2).unwrap();
        assert_eq!(
            results
                .iter()
                .map(|hit| hit.chunk_id.as_str())
                .collect::<Vec<_>>(),
            vec!["chunk-b"]
        );
    }

    #[test]
    fn vector_search_ignores_an_index_built_for_another_space() {
        let dir = tempdir().unwrap();
        let store = RagStore::new(dir.path()).unwrap();
        add_chunk_with_embedding_in_space(
            &store,
            "col-a",
            "doc-a",
            "chunk-a",
            "alpha",
            vec![1.0, 0.0],
            "other-space",
        );
        store.rebuild_hnsw_index("other-space").unwrap();

        // 索引属于另一个空间时不能用于本次查询，但仍要能按空间暴力扫描出结果。
        let results = search_vector(&store, &[0.9, 0.1], TEST_SPACE, &[], 2).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn pending_embeddings_include_chunks_whose_vector_belongs_to_another_space() {
        let dir = tempdir().unwrap();
        let store = RagStore::new(dir.path()).unwrap();
        add_chunk_with_embedding_in_space(
            &store,
            "col-a",
            "doc-a",
            "chunk-a",
            "alpha",
            vec![1.0, 0.0],
            "other-space",
        );

        // 换空间后旧向量必须可重算，否则新空间的检索永远拿不到可用向量。
        let pending = get_pending_embeddings(&store, "col-a", TEST_SPACE, 50).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].0, "chunk-a");

        // 同一空间的块不算待处理。
        let pending = get_pending_embeddings(&store, "col-a", "other-space", 50).unwrap();
        assert!(pending.is_empty());
    }
}
