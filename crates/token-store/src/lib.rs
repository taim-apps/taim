//! 基于平台钥匙串的进程级 bearer token 存储。
//!
//! 独占 bearer token 的内存状态与钥匙串 I/O。不涉及 HTTP，也不依赖
//! `handle-api-client` / `taim-member`。

use std::sync::Arc;
use std::sync::LazyLock;

use arc_swap::ArcSwap;
use chrono::{DateTime, Utc};
use oxideterm_secret_store::NativeSecretStore;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

/// 改名会使所有已存会话对现有用户全部失效、被迫重新授权，因此它们属于部署
/// 合同。`pub(crate)` 让集成测试仍可访问，同时不扩大公开 API。
pub(crate) const KEYCHAIN_SERVICE: &str = "com.taim.token";
pub(crate) const KEYCHAIN_ACCOUNT: &str = "bearer-token";

/// `token` 使用 `Zeroizing<String>`，缓冲区在 `Drop` 时被擦除。`Clone` 会分配
/// 一份同样会被擦除的新缓冲区，因此不会在分配器残留中留下原始 token。
///
/// `refresh_token` 与访问令牌同等对待：它是能换取访问令牌的凭据，同样存
/// 零化容器、同样不进日志。`None` 表示这份会话没有续期凭据（旧会话或服务端
/// 未下发），调用方据此走「需要重新授权」路径。
#[derive(Clone)]
pub struct SessionBlob {
    pub token: Zeroizing<String>,
    pub refresh_token: Option<Zeroizing<String>>,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
    pub tenant_id: u64,
}

impl std::fmt::Debug for SessionBlob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 日志里泄露 token 是我们要从机制上杜绝的那类缺陷。
        f.debug_struct("SessionBlob")
            .field("token", &"<redacted>")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("expires_at", &self.expires_at)
            .field("issued_at", &self.issued_at)
            .field("tenant_id", &self.tenant_id)
            .finish()
    }
}

impl Drop for SessionBlob {
    fn drop(&mut self) {
        // 防御未来重构替换内部类型的情况。
        self.token.zeroize();
        if let Some(refresh_token) = self.refresh_token.as_mut() {
            refresh_token.zeroize();
        }
    }
}

/// 与 [`SessionBlob`] 分开存放，使磁盘上的结构可以演进而不必改动内存结构。
#[derive(Serialize, Deserialize)]
struct PersistedSession {
    token: String,
    /// 刷新令牌。既有钥匙串条目没有这个字段，按缺省处理即可——没有续期
    /// 凭据的旧会话直接走「需要重新授权」路径，不做迁移兜底。
    #[serde(default)]
    refresh_token: Option<String>,
    expires_at: DateTime<Utc>,
    issued_at: DateTime<Utc>,
    tenant_id: u64,
}

impl std::fmt::Debug for PersistedSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 磁盘结构同样会被打印到日志，凭据字段一律脱敏。
        f.debug_struct("PersistedSession")
            .field("token", &"<redacted>")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("expires_at", &self.expires_at)
            .field("issued_at", &self.issued_at)
            .field("tenant_id", &self.tenant_id)
            .finish()
    }
}

/// `None` 表示尚未登录 / 已登出 / 恢复的会话已过期并被丢弃。
static CURRENT: LazyLock<ArcSwap<Option<Arc<SessionBlob>>>> =
    LazyLock::new(|| ArcSwap::from(Arc::new(None)));

/// 这是**唯一**的登录入口。先写钥匙串，再更新内存存储；钥匙串写入失败时
/// 内存状态保持不变，使并发请求继续使用上一个会话。
pub fn install_session(session: &SessionBlob) -> Result<(), anyhow::Error> {
    let payload = serde_json::to_string(&PersistedSession {
        token: (*session.token).clone(),
        refresh_token: session.refresh_token.as_ref().map(|token| (**token).clone()),
        expires_at: session.expires_at,
        issued_at: session.issued_at,
        tenant_id: session.tenant_id,
    })
    .map_err(|err| anyhow::anyhow!("serialize session: {err}"))?;
    keychain()
        .store(KEYCHAIN_ACCOUNT, &payload)
        .map_err(|err| anyhow::anyhow!("keychain store: {err}"))?;
    CURRENT.store(Arc::new(Some(Arc::new(SessionBlob {
        token: session.token.clone(),
        refresh_token: session.refresh_token.clone(),
        expires_at: session.expires_at,
        issued_at: session.issued_at,
        tenant_id: session.tenant_id,
    }))));
    Ok(())
}

/// 删除钥匙串条目按尽力而为处理：条目不存在也算成功，因此重复调用登出也能
/// 干净结束。
pub fn clear() -> Result<(), anyhow::Error> {
    let _ = keychain().delete(KEYCHAIN_ACCOUNT);
    CURRENT.store(Arc::new(None));
    Ok(())
}

/// * `Ok(Some(blob))` —— 钥匙串中存在未过期的会话，内存存储已被加载。
/// * `Ok(None)` —— 钥匙串中没有条目，或条目已超过 `expires_at`，后者会顺带被
///   删除。内存存储不受影响。
/// * `Err(_)` —— 真正的 I/O / 解析失败。
pub fn load_session() -> Result<Option<SessionBlob>, anyhow::Error> {
    load_from(keychain(), KEYCHAIN_ACCOUNT)
}

/// 与单例钥匙串句柄解耦，使测试可以针对非生产账号名驱动它。
fn load_from(
    store: &NativeSecretStore,
    account: &str,
) -> Result<Option<SessionBlob>, anyhow::Error> {
    let Some(raw) = store
        .get(account)
        .map_err(|err| anyhow::anyhow!("keychain get: {err}"))?
    else {
        return Ok(None);
    };

    let blob: SessionBlob = match serde_json::from_str::<PersistedSession>(&raw)
        .map_err(|err| anyhow::anyhow!("parse session: {err}"))
    {
        Ok(persisted) => SessionBlob {
            token: Zeroizing::new(persisted.token),
            refresh_token: persisted.refresh_token.map(Zeroizing::new),
            expires_at: persisted.expires_at,
            issued_at: persisted.issued_at,
            tenant_id: persisted.tenant_id,
        },
        Err(err) => return Err(err),
    };

    if is_expired(&blob) {
        // 过期会话绝不能进入内存存储。删除失效条目，避免下次启动重复付出同样的
        // 解析与过期判断开销。
        let _ = store.delete(account);
        return Ok(None);
    }

    let arc = Arc::new(SessionBlob {
        token: blob.token.clone(),
        refresh_token: blob.refresh_token.clone(),
        expires_at: blob.expires_at,
        issued_at: blob.issued_at,
        tenant_id: blob.tenant_id,
    });
    CURRENT.store(Arc::new(Some(arc.clone())));
    Ok(Some((*arc).clone()))
}

pub fn current_token() -> Option<Zeroizing<String>> {
    let guard = CURRENT.load();
    let Some(blob) = guard.as_ref().as_ref() else {
        return None;
    };
    Some(blob.token.clone())
}

pub fn current_session() -> Option<Arc<SessionBlob>> {
    let guard = CURRENT.load();
    guard.as_ref().as_ref().map(Arc::clone)
}

fn keychain() -> &'static NativeSecretStore {
    static INSTANCE: std::sync::OnceLock<NativeSecretStore> = std::sync::OnceLock::new();
    INSTANCE.get_or_init(|| NativeSecretStore::new(KEYCHAIN_SERVICE))
}

fn is_expired(blob: &SessionBlob) -> bool {
    blob.expires_at <= Utc::now()
}

impl SessionBlob {
    pub fn is_expired_at(&self, now: DateTime<Utc>) -> bool {
        self.expires_at <= now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // 磁盘上的钥匙串与开发环境共用，因此测试必须串行执行并使用互不相同的
    // 账号名，避免覆盖用户自己的会话。
    static KEYCHAIN_LOCK: Mutex<()> = Mutex::new(());

    fn test_keychain() -> NativeSecretStore {
        NativeSecretStore::new(KEYCHAIN_SERVICE)
    }

    #[test]
    fn expired_blob_is_not_installed_and_entry_is_removed() {
        let _g = KEYCHAIN_LOCK.lock().unwrap();
        let store = test_keychain();
        let account = "bearer-token.test.expired";

        let _ = store.delete(account);

        let past = Utc::now() - chrono::Duration::seconds(1);
        let payload = serde_json::to_string(&PersistedSession {
            token: "expired-token".into(),
            refresh_token: None,
            expires_at: past,
            issued_at: past - chrono::Duration::seconds(120),
            tenant_id: 7,
        })
        .unwrap();
        store
            .store(account, &payload)
            .expect("写入种子会话必须成功");

        CURRENT.store(Arc::new(None));

        let result = load_from(&store, account)
            .expect("可解析的会话不得产生 I/O 错误");

        assert!(
            result.is_none(),
            "过期会话不得被返回，实际得到 {:?}",
            result.map(|b| b.tenant_id)
        );
        assert!(
            store.get(account).expect("加载后读取").is_none(),
            "加载器必须删除过期的钥匙串条目"
        );
        assert!(
            current_token().is_none(),
            "过期会话不得进入进程级存储"
        );

        let _ = store.delete(account);
    }

    #[test]
    fn live_blob_is_published_into_the_store() {
        let _g = KEYCHAIN_LOCK.lock().unwrap();
        let store = test_keychain();
        let account = "bearer-token.test.live";

        let _ = store.delete(account);

        let future = Utc::now() + chrono::Duration::seconds(120);
        let payload = serde_json::to_string(&PersistedSession {
            token: "live-token".into(),
            refresh_token: Some("live-refresh".into()),
            expires_at: future,
            issued_at: Utc::now(),
            tenant_id: 3,
        })
        .unwrap();
        store
            .store(account, &payload)
            .expect("写入种子会话必须成功");

        CURRENT.store(Arc::new(None));

        let blob = load_from(&store, account)
            .expect("可解析的会话不得产生 I/O 错误")
            .expect("未过期的会话必须被返回");

        assert_eq!(blob.tenant_id, 3);
        assert_eq!(&*blob.token, "live-token");
        assert_eq!(
            blob.refresh_token.as_deref().map(|token| token.as_str()),
            Some("live-refresh"),
            "刷新令牌必须随会话一起从钥匙串恢复"
        );
        assert_eq!(
            current_token().as_deref(),
            Some("live-token".to_string()).as_ref()
        );
        assert_eq!(
            current_session().map(|s| s.tenant_id),
            Some(3),
            "加载器必须把会话发布到进程级存储中"
        );

        let _ = store.delete(account);
    }

    #[test]
    fn install_then_clear_round_trips_through_current_token() {
        let _g = KEYCHAIN_LOCK.lock().unwrap();
        CURRENT.store(Arc::new(None));

        // 直接操作内存存储，因为 `install_session` 会写入生产钥匙串账号，不能与
        // 并发测试共用。
        let future = Utc::now() + chrono::Duration::seconds(120);
        let arc = Arc::new(SessionBlob {
            token: Zeroizing::new("live-token".into()),
            refresh_token: Some(Zeroizing::new("live-refresh".into())),
            expires_at: future,
            issued_at: Utc::now(),
            tenant_id: 1,
        });
        CURRENT.store(Arc::new(Some(arc)));

        // `current_token` 必须能在不触碰钥匙串的情况下往返取回 bearer。
        let current = current_token().expect("token 必须存在");
        assert_eq!(&*current, "live-token");
        assert_eq!(current_session().map(|s| s.tenant_id), Some(1));

        CURRENT.store(Arc::new(None));
        assert!(current_token().is_none());
        assert!(current_session().is_none());
    }

    #[test]
    fn debug_redacts_token_in_memory() {
        let future = Utc::now() + chrono::Duration::seconds(120);
        let blob = SessionBlob {
            token: Zeroizing::new("live-token".into()),
            refresh_token: Some(Zeroizing::new("live-refresh".into())),
            expires_at: future,
            issued_at: Utc::now(),
            tenant_id: 1,
        };
        let rendered = format!("{blob:?}");
        assert!(
            !rendered.contains("live-token"),
            "Debug 输出不得泄露 token：{rendered}"
        );
        assert!(
            !rendered.contains("live-refresh"),
            "Debug 输出不得泄露刷新令牌：{rendered}"
        );
        assert!(
            rendered.contains("redacted"),
            "Debug 输出必须标记 token 已脱敏：{rendered}"
        );
    }

    #[test]
    fn persisted_session_without_refresh_token_loads_without_migration() {
        let _g = KEYCHAIN_LOCK.lock().unwrap();
        let store = test_keychain();
        let account = "bearer-token.test.legacy";

        let _ = store.delete(account);

        let future = Utc::now() + chrono::Duration::seconds(120);
        // 模拟既有钥匙串条目：只有 access token，没有 refresh token 字段。
        let payload = format!(
            r#"{{"token":"legacy-token","expires_at":"{}","issued_at":"{}","tenant_id":5}}"#,
            future.to_rfc3339(),
            Utc::now().to_rfc3339()
        );
        store
            .store(account, &payload)
            .expect("写入种子会话必须成功");

        CURRENT.store(Arc::new(None));

        let blob = load_from(&store, account)
            .expect("可解析的会话不得产生 I/O 错误")
            .expect("未过期的会话必须被返回");

        assert_eq!(&*blob.token, "legacy-token");
        assert!(
            blob.refresh_token.is_none(),
            "缺少刷新令牌的旧会话必须表现为没有续期凭据，而不是伪造一个"
        );

        let _ = store.delete(account);
    }
}