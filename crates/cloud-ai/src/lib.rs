mod catalog;
mod client;
mod config;
#[cfg(test)]
mod tests;

pub use catalog::{BackendModelCatalog, BackendModelEntry, BackendProtocol};
pub use client::build_managed_client;
pub use config::{
    is_managed_config, resolve_backend_model_id, select_backend_model, stream_managed_completion,
};
