//! Adapter for `GET /app-api/member/user/get` — the v1.1 Account page reads
//! the signed-in member's identity through this endpoint.
//!
//! The endpoint is **not** invoked during sign-in; it is a *follow-up* read
//! after `member/user` has been resolved from the bearer token the GUI is
//! already carrying. Like the other member endpoints it lives behind the
//! `/app-api` controller prefix and is answered through yudao's standard
//! `CommonResult<T>` envelope, so we go through
//! [`handle_api_client::ApiClient::get_json_with_decode`].

use handle_api_client::{ApiClient, ApiError};
use serde::{Deserialize, Deserializer, Serialize};

use crate::config::TaimMemberConfig;
use crate::error::TaimMemberError;

/// Field shape of the `data` payload returned inside the yudao
/// `CommonResult<T>` envelope.
///
/// Java source (`AppMemberUserInfoRespVO`) lives in `ruoyi-pro/`, which the
/// desktop tree cannot see at compile time; the field shapes here must stay in
/// lockstep with that file. Renames happen via `#[serde(rename = "...")]` so
/// GUI consumers keep using idiomatic snake_case Rust field names regardless
/// of what the backend ships.
///
/// The `mobile` field is **deliberately absent**: the backend VO
/// `AppMemberUserInfoRespVO` does ship a `mobile` field, but the MVP UI never
/// renders a phone number, so the Rust type carries one neither and the value
/// is never read off the wire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountInfoPayload {
    /// Backend-assigned platform id (Java `Long`). Renamed from
    /// `memberId` historically; the actual JSON key is whichever one the
    /// merged backend contract uses today — see `assert_field_shape_ok`.
    #[serde(alias = "userId", alias = "memberId", alias = "uid")]
    pub id: i64,
    /// Member email, already lower-cased by yudao. Backend returns null when
    /// the account was created via a channel that did not yield an address
    /// (e.g. Apple sign-in), so null is normalized to empty string here and
    /// the UI keeps rendering the placeholder.
    #[serde(default, deserialize_with = "deserialize_null_string")]
    pub email: String,
}

fn deserialize_null_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    // 后端 email 允许为空并以 null 下发，Option 会把空值语义扩散到调用方；
    // 这里收敛成空串，显示层沿用既有的空串占位逻辑。
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// Fetch the signed-in member's `AccountInfoPayload` against
/// [`TaimMemberConfig::account_url`].
///
/// This is the only request path the v1.1 Account UI needs. It runs
/// *after* a successful sign-in, reusing the bearer token
/// `AuthHeaderMiddleware` installs from `token-store`.
///
/// The client is injected rather than built here: connection pooling is
/// process-wide state, and a per-call client would spin up a fresh pool on
/// every open of the Account tab. Callers pass the shared client from
/// `process_runtime::api_client()`.
///
/// The returned future must be driven on a Tokio executor — see
/// [`AccountInfoRequest`], which does that for callers.
///
/// Returns `TaimMemberError::BackendRejected(code)` when the bearer is valid
/// but the backend wants to convey a domain-level refusal, and
/// `TaimMemberError::Other` for everything that does not fit a domain slot.
pub async fn fetch_account_info(
    client: &ApiClient,
    config: &TaimMemberConfig,
) -> Result<AccountInfoPayload, TaimMemberError> {
    let url = config.account_url();
    // 临时诊断:Account 页失败时静默回落 `—`,不记日志,导致线上
    // 无法区分"没发请求"和"被后端拒绝"。这里只打不含凭据的信号:URL、
    // 是否携带 bearer(布尔,不打印值)、结果种类。
    //
    // TODO(account-debug):web login 端到端排查结束后删除本段与下方
    // `match` 块。web 流程登录成功后经
    // `refresh_account_member` 走本函数,`携带bearer` 可区分"轮询已拿到
    // token 但身份接口拉不到"与"token 未落地"。
    #[cfg(debug_assertions)]
    eprintln!(
        "[account_info] 请求开始 url={url} 携带bearer={}",
        token_store::current_token().is_some()
    );
    let payload = client
        .get_json_with_decode::<AccountInfoPayload>(&url, None, "fetch_account_info")
        .await;
    #[cfg(debug_assertions)]
    {
        match &payload {
            Ok(value) => eprintln!(
                "[account_info] 请求成功 id={} email={:?}",
                value.id, value.email
            ),
            Err(err) => eprintln!("[account_info] 请求失败 {err:?}"),
        }
    }
    let payload = payload?;
    // 一旦 id 落到默认 0,这意味着后端换了字段名但忘了同步 Rust alias,
    // 在生产线上会留下 0-id 成员。把它映射成 transport error,让上层
    // `refresh_account_member` 静默回落 `member = None`,不把 0-id 写进
    // GUI 状态机。
    check_account_info_shape(&payload, &url)?;
    Ok(payload)
}

/// Drive [`fetch_account_info`] on the process-wide Tokio runtime.
///
/// This exists because of a hard constraint, not for abstraction's sake.
/// `reqwest` builds its timeout via `tokio::time::sleep`, and the bare
/// `tokio::spawn` that would carry the request resolves its handle with
/// `Handle::current()` — both **panic** when no Tokio runtime is entered.
/// A GUI `cx.spawn` body runs on GPUI's `spawn_local`, which is not a Tokio
/// context, so neither the spawn nor the request may happen there.
///
/// `process_runtime::spawn` is the supported bridge: it reaches for the
/// handle installed at startup, so the task lands on a Tokio worker and no
/// ambient runtime is required from the caller.
///
/// The client is the shared process-wide one, so no fetch builds its own
/// connection pool.
pub fn spawn_account_info_fetch(
    client: &'static ApiClient,
    config: TaimMemberConfig,
) -> tokio::task::JoinHandle<Result<AccountInfoPayload, TaimMemberError>> {
    process_runtime::spawn(async move { fetch_account_info(client, &config).await })
}

fn check_account_info_shape(payload: &AccountInfoPayload, url: &str) -> Result<(), TaimMemberError> {
    if payload.id <= 0 {
        return Err(ApiError::Transport {
            context: format!("fetch_account_info returned suspicious id (url={url})"),
            source: anyhow::anyhow!("member id must be positive, got {}", payload.id),
        }
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handle_api_client::ClientConfig;
    use serde_json::json;

    #[test]
    fn account_info_payload_accepts_camel_case_keys() {
        let json = json!({ "id": 42, "email": "demo@example.com" });
        let parsed: AccountInfoPayload = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.id, 42);
        assert_eq!(parsed.email, "demo@example.com");
    }

    #[test]
    fn account_info_payload_renames_user_id_to_id() {
        // Java has shipped at least two field names ("userId" then "memberId")
        // during the contract draft. The Rust type accepts either through
        // `#[serde(alias = ...)]`. A future rename on the Java side becomes a
        // PR-only change on this side — no Rust API churn.
        let json = json!({ "userId": 7, "email": "a@b" });
        let parsed: AccountInfoPayload = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.id, 7);
        let json = json!({ "memberId": 7, "email": "a@b" });
        let parsed: AccountInfoPayload = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.id, 7);
    }

    #[test]
    fn account_info_payload_null_email_normalizes_to_empty() {
        // 后端 AppMemberUserInfoRespVO.email 允许为空并以 null 下发（Apple 建号无邮箱）；
        // 此前必选 String 在此直接反序列化失败，导致账号页静默回落占位符。
        let json = json!({ "id": 2, "email": null });
        let parsed: AccountInfoPayload = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.id, 2);
        assert_eq!(parsed.email, "");
    }

    #[test]
    fn account_info_payload_roundtrips_to_camel_case() {
        let payload = AccountInfoPayload {
            id: 12,
            email: "round@example.com".into(),
        };
        let rendered = serde_json::to_value(&payload).unwrap();
        assert_eq!(rendered["id"], 12);
        assert_eq!(rendered["email"], "round@example.com");
    }

    #[test]
    fn check_account_info_shape_rejects_zero_id() {
        // Check the gating path directly: a zero id must surface as a
        // transport-layer error rather than letting the caller write a
        // 0-id member into the GUI state machine.
        let payload = AccountInfoPayload {
            id: 0,
            email: "drift@example.com".into(),
        };
        let result = check_account_info_shape(&payload, "https://example.test/x");
        assert!(result.is_err(), "zero id must error out");
        let err = format!("{:#?}", result.unwrap_err());
        assert!(
            err.contains("member id must be positive"),
            "error message must explain drift, got: {err}"
        );
        assert!(
            err.contains("example.test/x"),
            "error message must include the url for triage, got: {err}"
        );
    }

    #[test]
    fn check_account_info_shape_accepts_positive_id() {
        let payload = AccountInfoPayload {
            id: 9,
            email: "ok@example.com".into(),
        };
        assert!(check_account_info_shape(&payload, "https://example.test/x").is_ok());
    }

    #[test]
    fn spawning_the_fetch_never_needs_an_ambient_tokio_runtime() {
        // 回归测试:Account 页曾在 GPUI 的 `spawn_local` 里直接 await 请求,
        // `reqwest` 的超时经 `tokio::time::sleep` 走 `Handle::current()`,
        // 在非 tokio 上下文里 panic 并 abort 进程。
        //
        // 本测试刻意是同步 `#[test]`,**不是** `#[tokio::test]`:后者会
        // enter 一个 runtime,恰好掩盖要拦的 bug。测试运行在 cargo 的普通
        // 测试线程上,没有已 enter 的 runtime,与 GPUI 的 `spawn_local`
        // 处于同类环境。
        //
        // `process_runtime` 的 handle 由应用启动时装上。单元测试环境没有
        // 走过启动流程,因此这里显式装一个本地 runtime 的 handle;换成
        // `tokio::spawn` 会在同一位置 panic,而 `process_runtime::spawn`
        // 不会 —— 这正是本测试要区分的两种实现。
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("构造测试用 runtime");
        let leaked: &'static tokio::runtime::Runtime = Box::leak(Box::new(runtime));
        process_runtime::install_handle(leaked.handle().clone());

        let config = TaimMemberConfig::for_env(base_config::TaimEnv::Prod).unwrap();
        // 若实现回退到 `tokio::spawn`,这一行就会 panic;
        // `process_runtime::spawn` 则正常返回 handle。
        let handle = spawn_account_info_fetch(TestClient::leaked(), config);
        handle.abort();
    }

    /// 提供一个进程期 `ApiClient`,测试里不会真的连上生产端点。
    struct TestClient;

    impl TestClient {
        fn leaked() -> &'static ApiClient {
            static CELL: std::sync::OnceLock<ApiClient> = std::sync::OnceLock::new();
            CELL.get_or_init(|| {
                let config = TaimMemberConfig::for_env(base_config::TaimEnv::Prod).unwrap();
                ApiClient::new(&ClientConfig::from_profile(&config.api))
                    .expect("构造进程期 client")
            })
        }
    }
}
