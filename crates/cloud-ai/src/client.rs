use handle_api_client::client::{AuthHeaderMiddleware, TenantHeaderMiddleware};

/// 托管客户端：代理连接池 + 逐请求认证中间件；token 轮转免重建。
/// 认证归调用方组装，传输只选用，不解释中间件内容。
pub fn build_managed_client(
    tenant_id: u64,
) -> anyhow::Result<reqwest_middleware::ClientWithMiddleware> {
    let raw = oxideterm_network_proxy::application_http_client_builder()
        // 长流不能用 15s 客户端级超时；请求级仍可覆盖。
        .map(|builder| builder.timeout(std::time::Duration::from_secs(3600)))
        .and_then(|builder| builder.build().map_err(Into::into))
        .map_err(|error: oxideterm_network_proxy::ApplicationProxyError| {
            anyhow::anyhow!("failed to acquire managed AI client: {error}")
        })?;
    Ok(reqwest_middleware::ClientBuilder::new(raw)
        .with(AuthHeaderMiddleware)
        .with(TenantHeaderMiddleware::new(tenant_id))
        .build())
}
