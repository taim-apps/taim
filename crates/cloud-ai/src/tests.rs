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
        taim_context_window: None,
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
fn cloud_provider_groups_carry_the_managed_dimension_key_and_display_names() {
    let catalog = BackendModelCatalog::from_entries(vec![
        BackendModelEntry {
            taim_platform: "ZhiPu".to_string(),
            taim_display_name: "GLM-5.3-Flash".to_string(),
            ..entry("glm-5.3-flash", BackendProtocol::OpenaiCompatible, 21)
        },
        BackendModelEntry {
            taim_platform: "ZhiPu".to_string(),
            taim_display_name: "GLM-5.3".to_string(),
            ..entry("glm-5.3", BackendProtocol::OpenaiCompatible, 22)
        },
    ]);

    let groups = catalog.cloud_provider_groups();
    assert_eq!(groups.len(), 1);
    // 分组 id 必须与托管维度键一致：选中后写回 `active_provider_id`，
    // 两侧算法不同就会让云端模型选不中。
    assert_eq!(
        groups[0].id,
        crate::catalog::managed_provider_dimension("ZhiPu"),
        "分组 id 必须与托管维度键同源"
    );
    assert!(
        oxideterm_ai::is_managed_cloud_provider_id(&groups[0].id),
        "分组 id 必须落在托管前缀内"
    );
    // 模型标识是发请求用的，展示名是给人看的：两者不同，必须分别带出。
    assert_eq!(
        groups[0].models,
        vec![
            ("glm-5.3-flash".to_string(), "GLM-5.3-Flash".to_string()),
            ("glm-5.3".to_string(), "GLM-5.3".to_string()),
        ]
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
fn catalog_reads_the_context_window_the_backend_declares() {
    // 后端在模型目录里声明的窗口必须被读出来：客户端按模型标识推断可能与
    // 模型实际能力不符，模型换别名后推断直接失真。
    let body = serde_json::json!({
        "object": "list",
        "data": [
            {
                "id": "GLM-5.3-Flash",
                "owned_by": "ZhiPu",
                "taim_model_id": 65,
                "taim_platform": "ZhiPu",
                "taim_display_name": "GLM-5.3-Flash",
                "taim_protocol": "openai_compatible",
                "taim_context_window": 200000
            },
            {
                "id": "some-model-without-a-window",
                "owned_by": "ZhiPu",
                "taim_model_id": 66,
                "taim_platform": "ZhiPu",
                "taim_display_name": "某模型",
                "taim_protocol": "openai_compatible"
            }
        ]
    });

    let catalog = BackendModelCatalog::from_models_response(&body).unwrap();
    assert_eq!(
        catalog.entries()[0].taim_context_window,
        Some(200_000),
        "后端声明的窗口必须被读出"
    );
    assert_eq!(
        catalog.entries()[1].taim_context_window, None,
        "后端没给窗口时必须留空，客户端会自行按模型标识推断"
    );
}

#[test]
fn catalog_treats_a_null_context_window_as_unset() {
    // 后端未指定窗口时该键的值为 null（Jackson 序列化 Integer 空值的行为）。
    // null 必须解析成 None，不能解析失败让整份目录作废。
    let body = serde_json::json!({
        "object": "list",
        "data": [
            {
                "id": "GLM-5.3-Flash",
                "owned_by": "ZhiPu",
                "taim_model_id": 65,
                "taim_platform": "ZhiPu",
                "taim_display_name": "GLM-5.3-Flash",
                "taim_protocol": "openai_compatible",
                "taim_context_window": null
            }
        ]
    });

    let catalog = BackendModelCatalog::from_models_response(&body).unwrap();
    assert_eq!(
        catalog.entries()[0].taim_context_window, None,
        "null 窗口必须解析成未指定，不能让整份目录解析失败"
    );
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
        context_window: None,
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
        prompt_cache_key: None,
        input_usage: Default::default(),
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
        context_window: None,
        base_url: "https://api.example.test".to_string(),
        model: "deepseek-v4-pro".to_string(),
        api_key: None,
        max_response_tokens: None,
        reasoning_effort: Some("high".to_string()),
        safety_mode: oxideterm_ai::AiPolicySafetyMode::Default,
        profile_id: None,
        memory_context: None,
        memory_entry_ids: Vec::new(),
        prompt_cache_key: None,
        input_usage: Default::default(),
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
        context_window: None,
        base_url: "https://api.example.test".to_string(),
        model: "claude-sonnet-4-6".to_string(),
        api_key: None,
        max_response_tokens: None,
        reasoning_effort: None,
        safety_mode: oxideterm_ai::AiPolicySafetyMode::Default,
        profile_id: None,
        memory_context: None,
        memory_entry_ids: Vec::new(),
        prompt_cache_key: None,
        input_usage: Default::default(),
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
fn the_backend_catalog_window_reaches_the_stream_config() {
    // 后端模型目录给的窗口必须落到请求配置上：客户端按模型标识推断可能与
    // 模型实际能力不符，200K 级模型被当成 8K 时压缩请求的输出上限会压到
    // 256 token，开思考的模型把额度用尽后正文为空，压缩必然失败。
    let catalog = BackendModelCatalog::from_entries(vec![BackendModelEntry {
        taim_context_window: Some(200_000),
        ..entry("GLM-5.3-Flash", BackendProtocol::OpenaiCompatible, 65)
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
        provider_type: "glm".to_string(),
        protocol_type: None,
        context_window_provider: None,
        context_window: None,
        base_url: "https://api.example.test".to_string(),
        model: "GLM-5.3-Flash".to_string(),
        api_key: None,
        max_response_tokens: None,
        reasoning_effort: None,
        safety_mode: oxideterm_ai::AiPolicySafetyMode::Default,
        profile_id: None,
        memory_context: None,
        memory_entry_ids: Vec::new(),
        prompt_cache_key: None,
        input_usage: Default::default(),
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
        selected.context_window,
        Some(200_000),
        "后端目录给的窗口必须落到请求配置上，否则仍按模型标识推断"
    );
}

#[test]
fn a_catalog_without_a_window_leaves_the_window_unset() {
    // 后端未指定窗口时不能编一个值：客户端会按模型标识推断，
    // 编造会让未知窗口看起来像是已知窗口。
    let catalog = BackendModelCatalog::from_entries(vec![entry(
        "GLM-5.3-Flash",
        BackendProtocol::OpenaiCompatible,
        65,
    )]);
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
        provider_type: "glm".to_string(),
        protocol_type: None,
        context_window_provider: None,
        context_window: None,
        base_url: "https://api.example.test".to_string(),
        model: "GLM-5.3-Flash".to_string(),
        api_key: None,
        max_response_tokens: None,
        reasoning_effort: None,
        safety_mode: oxideterm_ai::AiPolicySafetyMode::Default,
        profile_id: None,
        memory_context: None,
        memory_entry_ids: Vec::new(),
        prompt_cache_key: None,
        input_usage: Default::default(),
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
        selected.context_window, None,
        "后端未给窗口时不得编造值，客户端会自行按模型标识推断"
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

/// 托管客户端必须真的把请求发出去，并带上认证与租户头。
///
/// 托管客户端在渲染期被调用，而 `reqwest` 的 `build()` 会同步加载系统原生根证书库，
/// macOS 上单次 0.7–3.5 秒。每次新建客户端会把整个 UI 事件循环卡住；复用代理
/// 运行时的池化客户端后，这条路径不再重建传输状态。
///
/// 这里断言的是可观察行为：托管客户端发出的请求确实到达服务端，并带着
/// `tenant-id` 与 `Authorization` 头——认证中间件与租户中间件都挂上了。
#[tokio::test]
async fn the_managed_client_sends_requests_with_the_tenant_and_auth_headers() {
    let _guard = session_lock().lock().await;
    let blob = token_store::SessionBlob {
        token: zeroize::Zeroizing::new("managed-access-token".into()),
        refresh_token: None,
        expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
        issued_at: chrono::Utc::now(),
        tenant_id: 162,
    };
    // 写不进钥匙串也不影响本用例：中间件读的是内存里的会话。
    let _ = token_store::install_session(&blob);

    let (base, server) = serve_one_request_head().await;
    let client = crate::build_managed_client(162).expect("the managed client must build");

    let _ = client
        .get(&base)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .expect("the request must reach the server");
    let head = server.await.expect("server task must finish");

    assert!(
        head.to_ascii_lowercase().contains("tenant-id: 162"),
        "托管请求必须带租户头,实际请求头: {head}"
    );
    assert!(
        head.to_ascii_lowercase()
            .contains("authorization: bearer managed-access-token"),
        "托管请求必须带当前会话令牌,实际请求头: {head}"
    );

    // 复位:会话存储是进程级共享量。
    let _ = token_store::clear();
}

/// 令牌轮转后，同一个托管客户端必须带新令牌。
///
/// 认证中间件逐请求从 `token-store` 读当前令牌，因此缓存或复用 HTTP 客户端
/// 都不影响令牌轮转——这一条正是「复用客户端」的前提。
#[tokio::test]
async fn the_managed_client_carries_the_rotated_token_without_being_rebuilt() {
    let _guard = session_lock().lock().await;
    let client = crate::build_managed_client(162).expect("the managed client must build");

    let install = |token: &str| {
        token_store::SessionBlob {
            token: zeroize::Zeroizing::new(token.into()),
            refresh_token: None,
            expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
            issued_at: chrono::Utc::now(),
            tenant_id: 162,
        }
    };
    let _ = token_store::install_session(&install("first-token"));

    let (first_base, first_server) = serve_one_request_head().await;
    let _ = client
        .get(&first_base)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .expect("the request must reach the server");
    let first_head = first_server.await.expect("server task must finish");
    assert!(
        first_head
            .to_ascii_lowercase()
            .contains("authorization: bearer first-token"),
        "首次请求必须带首次安装的令牌,实际请求头: {first_head}"
    );

    // 轮转令牌：同一个客户端对象，不重建。
    let _ = token_store::install_session(&install("rotated-token"));

    let (second_base, second_server) = serve_one_request_head().await;
    let _ = client
        .get(&second_base)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .expect("the request must reach the server");
    let second_head = second_server.await.expect("server task must finish");

    assert!(
        second_head
            .to_ascii_lowercase()
            .contains("authorization: bearer rotated-token"),
        "令牌轮转后同一客户端必须带新令牌,实际请求头: {second_head}"
    );
    assert!(
        !second_head.to_ascii_lowercase().contains("first-token"),
        "轮转后不得继续携带旧令牌,实际请求头: {second_head}"
    );

    let _ = token_store::clear();
}

/// 托管客户端的续期重放必须带上续期后的新令牌。
///
/// 拦截的具体错误：续期中间件挂在认证中间件的内层时，重放走内层链，不会再
/// 经过认证中间件，而它自己又摘掉了旧头——重放就成了匿名请求，后端再拒一次。
/// 续期做了，结果仍是「未登录」，而令牌其实已经换好了。
///
/// 断言：服务端第一次因旧令牌回 401，重放带新令牌后必须拿到 200。
#[tokio::test]
async fn the_managed_client_replays_with_the_renewed_token() {
    let _guard = session_lock().lock().await;

    // 装一个会把会话令牌轮转成 `renewed-token` 的续期器。
    struct RotatingRenewer;
    #[async_trait::async_trait]
    impl handle_api_client::SessionRenewer for RotatingRenewer {
        async fn renew(&self) -> Result<(), handle_api_client::RenewError> {
            let blob = token_store::SessionBlob {
                token: zeroize::Zeroizing::new("renewed-token".into()),
                refresh_token: None,
                expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
                issued_at: chrono::Utc::now(),
                tenant_id: 162,
            };
            token_store::install_session(&blob)
                .map_err(|_error| handle_api_client::RenewError::Fatal)
        }
    }
    process_runtime::install_session_renewer(std::sync::Arc::new(RotatingRenewer));

    let blob = token_store::SessionBlob {
        token: zeroize::Zeroizing::new("stale-token".into()),
        refresh_token: None,
        expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
        issued_at: chrono::Utc::now(),
        tenant_id: 162,
    };
    let _ = token_store::install_session(&blob);

    // 服务端第一次拒旧令牌,第二次必须见到新令牌才放行。
    let (base, server) = serve_token_checking().await;
    let client = crate::build_managed_client(162).expect("the managed client must build");

    let response = client
        .get(&base)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .expect("the request must reach the server");

    assert_eq!(
        response.status().as_u16(),
        200,
        "续期重放必须带上新令牌,否则后端会再拒一次"
    );

    let heads = server.await.expect("server task must finish");
    assert_eq!(heads.len(), 2, "未授权后必须重放一次请求");
    assert!(
        heads[1].to_ascii_lowercase().contains("bearer renewed-token"),
        "重放必须带续期后的令牌,实际请求头: {}",
        heads[1]
    );

    let _ = token_store::clear();
}

/// 起一个校验 `Authorization` 的服务端,返回基地址与每次收到的请求头。
///
/// 第一次请求无论带不带头都回 401；第二次必须带 `Bearer renewed-token` 才回
/// 200。这才是后端的真实行为：令牌不对就是拒绝。
async fn serve_token_checking() -> (String, tokio::task::JoinHandle<Vec<String>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind an ephemeral port");
    let addr = listener.local_addr().expect("read the bound address");
    let handle = tokio::spawn(async move {
        let mut heads = Vec::new();
        for round in 0..2 {
            let Ok(accepted) = listener.accept().await else {
                break;
            };
            let (mut stream, _) = accepted;
            let mut buf = [0u8; 4096];
            let mut head = String::new();
            loop {
                let n = stream.read(&mut buf).await.expect("read the request head");
                if n == 0 {
                    break;
                }
                head.push_str(&String::from_utf8_lossy(&buf[..n]));
                if head.contains("\r\n\r\n") {
                    break;
                }
            }
            heads.push(head.clone());
            // 第二次请求必须带续期后的令牌,否则按未授权拒绝。
            let authorized = round == 1 && head.contains("Bearer renewed-token");
            let status = if authorized {
                "200 OK"
            } else {
                "401 Unauthorized"
            };
            let _ = stream
                .write_all(
                    format!(
                        "HTTP/1.1 {status}\r\nContent-Length: 2\r\n\r\n{{}}"
                    )
                    .as_bytes(),
                )
                .await;
            let _ = stream.flush().await;
        }
        heads
    });
    (format!("http://{addr}"), handle)
}

/// 起一个只读一行请求头就应答的最小 HTTP 服务,返回基地址与收到的请求头。
async fn serve_one_request_head() -> (String, tokio::task::JoinHandle<String>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind an ephemeral port");
    let addr = listener.local_addr().expect("read the bound address");
    let handle = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept one request");
        let mut buf = [0u8; 4096];
        let mut head = String::new();
        // 头是分块到达的:读到空行(请求头结束)为止。
        loop {
            let n = stream.read(&mut buf).await.expect("read the request head");
            if n == 0 {
                break;
            }
            head.push_str(&String::from_utf8_lossy(&buf[..n]));
            if head.contains("\r\n\r\n") {
                break;
            }
        }
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
            .await;
        let _ = stream.flush().await;
        head
    });
    (format!("http://{addr}"), handle)
}

/// 会话存储的串行锁。
///
/// `token-store` 的当前会话是**进程级**的全局量：两个用例各自装上会话再清理，
/// 并行跑时一个用例的清理会把另一个用例刚装上的会话抹掉。
fn session_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}
