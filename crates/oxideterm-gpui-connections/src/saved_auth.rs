// Copyright (C) 2026 AnalyseDeCircuit
// SPDX-License-Identifier: GPL-3.0-only

use oxideterm_connections::{
    ConnectionCredentialSlot, ConnectionStore, SavedAuth, SavedConnection,
};
use oxideterm_ssh::{AuthMethod, NodeId, NodeOrigin, SshConfig, SshPasswordPrompt};

impl crate::entity::ConnectionFlowEntity {
    pub fn reveal_saved_password(&mut self, store: &ConnectionStore, cx: &mut gpui::Context<Self>) {
        let Some(id) = self
            .form
            .form
            .as_ref()
            .and_then(|form| form.saved_password_keychain_id.clone())
        else {
            return;
        };
        let store = store.clone();
        let executor = cx.background_executor().clone();
        self.start_password_load(
            async move {
                // Native credential access can block on the protected store.
                executor
                    .spawn(async move {
                        store
                            .get_saved_auth_password_optional(&SavedAuth::Password {
                                empty_password: false,
                                keychain_id: Some(id),
                                plaintext_password: None,
                            })
                            .map_err(|error| SavedPasswordLoadError::from_store_error(&error))?
                            .ok_or(SavedPasswordLoadError::NotFound)
                    })
                    .await
            },
            cx,
        );
    }
}

/// 认证成功时把待保存凭据移交给共享 worker 结果队列，由宿主持久化。
pub fn saved_password_authenticated_callback(
    target: SavedPasswordTarget,
    tx: oxideterm_workspace::delivery::ActiveDeliverySender<
        crate::launch::SshConnectionWorkerResult,
    >,
) -> Box<dyn FnOnce(zeroize::Zeroizing<String>) + Send> {
    Box::new(move |password| {
        // 认证成功时把唯一待保存的凭据所有权交给共享 worker 结果队列，由宿主持久化。
        let _ = tx.send(crate::launch::SshConnectionWorkerResult::PasswordAuthenticated {
            target,
            password,
        });
    })
}

/// 由 `SshPasswordPrompt` 构造已保存连接的密码保存目标与认证成功回调；
/// 仅当提示端点与已保存记录一致时才启用保存，桌面与 iOS 共用同一判定。
pub fn password_prompt_save_target(
    node_id: Option<NodeId>,
    prompt: &SshPasswordPrompt,
    node_origin: impl Fn(&NodeId) -> Option<(oxideterm_ssh::NodeMetadataSnapshot, Option<String>)>,
    store: &ConnectionStore,
    tx: oxideterm_workspace::delivery::ActiveDeliverySender<
        crate::launch::SshConnectionWorkerResult,
    >,
) -> Option<Box<dyn FnOnce(zeroize::Zeroizing<String>) + Send>> {
    let target = node_id.and_then(|node_id| {
        let (node, saved_id) = node_origin(&node_id)?;
        if node.host != prompt.host
            || node.port != prompt.port
            || node.username != prompt.username
        {
            return None;
        }
        let connection = store.get(&saved_id?)?;
        saved_password_target(connection, node_id, &node.origin, prompt.clone())
    })?;
    Some(saved_password_authenticated_callback(target, tx))
}

/// 保存认证成功后的密码；成功后同步刷新待确认的认证 consent 并更新节点内存态凭据。
pub fn persist_authenticated_prompt_password(
    store: &mut ConnectionStore,
    router: &oxideterm_ssh::NodeRouter,
    target: &SavedPasswordTarget,
    password: zeroize::Zeroizing<String>,
    pending_auth_save_targets: &mut [SavedAuthSaveTarget],
) -> bool {
    let secret = oxideterm_connections::SecretString::from(password);
    if !target.persist(store, &secret) {
        // Storage errors can contain protected-store paths; only a fixed message reaches diagnostics.
        tracing::warn!("Unable to save authenticated SSH prompt password");
        return false;
    }
    if let Some(connection) = store.get(&target.connection_id) {
        for pending in pending_auth_save_targets.iter_mut() {
            pending.refresh_after_password_save(target, connection);
        }
    }
    if let Some(mut node) = router.node_runtime_snapshot(&target.node_id.clone())
        && node.config.host == target.prompt.host
        && node.config.port == target.prompt.port
        && node.config.username == target.prompt.username
    {
        // Reconnect and additional terminals read the node-owned credential, not the old prompt policy.
        let auth = match &mut node.config.auth {
            oxideterm_ssh::AuthMethod::KerberosPreferred { fallback, .. } => fallback.as_mut(),
            auth => auth,
        };
        if matches!(auth, oxideterm_ssh::AuthMethod::Password { prompt: true, .. }) {
            *auth = oxideterm_ssh::AuthMethod::password_secret(secret.into_zeroizing());
            router.upsert_node_with_origin(target.node_id.clone(), node.config, node.origin);
        }
    }
    true
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SavedAuthSaveTarget {
    connection_id: String,
    host: String,
    port: u16,
    username: String,
    updated_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl SavedAuthSaveTarget {
    pub fn persist_confirmed_auth(
        pending: &mut Option<Self>,
        store: &mut ConnectionStore,
        config: SshConfig,
        current_connection_id: Option<&str>,
        authenticated_connection_id: &str,
        configured_credentials_confirmed: bool,
    ) -> Option<bool> {
        let id = pending.as_ref()?.connection_id.clone();
        let identity = store.saved_ssh_identity(&id)?;
        let auth = Self::take_confirmed_auth(
            pending,
            store.get(&id)?,
            config,
            current_connection_id,
            authenticated_connection_id,
            configured_credentials_confirmed,
        )?;
        // Only the configured credentials confirmed by this session may reach storage.
        let mut draft = crate::conversion::form_from_runtime_config(
            SshConfig {
                auth,
                ..Default::default()
            },
            None,
            String::new(),
        );
        draft.save_password = true;
        let auth = oxideterm_connections::saved_auth_from_draft(
            crate::configuration::auth_draft_from_form(&mut draft, true),
        );
        Some(matches!(
            store.with_confirmed_ssh_identity(&id, identity, |store| store
                .set_connection_auth(&id, auth)),
            Ok(true)
        ))
    }

    pub fn new(connection: &SavedConnection) -> Self {
        Self {
            connection_id: connection.id.clone(),
            host: connection.host.clone(),
            port: connection.port,
            username: connection.username.clone(),
            updated_at: connection.updated_at,
        }
    }

    pub fn is_current(&self, connection: &SavedConnection) -> bool {
        self.connection_id == connection.id
            && self.host == connection.host
            && self.port == connection.port
            && self.username == connection.username
            && self.updated_at == connection.updated_at
    }

    pub fn take_confirmed_auth(
        pending: &mut Option<Self>,
        connection: &SavedConnection,
        config: SshConfig,
        current_connection_id: Option<&str>,
        authenticated_connection_id: &str,
        configured_credentials_confirmed: bool,
    ) -> Option<AuthMethod> {
        // Replacement attempts retire the old physical connection. Check its receipt
        // before consuming consent, including after the current transport finishes.
        if current_connection_id != Some(authenticated_connection_id) {
            return None;
        }
        let target = pending.take()?;
        if !configured_credentials_confirmed
            || !target.is_current(connection)
            || config.host != target.host
            || config.port != target.port
            || config.username != target.username
        {
            return None;
        }
        Some(config.auth)
    }

    pub fn connection_id(&self) -> &str {
        &self.connection_id
    }

    pub fn refresh_after_password_save(
        &mut self,
        saved: &SavedPasswordTarget,
        connection: &SavedConnection,
    ) {
        // A verified write to a jump slot changes the record revision, not the
        // primary authentication the user consented to save. Never revive stale consent.
        if matches!(saved.slot, ConnectionCredentialSlot::ProxyHop { .. })
            && self.connection_id == saved.connection_id
            && self.connection_id == connection.id
            && self.updated_at == saved.updated_at
            && self.host == connection.host
            && self.port == connection.port
            && self.username == connection.username
        {
            self.updated_at = connection.updated_at;
        }
    }
}

pub use crate::form_state::SavedPasswordLoadError;

impl SavedPasswordLoadError {
    /// 便携密钥库的错误类型只存在于 `portable-runtime` 能力内，因此映射分支也随能力收口。
    #[cfg(feature = "portable-runtime")]
    pub fn from_store_error(error: &anyhow::Error) -> Self {
        use oxideterm_portable_runtime::keystore::PortableKeystoreError;
        match error.downcast_ref::<PortableKeystoreError>() {
            Some(PortableKeystoreError::Locked) => Self::Locked,
            Some(PortableKeystoreError::Missing | PortableKeystoreError::NotFound(_)) => {
                Self::NotFound
            }
            _ => Self::Unavailable,
        }
    }

    #[cfg(not(feature = "portable-runtime"))]
    pub fn from_store_error(_error: &anyhow::Error) -> Self {
        Self::Unavailable
    }
}

// Consent is tied to one saved record and slot, never inferred from an endpoint search.
pub struct SavedPasswordTarget {
    pub node_id: NodeId,
    pub connection_id: String,
    pub slot: ConnectionCredentialSlot,
    pub prompt: SshPasswordPrompt,
    updated_at: Option<chrono::DateTime<chrono::Utc>>,
}

pub fn saved_password_target(
    connection: &SavedConnection,
    node_id: NodeId,
    origin: &NodeOrigin,
    prompt: SshPasswordPrompt,
) -> Option<SavedPasswordTarget> {
    let slot = match origin {
        NodeOrigin::ManualPreset { hop_index, .. }
            if (*hop_index as usize) < connection.proxy_chain.len() =>
        {
            ConnectionCredentialSlot::ProxyHop {
                index: *hop_index as usize,
            }
        }
        NodeOrigin::ManualPreset { hop_index, .. }
            if (*hop_index as usize) != connection.proxy_chain.len() =>
        {
            return None;
        }
        _ => ConnectionCredentialSlot::Primary,
    };
    let target = SavedPasswordTarget {
        node_id,
        connection_id: connection.id.clone(),
        slot,
        prompt,
        updated_at: connection.updated_at,
    };
    target.is_current(connection).then_some(target)
}

impl SavedPasswordTarget {
    pub fn persist(
        &self,
        store: &mut ConnectionStore,
        secret: &oxideterm_connections::SecretString,
    ) -> bool {
        let Some(identity) = store.saved_ssh_identity(&self.connection_id) else {
            return false;
        };
        store
            .get(&self.connection_id)
            .is_some_and(|connection| self.is_current(connection))
            && matches!(
                store.with_confirmed_ssh_identity(&self.connection_id, identity, |store| store
                    .store_connection_credential(&self.connection_id, self.slot, secret)),
                Ok(true)
            )
    }

    pub fn is_current(&self, connection: &SavedConnection) -> bool {
        if connection.id != self.connection_id || connection.updated_at != self.updated_at {
            return false;
        }
        let (host, port, username, auth) = match self.slot {
            ConnectionCredentialSlot::Primary => (
                &connection.host,
                connection.port,
                &connection.username,
                &connection.auth,
            ),
            ConnectionCredentialSlot::ProxyHop { index } => {
                let Some(hop) = connection.proxy_chain.get(index) else {
                    return false;
                };
                (&hop.host, hop.port, &hop.username, &hop.auth)
            }
            ConnectionCredentialSlot::UpstreamProxy => return false,
        };
        host == &self.prompt.host
            && port == self.prompt.port
            && username == &self.prompt.username
            && matches!(auth.conventional_fallback(), SavedAuth::Password { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved_password_connection() -> SavedConnection {
        serde_json::from_value(serde_json::json!({
            "id": "saved-a", "name": "Saved", "host": "target.test", "username": "user",
            "auth": {"type": "password"}, "created_at": "2026-09-30T00:00:00Z",
            "proxy_chain": [{"host": "jump.test", "username": "jump-user", "auth": {"type": "password"}}]
        })).unwrap()
    }

    #[test]
    fn stale_authentication_receipt_cannot_consume_replacement_consent() {
        use oxideterm_ssh::{
            ConnectionConsumer, ConnectionPoolConfig, NodeRouter, SshConfig, SshConnectionRegistry,
        };
        let connection = saved_password_connection();
        let registry = SshConnectionRegistry::new(ConnectionPoolConfig::default());
        let router = NodeRouter::new(registry.clone());
        let node_id = NodeId::new("reused-node");
        let config = SshConfig::password("target.test", 22, "user", "new-fixture-password");
        let handle = registry.acquire(
            config.clone(),
            ConnectionConsumer::NodeRouter(node_id.0.clone()),
        );
        router.upsert_node(node_id.clone(), config);
        router
            .bind_connection(&node_id, handle.connection_id())
            .unwrap();
        let mut pending = Some(SavedAuthSaveTarget::new(&connection));

        for confirmed in [true, false] {
            let snapshot = router.node_runtime_snapshot(&node_id).unwrap();
            assert_eq!(
                SavedAuthSaveTarget::take_confirmed_auth(
                    &mut pending,
                    &connection,
                    snapshot.config,
                    snapshot.connection_id.as_deref(),
                    "retired-connection",
                    confirmed,
                ),
                None
            );
            assert!(pending.as_ref().unwrap().is_current(&connection));
        }
        let snapshot = router.node_runtime_snapshot(&node_id).unwrap();
        assert_eq!(
            SavedAuthSaveTarget::take_confirmed_auth(
                &mut pending,
                &connection,
                snapshot.config,
                snapshot.connection_id.as_deref(),
                handle.connection_id(),
                true,
            ),
            Some(AuthMethod::password("new-fixture-password"))
        );
        assert!(pending.is_none());
    }

    #[test]
    fn saving_a_jump_password_preserves_only_unchanged_primary_consent() {
        let mut connection = saved_password_connection();
        let mut pending = SavedAuthSaveTarget::new(&connection);
        let mut stale = pending.clone();
        stale.updated_at = Some(
            chrono::DateTime::parse_from_rfc3339("2026-09-29T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        );
        let target = saved_password_target(
            &connection,
            NodeId::new("jump"),
            &NodeOrigin::ManualPreset {
                saved_connection_id: connection.id.clone(),
                hop_index: 0,
                is_target: false,
            },
            SshPasswordPrompt {
                host: "jump.test".into(),
                port: 22,
                username: "jump-user".into(),
            },
        )
        .unwrap();
        // A successful protected-slot write changes the record revision without changing primary auth.
        connection.proxy_chain[0].auth = SavedAuth::Password {
            empty_password: false,
            keychain_id: Some("fixture-protected-reference".into()),
            plaintext_password: None,
        };
        connection.updated_at = Some(chrono::Utc::now());
        pending.refresh_after_password_save(&target, &connection);
        stale.refresh_after_password_save(&target, &connection);
        assert!(pending.is_current(&connection));
        assert!(!stale.is_current(&connection));

        connection.updated_at = Some(chrono::Utc::now() + chrono::Duration::seconds(1));
        assert!(
            !pending.is_current(&connection),
            "later user edits must still invalidate consent"
        );
    }

    #[test]
    fn password_prompt_target_keeps_saved_identity_and_jump_slot_and_rejects_stale_records() {
        let mut connection = saved_password_connection();
        connection.auth = SavedAuth::KerberosPreferred {
            server_identity: None,
            delegate_credentials: false,
            fallback: Box::new(connection.auth),
        };
        let node = NodeId::new("node-a");
        for (hop_index, host, username, expected_slot) in [
            (
                0,
                "jump.test",
                "jump-user",
                ConnectionCredentialSlot::ProxyHop { index: 0 },
            ),
            (1, "target.test", "user", ConnectionCredentialSlot::Primary),
        ] {
            let origin = NodeOrigin::ManualPreset {
                saved_connection_id: "saved-a".into(),
                hop_index,
                is_target: hop_index == 1,
            };
            let prompt = SshPasswordPrompt {
                host: host.into(),
                port: 22,
                username: username.into(),
            };
            let target =
                saved_password_target(&connection, node.clone(), &origin, prompt.clone()).unwrap();
            assert_eq!(
                (&target.connection_id, target.slot),
                (&"saved-a".to_string(), expected_slot)
            );
            let mut other = connection.clone();
            other.id = "saved-b".into();
            assert!(!target.is_current(&other));
            other = connection.clone();
            other.updated_at = Some(chrono::Utc::now());
            assert!(!target.is_current(&other));
            let mut wrong_endpoint = prompt;
            wrong_endpoint.port = 2222;
            assert!(
                saved_password_target(&connection, node.clone(), &origin, wrong_endpoint).is_none()
            );
        }
        connection.auth = SavedAuth::KeyboardInteractive;
        assert!(
            saved_password_target(
                &connection,
                node,
                &NodeOrigin::Restored {
                    saved_connection_id: "saved-a".into()
                },
                SshPasswordPrompt {
                    host: "target.test".into(),
                    port: 22,
                    username: "user".into()
                },
            )
            .is_none()
        );
    }
}
