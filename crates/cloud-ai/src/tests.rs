use oxideterm_ai::AiExecutionBackend;

use crate::catalog::{
    BackendModelCatalog, BackendModelEntry, BackendProtocol, CloudAiError, platform_provider_type,
};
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
fn platform_groups_keep_backend_order_and_split_by_platform() {
    let catalog = BackendModelCatalog::from_entries(vec![
        BackendModelEntry {
            taim_platform: "OpenAI".to_string(),
            ..entry("gpt-4o", BackendProtocol::OpenaiCompatible, 12)
        },
        BackendModelEntry {
            taim_platform: "Anthropic".to_string(),
            ..entry("claude-sonnet-4-5", BackendProtocol::Anthropic, 13)
        },
        BackendModelEntry {
            taim_platform: "OpenAI".to_string(),
            ..entry("gpt-4o-mini", BackendProtocol::OpenaiCompatible, 15)
        },
    ]);

    let groups = catalog.platform_groups();
    // 分组顺序与组内顺序都取后端返回顺序，客户端不重排。
    assert_eq!(
        groups.iter().map(|group| group.platform.as_str()).collect::<Vec<_>>(),
        ["OpenAI", "Anthropic"]
    );
    assert_eq!(
        groups[0]
            .entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>(),
        ["gpt-4o", "gpt-4o-mini"]
    );
    assert_eq!(
        groups[1]
            .entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>(),
        ["claude-sonnet-4-5"]
    );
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
fn a_successful_status_envelope_is_reported_as_a_backend_error() {
    // 目录端点要求登录：未登录时后端回 `CommonResult` 信封，HTTP 状态仍是 200。
    // 不识别这个信封就会落成"目录结构非法"，用户既看不到原因也无从判断该不该去登录。
    let body = r#"{"code":401,"msg":"账号未登录","data":null}"#;
    let error = crate::classify_backend_error(body).expect("信封应被识别为后端错误");

    assert!(
        matches!(error, CloudAiError::Backend { code: 401 }),
        "后端错误必须带出错误码，而不是退化成目录结构错误"
    );
    // 未登录码有独立文案：用户看到的是"去登录"，而不是"网关拒绝"。
    assert_eq!(
        error.label(),
        Some("settings_view.ai.cloud_not_logged_in"),
        "未登录必须提示去登录，而不是落进网关兜底"
    );
}

#[test]
fn managed_chat_root_appends_the_app_api_prefix_to_the_backend_root() {
    // 后端根不含 `/app-api`；客户端必须补上前缀与控制器路径。
    assert_eq!(
        crate::config::managed_chat_root("https://api.taim.app"),
        "https://api.taim.app/app-api/ai/v1/chat"
    );
    // 尾斜杠不能产生重复分隔符。
    assert_eq!(
        crate::config::managed_chat_root("https://api.taim.app/"),
        "https://api.taim.app/app-api/ai/v1/chat"
    );
    assert_eq!(
        crate::config::managed_chat_root("http://127.0.0.1:48080/"),
        "http://127.0.0.1:48080/app-api/ai/v1/chat"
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
        BackendModelEntry {
            taim_platform: "OpenAI".to_string(),
            ..entry("gpt-4o", BackendProtocol::OpenaiCompatible, 12)
        },
        BackendModelEntry {
            taim_platform: "Gemini".to_string(),
            ..entry("gemini-2.0-flash", BackendProtocol::Gemini, 14)
        },
    ]);
    // 中间件客户端需要网络代理运行时，这里只验证路由字段装配。
    let client = reqwest_middleware::ClientWithMiddleware::from(
        reqwest::Client::builder()
            .build()
            .expect("test client builds"),
    );
    let base = oxideterm_ai::AiChatStreamConfig {
        image_input: oxideterm_ai::AiImageInput::Auto,
        omit_history_images: false,
        api_protocol: oxideterm_ai::AiApiProtocol::default(),
        execution_backend: AiExecutionBackend::Backend,
        provider_id: None,
        acp_agent_id: None,
        acp_session_id: None,
        acp_config_selection: None,
        provider_type: "openai".to_string(),
        protocol_type: None,
        context_window_provider: None,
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

    // 平台维度决定厂商级参数与推理档位；协议维度决定用哪种原生协议构造请求。
    assert_eq!(selected.provider_type, "gemini");
    assert_eq!(
        selected.protocol_type.as_deref(),
        Some("gemini"),
        "协议族必须单独保留，不能被平台级 `provider_type` 顶掉"
    );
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

#[test]
fn platform_mapping_keeps_vendor_specific_provider_types() {
    // 协议族只有三个值；平台维度必须保留厂商级差异，否则推理档位与请求参数会失准。
    assert_eq!(platform_provider_type("OpenAI"), "openai");
    assert_eq!(platform_provider_type("AzureOpenAI"), "openai");
    assert_eq!(platform_provider_type("Anthropic"), "anthropic");
    assert_eq!(platform_provider_type("Gemini"), "gemini");
    assert_eq!(platform_provider_type("DeepSeek"), "deepseek");
    // 后端的 Moonshot 就是 KIMI。
    assert_eq!(platform_provider_type("Moonshot"), "kimi");
    assert_eq!(platform_provider_type("ZhiPu"), "glm");
    assert_eq!(platform_provider_type("Grok"), "xai");
    // 其余平台统一按 OpenAI 兼容处理。
    assert_eq!(platform_provider_type("SiliconFlow"), "openai_compatible");
    assert_eq!(platform_provider_type("MiniMax"), "openai_compatible");
}

#[test]
fn managed_deepseek_model_keeps_its_vendor_reasoning_format() {
    // DeepSeek 的 `thinking` + `reasoning_effort` 请求体只在平台级 `provider_type`
    // 为 `deepseek` 时才成立；塌缩成协议族会让推理参数整段丢失。
    let catalog = BackendModelCatalog::from_entries(vec![BackendModelEntry {
        taim_platform: "DeepSeek".to_string(),
        ..entry("deepseek-v4-pro", BackendProtocol::OpenaiCompatible, 21)
    }]);
    let client = reqwest_middleware::ClientWithMiddleware::from(
        reqwest::Client::builder()
            .build()
            .expect("test client builds"),
    );
    let base = oxideterm_ai::AiChatStreamConfig {
        image_input: oxideterm_ai::AiImageInput::Auto,
        omit_history_images: false,
        api_protocol: oxideterm_ai::AiApiProtocol::default(),
        execution_backend: AiExecutionBackend::Backend,
        provider_id: None,
        acp_agent_id: None,
        acp_session_id: None,
        acp_config_selection: None,
        provider_type: "openai".to_string(),
        protocol_type: None,
        context_window_provider: None,
        base_url: "https://api.example.test".to_string(),
        model: "deepseek-v4-pro".to_string(),
        api_key: None,
        max_response_tokens: None,
        reasoning_effort: Some("high".to_string()),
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
        &catalog.entries()[0].clone(),
        "https://api.taim.app/app-api/ai/v1/chat",
        client,
        &catalog,
    );

    assert_eq!(selected.provider_type, "deepseek");
    assert_eq!(selected.protocol_type.as_deref(), Some("openai_compatible"));
    // DeepSeek 的推理档位表按 `deepseek` 匹配；平台维度丢了就没有任何档位。
    let capability = oxideterm_ai::model_reasoning_capability(
        &selected.provider_type,
        &selected.model,
    );
    assert!(
        capability.known_model,
        "DeepSeek 平台维度丢失会让推理档位表整体失配"
    );
}

#[test]
fn managed_model_keeps_the_platform_as_its_context_window_dimension() {
    // 用户按「平台 + 模型」配的上下文窗口必须能被托管模型查到；
    // 查不到就回落 8192，Claude / Gemini 这类大窗口模型会被提前压缩。
    let catalog = BackendModelCatalog::from_entries(vec![BackendModelEntry {
        taim_platform: "Anthropic".to_string(),
        ..entry("claude-sonnet-4-6", BackendProtocol::Anthropic, 31)
    }]);
    let client = reqwest_middleware::ClientWithMiddleware::from(
        reqwest::Client::builder()
            .build()
            .expect("test client builds"),
    );
    let base = oxideterm_ai::AiChatStreamConfig {
        image_input: oxideterm_ai::AiImageInput::Auto,
        omit_history_images: false,
        api_protocol: oxideterm_ai::AiApiProtocol::default(),
        execution_backend: AiExecutionBackend::Backend,
        provider_id: None,
        acp_agent_id: None,
        acp_session_id: None,
        acp_config_selection: None,
        provider_type: "anthropic".to_string(),
        protocol_type: None,
        context_window_provider: None,
        base_url: "https://api.example.test".to_string(),
        model: "claude-sonnet-4-6".to_string(),
        api_key: None,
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
        &catalog.entries()[0].clone(),
        "https://api.taim.app/app-api/ai/v1/chat",
        client,
        &catalog,
    );

    assert_eq!(
        selected.context_window_provider.as_deref(),
        Some("taim-cloud:Anthropic"),
        "托管路径的上下文窗口 provider 维度必须是后端平台加前缀，\
         否则会与自管 provider id 撞键"
    );
    // 不能占用 `provider_id`：那是自管 provider 的钥匙串条目 id。
    assert!(
        selected.provider_id.is_none(),
        "托管路径不得占用自管 provider id，否则会误查钥匙串"
    );

    // 用户为该平台 + 模型配的窗口值必须能被查到。
    let user_windows = serde_json::json!({
        "taim-cloud:Anthropic": { "claude-sonnet-4-6": 300_000 }
    });
    let user_windows = user_windows.as_object().expect("user windows object");
    let window = oxideterm_ai::model_context_window(
        &selected.model,
        &serde_json::Map::new(),
        selected.context_window_provider.as_deref(),
        user_windows,
    );
    assert_eq!(
        window, 300_000,
        "托管模型查不到用户配置的窗口值就会按 8192 裁剪历史"
    );
}

#[test]
fn managed_embedding_endpoints_are_distinct_from_the_chat_family() {
    // 向量透传端点、向量目录端点与对话端点三者互不相同：
    // 把向量目录推导成对话目录会让用户选到不能对话的模型，
    // 把向量透传推导成对话透传的子路径会让请求发到错误端点。
    let backend = "https://api.taim.app";

    assert_eq!(
        crate::managed_embedding_root(backend),
        "https://api.taim.app/app-api/ai/v1/embeddings"
    );
    assert_eq!(
        crate::managed_embedding_models_root(backend),
        "https://api.taim.app/app-api/ai/v1/embedding-models"
    );
    assert_eq!(
        crate::managed_chat_root(backend),
        "https://api.taim.app/app-api/ai/v1/chat"
    );
    // 目录端点不能是向量透传端点的固定替换：那会落到对话目录。
    assert_ne!(
        crate::managed_embedding_models_root(backend),
        crate::managed_chat_root(backend).replace("/chat", "/models")
    );
}

#[test]
fn managed_embedding_roots_tolerate_a_trailing_slash() {
    // 后端根来自配置，可能带尾斜杠；不修剪会拼出双斜杠路径。
    let backend = "https://api.taim.app/";

    assert_eq!(
        crate::managed_embedding_root(backend),
        "https://api.taim.app/app-api/ai/v1/embeddings"
    );
    assert_eq!(
        crate::managed_embedding_models_root(backend),
        "https://api.taim.app/app-api/ai/v1/embedding-models"
    );
}
