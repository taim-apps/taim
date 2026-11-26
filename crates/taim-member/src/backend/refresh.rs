//! 会话续期：拿刷新令牌换新的访问令牌。
//!
//! 刷新端点靠刷新令牌自身的校验，**不**接受过期的访问令牌，所以这条
//! 请求不带 `Authorization` 头（见 `handle_api_client::OmitAuthorization`）。
//!
//! 刷新失败分两级（见 `taim-doc/鉴权和用户数据加密/端到端加密/detail/会话续期.md`
//! §5）：网络失败 / 超时 / 服务端 5xx 可重试；刷新令牌无效或过期不可重试，
//! 必须清会话走登录引导。判定依据是**业务码**而不是 HTTP 状态——后端的
//! 业务错误一律是 HTTP 200 + 响应体里的业务码。

use chrono::{DateTime, Utc};
use handle_api_client::{ApiClient, ApiError};
use serde::Deserialize;
use zeroize::Zeroizing;

use crate::config::TaimMemberConfig;
use crate::error::TaimMemberError;

/// 刷新端点的响应体。
///
/// 对应后端 `AppAuthLoginRespVO`：`expiresTime` 是 `LocalDateTime`，由
/// `TimestampLocalDateTimeSerializer` 序列化成 UTC epoch 毫秒。
///
/// 响应里的 `refreshToken` **不读**：服务端刷新时沿用同一个刷新令牌
/// （`OAuth2TokenServiceImpl#createOAuth2AccessToken` 复制
/// `refreshTokenDO.getRefreshToken()`），客户端手上的那个仍然有效。
/// 字段名是 camelCase：后端 VO 没有显式 `@JsonProperty`，走的是 Jackson 的
/// 驼峰命名。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshTokenPayload {
    access_token: String,
    expires_time: i64,
}

/// 刷新后的会话。
///
/// 只带新的访问令牌与过期时间：服务端刷新时沿用同一个刷新令牌
/// （`OAuth2TokenServiceImpl#createOAuth2AccessToken` 复制
/// `refreshTokenDO.getRefreshToken()`），客户端手上的那个仍然有效。
#[derive(Debug)]
pub struct RefreshedSession {
    pub token: Zeroizing<String>,
    pub expires_at: DateTime<Utc>,
}

/// 刷新失败的两级分类。
///
/// 调用方的处置完全不同：可重试的失败退避后再试，不可重试的失败要清会话
/// 并走登录引导——重试一万次也是同一结果。
#[derive(Debug)]
pub enum RefreshFailure {
    /// 可重试：网络失败、超时、服务端 5xx。
    Retryable(anyhow::Error),
    /// 不可重试：刷新令牌无效或已过期，登录已不可恢复。
    Fatal,
}

impl RefreshFailure {
    /// 从刷新调用返回的错误判定分类。
    ///
    /// 判定依据是业务码：后端对「无效的刷新令牌」回 `BAD_REQUEST`（400），
    /// 对「刷新令牌已过期」回 `UNAUTHORIZED`（401）。两者都不可重试。
    pub fn classify(error: &TaimMemberError) -> Self {
        match error {
            TaimMemberError::BackendRejected(code) | TaimMemberError::SessionExpired(code) => {
                if *code == handle_api_client::error::BAD_REQUEST
                    || *code == handle_api_client::error::UNAUTHORIZED
                {
                    return Self::Fatal;
                }
                Self::Retryable(anyhow::anyhow!("backend rejected the refresh (code {code})"))
            }
            other => Self::Retryable(anyhow::anyhow!("{other}")),
        }
    }
}

/// 用刷新令牌换一个新的访问令牌。
///
/// 请求**不带**访问令牌：服务端会先校验它，带上一个已过期的令牌会把一次
/// 本该成功的续期变成 401。
pub async fn refresh_access_token(
    client: &ApiClient,
    config: &TaimMemberConfig,
    refresh_token: &str,
) -> Result<RefreshedSession, TaimMemberError> {
    let url = config.refresh_token_url();
    let payload = client
        .post_with_query_without_authorization_with_decode::<RefreshTokenPayload>(
            &url,
            ("refreshToken", refresh_token),
            "refresh_access_token",
        )
        .await?;
    let expires_at = DateTime::<Utc>::from_timestamp_millis(payload.expires_time).ok_or_else(|| {
        TaimMemberError::from(ApiError::Transport {
            context: format!("refresh-token payload expires_time ({url})"),
            source: anyhow::anyhow!("expires_time out of range"),
        })
    })?;
    Ok(RefreshedSession {
        token: Zeroizing::new(payload.access_token),
        expires_at,
    })
}

/// 用刷新令牌续期当前会话，并把新令牌写回 `token-store`。
///
/// 写回沿用 `install_session` 的顺序（先钥匙串、后内存），所以钥匙串写入
/// 失败时内存里的令牌不会被换掉——否则冷启动恢复出来的还是旧令牌，与内存
/// 里的对不上。
///
/// 返回 `Ok(false)` 表示刷新失败但**可重试**：调用方可以退避后再试。
/// 返回 `Err` 表示不可重试（刷新令牌失效）或持久化失败：调用方应清会话
/// 走登录引导。
pub async fn renew_current_session(
    client: &ApiClient,
    config: &TaimMemberConfig,
) -> Result<bool, TaimMemberError> {
    let Some(session) = token_store::current_session() else {
        // 没有会话就没什么可续期的。返回 `Ok(true)` 让调用方不要重试——
        // 它要处理的是「没有会话」，不是「续期失败」。
        return Ok(true);
    };
    let Some(refresh_token) = session.refresh_token.clone() else {
        // 这份会话没有续期凭据（服务端没下发，或旧会话）。只能重新登录。
        return Err(TaimMemberError::Other(anyhow::anyhow!(
            "session has no refresh token; a fresh sign-in is required"
        )));
    };

    let refreshed = match refresh_access_token(client, config, &refresh_token).await {
        Ok(refreshed) => refreshed,
        Err(error) => {
            return match RefreshFailure::classify(&error) {
                RefreshFailure::Retryable(_) => Ok(false),
                RefreshFailure::Fatal => Err(error),
            };
        }
    };

    // 刷新令牌沿用原值，不写回——服务端刷新后返回的也是同一个值。
    let blob = token_store::SessionBlob {
        token: refreshed.token,
        refresh_token: session.refresh_token.clone(),
        expires_at: refreshed.expires_at,
        issued_at: Utc::now(),
        tenant_id: session.tenant_id,
    };
    token_store::install_session(&blob).map_err(|error| {
        TaimMemberError::Other(anyhow::anyhow!("failed to persist the refreshed session: {error}"))
    })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use handle_api_client::decode;
    use serde_json::json;

    /// 刷新成功时的响应体形状：后端返回的是 `AppAuthLoginRespVO`，其中
    /// `expiresTime` 被 `TimestampLocalDateTimeSerializer` 序列化成 UTC
    /// epoch 毫秒。字段名是 camelCase（该 VO 没有显式 `@JsonProperty`）。
    #[test]
    fn the_refresh_payload_is_decoded_from_the_envelope() {
        let body = json!({
            "code": 0,
            "msg": "",
            "data": {
                "userId": 42,
                "accessToken": "new-access-token",
                "refreshToken": "same-refresh-token",
                "expiresTime": 1_762_131_600_000i64,
            }
        })
        .to_string();

        let payload: RefreshTokenPayload =
            decode(200, &body, "refresh_access_token").expect("envelope must decode");
        assert_eq!(payload.access_token, "new-access-token");
        assert_eq!(payload.expires_time, 1_762_131_600_000i64);    }

    /// 「无效的刷新令牌」回的是 `BAD_REQUEST`（400），不是 401。它与
    /// 「刷新令牌已过期」（401）一样不可重试：两种情况的处置相同。
    #[test]
    fn an_invalid_refresh_token_is_fatal_rather_than_retryable() {
        let error = TaimMemberError::BackendRejected(handle_api_client::error::BAD_REQUEST);
        assert!(
            matches!(
                RefreshFailure::classify(&error),
                RefreshFailure::Fatal
            ),
            "无效的刷新令牌必须判为不可重试"
        );
    }

    /// 「刷新令牌已过期」回 401，同样不可重试。
    #[test]
    fn an_expired_refresh_token_is_fatal_rather_than_retryable() {
        let error = TaimMemberError::SessionExpired(handle_api_client::error::UNAUTHORIZED);
        assert!(
            matches!(
                RefreshFailure::classify(&error),
                RefreshFailure::Fatal
            ),
            "过期的刷新令牌必须判为不可重试"
        );
    }

    /// 网络失败与其它业务拒绝可重试：它们不代表刷新令牌失效。
    #[test]
    fn a_transport_failure_is_retryable() {
        let error = TaimMemberError::Other(anyhow::anyhow!("connection reset"));
        assert!(
            matches!(
                RefreshFailure::classify(&error),
                RefreshFailure::Retryable(_)
            ),
            "网络失败必须判为可重试"
        );
    }

    /// 业务码 500（服务端内部错误）可重试：它不是刷新令牌的问题。
    #[test]
    fn a_server_side_error_is_retryable() {
        let error = TaimMemberError::BackendRejected(500);
        assert!(
            matches!(
                RefreshFailure::classify(&error),
                RefreshFailure::Retryable(_)
            ),
            "服务端 5xx 必须判为可重试"
        );
    }
}
