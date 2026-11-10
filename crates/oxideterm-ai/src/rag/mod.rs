// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

pub mod bm25;
pub mod chunker;
pub mod embedding;
pub mod error;
pub mod hnsw;
pub mod search;
pub mod store;
pub mod types;

use std::sync::{LazyLock, Mutex, atomic::AtomicBool};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use error::RagError;
pub use store::{Bm25IndexStatus, RagStore};
pub use types::{DocCollection, DocFormat, DocMetadata, DocScope, EmbeddingRecord, SearchSource};

const MAX_NAME_LENGTH: usize = 1000;
const MAX_CONTENT_SIZE: usize = 10 * 1024 * 1024;
const MAX_QUERY_LENGTH: usize = 10_000;

#[derive(Default)]
struct HnswRebuildState {
    running: bool,
    /// 待重建的向量空间。
    ///
    /// 一个索引文件只服务一个空间，因此重建必须知道建的是哪个空间的索引；
    /// 多个空间同时排队时后者覆盖前者，与索引文件只能存一份的现实一致。
    pending_space: Option<String>,
}

#[derive(Default)]
struct HnswRebuildCoordinator {
    state: Mutex<HnswRebuildState>,
}

impl HnswRebuildCoordinator {
    /// 登记一次重建请求；返回是否需要新起后台线程。
    fn request_or_queue(&self, space_id: String) -> bool {
        let mut state = self.state.lock().expect("hnsw rebuild lock poisoned");
        state.pending_space = Some(space_id);
        if state.running {
            false
        } else {
            state.running = true;
            true
        }
    }

    /// 取出待重建的空间标识；没有排队请求时同时释放运行权。
    ///
    /// 取空与释放运行权必须在同一次持锁里完成：否则请求落在两者之间时，
    /// 既没有线程会接手重建，运行权又已经被释放，这次重建就永远丢了。
    fn take_space(&self) -> Option<String> {
        let mut state = self.state.lock().expect("hnsw rebuild lock poisoned");
        match state.pending_space.take() {
            Some(space_id) => Some(space_id),
            None => {
                state.running = false;
                None
            }
        }
    }

    fn abort(&self) {
        let mut state = self.state.lock().expect("hnsw rebuild lock poisoned");
        state.running = false;
        state.pending_space = None;
    }
}

static HNSW_REBUILD_COORDINATOR: LazyLock<HnswRebuildCoordinator> =
    LazyLock::new(HnswRebuildCoordinator::default);

fn queue_hnsw_rebuild(store: RagStore, space_id: String) {
    if !HNSW_REBUILD_COORDINATOR.request_or_queue(space_id) {
        tracing::debug!("HNSW rebuild already running; queued another pass");
        return;
    }

    if let Err(error) = std::thread::Builder::new()
        .name("oxideterm-rag-hnsw-rebuild".to_string())
        .spawn(move || {
            // 取不到待重建的空间说明没有排队请求：运行权已随之释放，退出即可。
            while let Some(space_id) = HNSW_REBUILD_COORDINATOR.take_space() {
                if let Err(error) = store.rebuild_hnsw_index(&space_id) {
                    tracing::warn!("Async HNSW rebuild failed: {}", error);
                }
            }
        })
    {
        HNSW_REBUILD_COORDINATOR.abort();
        tracing::warn!("Failed to spawn HNSW rebuild thread: {}", error);
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCollectionRequest {
    pub name: String,
    pub scope: DocScopeRequest,
}

#[derive(Debug, Deserialize)]
pub enum DocScopeRequest {
    Global,
    Connection { connection_id: String },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDocumentRequest {
    pub collection_id: String,
    pub title: String,
    pub content: String,
    pub format: String,
    pub source_path: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreEmbeddingsRequest {
    pub embeddings: Vec<EmbeddingInputRequest>,
    /// 产出这些向量的空间标识。
    pub space_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingInputRequest {
    pub chunk_id: String,
    pub vector: Vec<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub query: String,
    pub collection_ids: Vec<String>,
    pub query_vector: Option<Vec<f32>>,
    /// 查询向量所属的向量空间标识。
    ///
    /// 为空表示调用方没有可比较的空间：检索退化为纯关键词检索。给了向量但
    /// 不给空间标识会让检索方无从判断向量可比性，只能放弃向量路径。
    pub query_space: Option<String>,
    pub top_k: Option<usize>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionResponse {
    pub id: String,
    pub name: String,
    pub scope: DocScope,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocumentResponse {
    pub id: String,
    pub collection_id: String,
    pub title: String,
    pub source_path: Option<String>,
    pub format: String,
    pub chunk_count: usize,
    pub indexed_at: i64,
    pub version: u64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocumentContentResponse {
    pub document: DocumentResponse,
    pub content: String,
    pub semantic_index: SemanticIndexState,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum KeywordIndexState {
    Ready,
    Pending,
    Rebuilding,
    Failed { message: String },
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum SemanticIndexState {
    Ready,
    Pending { chunk_count: usize },
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSaveOutcome {
    pub document: DocumentResponse,
    pub keyword_index: KeywordIndexState,
    pub semantic_index: SemanticIndexState,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StatsResponse {
    pub doc_count: usize,
    pub chunk_count: usize,
    pub embedded_chunk_count: usize,
    pub last_updated: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PendingEmbeddingResponse {
    pub chunk_id: String,
    pub content: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultResponse {
    pub chunk_id: String,
    pub doc_id: String,
    pub doc_title: String,
    pub section_path: Option<String>,
    pub content: String,
    pub score: f64,
    pub source: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PaginatedDocuments {
    pub documents: Vec<DocumentResponse>,
    pub total: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateBlankDocumentRequest {
    pub collection_id: String,
    pub title: String,
    pub format: String,
}

fn content_hash(text: &str) -> String {
    let hash = Sha256::digest(text.as_bytes());
    format!(
        "{:032x}",
        u128::from_be_bytes(hash[..16].try_into().unwrap())
    )
}

fn build_context_prefix(title: &str, section_path: Option<&str>) -> String {
    match section_path {
        Some(path) if !path.is_empty() => {
            format!("From document '{}', section: {}.", title, path)
        }
        _ => format!("From document '{}'.", title),
    }
}

fn doc_format_from_wire(value: &str) -> Result<DocFormat, String> {
    match value {
        "markdown" => Ok(DocFormat::Markdown),
        "plaintext" | "txt" => Ok(DocFormat::PlainText),
        other => Err(format!("Unsupported format: {other}")),
    }
}

fn doc_format_to_wire(format: &DocFormat) -> &'static str {
    match format {
        DocFormat::Markdown => "markdown",
        DocFormat::PlainText => "plaintext",
    }
}

fn document_response(meta: DocMetadata) -> DocumentResponse {
    DocumentResponse {
        id: meta.id,
        collection_id: meta.collection_id,
        title: meta.title,
        source_path: meta.source_path,
        format: doc_format_to_wire(&meta.format).to_string(),
        chunk_count: meta.chunk_count,
        indexed_at: meta.indexed_at,
        version: meta.version,
    }
}

pub fn rag_create_collection(
    store: &RagStore,
    request: CreateCollectionRequest,
) -> Result<CollectionResponse, String> {
    if request.name.len() > MAX_NAME_LENGTH {
        return Err("Collection name too long".to_string());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().timestamp_millis();
    let scope = match request.scope {
        DocScopeRequest::Global => DocScope::Global,
        DocScopeRequest::Connection { connection_id } => DocScope::Connection(connection_id),
    };
    let collection = DocCollection {
        id: id.clone(),
        name: request.name,
        scope: scope.clone(),
        created_at: now,
        updated_at: now,
    };
    store
        .create_collection(&collection)
        .map_err(|e| e.to_string())?;
    Ok(CollectionResponse {
        id,
        name: collection.name,
        scope,
        created_at: now,
        updated_at: now,
    })
}

pub fn rag_list_collections(
    store: &RagStore,
    scope_filter: Option<&str>,
) -> Result<Vec<CollectionResponse>, String> {
    store
        .list_collections(scope_filter)
        .map_err(|e| e.to_string())
        .map(|collections| {
            collections
                .into_iter()
                .map(|c| CollectionResponse {
                    id: c.id,
                    name: c.name,
                    scope: c.scope,
                    created_at: c.created_at,
                    updated_at: c.updated_at,
                })
                .collect()
        })
}

pub fn rag_delete_collection(store: &RagStore, collection_id: &str) -> Result<(), String> {
    store
        .delete_collection(collection_id)
        .map_err(|e| e.to_string())?;
    let rebuild = bm25::reindex_all(store, None, None);
    store.record_manual_bm25_rebuild(&rebuild);
    rebuild.map_err(|e| e.to_string())?;
    Ok(())
}

pub fn rag_get_collection_stats(
    store: &RagStore,
    collection_id: &str,
) -> Result<StatsResponse, String> {
    let stats = store
        .get_collection_stats(collection_id)
        .map_err(|e| e.to_string())?;
    Ok(StatsResponse {
        doc_count: stats.doc_count,
        chunk_count: stats.chunk_count,
        embedded_chunk_count: stats.embedded_chunk_count,
        last_updated: stats.last_updated,
    })
}

pub fn rag_add_document(
    store: &RagStore,
    request: AddDocumentRequest,
) -> Result<DocumentResponse, String> {
    if request.title.len() > MAX_NAME_LENGTH {
        return Err("Document title too long".to_string());
    }
    if request.content.len() > MAX_CONTENT_SIZE {
        return Err("Document content too large".to_string());
    }
    let doc_id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().timestamp_millis();
    let format = doc_format_from_wire(&request.format)?;
    let mut chunks = chunker::chunk_document(&doc_id, &request.content, &format);
    let hash = content_hash(&request.content);
    if store
        .check_content_hash_exists(&request.collection_id, &hash)
        .map_err(|e| e.to_string())?
    {
        return Err(format!(
            "Duplicate document: identical content already exists in this collection (hash: {})",
            &hash[..8]
        ));
    }
    for chunk in &mut chunks {
        chunk.context_prefix = Some(build_context_prefix(
            &request.title,
            chunk.section_path.as_deref(),
        ));
    }
    let metadata = DocMetadata {
        id: doc_id,
        collection_id: request.collection_id.clone(),
        title: request.title.clone(),
        source_path: request.source_path,
        format,
        content_hash: hash,
        indexed_at: now,
        chunk_count: chunks.len(),
        version: 0,
    };
    store
        .add_document(&metadata, &chunks, Some(&request.content))
        .map_err(|e| e.to_string())?;
    if !chunks.is_empty()
        && let Err(error) = store.queue_bm25_rebuild()
    {
        // Persistence has already committed. Preserve the document result and expose the
        // indexing failure through the observable keyword-index state instead of lying that the
        // import itself failed.
        tracing::warn!(
            "Document imported but BM25 rebuild could not start: {}",
            error
        );
    }
    Ok(document_response(metadata))
}

pub fn rag_remove_document(store: &RagStore, doc_id: &str) -> Result<(), String> {
    store.remove_document(doc_id).map_err(|e| e.to_string())?;
    let rebuild = bm25::reindex_all(store, None, None);
    store.record_manual_bm25_rebuild(&rebuild);
    rebuild.map_err(|e| e.to_string())?;
    Ok(())
}

pub fn rag_reindex_collection(store: &RagStore, _collection_id: &str) -> Result<usize, String> {
    let rebuild = bm25::reindex_all(store, None, None);
    store.record_manual_bm25_rebuild(&rebuild);
    rebuild.map_err(|e| e.to_string())
}

pub fn rag_reindex_collection_with_progress(
    store: &RagStore,
    _collection_id: &str,
    cancel: Option<&AtomicBool>,
    on_progress: Option<&mut dyn FnMut(usize, usize)>,
) -> Result<usize, String> {
    let rebuild = bm25::reindex_all(store, cancel, on_progress);
    store.record_manual_bm25_rebuild(&rebuild);
    rebuild.map_err(|e| e.to_string())
}

pub fn rag_list_documents(
    store: &RagStore,
    collection_id: &str,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<PaginatedDocuments, String> {
    let doc_ids = store
        .get_collection_doc_ids(collection_id)
        .map_err(|e| e.to_string())?;
    let total = doc_ids.len();
    let start = offset.unwrap_or(0).min(total);
    let end = limit.map_or(total, |limit| (start + limit).min(total));
    let mut documents = Vec::new();
    for doc_id in &doc_ids[start..end] {
        if let Some(meta) = store.get_doc_metadata(doc_id).map_err(|e| e.to_string())? {
            documents.push(document_response(meta));
        }
    }
    Ok(PaginatedDocuments { documents, total })
}

pub fn rag_get_pending_embeddings(
    store: &RagStore,
    collection_id: &str,
    space_id: &str,
    limit: Option<usize>,
) -> Result<Vec<PendingEmbeddingResponse>, String> {
    embedding::get_pending_embeddings(store, collection_id, space_id, limit.unwrap_or(50))
        .map_err(|e| e.to_string())
        .map(|pending| {
            pending
                .into_iter()
                .map(|(chunk_id, content)| PendingEmbeddingResponse { chunk_id, content })
                .collect()
        })
}

pub fn rag_store_embeddings(
    store: &RagStore,
    request: StoreEmbeddingsRequest,
) -> Result<usize, String> {
    if request.space_id.trim().is_empty() {
        return Err("Embedding space id must not be empty".to_string());
    }
    let space_id = request.space_id.clone();
    let records: Vec<EmbeddingRecord> = request
        .embeddings
        .into_iter()
        .map(|input| {
            let dimensions = input.vector.len();
            EmbeddingRecord {
                chunk_id: input.chunk_id,
                vector: input.vector,
                space_id: space_id.clone(),
                dimensions,
            }
        })
        .collect();
    if let Some(first) = records.first() {
        let expected_dim = first.dimensions;
        if expected_dim == 0 {
            return Err("Embedding vectors must not be empty".to_string());
        }
        if let Some(bad) = records
            .iter()
            .find(|record| record.dimensions != expected_dim)
        {
            return Err(format!(
                "Dimension mismatch: expected {} but chunk {} has {}",
                expected_dim, bad.chunk_id, bad.dimensions
            ));
        }
    }
    let count = embedding::store_embeddings(store, records).map_err(|e| e.to_string())?;
    queue_hnsw_rebuild(store.clone(), space_id);
    Ok(count)
}

pub fn rag_search(
    store: &RagStore,
    request: SearchRequest,
) -> Result<Vec<SearchResultResponse>, String> {
    if request.query.len() > MAX_QUERY_LENGTH {
        return Err("Search query too long".to_string());
    }
    if let Some(query_vector) = &request.query_vector {
        if query_vector.is_empty() {
            return Err("Query vector must not be empty".to_string());
        }
    }
    let top_k = request.top_k.unwrap_or(5);
    // 有向量但没有空间标识时不能走向量路径：检索方无从判断向量是否可比，
    // 强行比较会得到跨空间的相似度。此时退化为纯关键词检索。
    let mode = match (request.query_vector, request.query_space) {
        (Some(query_vector), Some(query_space)) => {
            search::SearchMode::Hybrid { query_vector, query_space }
        }
        _ => search::SearchMode::KeywordOnly,
    };
    search::search(store, &request.query, &request.collection_ids, mode, top_k)
        .map_err(|e| e.to_string())
        .map(|results| {
            results
                .into_iter()
                .map(|result| SearchResultResponse {
                    chunk_id: result.chunk_id,
                    doc_id: result.doc_id,
                    doc_title: result.doc_title,
                    section_path: result.section_path,
                    content: result.content,
                    score: result.score,
                    source: match result.source {
                        SearchSource::Bm25Only => "bm25",
                        SearchSource::VectorOnly => "vector",
                        SearchSource::Both => "both",
                    }
                    .to_string(),
                })
                .collect()
        })
}

pub fn rag_get_document_content(store: &RagStore, doc_id: &str) -> Result<String, String> {
    store
        .get_raw_content(doc_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No raw content stored for document {doc_id}"))
}

pub fn rag_get_document(
    store: &RagStore,
    doc_id: &str,
) -> Result<DocumentContentResponse, RagError> {
    let (metadata, content, pending_embeddings) = store.get_document_for_editing(doc_id)?;
    Ok(DocumentContentResponse {
        document: document_response(metadata),
        content,
        semantic_index: if pending_embeddings == 0 {
            SemanticIndexState::Ready
        } else {
            SemanticIndexState::Pending {
                chunk_count: pending_embeddings,
            }
        },
    })
}

pub fn rag_save_document(
    store: &RagStore,
    doc_id: &str,
    content: String,
    expected_version: Option<u64>,
) -> Result<DocumentSaveOutcome, RagError> {
    if content.len() > MAX_CONTENT_SIZE {
        return Err(RagError::InvalidInput(
            "Document content too large".to_string(),
        ));
    }
    let metadata = store
        .get_doc_metadata(doc_id)?
        .ok_or_else(|| RagError::DocumentNotFound(doc_id.to_string()))?;
    let now = chrono::Utc::now().timestamp_millis();
    let mut chunks = chunker::chunk_document(doc_id, &content, &metadata.format);
    let hash = content_hash(&content);
    let mut reusable_chunks: std::collections::HashMap<_, Vec<String>> =
        std::collections::HashMap::new();
    for old in store.get_chunks_for_doc(doc_id)? {
        reusable_chunks
            .entry((old.content, old.section_path, old.context_prefix))
            .or_default()
            .push(old.id);
    }
    for chunk in &mut chunks {
        chunk.context_prefix = Some(build_context_prefix(
            &metadata.title,
            chunk.section_path.as_deref(),
        ));
        // Embeddings describe text and its context, not its position in the document.
        if let Some(ids) = reusable_chunks.get_mut(&(
            chunk.content.clone(),
            chunk.section_path.clone(),
            chunk.context_prefix.clone(),
        )) && let Some(id) = ids.pop()
        {
            chunk.id = id;
        }
    }
    let chunk_ids: Vec<_> = chunks.iter().map(|chunk| chunk.id.clone()).collect();
    let pending_count = chunks.len() - store.get_embeddings_for_chunks(&chunk_ids)?.len();
    let updated = store.update_document(doc_id, &content, &chunks, &hash, now, expected_version)?;
    // Document persistence has already committed at this point. The global keyword index is
    // rebuilt by one coalescing owner so autosave bursts do not repeat the same full scan.
    let keyword_index = match store.queue_bm25_rebuild() {
        Ok(()) => KeywordIndexState::Pending,
        Err(error) => KeywordIndexState::Failed {
            message: error.to_string(),
        },
    };
    let semantic_index = if pending_count == 0 {
        SemanticIndexState::Ready
    } else {
        SemanticIndexState::Pending {
            chunk_count: pending_count,
        }
    };
    Ok(DocumentSaveOutcome {
        document: document_response(updated),
        keyword_index,
        semantic_index,
    })
}

pub fn rag_keyword_index_state(store: &RagStore) -> KeywordIndexState {
    match store.bm25_index_status() {
        Ok(Bm25IndexStatus::Ready) => KeywordIndexState::Ready,
        Ok(Bm25IndexStatus::Pending) => KeywordIndexState::Pending,
        Ok(Bm25IndexStatus::Rebuilding) => KeywordIndexState::Rebuilding,
        Ok(Bm25IndexStatus::Failed(message)) => KeywordIndexState::Failed { message },
        Err(error) => KeywordIndexState::Failed {
            message: error.to_string(),
        },
    }
}

pub fn rag_document_semantic_index_state(
    store: &RagStore,
    doc_id: &str,
) -> Result<SemanticIndexState, RagError> {
    let pending = store.get_pending_embedding_count_for_doc(doc_id)?;
    Ok(if pending == 0 {
        SemanticIndexState::Ready
    } else {
        SemanticIndexState::Pending {
            chunk_count: pending,
        }
    })
}

pub fn rag_update_document(
    store: &RagStore,
    doc_id: &str,
    content: String,
    expected_version: Option<u64>,
) -> Result<DocumentResponse, String> {
    rag_save_document(store, doc_id, content, expected_version)
        .map(|outcome| outcome.document)
        .map_err(|error| error.to_string())
}

pub fn rag_create_blank_document(
    store: &RagStore,
    request: CreateBlankDocumentRequest,
) -> Result<DocumentResponse, String> {
    if request.title.len() > MAX_NAME_LENGTH {
        return Err("Document title too long".to_string());
    }
    let doc_id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().timestamp_millis();
    let format = doc_format_from_wire(&request.format)?;
    let metadata = DocMetadata {
        id: doc_id,
        collection_id: request.collection_id,
        title: request.title,
        source_path: None,
        format,
        content_hash: String::new(),
        indexed_at: now,
        chunk_count: 0,
        version: 0,
    };
    store
        .add_document(&metadata, &[], Some(""))
        .map_err(|e| e.to_string())?;
    Ok(document_response(metadata))
}

pub fn rag_copy_document(
    store: &RagStore,
    doc_id: &str,
    collection_id: String,
    title: String,
) -> Result<DocumentResponse, RagError> {
    if title.trim().is_empty() || title.len() > MAX_NAME_LENGTH {
        return Err(RagError::InvalidInput("Invalid note title".into()));
    }
    let (mut metadata, content, _) = store.get_document_for_editing(doc_id)?;
    let content = zeroize::Zeroizing::new(content);
    metadata.id = uuid::Uuid::new_v4().to_string();
    metadata.collection_id = collection_id;
    metadata.title = title;
    metadata.version = 0;
    metadata.indexed_at = chrono::Utc::now().timestamp_millis();
    let mut chunks = chunker::chunk_document(&metadata.id, &content, &metadata.format);
    for chunk in &mut chunks {
        chunk.context_prefix = Some(build_context_prefix(
            &metadata.title,
            chunk.section_path.as_deref(),
        ));
    }
    metadata.chunk_count = chunks.len();
    // One transaction publishes the complete copy; a failed paste cannot leave a blank note.
    store.add_document(&metadata, &chunks, Some(&content))?;
    let _ = store.queue_bm25_rebuild();
    Ok(document_response(metadata))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider_embeddings::{embedding_space_identity, managed_embedding_space_identity};

    fn temp_store(test_name: &str) -> RagStore {
        let directory = std::env::temp_dir().join(format!(
            "oxideterm_rag_facade_{}_{}_{}",
            test_name,
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        RagStore::new(&directory).unwrap()
    }

    #[test]
    fn hnsw_rebuild_coordinator_keeps_the_latest_request_and_releases_when_idle() {
        let coordinator = HnswRebuildCoordinator::default();

        // 第一轮请求自己起线程；运行期间的请求只能覆盖待重建空间，因为索引文件
        // 只能服务一个空间，最后一次入库的空间就是索引应当服务的空间。
        assert!(coordinator.request_or_queue("space-a".to_string()));
        assert!(!coordinator.request_or_queue("space-b".to_string()));

        assert_eq!(coordinator.take_space(), Some("space-b".to_string()));
        // 没有待重建请求时运行权随之释放，下一次请求重新起线程。
        assert_eq!(coordinator.take_space(), None);
        assert!(coordinator.request_or_queue("space-c".to_string()));
    }

    #[test]
    fn search_degrades_to_keyword_retrieval_for_a_foreign_vector_space() {
        let store = temp_store("search_space_guard");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "docs".to_string(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        let document = rag_add_document(
            &store,
            AddDocumentRequest {
                collection_id: collection.id,
                title: "runbook".to_string(),
                content: "restart the gateway service to apply the configuration".to_string(),
                format: "plaintext".to_string(),
                source_path: None,
            },
        )
        .unwrap();
        let chunks = store.get_chunks_for_doc(&document.id).unwrap();
        let chunk_id = chunks[0].id.clone();
        // 维度相同的向量，但来自另一个空间：维度检查无法把它们区分开。
        store
            .store_embeddings_batch(&[EmbeddingRecord {
                chunk_id: chunk_id.clone(),
                vector: vec![1.0, 0.0],
                space_id: "other-space".to_string(),
                dimensions: 2,
            }])
            .unwrap();
        store.wait_for_bm25_rebuild(std::time::Duration::from_secs(5));
        // 查询空间与向量空间不匹配时，向量路径不得参与：检索退化为关键词检索，
        // 结果仍然可用但不会声称命中向量。
        let results = rag_search(
            &store,
            SearchRequest {
                query: "gateway".to_string(),
                collection_ids: Vec::new(),
                query_vector: Some(vec![1.0, 0.0]),
                query_space: Some("test-space".to_string()),
                top_k: Some(5),
            },
        )
        .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].chunk_id, chunk_id);
        assert_eq!(results[0].source, "bm25");

        // 查询空间与向量空间一致时，向量路径参与检索。
        let results = rag_search(
            &store,
            SearchRequest {
                query: "gateway".to_string(),
                collection_ids: Vec::new(),
                query_vector: Some(vec![1.0, 0.0]),
                query_space: Some("other-space".to_string()),
                top_k: Some(5),
            },
        )
        .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].source, "both");
    }

    #[test]
    fn search_without_a_vector_space_ignores_the_query_vector() {
        let store = temp_store("search_missing_space");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "docs".to_string(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        let document = rag_add_document(
            &store,
            AddDocumentRequest {
                collection_id: collection.id,
                title: "runbook".to_string(),
                content: "restart the gateway service to apply the configuration".to_string(),
                format: "plaintext".to_string(),
                source_path: None,
            },
        )
        .unwrap();
        let chunks = store.get_chunks_for_doc(&document.id).unwrap();
        store
            .store_embeddings_batch(&[EmbeddingRecord {
                chunk_id: chunks[0].id.clone(),
                vector: vec![1.0, 0.0],
                space_id: "some-space".to_string(),
                dimensions: 2,
            }])
            .unwrap();
        store.wait_for_bm25_rebuild(std::time::Duration::from_secs(5));

        // 没有空间标识就无从判断向量可比性，只能放弃向量路径。
        let results = rag_search(
            &store,
            SearchRequest {
                query: "gateway".to_string(),
                collection_ids: Vec::new(),
                query_vector: Some(vec![1.0, 0.0]),
                query_space: None,
                top_k: Some(5),
            },
        )
        .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].source, "bm25");
    }

    /// 入库空间与查询空间必须一致：索引期写入的空间与查询期声明的空间不同时，
    /// 向量路径不得参与，否则跨空间的余弦相似度没有意义。
    ///
    /// 覆盖自建与云托管两条路径：两者构造空间标识的方式不同，但合同一致。
    #[test]
    fn embeddings_are_recomputed_when_the_target_space_changes() {
        let store = temp_store("space_reindex");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "docs".to_string(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        let document = rag_add_document(
            &store,
            AddDocumentRequest {
                collection_id: collection.id.clone(),
                title: "runbook".to_string(),
                content: "restart the gateway service to apply the configuration".to_string(),
                format: "plaintext".to_string(),
                source_path: None,
            },
        )
        .unwrap();
        let chunk_id = store.get_chunks_for_doc(&document.id).unwrap()[0].id.clone();

        // 自建路径：空间标识由 provider 与模型共同决定。
        let self_hosted_space = embedding_space_identity("openai-compatible", "text-embedding-3-small");
        // 云托管路径：空间标识由托管后端与模型共同决定。
        let managed_space = managed_embedding_space_identity("text-embedding-3-small");

        // 用自建空间入库。
        let stored = rag_store_embeddings(
            &store,
            StoreEmbeddingsRequest {
                embeddings: vec![EmbeddingInputRequest {
                    chunk_id: chunk_id.clone(),
                    vector: vec![1.0, 0.0],
                }],
                space_id: self_hosted_space.clone(),
            },
        )
        .unwrap();
        assert_eq!(stored, 1);

        // 目标空间仍是自建空间时，块已有向量，不该重复入库。
        let pending = rag_get_pending_embeddings(&store, &collection.id, &self_hosted_space, None)
            .unwrap();
        assert!(pending.is_empty(), "同一空间的向量不应被判定为待处理");

        // 换成云托管空间：旧向量属于另一个空间，必须重算。
        let pending = rag_get_pending_embeddings(&store, &collection.id, &managed_space, None).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].chunk_id, chunk_id);

        // 云托管空间入库后，该空间不再有待处理块。
        rag_store_embeddings(
            &store,
            StoreEmbeddingsRequest {
                embeddings: vec![EmbeddingInputRequest {
                    chunk_id,
                    vector: vec![1.0, 0.0],
                }],
                space_id: managed_space.clone(),
            },
        )
        .unwrap();
        let pending = rag_get_pending_embeddings(&store, &collection.id, &managed_space, None).unwrap();
        assert!(pending.is_empty(), "目标空间的向量不应被判定为待处理");

        // 查询期声明的空间与入库空间不同时，只能命中关键词检索。
        let results = rag_search(
            &store,
            SearchRequest {
                query: "gateway".to_string(),
                collection_ids: Vec::new(),
                query_vector: Some(vec![1.0, 0.0]),
                query_space: Some(self_hosted_space),
                top_k: Some(5),
            },
        )
        .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].source, "bm25");

        // 查询期声明的空间与入库空间一致时，向量路径参与检索。
        let results = rag_search(
            &store,
            SearchRequest {
                query: "gateway".to_string(),
                collection_ids: Vec::new(),
                query_vector: Some(vec![1.0, 0.0]),
                query_space: Some(managed_space),
                top_k: Some(5),
            },
        )
        .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].source, "both");
    }

    #[test]
    fn typed_document_save_reports_persistence_and_index_states() {
        let store = temp_store("typed_save_outcome");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "docs".to_string(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        let document = rag_create_blank_document(
            &store,
            CreateBlankDocumentRequest {
                collection_id: collection.id.clone(),
                title: "guide".to_string(),
                format: "markdown".to_string(),
            },
        )
        .unwrap();
        let listed = rag_list_documents(&store, &collection.id, None, None).unwrap();
        assert_eq!(listed.documents, vec![document.clone()]);
        assert_eq!(rag_get_document(&store, &document.id).unwrap().content, "");

        let outcome = rag_save_document(
            &store,
            &document.id,
            "# Updated guide\n\nSearchable content.".to_string(),
            Some(document.version),
        )
        .unwrap();

        assert_eq!(outcome.document.version, 1);
        assert_eq!(outcome.keyword_index, KeywordIndexState::Pending);
        assert_eq!(
            store.wait_for_bm25_rebuild(std::time::Duration::from_secs(5)),
            Bm25IndexStatus::Ready
        );
        assert_eq!(rag_keyword_index_state(&store), KeywordIndexState::Ready);
        assert!(matches!(
            outcome.semantic_index,
            SemanticIndexState::Pending { chunk_count } if chunk_count > 0
        ));
        assert_eq!(
            rag_document_semantic_index_state(&store, &document.id).unwrap(),
            outcome.semantic_index
        );
        let loaded = rag_get_document(&store, &document.id).unwrap();
        assert_eq!(loaded.document.version, 1);
        assert_eq!(loaded.content, "# Updated guide\n\nSearchable content.");
        assert_eq!(loaded.semantic_index, outcome.semantic_index);

        let pending = rag_get_pending_embeddings(
            &store,
            &loaded.document.collection_id,
            "test-space",
            None,
        )
        .unwrap();
        let embeddings = pending
            .into_iter()
            .map(|chunk| EmbeddingRecord {
                chunk_id: chunk.chunk_id,
                vector: vec![1.0, 0.0],
                space_id: "test-space".to_string(),
                dimensions: 2,
            })
            .collect::<Vec<_>>();
        store.store_embeddings_batch(&embeddings).unwrap();
        assert_eq!(
            rag_get_document(&store, &document.id)
                .unwrap()
                .semantic_index,
            SemanticIndexState::Ready
        );
        assert_eq!(
            rag_document_semantic_index_state(&store, &document.id).unwrap(),
            SemanticIndexState::Ready
        );
    }

    #[test]
    fn note_edits_reuse_unchanged_vectors_and_allow_duplicate_text() {
        let store = temp_store("note_vector_reuse");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "Notes".into(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        let target = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "Archive".into(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        let source = "# First\n\nBefore.\n\n# Stable\n\nKeep this paragraph.";
        let doc = rag_add_document(
            &store,
            AddDocumentRequest {
                collection_id: collection.id.clone(),
                title: "Runbook".into(),
                content: source.into(),
                format: "markdown".into(),
                source_path: None,
            },
        )
        .unwrap();
        let chunks = store.get_chunks_for_doc(&doc.id).unwrap();
        let stable = chunks
            .iter()
            .find(|chunk| chunk.section_path.as_deref() == Some("Stable"))
            .unwrap();
        let first = chunks
            .iter()
            .find(|chunk| chunk.section_path.as_deref() == Some("First"))
            .unwrap();
        store
            .store_embeddings_batch(&[EmbeddingRecord {
                chunk_id: stable.id.clone(),
                vector: vec![1.0, 0.0],
                space_id: "fixture".into(),
                dimensions: 2,
            }])
            .unwrap();
        let duplicate = rag_create_blank_document(
            &store,
            CreateBlankDocumentRequest {
                collection_id: collection.id.clone(),
                title: "Copy".into(),
                format: "markdown".into(),
            },
        )
        .unwrap();
        rag_save_document(&store, &duplicate.id, source.into(), Some(0)).unwrap();
        assert_eq!(
            rag_get_document_content(&store, &duplicate.id).unwrap(),
            source
        );
        let changed = source.replace("Before.", "After editing.");
        let saved = rag_save_document(&store, &doc.id, changed.clone(), Some(doc.version)).unwrap();
        let updated_chunks = store.get_chunks_for_doc(&doc.id).unwrap();
        assert_eq!(
            updated_chunks
                .iter()
                .find(|chunk| chunk.section_path.as_deref() == Some("Stable"))
                .unwrap()
                .id,
            stable.id
        );
        assert!(updated_chunks.iter().all(|chunk| chunk.id != first.id));
        assert_eq!(
            store
                .get_embeddings_for_chunks(std::slice::from_ref(&stable.id))
                .unwrap()[0]
                .vector,
            vec![1.0, 0.0]
        );
        assert_eq!(
            saved.semantic_index,
            SemanticIndexState::Pending { chunk_count: 1 }
        );
        let moved = store
            .edit_document_metadata(&doc.id, None, Some(&target.id), saved.document.version)
            .unwrap();
        assert_eq!(
            rag_list_documents(&store, &collection.id, None, None)
                .unwrap()
                .documents
                .iter()
                .map(|doc| doc.id.as_str())
                .collect::<Vec<_>>(),
            [duplicate.id.as_str()]
        );
        assert_eq!(
            rag_list_documents(&store, &target.id, None, None)
                .unwrap()
                .documents
                .iter()
                .map(|doc| doc.id.as_str())
                .collect::<Vec<_>>(),
            [doc.id.as_str()]
        );
        let renamed = store
            .edit_document_metadata(&doc.id, Some("Renamed"), None, moved.version)
            .unwrap();
        assert_eq!(renamed.title, "Renamed");
        assert_eq!(rag_get_document_content(&store, &doc.id).unwrap(), changed);
        assert!(matches!(
            store.edit_document_metadata(&doc.id, Some("Stale"), None, moved.version),
            Err(RagError::VersionConflict { .. })
        ));
    }

    #[test]
    fn blank_document_creation_rejects_a_deleted_parent_collection() {
        let store = temp_store("blank_document_deleted_parent");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "docs".to_string(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        rag_delete_collection(&store, &collection.id).unwrap();

        let result = rag_create_blank_document(
            &store,
            CreateBlankDocumentRequest {
                collection_id: collection.id.clone(),
                title: "guide".to_string(),
                format: "markdown".to_string(),
            },
        );

        assert!(result.is_err());
        assert!(
            store
                .get_collection_doc_ids(&collection.id)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn imported_document_enters_the_coalesced_keyword_index() {
        let store = temp_store("imported_document_keyword_index");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "docs".to_string(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();

        let document = rag_add_document(
            &store,
            AddDocumentRequest {
                collection_id: collection.id.clone(),
                title: "Imported guide".to_string(),
                content: "importeduniqueterm".to_string(),
                format: "markdown".to_string(),
                source_path: Some("/docs/imported.md".to_string()),
            },
        )
        .unwrap();

        assert_eq!(document.version, 0);
        assert_eq!(
            store.wait_for_bm25_rebuild(std::time::Duration::from_secs(5)),
            Bm25IndexStatus::Ready
        );
        assert!(
            !bm25::search_bm25(&store, "importeduniqueterm", &[collection.id], 10)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn cancelled_manual_rebuild_keeps_the_observable_index_state() {
        let store = temp_store("cancelled_manual_rebuild_status");

        store.record_manual_bm25_rebuild(&Err(RagError::Cancelled));

        assert!(matches!(
            store.bm25_index_status().unwrap(),
            Bm25IndexStatus::Ready
        ));
    }

    #[test]
    fn queued_keyword_rebuild_publishes_the_latest_saved_version() {
        let store = temp_store("coalesced_keyword_rebuild");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "docs".to_string(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        let document = rag_create_blank_document(
            &store,
            CreateBlankDocumentRequest {
                collection_id: collection.id.clone(),
                title: "guide".to_string(),
                format: "markdown".to_string(),
            },
        )
        .unwrap();

        let first = rag_save_document(
            &store,
            &document.id,
            "firstuniqueterm".to_string(),
            Some(document.version),
        )
        .unwrap();
        let second = rag_save_document(
            &store,
            &document.id,
            "seconduniqueterm".to_string(),
            Some(first.document.version),
        )
        .unwrap();

        assert_eq!(second.keyword_index, KeywordIndexState::Pending);
        assert_eq!(
            store.wait_for_bm25_rebuild(std::time::Duration::from_secs(5)),
            Bm25IndexStatus::Ready
        );
        let collection_ids = vec![collection.id];
        assert!(
            bm25::search_bm25(&store, "firstuniqueterm", &collection_ids, 10)
                .unwrap()
                .is_empty()
        );
        assert!(
            !bm25::search_bm25(&store, "seconduniqueterm", &collection_ids, 10)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn later_keyword_failure_does_not_undo_a_committed_document() {
        let store = temp_store("committed_document_index_failure");
        let collection = rag_create_collection(
            &store,
            CreateCollectionRequest {
                name: "docs".to_string(),
                scope: DocScopeRequest::Global,
            },
        )
        .unwrap();
        let document = rag_create_blank_document(
            &store,
            CreateBlankDocumentRequest {
                collection_id: collection.id,
                title: "guide".to_string(),
                format: "markdown".to_string(),
            },
        )
        .unwrap();
        store.fail_next_bm25_rebuild();

        let outcome = rag_save_document(
            &store,
            &document.id,
            "durable content".to_string(),
            Some(document.version),
        )
        .unwrap();

        assert_eq!(outcome.document.version, 1);
        assert!(matches!(
            store.wait_for_bm25_rebuild(std::time::Duration::from_secs(5)),
            Bm25IndexStatus::Failed(_)
        ));
        let loaded = rag_get_document(&store, &document.id).unwrap();
        assert_eq!(loaded.document.version, 1);
        assert_eq!(loaded.content, "durable content");
        let data_dir = store.data_dir().to_path_buf();
        drop(store);

        let reopened = RagStore::new(&data_dir).unwrap();
        assert_eq!(
            reopened.wait_for_bm25_rebuild(std::time::Duration::from_secs(5)),
            Bm25IndexStatus::Ready
        );
        assert_eq!(
            rag_get_document(&reopened, &document.id).unwrap().content,
            "durable content"
        );
    }
}
