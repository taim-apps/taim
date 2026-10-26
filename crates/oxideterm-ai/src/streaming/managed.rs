use anyhow::{Context, Result};

use crate::AiChatStreamConfig;

/// 托管路径选用调用方注入的中间件客户端；自管路径回落应用级连接池。
/// 组装与认证归调用方，传输只做选用，不解释中间件内容。
pub(crate) fn managed_http_client(
    config: &AiChatStreamConfig,
    context: &str,
) -> Result<reqwest_middleware::ClientWithMiddleware> {
    if let Some(client) = &config.http_client {
        return Ok(client.clone());
    }
    // 自管路径保持原有连接池行为；包一层无中间件客户端以统一请求写法。
    let client = oxideterm_network_proxy::application_http_client()
        .with_context(|| format!("failed to acquire {context}"))?;
    Ok(reqwest_middleware::ClientWithMiddleware::from(client))
}

/// 托管路径的附加头（如 tenant-id）逐个追加；自管路径 `extra_headers` 为空，无影响。
pub(crate) fn apply_extra_headers(
    mut request: reqwest_middleware::RequestBuilder,
    config: &AiChatStreamConfig,
) -> reqwest_middleware::RequestBuilder {
    for (name, value) in &config.extra_headers {
        request = request.header(name.as_str(), value.as_str());
    }
    request
}
