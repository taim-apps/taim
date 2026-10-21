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
use serde::{Deserialize, Serialize};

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
/// The `mobile` field is **deliberately absent**: desensitization happens
/// server-side as documented in `taim-doc/帐号页/Account-MVP.md` §10.5 and
/// the MVP UI never renders a phone number, so the Rust type does not carry
/// one either.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountInfoPayload {
    /// Backend-assigned platform id (Java `Long`). Renamed from
    /// `memberId` historically; the actual JSON key is whichever one the
    /// merged backend contract uses today — see `assert_field_shape_ok`.
    #[serde(alias = "userId", alias = "memberId", alias = "uid")]
    pub id: i64,
    /// Member email, already lower-cased by yudao. Empty string when the
    /// account was created via a channel that did not yield an address.
    pub email: String,
}

/// Fetch the signed-in member's `AccountInfoPayload`.
///
/// This is the only request path the v1.1 Account UI needs. It runs
/// *after* a successful sign-in, reusing the bearer token
/// `AuthHeaderMiddleware` installs from `token-store`.
///
/// Returns `TaimMemberError::BackendRejected(code)` when the bearer is valid
/// but the backend wants to convey a domain-level refusal, and
/// `TaimMemberError::Other` for everything that does not fit a domain slot.
pub async fn fetch_account_info(
    client: &ApiClient,
    config: &TaimMemberConfig,
) -> Result<AccountInfoPayload, TaimMemberError> {
    let url = config.account_url();
    let payload = client
        .get_json_with_decode::<AccountInfoPayload>(&url, "", "", "fetch_account_info")
        .await?;
    // 一旦 id 落到默认 0,这意味着后端换了字段名但忘了同步 Rust alias,
    // 在生产线上会留下 0-id 成员。把它映射成 transport error,让上层
    // 走"未知失败"渲染路径,与 §A4 `MemberAccountRefresh::Failed` 对齐。
    check_account_info_shape(&payload, &url)?;
    Ok(payload)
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
}
