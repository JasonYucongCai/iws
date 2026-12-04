use std::borrow::Cow; // iws-deepseek function wire aliases 2026-12-01-23-06
use std::collections::{HashMap, HashSet}; // iws-deepseek function wire aliases 2026-12-01-23-06
use std::sync::Arc;

use async_trait::async_trait;
use iws_ipp::validation::{parse_json_strict, validate_payload};
use iws_utility::secret::SecretResolver;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256}; // iws-deepseek function wire aliases 2026-12-01-23-06

use crate::turns::{ModelTurn, ToolCall, TurnMessage, TurnResponse};
use crate::{
    BackendCapabilities, FinishReason, ModelBackend, ModelBackendConfigurationError,
    ModelBackendIdentity, ModelFault, ModelRequest, ModelResponse, OpenAiCompatibleBackend,
    OpenAiCompatibleConfig, TokenUsage,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApiType {
    Responses,
    #[default]
    ChatCompletions,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReasoningEffortFormat {
    Responses,
    ChatCompletions,
}

impl From<ApiType> for ReasoningEffortFormat {
    fn from(api_type: ApiType) -> Self {
        match api_type {
            ApiType::Responses => Self::Responses,
            ApiType::ChatCompletions => Self::ChatCompletions,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    Minimal,
    Low,
    Medium,
    High,
    Max,
}

#[cfg(test)]
mod metadata_tests {
    use super::{ApiType, ReasoningEffort, ReasoningEffortFormat};

    #[test]
    fn catalog_metadata_uses_the_declared_json_values() {
        assert_eq!(
            serde_json::to_string(&ApiType::ChatCompletions).unwrap(),
            "\"chat-completions\""
        );
        assert_eq!(
            serde_json::to_string(&ReasoningEffortFormat::Responses).unwrap(),
            "\"responses\""
        );
        assert_eq!(
            serde_json::to_string(&ReasoningEffort::Max).unwrap(),
            "\"max\""
        );
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    Deepseek,
    Openai,
    Anthropic,
    Grok,
    Custom,
    Copilot,
    Offline,
}

impl ProviderKind {
    pub const ALL: [Self; 5] = [
        Self::Deepseek,
        Self::Openai,
        Self::Anthropic,
        Self::Grok,
        Self::Custom,
    ];

    pub fn default_endpoint(self) -> Option<&'static str> {
        match self {
            Self::Deepseek => Some("https://api.deepseek.com"),
            Self::Openai => Some("https://api.openai.com/v1"),
            Self::Anthropic => Some("https://api.anthropic.com/v1"),
            Self::Grok => Some("https://api.x.ai/v1"),
            Self::Custom | Self::Copilot | Self::Offline => None,
        }
    }

    pub fn credential_variable(self) -> &'static str {
        match self {
            Self::Deepseek => "DEEPSEEK_API_KEY",
            Self::Openai => "OPENAI_API_KEY",
            Self::Anthropic => "ANTHROPIC_API_KEY",
            Self::Grok => "XAI_API_KEY",
            Self::Custom | Self::Copilot | Self::Offline => "CUSTOM_API_KEY",
        }
    }

    pub fn from_vendor(vendor: &str) -> Option<Self> {
        match vendor {
            "deepseek" => Some(Self::Deepseek),
            "openai" => Some(Self::Openai),
            "anthropic" => Some(Self::Anthropic),
            "grok" => Some(Self::Grok),
            "customendpoint" | "custom" => Some(Self::Custom),
            "copilot" => Some(Self::Copilot),
            "offline" => Some(Self::Offline),
            _ => None,
        }
    }

    pub fn vendor(self) -> &'static str {
        match self {
            Self::Deepseek => "deepseek",
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
            Self::Grok => "grok",
            Self::Custom => "customendpoint",
            Self::Copilot => "copilot",
            Self::Offline => "offline",
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LocalBackendSpec {
    pub provider: ProviderKind,
    pub model: String,
    pub endpoint: Option<String>,
    pub model_name: String,
    pub api_type: ApiType,
    pub input_cost_per_1k: Option<f64>,
    pub output_cost_per_1k: Option<f64>,
    pub tool_calling: bool,
    pub vision: bool,
    pub max_input_tokens: u64,
    pub max_output_tokens: u32,
    pub thinking: bool,
    pub supports_reasoning_effort: Vec<ReasoningEffort>,
    pub reasoning_effort_format: Option<ReasoningEffortFormat>,
    pub default_reasoning_effort: Option<ReasoningEffort>,
}

impl Default for LocalBackendSpec {
    fn default() -> Self {
        Self {
            provider: ProviderKind::default(),
            model: String::new(),
            endpoint: None,
            model_name: String::new(),
            api_type: ApiType::default(),
            input_cost_per_1k: None,
            output_cost_per_1k: None,
            tool_calling: true,
            vision: false,
            max_input_tokens: 131072,
            max_output_tokens: 4096,
            thinking: false,
            supports_reasoning_effort: Vec::new(),
            reasoning_effort_format: None,
            default_reasoning_effort: None,
        }
    }
}

impl LocalBackendSpec {
    pub fn normalized(mut self) -> Result<Self, ModelBackendConfigurationError> {
        self.model = self.model.trim().to_owned();
        self.model_name = self.model_name.trim().to_owned();
        if self.model_name.is_empty() {
            self.model_name = self.model.clone();
        }
        use ReasoningEffort::{High, Low, Max, Medium, Minimal};
        if self.supports_reasoning_effort.is_empty()
            && (self.thinking || self.default_reasoning_effort.is_some())
        {
            self.supports_reasoning_effort = match (self.provider, self.api_type) {
                (ProviderKind::Deepseek, _) => vec![Low, High, Max],
                (ProviderKind::Openai, ApiType::Responses) => vec![Low, Medium, High],
                (ProviderKind::Openai, ApiType::ChatCompletions) => {
                    vec![Minimal, Low, Medium, High]
                }
                (ProviderKind::Grok, _) => vec![Low, High],
                (ProviderKind::Custom | ProviderKind::Copilot, _) => {
                    self.default_reasoning_effort.into_iter().collect()
                }
                (ProviderKind::Anthropic | ProviderKind::Offline, _) => Vec::new(),
            };
        }
        if !self.supports_reasoning_effort.is_empty()
            && (self.provider == ProviderKind::Deepseek || self.reasoning_effort_format.is_none())
        {
            self.reasoning_effort_format = Some(self.api_type.into());
        }
        if self.model.is_empty()
            || self.model.len() > 128
            || self.model.chars().any(char::is_control)
            || self.model_name.len() > 128
            || self.model_name.chars().any(char::is_control)
            || [self.input_cost_per_1k, self.output_cost_per_1k]
                .into_iter()
                .flatten()
                .any(|price| !price.is_finite() || price < 0.0)
            || self.max_input_tokens == 0
            || self.max_output_tokens == 0
            || self.supports_reasoning_effort.len() > 5
            || self
                .default_reasoning_effort
                .is_some_and(|effort| !self.supports_reasoning_effort.contains(&effort))
        {
            return Err(ModelBackendConfigurationError::InvalidLimits);
        }
        if self.provider != ProviderKind::Offline {
            let endpoint = self
                .endpoint
                .as_deref()
                .or_else(|| self.provider.default_endpoint())
                .map(str::trim)
                .filter(|value| !value.is_empty() && value.len() <= 2048)
                .ok_or(ModelBackendConfigurationError::InvalidEndpoint)?;
            let url = url::Url::parse(endpoint)
                .map_err(|_| ModelBackendConfigurationError::InvalidEndpoint)?;
            let loopback = match url.host() {
                Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            };
            if url.host().is_none()
                || !(url.scheme() == "https" || url.scheme() == "http" && loopback)
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err(ModelBackendConfigurationError::InvalidEndpoint);
            }
            self.endpoint = Some(url.as_str().trim_end_matches('/').to_owned());
        } else if self
            .endpoint
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        {
            return Err(ModelBackendConfigurationError::InvalidEndpoint);
        } else {
            self.endpoint = None;
        }
        Ok(self)
    }
}

pub fn budgeted_local_limits(
    request_bytes: usize,
    output_tokens: u32,
    input_price: f64,
    output_price: f64,
    budget: f64,
) -> Result<(usize, u32), ModelBackendConfigurationError> {
    if (request_bytes as f64 * input_price + output_tokens as f64 * output_price) / 1000.0 <= budget
    {
        return Ok((request_bytes, output_tokens));
    }
    let capped_output = if output_price > 0.0 {
        output_tokens.min((budget * 490.0 / output_price).floor() as u32)
    } else {
        output_tokens
    };
    let remaining = budget * 990.0 - f64::from(capped_output) * output_price;
    let capped_input = if input_price > 0.0 {
        request_bytes.min((remaining / input_price).floor() as usize)
    } else {
        request_bytes
    };
    if capped_input < 1024 || capped_output < 64 {
        return Err(ModelBackendConfigurationError::BudgetInsufficient);
    }
    Ok((capped_input, capped_output))
}

#[cfg(test)]
#[test]
fn managed_backends_infer_provider_reasoning_from_thinking_and_default() {
    let spec = LocalBackendSpec {
        provider: ProviderKind::Deepseek,
        model: "deepseek-v4-pro".into(),
        thinking: true,
        api_type: ApiType::Responses,
        ..LocalBackendSpec::default()
    };
    let backend = spec.clone().normalized().unwrap();
    assert_eq!(
        backend.supports_reasoning_effort,
        vec![
            ReasoningEffort::Low,
            ReasoningEffort::High,
            ReasoningEffort::Max
        ]
    );
    assert_eq!(
        backend.reasoning_effort_format,
        Some(ReasoningEffortFormat::Responses)
    );
    assert!(
        LocalBackendSpec {
            default_reasoning_effort: Some(ReasoningEffort::Medium),
            ..spec
        }
        .normalized()
        .is_err()
    );
}

#[cfg(test)]
#[test]
fn managed_backends_bind_only_explicit_safe_endpoints_and_budgeted_limits() {
    let spec = LocalBackendSpec {
        provider: ProviderKind::Custom,
        model: " test-model ".into(),
        endpoint: Some("http://127.0.0.1:8792/v1/".into()),
        input_cost_per_1k: Some(0.003),
        output_cost_per_1k: Some(0.015),
        ..LocalBackendSpec::default()
    };
    let normalized = spec.clone().normalized().unwrap();
    assert_eq!(normalized.model, "test-model");
    assert_eq!(
        normalized.endpoint.as_deref(),
        Some("http://127.0.0.1:8792/v1")
    );
    for endpoint in [
        "http://remote.example/v1",
        "https://user:password@remote.example",
        "https://remote.example/?key=test",
    ] {
        assert!(
            (LocalBackendSpec {
                endpoint: Some(endpoint.into()),
                ..spec.clone()
            })
            .normalized()
            .is_err()
        );
    }
    assert_eq!(
        (LocalBackendSpec {
            provider: ProviderKind::Openai,
            endpoint: None,
            ..spec.clone()
        })
        .normalized()
        .unwrap()
        .endpoint
        .as_deref(),
        Some("https://api.openai.com/v1")
    );
    let (bytes, tokens) = budgeted_local_limits(
        65_536,
        4096,
        spec.input_cost_per_1k.unwrap(),
        spec.output_cost_per_1k.unwrap(),
        0.10,
    )
    .unwrap();
    assert!(bytes > 1024 && tokens > 3000);
    assert!(
        (bytes as f64 * spec.input_cost_per_1k.unwrap()
            + f64::from(tokens) * spec.output_cost_per_1k.unwrap())
            / 1000.0
            <= 0.10
    );
    assert!(budgeted_local_limits(65_536, 4096, 1.0, 100.0, 0.10).is_err());
}

pub struct ProviderBackend {
    kind: ProviderKind,
    transport: OpenAiCompatibleBackend,
}

impl ProviderBackend {
    fn wire_tool_name<'name>(&self, name: &'name str) -> Cow<'name, str> { // iws-deepseek function wire aliases 2026-12-01-23-06
        const PREFIX: &str = "iws_fn_"; // iws-deepseek reserve alias namespace 2026-12-01-23-06
        if self.kind != ProviderKind::Deepseek || (!name.is_empty() && name.len() <= 128 // iws-deepseek function wire aliases 2026-12-01-23-06
            && !name.starts_with(PREFIX) && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))) { // iws-deepseek function wire aliases 2026-12-01-23-06
            return Cow::Borrowed(name); // iws-deepseek preserve valid function names 2026-12-01-23-06
        } // iws-deepseek function wire aliases 2026-12-01-23-06
        Cow::Owned(format!("{PREFIX}{:x}", Sha256::digest(name.as_bytes()))) // iws-deepseek stable bounded function alias 2026-12-01-23-06
    } // iws-deepseek function wire aliases 2026-12-01-23-06

    fn wire_tool_description<'description>(&self, tool: &'description crate::turns::ModelTool) -> Cow<'description, str> { // iws-deepseek retain local tool labels 2026-12-01-23-08
        if self.wire_tool_name(&tool.name) == tool.name { // iws-deepseek retain local tool labels 2026-12-01-23-08
            Cow::Borrowed(&tool.description) // iws-deepseek retain local tool labels 2026-12-01-23-08
        } else { // iws-deepseek retain local tool labels 2026-12-01-23-08
            Cow::Owned(format!("IWS tool ID: {}. {}", tool.name, tool.description)) // iws-deepseek retain local tool labels 2026-12-01-23-08
        } // iws-deepseek retain local tool labels 2026-12-01-23-08
    } // iws-deepseek retain local tool labels 2026-12-01-23-08

    pub fn new(
        kind: ProviderKind,
        mut config: OpenAiCompatibleConfig,
        secrets: Arc<dyn SecretResolver>,
    ) -> Result<Self, ModelBackendConfigurationError> {
        if config.endpoint.is_empty() {
            config.endpoint = kind
                .default_endpoint()
                .ok_or(ModelBackendConfigurationError::InvalidEndpoint)?
                .to_owned();
        }
        if kind == ProviderKind::Deepseek && !config.supported_reasoning_effort.is_empty() {
            config.reasoning_effort_format = Some(config.api_type.into());
        }
        let original_endpoint = config.endpoint.clone();
        let mut transport = OpenAiCompatibleBackend::new(config, secrets)?;
        if kind == ProviderKind::Anthropic {
            let mut endpoint = url::Url::parse(&original_endpoint)
                .map_err(|_| ModelBackendConfigurationError::InvalidEndpoint)?;
            let path = endpoint.path().trim_end_matches('/');
            if !path.ends_with("/messages") {
                endpoint.set_path(&format!("{path}/messages"));
            }
            transport.endpoint = endpoint;
        }
        Ok(Self { kind, transport })
    }

    fn body(&self, turn: &ModelTurn) -> Result<Value, ModelFault> {
        let request = &turn.request;
        if request.request_id.trim().is_empty()
            || request.model_id != self.transport.config.model_id
            || request.max_output_tokens == 0
            || request.max_output_tokens > self.transport.config.max_output_tokens
        {
            return Err(ModelFault::InvalidRequest(
                "request identity or token limit is invalid".to_owned(),
            ));
        }
        self.validate_reasoning_effort(request.reasoning_effort)?;
        if !turn.tools.is_empty() && !self.transport.config.tool_calling {
            return Err(ModelFault::InvalidRequest(
                "tool calling is disabled for this model".to_owned(),
            ));
        }
        if self.transport.config.api_type == ApiType::Responses {
            return self.responses_body(turn);
        }
        let anthropic = self.kind == ProviderKind::Anthropic;
        let mut messages = OpenAiCompatibleBackend::provider_messages(request);
        let system: Vec<_> = messages
            .iter()
            .filter(|message| message["role"] == "system")
            .map(|message| message["content"].as_str().unwrap_or_default())
            .collect();
        let system = system.join("\n\n");
        if anthropic {
            messages.retain(|message| message["role"] != "system");
        }
        for message in &turn.conversation {
            messages.push(match message {
                TurnMessage::User { content } => json!({"role": "user", "content": content}),
                TurnMessage::Assistant { content, tool_calls, continuation } if anthropic => {
                    let blocks = if continuation.is_array() {
                        continuation.clone()
                    } else {
                        let mut blocks = Vec::new();
                        if !content.is_empty() { blocks.push(json!({"type": "text", "text": content})); }
                        blocks.extend(tool_calls.iter().map(|call| json!({"type": "tool_use", "id": call.call_id, "name": call.tool_id, "input": call.arguments})));
                        json!(blocks)
                    };
                    json!({"role": "assistant", "content": blocks})
                }
                TurnMessage::Assistant { content, tool_calls, continuation } => {
                    let mut message = json!({"role": "assistant", "content": content});
                    if !tool_calls.is_empty() {
                        message["tool_calls"] = json!(tool_calls.iter().map(|call| json!({"id": call.call_id, "type": "function", "function": {"name": self.wire_tool_name(&call.tool_id), "arguments": call.arguments.to_string()}})).collect::<Vec<_>>()); // iws-deepseek replay function alias 2026-12-01-23-06
                    }
                    if self.kind == ProviderKind::Deepseek && continuation.is_string() {
                        message["reasoning_content"] = continuation.clone();
                    }
                    message
                }
                TurnMessage::ToolResult { call_id, content, is_error } if anthropic => json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": call_id, "content": content, "is_error": is_error}]}),
                TurnMessage::ToolResult { call_id, content, .. } => json!({"role": "tool", "tool_call_id": call_id, "content": content}),
            });
        }
        let mut body = json!({"model": request.model_id, "messages": messages, "stream": false});
        body[if self.kind == ProviderKind::Openai {
            "max_completion_tokens"
        } else {
            "max_tokens"
        }] = json!(request.max_output_tokens);
        if anthropic && !system.is_empty() {
            body["system"] = json!(system);
        }
        if let Some(effort) = request.reasoning_effort {
            match self.transport.config.reasoning_effort_format {
                Some(ReasoningEffortFormat::ChatCompletions) => {
                    body["reasoning_effort"] = json!(effort);
                }
                Some(ReasoningEffortFormat::Responses) => {
                    body["reasoning"] = json!({"effort": effort});
                }
                None => {
                    return Err(ModelFault::InvalidRequest(
                        "reasoning effort format is not configured for this model".to_owned(),
                    ));
                }
            }
        }
        if !turn.tools.is_empty() {
            body["tools"] = json!(turn.tools.iter().map(|tool| {
                if anthropic { json!({"name": tool.name, "description": tool.description, "input_schema": tool.parameters}) }
                else { json!({"type": "function", "function": {"name": self.wire_tool_name(&tool.name), "description": self.wire_tool_description(tool), "parameters": tool.parameters}}) } // iws-deepseek chat function alias 2026-12-01-23-08
            }).collect::<Vec<_>>());
        }
        if let Some(schema) = &request.response_schema {
            if !self.transport.config.structured_output {
                return Err(ModelFault::InvalidRequest(
                    "structured output is disabled".to_owned(),
                ));
            }
            if anthropic {
                body["output_config"] =
                    json!({"format": {"type": "json_schema", "schema": schema}});
            } else if self.kind == ProviderKind::Deepseek {
                body["response_format"] = json!({"type": "json_object"});
                body["messages"].as_array_mut().unwrap().insert(0, json!({"role": "system", "content": format!("Return JSON matching this schema: {schema}")}));
            } else {
                body["response_format"] = json!({"type": "json_schema", "json_schema": {"name": "ipp_result", "strict": true, "schema": schema}});
            }
        }
        Ok(body)
    }

    fn validate_reasoning_effort(&self, effort: Option<ReasoningEffort>) -> Result<(), ModelFault> {
        if let Some(effort) = effort
            && (self.transport.config.reasoning_effort_format.is_none()
                || !self
                    .transport
                    .config
                    .supported_reasoning_effort
                    .contains(&effort))
        {
            return Err(ModelFault::InvalidRequest(
                "reasoning effort is not supported by this model".to_owned(),
            ));
        }
        Ok(())
    }

    fn responses_body(&self, turn: &ModelTurn) -> Result<Value, ModelFault> {
        let request = &turn.request;
        let mut input = OpenAiCompatibleBackend::provider_messages(request)
            .into_iter()
            .map(|message| {
                let role = message["role"].as_str().unwrap_or("user");
                json!({"role": role, "content": message["content"]})
            })
            .collect::<Vec<_>>();
        for message in &turn.conversation {
            match message {
                TurnMessage::User { content } => {
                    input.push(json!({"role": "user", "content": content}));
                }
                TurnMessage::Assistant {
                    content,
                    tool_calls,
                    continuation,
                } => {
                    if let Some(items) = continuation.as_array() {
                        input.extend(items.iter().cloned());
                    } else {
                        if !content.is_empty() {
                            input.push(json!({
                                "type": "message",
                                "role": "assistant",
                                "content": [{"type": "output_text", "text": content}]
                            }));
                        }
                        input.extend(tool_calls.iter().map(|call| {
                            json!({
                                "type": "function_call",
                                "call_id": call.call_id,
                                "name": self.wire_tool_name(&call.tool_id), // iws-deepseek replay function alias 2026-12-01-23-06
                                "arguments": call.arguments.to_string()
                            })
                        }));
                    }
                }
                TurnMessage::ToolResult {
                    call_id, content, ..
                } => input.push(json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": content
                })),
            }
        }

        let mut body = json!({
            "model": request.model_id,
            "input": input,
            "max_output_tokens": request.max_output_tokens,
            "stream": false,
            "store": false
        });
        if let Some(effort) = request.reasoning_effort {
            match self.transport.config.reasoning_effort_format {
                Some(ReasoningEffortFormat::Responses) => {
                    body["reasoning"] = json!({"effort": effort});
                }
                Some(ReasoningEffortFormat::ChatCompletions) => {
                    body["reasoning_effort"] = json!(effort);
                }
                None => {
                    return Err(ModelFault::InvalidRequest(
                        "reasoning effort format is not configured for this model".to_owned(),
                    ));
                }
            }
        }
        if !turn.tools.is_empty() {
            if !self.transport.config.tool_calling {
                return Err(ModelFault::InvalidRequest(
                    "tool calling is disabled for this model".to_owned(),
                ));
            }
            body["tools"] = json!(
                turn.tools
                    .iter()
                    .map(|tool| json!({
                        "type": "function",
                        "name": self.wire_tool_name(&tool.name), // iws-deepseek Responses function alias 2026-12-01-23-06
                        "description": self.wire_tool_description(tool), // iws-deepseek retain local tool labels 2026-12-01-23-08
                        "parameters": tool.parameters,
                        "strict": false
                    }))
                    .collect::<Vec<_>>()
            );
            body["tool_choice"] = json!("auto");
        }
        if let Some(schema) = &request.response_schema {
            if !self.transport.config.structured_output {
                return Err(ModelFault::InvalidRequest(
                    "structured output is disabled".to_owned(),
                ));
            }
            body["text"] = json!({"format": {
                "type": "json_schema",
                "name": "ipp_result",
                "strict": true,
                "schema": schema
            }});
        }
        Ok(body)
    }
}

#[async_trait]
impl ModelBackend for ProviderBackend {
    fn backend_id(&self) -> &str {
        &self.transport.config.backend_id
    }

    fn identity(&self) -> ModelBackendIdentity {
        let api_contract_id = match (self.kind, self.transport.config.api_type) {
            (ProviderKind::Anthropic, ApiType::ChatCompletions) => "anthropic.messages",
            (_, ApiType::Responses) => "openai-compatible.responses",
            (_, ApiType::ChatCompletions) => "openai-compatible.chat-completions",
        };
        ModelBackendIdentity {
            provider_id: Some(self.kind.vendor().to_owned()),
            api_contract_id: Some(api_contract_id.to_owned()),
            ..ModelBackendIdentity::default()
        }
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            buffered_output: true,
            structured_output: self.transport.config.structured_output,
            tool_calls: self.transport.config.tool_calling,
            cancellation: false,
        }
    }

    fn max_output_tokens(&self) -> Option<u32> {
        Some(self.transport.config.max_output_tokens)
    }

    async fn complete(&self, request: ModelRequest) -> Result<ModelResponse, ModelFault> {
        let response_schema = request.response_schema.clone();
        let response = self
            .complete_turn(ModelTurn {
                request,
                tools: Vec::new(),
                conversation: Vec::new(),
            })
            .await?
            .response;
        // A one-shot response has no Agent stop gate to decide whether it is final.
        if response.finish_reason == FinishReason::Stop
            && let Some(schema) = response_schema
        {
            let parsed = parse_json_strict(response.content.as_bytes())
                .map_err(|_| ModelFault::OutputSchemaMismatch)?;
            validate_payload(&schema, &parsed).map_err(|_| ModelFault::OutputSchemaMismatch)?;
        }
        Ok(response)
    }

    async fn complete_turn(&self, turn: ModelTurn) -> Result<TurnResponse, ModelFault> {
        let mut offered = HashMap::new(); // iws-deepseek bind function aliases to offered tools 2026-12-01-23-06
        for tool in &turn.tools { // iws-deepseek bind function aliases to offered tools 2026-12-01-23-06
            if offered.insert(self.wire_tool_name(&tool.name), tool.name.as_str()).is_some() { // iws-deepseek reject ambiguous function alias 2026-12-01-23-06
                return Err(ModelFault::InvalidRequest("duplicate provider function name".to_owned())); // iws-deepseek reject ambiguous function alias 2026-12-01-23-06
            } // iws-deepseek reject ambiguous function alias 2026-12-01-23-06
        } // iws-deepseek bind function aliases to offered tools 2026-12-01-23-06
        let body = self.body(&turn)?;
        let encoded = serde_json::to_vec(&body).map_err(|_| ModelFault::InvalidResponse)?;
        let value = self
            .transport
            .send_body(
                encoded,
                turn.request.max_output_tokens,
                self.kind == ProviderKind::Anthropic,
            )
            .await?;
        let mut response = decode_with_api_type( // iws-deepseek restore Executor tool IDs 2026-12-01-23-06
            self.kind,
            self.transport.config.api_type,
            &turn.request.request_id,
            value,
        )?;
        let mut ids = HashSet::new();
        for call in &mut response.tool_calls { // iws-deepseek restore Executor tool IDs 2026-12-01-23-06
            if call.call_id.is_empty()
                || !ids.insert(&call.call_id)
                || !call.arguments.is_object()
            {
                return Err(ModelFault::InvalidResponse);
            }
            let tool_id = offered.get(call.tool_id.as_str()).ok_or(ModelFault::InvalidResponse)?; // iws-deepseek reject unoffered provider tool calls 2026-12-01-23-06
            call.tool_id = (*tool_id).to_owned(); // iws-deepseek restore Executor tool IDs 2026-12-01-23-06
        }
        Ok(response)
    }
}

#[cfg(test)]
fn decode(kind: ProviderKind, request_id: &str, value: Value) -> Result<TurnResponse, ModelFault> {
    decode_with_api_type(kind, ApiType::ChatCompletions, request_id, value)
}

fn decode_with_api_type(
    kind: ProviderKind,
    api_type: ApiType,
    request_id: &str,
    value: Value,
) -> Result<TurnResponse, ModelFault> {
    if api_type == ApiType::Responses {
        return decode_responses(request_id, value);
    }
    let mut calls = Vec::new();
    let content;
    let reason;
    let continuation;
    let usage;
    if kind == ProviderKind::Anthropic {
        let blocks = value["content"]
            .as_array()
            .ok_or(ModelFault::InvalidResponse)?;
        let mut texts = Vec::new();
        for block in blocks {
            match block["type"].as_str() {
                Some("text") => texts.push(
                    block["text"]
                        .as_str()
                        .ok_or(ModelFault::InvalidResponse)?
                        .to_owned(),
                ),
                Some("tool_use") => calls.push(ToolCall {
                    call_id: string(block, "id")?,
                    tool_id: string(block, "name")?,
                    arguments: block["input"].clone(),
                }),
                Some("thinking" | "redacted_thinking") => {}
                _ => return Err(ModelFault::InvalidResponse),
            }
        }
        content = texts.join("\n");
        reason = string(&value, "stop_reason")?;
        continuation = value["content"].clone();
        usage = value
            .get("usage")
            .filter(|usage| !usage.is_null())
            .map(|usage| {
                let mut input_tokens = usage["input_tokens"]
                    .as_u64()
                    .ok_or(ModelFault::InvalidResponse)?;
                for field in ["cache_read_input_tokens", "cache_creation_input_tokens"] {
                    let cache_tokens = usage
                        .get(field)
                        .filter(|value| !value.is_null())
                        .map(|value| value.as_u64().ok_or(ModelFault::InvalidResponse))
                        .transpose()?
                        .unwrap_or_default();
                    input_tokens = input_tokens
                        .checked_add(cache_tokens)
                        .ok_or(ModelFault::InvalidResponse)?;
                }
                Ok::<TokenUsage, ModelFault>(TokenUsage { // iws-llm fix provider usage error inference on Rust 1.100 2026-12-03-09-34
                    input_tokens,
                    output_tokens: usage["output_tokens"]
                        .as_u64()
                        .ok_or(ModelFault::InvalidResponse)?,
                })
            })
            .transpose()?;
    } else {
        let choice = value["choices"]
            .as_array()
            .and_then(|choices| choices.first())
            .ok_or(ModelFault::InvalidResponse)?;
        let message = &choice["message"];
        content = message["refusal"]
            .as_str()
            .or_else(|| message["content"].as_str())
            .unwrap_or_default()
            .to_owned();
        reason = if message["refusal"].is_string() {
            "content_filter".to_owned()
        } else {
            string(choice, "finish_reason")?
        };
        if let Some(tool_calls) = message.get("tool_calls").filter(|calls| !calls.is_null()) {
            for call in tool_calls.as_array().ok_or(ModelFault::InvalidResponse)? {
                if call["type"] != "function" {
                    return Err(ModelFault::InvalidResponse);
                }
                calls.push(ToolCall {
                    call_id: string(call, "id")?,
                    tool_id: string(&call["function"], "name")?,
                    arguments: parse_json_strict(
                        string(&call["function"], "arguments")?.as_bytes(),
                    )
                    .map_err(|_| ModelFault::InvalidResponse)?,
                });
            }
        }
        continuation = message["reasoning_content"].clone();
        usage = value
            .get("usage")
            .filter(|usage| !usage.is_null())
            .map(|usage| {
                Ok::<TokenUsage, ModelFault>(TokenUsage { // iws-llm fix Responses usage error inference on Rust 1.100 2026-12-03-09-34
                    input_tokens: usage["prompt_tokens"]
                        .as_u64()
                        .ok_or(ModelFault::InvalidResponse)?,
                    output_tokens: usage["completion_tokens"]
                        .as_u64()
                        .ok_or(ModelFault::InvalidResponse)?,
                })
            })
            .transpose()?;
    }
    let finish_reason = match reason.as_str() {
        "stop" | "end_turn" | "stop_sequence" => FinishReason::Stop,
        "tool_calls" | "tool_use" if !calls.is_empty() => FinishReason::Stop,
        "length" | "max_tokens" | "model_context_window_exceeded" => FinishReason::Length,
        "content_filter" | "refusal" => FinishReason::Refusal,
        "insufficient_system_resource" | "aborted" => return Err(ModelFault::Unavailable),
        _ => return Err(ModelFault::InvalidResponse),
    };
    if !calls.is_empty()
        && !matches!(
            reason.as_str(),
            "tool_calls" | "tool_use" | "length" | "max_tokens"
        )
    {
        return Err(ModelFault::InvalidResponse);
    }
    if calls.is_empty() && content.is_empty() && finish_reason == FinishReason::Stop {
        return Err(ModelFault::InvalidResponse);
    }
    Ok(TurnResponse {
        response: ModelResponse {
            request_id: request_id.to_owned(),
            content,
            finish_reason,
            usage,
        },
        tool_calls: calls,
        continuation,
    })
}

fn decode_responses(request_id: &str, value: Value) -> Result<TurnResponse, ModelFault> {
    let output = value["output"]
        .as_array()
        .ok_or(ModelFault::InvalidResponse)?;
    let mut content = Vec::new();
    let mut calls = Vec::new();
    let mut refused = false;
    for item in output {
        match item["type"].as_str() {
            Some("message") => {
                let blocks = item["content"]
                    .as_array()
                    .ok_or(ModelFault::InvalidResponse)?;
                for block in blocks {
                    match block["type"].as_str() {
                        Some("output_text") => content.push(string(block, "text")?),
                        Some("refusal") => {
                            refused = true;
                            content.push(string(block, "refusal")?);
                        }
                        Some("summary_text" | "reasoning_text") => {}
                        _ => return Err(ModelFault::InvalidResponse),
                    }
                }
            }
            Some("function_call") => calls.push(ToolCall {
                call_id: string(item, "call_id")?,
                tool_id: string(item, "name")?,
                arguments: parse_json_strict(string(item, "arguments")?.as_bytes())
                    .map_err(|_| ModelFault::InvalidResponse)?,
            }),
            Some("reasoning") => {}
            _ => return Err(ModelFault::InvalidResponse),
        }
    }
    let status = string(&value, "status")?;
    let finish_reason = if refused {
        FinishReason::Refusal
    } else {
        match status.as_str() {
            "completed" => FinishReason::Stop,
            "incomplete" => FinishReason::Length,
            "failed" => return Err(ModelFault::Rejected),
            _ => return Err(ModelFault::InvalidResponse),
        }
    };
    if calls.is_empty() && content.is_empty() && finish_reason == FinishReason::Stop {
        return Err(ModelFault::InvalidResponse);
    }
    let usage = value
        .get("usage")
        .filter(|usage| !usage.is_null())
        .map(|usage| {
            Ok::<TokenUsage, ModelFault>(TokenUsage { // iws-llm fix provider usage error inference on Rust 1.100 2026-12-03-09-34
                input_tokens: usage["input_tokens"]
                    .as_u64()
                    .ok_or(ModelFault::InvalidResponse)?,
                output_tokens: usage["output_tokens"]
                    .as_u64()
                    .ok_or(ModelFault::InvalidResponse)?,
            })
        })
        .transpose()?;
    Ok(TurnResponse {
        response: ModelResponse {
            request_id: request_id.to_owned(),
            content: content.join("\n"),
            finish_reason,
            usage,
        },
        tool_calls: calls,
        continuation: value["output"].clone(),
    })
}

fn string(value: &Value, key: &str) -> Result<String, ModelFault> {
    value[key]
        .as_str()
        .map(str::to_owned)
        .ok_or(ModelFault::InvalidResponse)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turns::ModelTool;
    use iws_utility::secret::{SecretFault, SecretReference, SecretValue};

    struct TestSecret;
    #[async_trait]
    impl SecretResolver for TestSecret {
        async fn resolve(&self, _: &SecretReference) -> Result<SecretValue, SecretFault> {
            Ok(SecretValue::new(b"mock-key".to_vec()))
        }
    }

    fn backend(kind: ProviderKind, endpoint: String) -> ProviderBackend {
        backend_with_structured_output(kind, endpoint, false)
    }

    fn backend_with_structured_output(
        kind: ProviderKind,
        endpoint: String,
        structured_output: bool,
    ) -> ProviderBackend {
        ProviderBackend::new(
            kind,
            OpenAiCompatibleConfig {
                backend_id: "test".to_owned(),
                endpoint,
                api_type: ApiType::ChatCompletions,
                model_id: "test-model".to_owned(),
                credential_ref: SecretReference::parse("secret://test").unwrap(),
                timeout_ms: 2000,
                max_request_bytes: 65536,
                max_response_bytes: 65536,
                max_output_tokens: 256,
                tool_calling: true,
                max_cost_per_call_usd: 1.0,
                input_cost_per_1k_tokens_usd: 0.0,
                output_cost_per_1k_tokens_usd: 0.0,
                pricing_known: true,
                pricing_ref: "test".to_owned(),
                reasoning_effort_format: None,
                supported_reasoning_effort: Vec::new(),
                structured_output,
            },
            Arc::new(TestSecret),
        )
        .unwrap()
    }

    #[test] // iws-llm reject finite per-call caps when provider pricing is unknown 2026-12-04-01-49
    fn unknown_provider_pricing_rejects_the_binding() { // iws-llm cover fail-closed construction 2026-12-04-01-49
        let result = ProviderBackend::new( // iws-llm validate the normal provider construction path 2026-12-04-01-49
            ProviderKind::Deepseek, // iws-llm exercise a remote provider binding without network access 2026-12-04-01-49
            OpenAiCompatibleConfig { // iws-llm supply the capped provider contract 2026-12-04-01-49
                backend_id: "test".to_owned(), // iws-llm use a bounded fixture identity 2026-12-04-01-49
                endpoint: "https://provider.example/v1".to_owned(), // iws-llm keep the fixture endpoint inert 2026-12-04-01-49
                api_type: ApiType::ChatCompletions, // iws-llm select the fixture API contract 2026-12-04-01-49
                model_id: "test-model".to_owned(), // iws-llm use a fixture model identity 2026-12-04-01-49
                credential_ref: SecretReference::parse("secret://test").unwrap(), // iws-llm use a non-resolved fixture reference 2026-12-04-01-49
                timeout_ms: 1000, // iws-llm provide a valid bounded timeout 2026-12-04-01-49
                max_request_bytes: 4096, // iws-llm provide a valid request ceiling 2026-12-04-01-49
                max_response_bytes: 4096, // iws-llm provide a valid response ceiling 2026-12-04-01-49
                max_output_tokens: 128, // iws-llm provide a valid output ceiling 2026-12-04-01-49
                tool_calling: false, // iws-llm keep tool capability outside this test 2026-12-04-01-49
                max_cost_per_call_usd: 0.10, // iws-llm retain a finite declared cost cap 2026-12-04-01-49
                input_cost_per_1k_tokens_usd: 0.0, // iws-llm represent unavailable rates without treating them as proof 2026-12-04-01-49
                output_cost_per_1k_tokens_usd: 0.0, // iws-llm represent unavailable rates without treating them as proof 2026-12-04-01-49
                pricing_known: false, // iws-llm reproduce the unknown-pricing condition 2026-12-04-01-49
                pricing_ref: "test".to_owned(), // iws-llm provide the required fixture reference 2026-12-04-01-49
                reasoning_effort_format: None, // iws-llm omit optional reasoning metadata 2026-12-04-01-49
                supported_reasoning_effort: Vec::new(), // iws-llm omit optional reasoning levels 2026-12-04-01-49
                structured_output: false, // iws-llm keep structured output outside this test 2026-12-04-01-49
            }, // iws-llm finish the fixture configuration 2026-12-04-01-49
            Arc::new(TestSecret), // iws-llm use a local resolver that is not invoked during construction 2026-12-04-01-49
        ); // iws-llm capture construction outcome without making a provider request 2026-12-04-01-49
        assert!(matches!( // iws-llm require the explicit unknown-pricing fault 2026-12-04-01-49
            result, // iws-llm inspect the provider construction outcome 2026-12-04-01-49
            Err(ModelBackendConfigurationError::PricingUnknown) // iws-llm ensure a finite cap is never bypassed 2026-12-04-01-49
        )); // iws-llm close the construction assertion 2026-12-04-01-49
    } // iws-llm close the unknown-pricing regression 2026-12-04-01-49

    #[test]
    fn provider_identity_preserves_binding_without_claiming_unpinned_versions() {
        let backend = backend(
            ProviderKind::Deepseek,
            "http://127.0.0.1:8792/v1".to_owned(),
        );

        assert_eq!(
            backend.identity(),
            ModelBackendIdentity {
                provider_id: Some("deepseek".to_owned()),
                model_revision: None,
                api_contract_id: Some("openai-compatible.chat-completions".to_owned()),
                api_version: None,
            }
        );
    }

    #[test]
    fn anthropic_cache_usage_rejects_malformed_or_overflowing_counts() {
        for usage in [
            json!({
                "input_tokens": u64::MAX,
                "cache_read_input_tokens": 1,
                "output_tokens": 1
            }),
            json!({
                "input_tokens": 1,
                "cache_creation_input_tokens": "1",
                "output_tokens": 1
            }),
        ] {
            let error = decode(
                ProviderKind::Anthropic,
                "round-1",
                json!({
                    "content": [{"type": "text", "text": "ok"}],
                    "stop_reason": "end_turn",
                    "usage": usage
                }),
            )
            .expect_err("invalid cache usage is not reported as a successful total");

            assert_eq!(error, ModelFault::InvalidResponse);
        }
    }

    fn turn() -> ModelTurn {
        ModelTurn {
            request: ModelRequest {
                request_id: "turn".to_owned(),
                model_id: "test-model".to_owned(),
                messages: vec![
                    iws_agentic::prompt::PromptSegment {
                        source: iws_agentic::prompt::PromptSource::TrustedInstructions,
                        text: "Trusted role".to_owned(),
                    },
                    iws_agentic::prompt::PromptSegment::untrusted_user("Read file"),
                ],
                max_output_tokens: 64,
                reasoning_effort: None,
                response_schema: None,
            },
            tools: vec![ModelTool {
                name: "read_file".to_owned(),
                description: "Read".to_owned(),
                parameters: json!({"type": "object"}),
            }],
            conversation: Vec::new(),
        }
    }

    #[test]
    fn reasoning_effort_format_is_independent_from_api_type() {
        let mut backend = backend(ProviderKind::Custom, "https://provider.example/v1".into());
        backend.transport.config.supported_reasoning_effort = vec![ReasoningEffort::High];
        backend.transport.config.reasoning_effort_format =
            Some(ReasoningEffortFormat::ChatCompletions);
        let mut request = turn();
        request.request.reasoning_effort = Some(ReasoningEffort::High);
        assert_eq!(backend.body(&request).unwrap()["reasoning_effort"], "high");

        backend.transport.config.api_type = ApiType::Responses;
        let body = backend.body(&request).unwrap();
        assert_eq!(body["reasoning_effort"], "high");
        assert!(body.get("reasoning").is_none());
    }

    #[tokio::test]
    async fn deepseek_uses_native_route_and_reasoning_format_for_each_api() {
        use axum::{Json, Router, http::StatusCode, routing::post};

        let router = Router::new()
            .route(
                "/responses",
                post(async |Json(body): Json<Value>| {
                    assert_eq!(body["reasoning"]["effort"], "high");
                    assert!(body.get("reasoning_effort").is_none());
                    assert!(body["input"].is_array());
                    StatusCode::UNAUTHORIZED
                }),
            )
            .route(
                "/chat/completions",
                post(async |Json(body): Json<Value>| {
                    assert_eq!(body["reasoning_effort"], "high");
                    assert!(body.get("reasoning").is_none());
                    assert!(body["messages"].is_array());
                    StatusCode::FORBIDDEN
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        for (api_type, supplied_format, fault) in [
            (
                ApiType::Responses,
                ReasoningEffortFormat::ChatCompletions,
                ModelFault::AuthenticationFailed,
            ),
            (
                ApiType::ChatCompletions,
                ReasoningEffortFormat::Responses,
                ModelFault::AccessDenied,
            ),
        ] {
            let mut config = backend(ProviderKind::Deepseek, endpoint.clone())
                .transport
                .config;
            config.api_type = api_type;
            config.reasoning_effort_format = Some(supplied_format);
            config.supported_reasoning_effort = vec![ReasoningEffort::High];
            let backend =
                ProviderBackend::new(ProviderKind::Deepseek, config, Arc::new(TestSecret)).unwrap();
            let mut turn = turn();
            turn.request.reasoning_effort = Some(ReasoningEffort::High);
            assert_eq!(backend.complete_turn(turn).await.unwrap_err(), fault);
        }
        server.abort();
    }

    #[test]
    fn responses_requests_and_tool_outputs_use_native_shapes() {
        let mut backend = backend(ProviderKind::Custom, "https://provider.example/v1".into());
        backend.transport.config.api_type = ApiType::Responses;
        backend.transport.config.reasoning_effort_format = Some(ReasoningEffortFormat::Responses);
        backend.transport.config.supported_reasoning_effort = vec![ReasoningEffort::Max];
        let mut request = turn();
        request.request.reasoning_effort = Some(ReasoningEffort::Max);
        request.conversation.push(TurnMessage::ToolResult {
            call_id: "call-1".to_owned(),
            content: "file contents".to_owned(),
            is_error: false,
        });

        let body = backend.body(&request).unwrap();
        assert_eq!(body["reasoning"]["effort"], "max");
        assert_eq!(body["input"][2]["type"], "function_call_output");
        assert_eq!(body["input"][2]["call_id"], "call-1");
        assert_eq!(body["tools"][0]["type"], "function");

        let decoded = decode_with_api_type(
            ProviderKind::Custom,
            ApiType::Responses,
            "turn",
            json!({
                "status": "completed",
                "output": [
                    {"type": "message", "content": [{"type": "output_text", "text": "Need a file."}]},
                    {"type": "function_call", "call_id": "call-1", "name": "read_file", "arguments": "{\"path\":\"a.txt\"}"}
                ],
                "usage": {"input_tokens": 9, "output_tokens": 4}
            }),
        )
        .unwrap();
        assert_eq!(decoded.tool_calls[0].tool_id, "read_file");
        assert_eq!(decoded.tool_calls[0].arguments["path"], "a.txt");
        assert_eq!(decoded.response.usage.unwrap().input_tokens, 9);
    }

    #[tokio::test] // iws-deepseek namespaced tool regression 2026-12-01-23-08
    async fn deepseek_responses_accepts_namespaced_tools_and_replays_the_alias() { // iws-deepseek namespaced tool regression 2026-12-01-23-08
        use axum::{Json, Router, http::StatusCode, routing::post}; // iws-deepseek namespaced tool regression 2026-12-01-23-08
        let router = Router::new().route("/responses", post(async |Json(body): Json<Value>| { // iws-deepseek namespaced tool regression 2026-12-01-23-08
            let tool = &body["tools"][0]; // iws-deepseek namespaced tool regression 2026-12-01-23-08
            let alias = tool["name"].as_str().unwrap_or_default(); // iws-deepseek namespaced tool regression 2026-12-01-23-08
            if alias.is_empty() || alias.len() > 128 || !alias.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) { // iws-deepseek reproduce provider 400 2026-12-01-23-08
                return (StatusCode::BAD_REQUEST, Json(json!({}))); // iws-deepseek reproduce provider 400 2026-12-01-23-08
            } // iws-deepseek reproduce provider 400 2026-12-01-23-08
            let input = body["input"].as_array().unwrap(); // iws-deepseek namespaced tool regression 2026-12-01-23-08
            if input.iter().any(|item| item["type"] == "function_call_output") { // iws-deepseek verify provider continuation 2026-12-01-23-08
                assert!(input.iter().any(|item| item["type"] == "function_call" && item["name"] == alias && item["call_id"] == "fixture-call")); // iws-deepseek verify provider continuation 2026-12-01-23-08
                return (StatusCode::OK, Json(json!({"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"done"}]}]}))); // iws-deepseek verify provider continuation 2026-12-01-23-08
            } // iws-deepseek verify provider continuation 2026-12-01-23-08
            let name = if alias == "read_file" { "iws_fn_not_offered" } else { alias }; // iws-deepseek reject unoffered alias regression 2026-12-01-23-08
            (StatusCode::OK, Json(json!({"status":"completed","output":[{"type":"function_call","call_id":"fixture-call","name":name,"arguments":"{}"}]}))) // iws-deepseek namespaced tool regression 2026-12-01-23-08
        })); // iws-deepseek namespaced tool regression 2026-12-01-23-08
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); // iws-deepseek namespaced tool regression 2026-12-01-23-08
        let endpoint = format!("http://{}", listener.local_addr().unwrap()); // iws-deepseek namespaced tool regression 2026-12-01-23-08
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() }); // iws-deepseek namespaced tool regression 2026-12-01-23-08
        let mut config = backend(ProviderKind::Deepseek, endpoint).transport.config; // iws-deepseek namespaced tool regression 2026-12-01-23-08
        config.api_type = ApiType::Responses; // iws-deepseek match failing managed profile 2026-12-01-23-08
        let backend = ProviderBackend::new(ProviderKind::Deepseek, config, Arc::new(TestSecret)).unwrap(); // iws-deepseek namespaced tool regression 2026-12-01-23-08
        let mut request = turn(); // iws-deepseek namespaced tool regression 2026-12-01-23-08
        assert_eq!(backend.complete_turn(request.clone()).await.unwrap_err(), ModelFault::InvalidResponse); // iws-deepseek reject unoffered alias regression 2026-12-01-23-08
        request.tools[0].name = "iws_si.catalog".to_owned(); // iws-deepseek reproduce namespaced SI tool 2026-12-01-23-08
        let first = backend.complete_turn(request.clone()).await.unwrap(); // iws-deepseek namespaced tool regression 2026-12-01-23-08
        assert_eq!(first.tool_calls[0].tool_id, "iws_si.catalog"); // iws-deepseek verify Executor receives exact identifier 2026-12-01-23-08
        request.conversation.push(TurnMessage::Assistant { content: first.response.content, tool_calls: first.tool_calls, continuation: first.continuation }); // iws-deepseek verify provider continuation 2026-12-01-23-08
        request.conversation.push(TurnMessage::ToolResult { call_id: "fixture-call".to_owned(), content: "{}".to_owned(), is_error: false }); // iws-deepseek verify provider continuation 2026-12-01-23-08
        assert_eq!(backend.complete_turn(request).await.unwrap().response.content, "done"); // iws-deepseek verify provider continuation 2026-12-01-23-08
        server.abort(); // iws-deepseek namespaced tool regression 2026-12-01-23-08
    } // iws-deepseek namespaced tool regression 2026-12-01-23-08

    #[test]
    fn models_reject_undeclared_reasoning_effort() {
        let backend = backend(ProviderKind::Custom, "https://provider.example/v1".into());
        let mut request = turn();
        request.request.reasoning_effort = Some(ReasoningEffort::High);
        assert!(matches!(
            backend.body(&request),
            Err(ModelFault::InvalidRequest(_))
        ));
    }

    #[tokio::test] //DeepSeek-V4-flash
    async fn a_200_kib_turn_body_is_admitted_once_the_budget_follows_the_model() {
        //DeepSeek-V4-flash
        // Reproduces the reported round-13 failure boundary: with a fixed 64 KiB //DeepSeek-V4-flash
        // cap a long turn is rejected; with the budget derived from a 1M-token //DeepSeek-V4-flash
        // model the same body is admitted and reaches the network layer. //DeepSeek-V4-flash
        fn budget_for(tokens: u64) -> usize {
            //DeepSeek-V4-flash
            usize::try_from(tokens.saturating_mul(4).clamp(64 * 1024, 8 * 1024 * 1024)).unwrap() //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
        async fn attempt(max_request_bytes: usize) -> ModelFault {
            //DeepSeek-V4-flash
            let transport = OpenAiCompatibleConfig {
                //DeepSeek-V4-flash
                backend_id: "test".to_owned(), //DeepSeek-V4-flash
                // Nothing listens here; only the local size gate is under test. //DeepSeek-V4-flash
                endpoint: "http://127.0.0.1:1/v1/chat/completions".to_owned(), //DeepSeek-V4-flash
                api_type: ApiType::ChatCompletions,                            //DeepSeek-V4-flash
                model_id: "test-model".to_owned(),                             //DeepSeek-V4-flash
                credential_ref: SecretReference::parse("secret://test").unwrap(), //DeepSeek-V4-flash
                timeout_ms: 500,                        //DeepSeek-V4-flash
                max_request_bytes,                      //DeepSeek-V4-flash
                max_response_bytes: 65536,              //DeepSeek-V4-flash
                max_output_tokens: 256,                 //DeepSeek-V4-flash
                tool_calling: true,                     //DeepSeek-V4-flash
                max_cost_per_call_usd: 1.0,             //DeepSeek-V4-flash
                input_cost_per_1k_tokens_usd: 0.0,      //DeepSeek-V4-flash
                output_cost_per_1k_tokens_usd: 0.0,     //DeepSeek-V4-flash
                pricing_known: true, //DeepSeek-V4-flash; iws-llm use a known zero-rate local fixture 2026-12-04-01-49
                pricing_ref: "test".to_owned(),         //DeepSeek-V4-flash
                reasoning_effort_format: None,          //DeepSeek-V4-flash
                supported_reasoning_effort: Vec::new(), //DeepSeek-V4-flash
                structured_output: false,               //DeepSeek-V4-flash
            }; //DeepSeek-V4-flash
            let backend = //DeepSeek-V4-flash
                ProviderBackend::new(ProviderKind::Deepseek, transport, Arc::new(TestSecret)) //DeepSeek-V4-flash
                    .unwrap(); //DeepSeek-V4-flash
            let mut turn = turn(); //DeepSeek-V4-flash
            for index in 0..8 {
                //DeepSeek-V4-flash
                turn.conversation.push(TurnMessage::ToolResult {
                    //DeepSeek-V4-flash
                    call_id: format!("call-{index}"), //DeepSeek-V4-flash
                    content: "x".repeat(200 * 1024 / 8), //DeepSeek-V4-flash
                    is_error: false,                  //DeepSeek-V4-flash
                }); //DeepSeek-V4-flash
            } //DeepSeek-V4-flash
            backend //DeepSeek-V4-flash
                .complete_turn(turn) //DeepSeek-V4-flash
                .await //DeepSeek-V4-flash
                .expect_err("no server is listening") //DeepSeek-V4-flash
        } //DeepSeek-V4-flash

        let old = attempt(64 * 1024).await; //DeepSeek-V4-flash
        assert!(
            //DeepSeek-V4-flash
            matches!(old, ModelFault::RequestTooLarge { .. }), //DeepSeek-V4-flash
            "the old 64 KiB cap must reject a 200 KiB turn: {old:?}"  //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
        let new = attempt(budget_for(1_000_000)).await; //DeepSeek-V4-flash
        assert!(
            //DeepSeek-V4-flash
            !matches!(new, ModelFault::RequestTooLarge { .. }), //DeepSeek-V4-flash
            "the derived budget must admit the same turn: {new:?}"  //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    #[tokio::test] //DeepSeek-V4-flash
    async fn oversized_turns_fail_with_a_distinct_request_too_large_fault() {
        //DeepSeek-V4-flash
        // A long agentic turn re-sends the whole conversation each round, so the //DeepSeek-V4-flash
        // body grows. This must be reported as its own fault, not a generic //DeepSeek-V4-flash
        // invalid request, so the UI can explain it. //DeepSeek-V4-flash
        let transport = OpenAiCompatibleConfig {
            //DeepSeek-V4-flash
            backend_id: "test".to_owned(), //DeepSeek-V4-flash
            endpoint: "https://provider.example/v1".to_owned(), //DeepSeek-V4-flash
            api_type: ApiType::ChatCompletions, //DeepSeek-V4-flash
            model_id: "test-model".to_owned(), //DeepSeek-V4-flash
            credential_ref: SecretReference::parse("secret://test").unwrap(), //DeepSeek-V4-flash
            timeout_ms: 2000,              //DeepSeek-V4-flash
            max_request_bytes: 1024,       //DeepSeek-V4-flash
            max_response_bytes: 65536,     //DeepSeek-V4-flash
            max_output_tokens: 256,        //DeepSeek-V4-flash
            tool_calling: true,            //DeepSeek-V4-flash
            max_cost_per_call_usd: 1.0,    //DeepSeek-V4-flash
            input_cost_per_1k_tokens_usd: 0.0, //DeepSeek-V4-flash
            output_cost_per_1k_tokens_usd: 0.0, //DeepSeek-V4-flash
            pricing_known: true, //DeepSeek-V4-flash; iws-llm use a known zero-rate local fixture 2026-12-04-01-49
            pricing_ref: "test".to_owned(), //DeepSeek-V4-flash
            reasoning_effort_format: None, //DeepSeek-V4-flash
            supported_reasoning_effort: Vec::new(), //DeepSeek-V4-flash
            structured_output: false,      //DeepSeek-V4-flash
        }; //DeepSeek-V4-flash
        let backend = //DeepSeek-V4-flash
            ProviderBackend::new(ProviderKind::Deepseek, transport, Arc::new(TestSecret)).unwrap(); //DeepSeek-V4-flash
        let mut turn = turn(); //DeepSeek-V4-flash
        turn.conversation.push(TurnMessage::ToolResult {
            //DeepSeek-V4-flash
            call_id: "call-1".to_owned(), //DeepSeek-V4-flash
            content: "x".repeat(4096),    //DeepSeek-V4-flash
            is_error: false,              //DeepSeek-V4-flash
        }); //DeepSeek-V4-flash

        let error = backend //DeepSeek-V4-flash
            .complete_turn(turn) //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .expect_err("an oversized request must be rejected locally"); //DeepSeek-V4-flash
        // The fault must identify both the request size and the configured limit. //DeepSeek-V4-flash
        match error {
            //DeepSeek-V4-flash
            ModelFault::RequestTooLarge { bytes, limit } => {
                //DeepSeek-V4-flash
                assert!(bytes > limit, "{bytes} should exceed {limit}"); //DeepSeek-V4-flash
                assert_eq!(limit, 1024); //DeepSeek-V4-flash
            } //DeepSeek-V4-flash
            other => panic!("expected RequestTooLarge, got {other:?}"), //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    #[tokio::test]
    async fn all_provider_profiles_use_native_tool_protocols_and_authentication() {
        use axum::{Json, Router, extract::State, http::HeaderMap, routing::post};
        async fn mock(
            State(kind): State<ProviderKind>,
            headers: HeaderMap,
            Json(body): Json<Value>,
        ) -> Json<Value> {
            assert_eq!(body["stream"], false);
            assert_eq!(
                body["tools"][0][if kind == ProviderKind::Anthropic {
                    "name"
                } else {
                    "type"
                }],
                if kind == ProviderKind::Anthropic {
                    "read_file"
                } else {
                    "function"
                }
            );
            if kind == ProviderKind::Anthropic {
                assert_eq!(headers["x-api-key"], "mock-key");
                assert_eq!(headers["anthropic-version"], "2023-06-01");
                assert_eq!(body["system"], "Trusted role");
                assert_eq!(body["messages"][0]["role"], "user");
                Json(
                    json!({"content": [{"type": "tool_use", "id": "call-1", "name": "read_file", "input": {"path": "README.md"}}], "stop_reason": "tool_use", "usage": {"input_tokens": 5, "output_tokens": 7}}),
                )
            } else {
                assert_eq!(headers["authorization"], "Bearer mock-key");
                Json(
                    json!({"choices": [{"finish_reason": "tool_calls", "message": {"content": null, "tool_calls": [{"type": "function", "id": "call-1", "function": {"name": "read_file", "arguments": "{\"path\":\"README.md\"}"}}]}}], "usage": {"prompt_tokens": 5, "completion_tokens": 7}}),
                )
            }
        }
        for kind in ProviderKind::ALL {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                axum::serve(
                    listener,
                    Router::new()
                        .route("/v1/chat/completions", post(mock))
                        .route("/v1/messages", post(mock))
                        .with_state(kind),
                )
                .await
                .unwrap();
            });
            let provider = backend(kind, endpoint);
            assert_eq!(
                provider.capabilities(),
                BackendCapabilities {
                    buffered_output: true,
                    structured_output: false,
                    tool_calls: true,
                    cancellation: false,
                }
            );
            let response = provider.complete_turn(turn()).await.unwrap();
            assert_eq!(response.tool_calls[0].arguments["path"], "README.md");
            assert_eq!(response.response.usage.unwrap().output_tokens, 7);
            server.abort();
        }
    }

    #[test]
    fn tool_continuations_round_trip_native_ids_and_opaque_blocks() {
        for kind in ProviderKind::ALL {
            let provider = backend(kind, "https://example.com/v1".to_owned());
            let response = if kind == ProviderKind::Anthropic {
                json!({
                    "content": [
                        {"type": "thinking", "thinking": "opaque reasoning", "signature": "sig"},
                        {"type": "tool_use", "id": "call-1", "name": "read_file",
                         "input": {"path": "README.md"}}
                    ],
                    "stop_reason": "tool_use"
                })
            } else {
                let mut message = json!({
                    "content": null,
                    "tool_calls": [{
                        "type": "function",
                        "id": "call-1",
                        "function": {"name": "read_file", "arguments": "{\"path\":\"README.md\"}"}
                    }]
                });
                if kind == ProviderKind::Deepseek {
                    message["reasoning_content"] = json!("opaque reasoning");
                }
                json!({
                    "choices": [{"finish_reason": "tool_calls", "message": message}]
                })
            };
            let decoded = decode(kind, "turn", response).unwrap();
            let mut request = turn();
            request.conversation = vec![
                TurnMessage::Assistant {
                    content: decoded.response.content,
                    tool_calls: decoded.tool_calls,
                    continuation: decoded.continuation,
                },
                TurnMessage::ToolResult {
                    call_id: "call-1".to_owned(),
                    content: "result".to_owned(),
                    is_error: false,
                },
            ];
            let body = provider.body(&request).unwrap();
            let messages = body["messages"].as_array().unwrap();
            let assistant = messages
                .iter()
                .find(|message| message["role"] == "assistant")
                .unwrap();
            if kind == ProviderKind::Anthropic {
                assert_eq!(assistant["content"][0]["thinking"], "opaque reasoning");
                assert_eq!(assistant["content"][1]["id"], "call-1");
                assert_eq!(
                    messages.last().unwrap()["content"][0]["tool_use_id"],
                    "call-1"
                );
            } else {
                assert_eq!(assistant["tool_calls"][0]["id"], "call-1");
                assert_eq!(messages.last().unwrap()["tool_call_id"], "call-1");
                if kind == ProviderKind::Deepseek {
                    assert_eq!(assistant["reasoning_content"], "opaque reasoning");
                }
            }
        }
    }

    #[test]
    fn provider_decoders_classify_invalid_empty_refused_and_truncated_results() {
        assert!(matches!(
            decode(ProviderKind::Openai, "turn", json!({"choices": []})),
            Err(ModelFault::InvalidResponse)
        ));
        assert!(matches!(
            decode(
                ProviderKind::Anthropic,
                "turn",
                json!({"content": "not-an-array", "stop_reason": "end_turn"})
            ),
            Err(ModelFault::InvalidResponse)
        ));
        assert!(matches!(
            decode(
                ProviderKind::Openai,
                "turn",
                json!({
                    "choices": [{
                        "finish_reason": "stop",
                        "message": {"content": ""}
                    }]
                })
            ),
            Err(ModelFault::InvalidResponse)
        ));
        assert!(matches!(
            decode(
                ProviderKind::Anthropic,
                "turn",
                json!({"content": [], "stop_reason": "end_turn"})
            ),
            Err(ModelFault::InvalidResponse)
        ));

        let openai_refusal = decode(
            ProviderKind::Openai,
            "turn",
            json!({
                "choices": [{
                    "finish_reason": "content_filter",
                    "message": {"content": null, "refusal": "Request declined"}
                }]
            }),
        )
        .unwrap();
        assert_eq!(openai_refusal.response.finish_reason, FinishReason::Refusal);
        assert_eq!(openai_refusal.response.content, "Request declined");

        let anthropic_refusal = decode(
            ProviderKind::Anthropic,
            "turn",
            json!({
                "content": [{"type": "text", "text": "Request declined"}],
                "stop_reason": "refusal"
            }),
        )
        .unwrap();
        assert_eq!(
            anthropic_refusal.response.finish_reason,
            FinishReason::Refusal
        );
        assert_eq!(anthropic_refusal.response.content, "Request declined");

        let openai_truncated = decode(
            ProviderKind::Openai,
            "turn",
            json!({
                "choices": [{
                    "finish_reason": "length",
                    "message": {"content": "{\"answer\":"}
                }]
            }),
        )
        .unwrap();
        assert_eq!(
            openai_truncated.response.finish_reason,
            FinishReason::Length
        );
        let anthropic_truncated = decode(
            ProviderKind::Anthropic,
            "turn",
            json!({
                "content": [{"type": "text", "text": "{\"answer\":"}],
                "stop_reason": "max_tokens"
            }),
        )
        .unwrap();
        assert_eq!(
            anthropic_truncated.response.finish_reason,
            FinishReason::Length
        );
    }

    #[test]
    fn providers_reject_structured_output_when_it_is_not_configured() {
        for kind in ProviderKind::ALL {
            let provider = backend(kind, "https://example.com/v1".to_owned());
            assert!(!provider.capabilities().structured_output);
            assert!(provider.capabilities().tool_calls);
            let mut request = turn();
            request.request.response_schema = Some(json!({"type": "object"}));
            assert!(matches!(
                provider.body(&request),
                Err(ModelFault::InvalidRequest(_))
            ));
        }
    }

    #[tokio::test]
    async fn all_provider_profiles_validate_configured_structured_output() {
        use axum::{Json, Router, extract::State, routing::post};
        async fn mock(State(kind): State<ProviderKind>, Json(body): Json<Value>) -> Json<Value> {
            if kind == ProviderKind::Anthropic {
                assert_eq!(body["output_config"]["format"]["type"], "json_schema");
                assert_eq!(body["output_config"]["format"]["schema"]["type"], "object");
            } else if kind == ProviderKind::Deepseek {
                assert_eq!(body["response_format"]["type"], "json_object");
                assert!(
                    body["messages"][0]["content"]
                        .as_str()
                        .unwrap()
                        .contains("Return JSON matching")
                );
            } else {
                assert_eq!(body["response_format"]["type"], "json_schema");
            }

            if kind == ProviderKind::Anthropic {
                Json(json!({
                    "content": [{"type": "text", "text": "{\"answer\":\"ok\"}"}],
                    "stop_reason": "end_turn"
                }))
            } else {
                Json(json!({
                    "choices": [{
                        "finish_reason": "stop",
                        "message": {"content": "{\"answer\":\"ok\"}"}
                    }]
                }))
            }
        }

        for kind in ProviderKind::ALL {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                axum::serve(
                    listener,
                    Router::new()
                        .route("/v1/chat/completions", post(mock))
                        .route("/v1/messages", post(mock))
                        .with_state(kind),
                )
                .await
                .unwrap();
            });

            let provider = backend_with_structured_output(kind, endpoint, true);
            assert_eq!(
                provider.capabilities(),
                BackendCapabilities {
                    buffered_output: true,
                    structured_output: true,
                    tool_calls: true,
                    cancellation: false,
                }
            );
            let mut request = turn();
            request.tools.clear();
            request.request.response_schema = Some(json!({
                "type": "object",
                "required": ["answer"],
                "properties": {"answer": {"type": "string"}},
                "additionalProperties": false
            }));
            let response = provider.complete_turn(request).await.unwrap();
            assert_eq!(response.response.content, "{\"answer\":\"ok\"}");
            assert_eq!(response.response.finish_reason, FinishReason::Stop);
            server.abort();
        }
    }

    #[tokio::test]
    async fn complete_turn_defers_schema_validation_for_intermediate_responses() {
        use axum::{Json, Router, extract::State, routing::post};
        async fn mock(State(kind): State<ProviderKind>, Json(_body): Json<Value>) -> Json<Value> {
            if kind == ProviderKind::Anthropic {
                Json(json!({
                    "content": [{"type": "text", "text": "not JSON yet"}],
                    "stop_reason": "end_turn"
                }))
            } else {
                Json(json!({
                    "choices": [{
                        "finish_reason": "stop",
                        "message": {"content": "not JSON yet"}
                    }]
                }))
            }
        }

        for kind in ProviderKind::ALL {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                axum::serve(
                    listener,
                    Router::new()
                        .route("/v1/chat/completions", post(mock))
                        .route("/v1/messages", post(mock))
                        .with_state(kind),
                )
                .await
                .unwrap();
            });

            let provider = backend_with_structured_output(kind, endpoint, true);
            let mut request = turn();
            request.tools.clear();
            request.request.response_schema = Some(json!({
                "type": "object",
                "required": ["answer"],
                "properties": {"answer": {"type": "string"}},
                "additionalProperties": false
            }));

            let response = provider
                .complete_turn(request)
                .await
                .expect("the Agent decides whether a no-tool response is final");

            assert_eq!(response.response.content, "not JSON yet");
            assert_eq!(response.response.finish_reason, FinishReason::Stop);
            server.abort();
        }
    }

    #[tokio::test]
    async fn complete_still_validates_final_structured_response() {
        use axum::{Json, Router, routing::post};
        async fn mock(Json(_body): Json<Value>) -> Json<Value> {
            Json(json!({
                "choices": [{
                    "finish_reason": "stop",
                    "message": {"content": "not JSON"}
                }]
            }))
        }

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route("/v1/chat/completions", post(mock)),
            )
            .await
            .unwrap();
        });

        let provider = backend_with_structured_output(ProviderKind::Openai, endpoint, true);
        let mut request = turn().request;
        request.response_schema = Some(json!({
            "type": "object",
            "required": ["answer"],
            "properties": {"answer": {"type": "string"}},
            "additionalProperties": false
        }));

        assert!(matches!(
            provider.complete(request).await,
            Err(ModelFault::OutputSchemaMismatch)
        ));
        server.abort();
    }

    #[tokio::test]
    async fn duplicate_provider_tool_call_ids_are_rejected() {
        use axum::{Json, Router, routing::post};
        async fn duplicate_ids(Json(_request): Json<Value>) -> Json<Value> {
            Json(json!({
                "choices": [{
                    "finish_reason": "tool_calls",
                    "message": {
                        "content": null,
                        "tool_calls": [
                            {"type": "function", "id": "call-1",
                             "function": {"name": "read_file", "arguments": "{}"}},
                            {"type": "function", "id": "call-1",
                             "function": {"name": "read_file", "arguments": "{}"}}
                        ]
                    }
                }]
            }))
        }

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route("/v1/chat/completions", post(duplicate_ids)),
            )
            .await
            .unwrap();
        });
        let provider = backend(ProviderKind::Openai, endpoint);
        assert!(matches!(
            provider.complete_turn(turn()).await,
            Err(ModelFault::InvalidResponse)
        ));
        server.abort();
    }
}
