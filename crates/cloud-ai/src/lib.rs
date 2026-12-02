mod catalog;
mod client;
mod config;
mod error;
mod managed_embedding;
#[cfg(test)]
mod tests;

pub use catalog::{
    BackendModelCatalog, BackendModelEntry, BackendPlatformGroup, BackendProtocol, CloudAiError,
    CloudProviderGroup, MANAGED_PROVIDER_PREFIX, backend_error_code, backend_error_label,
    managed_provider_dimension, platform_provider_type,
};
pub use client::{build_managed_client, fetch_backend_catalog, fetch_backend_embedding_catalog};
pub use config::{
    is_managed_config, managed_base_url, managed_chat_root, managed_embedding_models_root,
    managed_embedding_root, resolve_backend_model_id, select_backend_model,
    stream_managed_completion,
};
pub use error::{
    GATEWAY_ERROR_FALLBACK_LABEL, GATEWAY_ERROR_PREFIX, backend_error_code_from_body,
    classify_backend_error, gateway_error_code, gateway_error_label, is_balance_insufficient,
    is_gateway_error, is_not_logged_in,
};
pub use managed_embedding::ManagedEmbeddingRuntime;
