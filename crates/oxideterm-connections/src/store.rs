use std::{
    collections::{HashMap, HashSet},
    fmt, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use chrono::{DateTime, Duration, Utc};
use oxideterm_atomic_file::{durable_remove, durable_write_with_before_replace};
use oxideterm_remote_desktop_model::{RemoteDesktopProtocol, RemoteDesktopSessionOptions};
use russh::keys::{PrivateKey, PublicKeyBase64};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const MANAGED_SSH_KEYCHAIN_SERVICE: &str = "com.taim.managed-ssh-keys";
const PRIVILEGE_CREDENTIAL_KEYCHAIN_SERVICE: &str = "com.taim.privilege-credentials";

// Store internals remain included at the crate-root store module so saved
// connection serialization and keychain helper visibility stay unchanged.
include!("store/types.rs");
include!("store/encrypted_config.rs");
include!("store/connection_store.rs");
include!("store/helpers.rs");
include!("store/sync.rs");
include!("store/ftp.rs");
include!("store/local_terminal.rs");
include!("store/plugin.rs");
include!("store/resolved_sync.rs");
include!("store/managed_sync.rs");
include!("store/privilege_sync.rs");
#[cfg(test)]
include!("store/tests.rs");

mod credential_sync;
mod saved_identity;
pub use saved_identity::SavedSshIdentity;
mod totp;
mod write_coordination;
pub use credential_sync::{
    CLEARED_PROFILE_CREDENTIAL_KIND, CredentialOwner, CredentialSlot, CredentialSyncSelection,
    CredentialTarget, PROFILE_CREDENTIAL_KIND, PreparedProfileCredentials,
    ProfileCredentialRestoreSummary, is_profile_credential,
};
pub use totp::{TotpBinding, TotpResolver};

mod backend_vault;
mod managed_key;
mod migration;
mod vault_codec;
mod vault_credentials;
mod vault_partition;
#[cfg(test)]
mod vault_partition_tests;
#[cfg(test)]
mod vault_profile_tests;
mod vault_payload;
mod vault_persistence;
mod vault_record;
pub mod vault_sync;

pub use backend_vault::{RawVaultRecord, VaultBackend};
pub use managed_key::ManagedKeyReader;
pub use migration::{MigrationOutcome, migrate_to_vault};
pub use vault_credentials::CredentialPlacement;
pub use vault_record::{
    VAULT_RECORD_ID_MAX_LEN, VaultRecordEntry, VaultRecordFile, VaultRecordKind,
    VaultRecordPayload, VaultRecordSet, VaultTombstone, vault_record_id,
};
pub use vault_sync::{
    RemoteVaultRecord, VaultSyncPlan, VaultUpload, kind_of, plan_pull, plan_upload,
};
