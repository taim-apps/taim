use oxideterm_ai::AiExecutionBackend;

use crate::catalog::{BackendModelCatalog, BackendModelEntry, BackendProtocol, CloudAiError};
use crate::config::resolve_backend_model_id;

fn entry(id: &str, protocol: BackendProtocol, taim_model_id: u64) -> BackendModelEntry {
    BackendModelEntry {
        id: id.to_string(),
        owned_by: None,
        taim_model_id,
        taim_platform: "Test".to_string(),
        taim_display_name: id.to_string(),
        taim_protocol: protocol,
    }
}

#[test]
fn catalog_parses_openai_list_and_rejects_unknown_model() {
    let body = serde_json::json!({
        "object": "list",
        "data": [
            {
                "id": "gpt-4o",
                "owned_by": "openai",
                "taim_model_id": 12,
                "taim_platform": "OpenAI",
                "taim_display_name": "GPT-4o",
                "taim_protocol": "openai_compatible"
            },
            {
                "id": "claude-sonnet-4-5",
                "owned_by": "anthropic",
                "taim_model_id": 13,
                "taim_platform": "Anthropic",
                "taim_display_name": "Claude Sonnet 4-5",
                "taim_protocol": "anthropic"
            }
        ]
    });

    let catalog = BackendModelCatalog::from_models_response(&body).unwrap();
    assert_eq!(resolve_backend_model_id(&catalog, "gpt-4o").unwrap(), 12);
    assert_eq!(
        resolve_backend_model_id(&catalog, "claude-sonnet-4-5").unwrap(),
        13
    );
    // Ollama 不进托管目录：未知标识必须报错，不猜 id 硬发。
    assert!(matches!(
        resolve_backend_model_id(&catalog, "llama3"),
        Err(CloudAiError::UnknownModel(_))
    ));
}

#[test]
fn catalog_url_derives_models_sibling_of_chat_root() {
    // 端点根是 `.../ai/v1/chat`，目录在它的兄弟路径 `.../ai/v1/models`
    assert_eq!(
        crate::client::catalog_url("https://api.taim.app/app-api/ai/v1/chat/"),
        "https://api.taim.app/app-api/ai/v1/models"
    );
    assert_eq!(
        crate::client::catalog_url("https://api.taim.app/app-api/ai/v1/chat"),
        "https://api.taim.app/app-api/ai/v1/models"
    );
}

#[test]
fn catalog_rejects_unknown_protocol_value() {
    let body = serde_json::json!({
        "object": "list",
        "data": [
            {
                "id": "llama3",
                "taim_model_id": 14,
                "taim_platform": "Ollama",
                "taim_display_name": "Llama 3",
                "taim_protocol": "ollama"
            }
        ]
    });

    assert!(matches!(
        BackendModelCatalog::from_models_response(&body),
        Err(CloudAiError::InvalidCatalog(_))
    ));
}

#[test]
fn select_backend_model_routes_by_catalog_entry() {
    let catalog = BackendModelCatalog::from_entries(vec![
        entry("gpt-4o", BackendProtocol::OpenaiCompatible, 12),
        entry("gemini-2.0-flash", BackendProtocol::Gemini, 14),
    ]);
    // 中间件客户端需要网络代理运行时，这里只验证路由字段装配。
    let client = reqwest_middleware::ClientWithMiddleware::from(
        reqwest::Client::builder()
            .build()
            .expect("test client builds"),
    );
    let base = oxideterm_ai::AiChatStreamConfig {
        api_protocol: oxideterm_ai::AiApiProtocol::default(),
        execution_backend: AiExecutionBackend::Backend,
        provider_id: None,
        acp_agent_id: None,
        acp_session_id: None,
        acp_config_selection: None,
        provider_type: "openai".to_string(),
        base_url: "https://api.example.test".to_string(),
        model: "gpt-4o".to_string(),
        api_key: Some(oxideterm_ai::SharedAiProviderKey::new(
            zeroize::Zeroizing::new("must-not-leak".to_string()),
        )),
        max_response_tokens: None,
        reasoning_effort: None,
        safety_mode: oxideterm_ai::AiPolicySafetyMode::Default,
        profile_id: None,
        memory_context: None,
        memory_entry_ids: Vec::new(),
        tool_policy: oxideterm_ai::AiToolUsePolicy::default(),
        tools: Vec::new(),
        tool_choice: oxideterm_ai::AiToolChoice::Auto,
        http_client: None,
        extra_headers: Vec::new(),
        backend_model_ids: std::collections::HashMap::new(),
        backend_model_id: None,
    };
    let selected = crate::select_backend_model(
        base,
        &catalog.entries()[1].clone(),
        "https://api.taim.app/app-api/ai/v1/chat/",
        client,
        &catalog,
    );

    assert_eq!(selected.provider_type, "gemini");
    assert_eq!(
        selected.base_url,
        "https://api.taim.app/app-api/ai/v1/chat"
    );
    // provider key 只存在后端；托管请求不得携带。
    assert!(selected.api_key.is_none());
    assert!(selected.http_client.is_some());
    assert_eq!(selected.backend_model_id, Some(14));
    assert_eq!(selected.backend_model_ids.get("gpt-4o"), Some(&12));
}
