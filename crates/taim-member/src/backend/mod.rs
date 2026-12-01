//! Network adapters that talk to the yudao-java backend.

pub mod account;
pub mod apple_oauth;
pub mod balance;
pub mod notification;
pub mod refresh;
pub mod renewal;
pub mod session;
pub mod subscription;

pub use account::{AccountInfoPayload, fetch_account_info};
pub use apple_oauth::IssuedSession;
pub use balance::{
    BalanceAccountPayload, BalanceGrantPayload, BalancePagePayload, BalanceTransactionPayload,
    fetch_balance, fetch_balance_grants, fetch_balance_transactions, spawn_balance_fetch,
    spawn_balance_grants_fetch,
};
pub use notification::{
    HandshakeOutcome, HeartbeatMonitor, NotificationCancellation, NotificationChannel,
    NotificationEvent, VaultChanged, classify_handshake, parse_vault_version,
};
pub use refresh::{RefreshFailure, RefreshedSession, refresh_access_token};
pub use renewal::{
    RENEWAL_LEAD, SessionRenewal, current_session_needs_renewal, ensure_session_valid,
    install_session_renewal, installed_renewal, session_needs_renewal,
    spawn_session_renewal_task,
};
pub use session::AccountSession;
pub use subscription::{
    SubscriptionStatusPayload, fetch_subscription_status, spawn_subscription_status_fetch,
};