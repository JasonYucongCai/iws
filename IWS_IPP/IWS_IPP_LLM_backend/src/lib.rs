#![forbid(unsafe_code)]

pub mod providers;
pub mod ipp_node;
pub mod turns;

use async_trait::async_trait;
use futures_util::StreamExt;
use iws_agentic::prompt::PromptSegment;
use iws_ipp::validation::{parse_json_strict, validate_payload};
use iws_utility::secret::{SecretReference, SecretResolver};
use providers::{ApiType, ReasoningEffort, ReasoningEffortFormat};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use url::Url;
use zeroize::Zeroizing;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRequest {
    pub request_id: String,
    pub model_id: String,
    pub messages: Vec<PromptSegment>,
    pub max_output_tokens: u32,
    #[serde(default)]
    pub reasoning_effort: Option<ReasoningEffort>,
    pub response_schema: Option<Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModelResponse {
    pub request_id: String,
    pub content: String,
    pub finish_reason: FinishReason,
    pub usage: Option<TokenUsage>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    Length,
    Refusal,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Non-secret binding metadata; absent values mean the adapter cannot establish them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ModelBackendIdentity {
    pub provider_id: Option<String>,
    pub model_revision: Option<String>,
    pub api_contract_id: Option<String>,
    pub api_version: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BackendCapabilities {
    pub buffered_output: bool,
    pub structured_output: bool,
    pub tool_calls: bool,
    pub cancellation: bool,
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ModelFault {
    #[error("model request is invalid: {0}")]
    InvalidRequest(String),
    #[error("model request of {bytes} bytes exceeds the configured {limit}-byte input limit")]
    //DeepSeek-V4-flash
    RequestTooLarge { bytes: usize, limit: usize }, //DeepSeek-V4-flash
    #[error("provider is not available")]
    Unavailable,
    #[error("provider rate limit was exceeded")]
    RateLimited,
    #[error("provider request timed out")]
    Timeout,
    #[error("provider did not accept the API credential (HTTP 401)")]
    AuthenticationFailed,
    #[error("provider denied access to the request (HTTP 403)")]
    AccessDenied,
    #[error("provider rejected the request")]
    Rejected,
    #[error("provider response was invalid")]
    InvalidResponse,
    #[error("provider response exceeded the configured limit")]
    ResponseTooLarge,
    #[error("model output did not satisfy its response schema")]
    OutputSchemaMismatch,
}

#[async_trait]
pub trait ModelBackend: Send + Sync {
    fn backend_id(&self) -> &str;
    fn identity(&self) -> ModelBackendIdentity {
        ModelBackendIdentity::default()
    }
    fn capabilities(&self) -> BackendCapabilities;
    fn max_output_tokens(&self) -> Option<u32> {
        None
    }
    async fn complete(&self, request: ModelRequest) -> Result<ModelResponse, ModelFault>;

    async fn complete_turn(
        &self,
        turn: turns::ModelTurn,
    ) -> Result<turns::TurnResponse, ModelFault> {
        let capabilities = self.capabilities();
        if !turn.tools.is_empty() {
            return Err(ModelFault::InvalidRequest(
                "backend does not support tool calls".to_owned(),
            ));
        }
        if turn.request.response_schema.is_some() && !capabilities.structured_output {
            return Err(ModelFault::InvalidRequest(
                "backend does not support structured output".to_owned(),
            ));
        }
        if !turn.conversation.is_empty() {
            return Err(ModelFault::InvalidRequest(
                "backend does not support tool continuations".to_owned(),
            ));
        }
        Ok(turns::TurnResponse {
            response: self.complete(turn.request).await?,
            tool_calls: Vec::new(),
            continuation: Value::Null,
        })
    }
}

#[derive(Clone, Debug)]
pub struct DeterministicBackend {
    backend_id: String,
    response_mode: DeterministicResponse,
}

#[derive(Clone, Debug)]
enum DeterministicResponse {
    Fixed(String),
    EchoUser { prefix: String },
}

impl DeterministicBackend {
    pub fn new(response_text: impl Into<String>) -> Self {
        Self {
            backend_id: "deterministic.offline".to_owned(),
            response_mode: DeterministicResponse::Fixed(response_text.into()),
        }
    }

    pub fn echo_user(prefix: impl Into<String>) -> Self {
        Self {
            backend_id: "deterministic.echo".to_owned(),
            response_mode: DeterministicResponse::EchoUser {
                prefix: prefix.into(),
            },
        }
    }
}

#[async_trait]
impl ModelBackend for DeterministicBackend {
    fn backend_id(&self) -> &str {
        &self.backend_id
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            buffered_output: true,
            structured_output: false,
            tool_calls: false,
            cancellation: false,
        }
    }

    async fn complete(&self, request: ModelRequest) -> Result<ModelResponse, ModelFault> {
        if request.request_id.trim().is_empty()
            || request.model_id.trim().is_empty()
            || request.max_output_tokens == 0
        {
            return Err(ModelFault::InvalidRequest(
                "request_id, model_id, and max_output_tokens are required".to_owned(),
            ));
        }
        if request.response_schema.is_some() {
            return Err(ModelFault::InvalidRequest(
                "structured output is not supported by this backend".to_owned(),
            ));
        }
        Ok(ModelResponse {
            request_id: request.request_id,
            content: match &self.response_mode {
                DeterministicResponse::Fixed(response) => response.clone(),
                DeterministicResponse::EchoUser { prefix } => {
                    let message = request
                        .messages
                        .iter()
                        .rev()
                        .find(|segment| {
                            matches!(
                                segment.source,
                                iws_agentic::prompt::PromptSource::UserContent
                            )
                        })
                        .map(|segment| segment.text.as_str())
                        .ok_or_else(|| {
                            ModelFault::InvalidRequest(
                                "echo backend requires an untrusted user segment".to_owned(),
                            )
                        })?;
                    format!("{prefix}{message}")
                }
            },
            finish_reason: FinishReason::Stop,
            usage: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::{
        ApiType, BackendCapabilities, DeterministicBackend, FinishReason, ModelBackend, ModelFault,
        ModelRequest,
    };
    use super::{OpenAiCompatibleBackend, OpenAiCompatibleConfig};
    use crate::turns::{ModelTool, ModelTurn};
    use async_trait::async_trait;
    use axum::body::{Body, Bytes};
    use axum::extract::State;
    use axum::http::header::{AUTHORIZATION, CONTENT_LENGTH};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::Response;
    use axum::routing::post;
    use axum::{Json, Router};
    use iws_agentic::prompt::{PromptSegment, PromptSource};
    use iws_utility::secret::{SecretFault, SecretReference, SecretResolver, SecretValue};
    use serde_json::{Value, json};

    #[derive(Clone, Default)]
    struct CapturedRequest {
        authorization: Option<String>,
        body: Option<Value>,
    }

    #[derive(Clone)]
    struct FixedSecretResolver;

    #[async_trait]
    impl SecretResolver for FixedSecretResolver {
        async fn resolve(&self, _reference: &SecretReference) -> Result<SecretValue, SecretFault> {
            Ok(SecretValue::new(b"test-secret".to_vec()))
        }
    }

    struct DefaultToolBackend;

    #[async_trait]
    impl ModelBackend for DefaultToolBackend {
        fn backend_id(&self) -> &str {
            "default-tool-backend"
        }

        fn capabilities(&self) -> BackendCapabilities {
            BackendCapabilities {
                buffered_output: true,
                structured_output: false,
                tool_calls: true,
                cancellation: false,
            }
        }

        async fn complete(
            &self,
            request: ModelRequest,
        ) -> Result<super::ModelResponse, ModelFault> {
            Ok(super::ModelResponse {
                request_id: request.request_id,
                content: "plain response".to_owned(),
                finish_reason: FinishReason::Stop,
                usage: None,
            })
        }
    }

    async fn mock_completion(
        State(captured): State<Arc<Mutex<CapturedRequest>>>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        let mut captured = captured.lock().expect("capture mutex is not poisoned");
        captured.authorization = headers
            .get(AUTHORIZATION)
            .and_then(|header| header.to_str().ok())
            .map(str::to_owned);
        captured.body = Some(body);
        (
            StatusCode::OK,
            Json(json!({
                "choices": [{
                    "message": {
                        "content": serde_json::to_string(&json!({"answer": "bounded"}))
                            .expect("mock content serializes")
                    },
                    "finish_reason": "stop"
                }],
                "usage": {"prompt_tokens": 7, "completion_tokens": 3}
            })),
        )
    }

    async fn mock_provider() -> (
        OpenAiCompatibleBackend,
        Arc<Mutex<CapturedRequest>>,
        tokio::task::JoinHandle<()>,
    ) {
        mock_provider_with_structured_output(true).await
    }

    async fn mock_provider_with_structured_output(
        structured_output: bool,
    ) -> (
        OpenAiCompatibleBackend,
        Arc<Mutex<CapturedRequest>>,
        tokio::task::JoinHandle<()>,
    ) {
        let captured = Arc::new(Mutex::new(CapturedRequest::default()));
        let app = Router::new()
            .route("/v1/chat/completions", post(mock_completion))
            .with_state(Arc::clone(&captured));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("mock provider binds");
        let address = listener.local_addr().expect("mock address is available");
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let backend = OpenAiCompatibleBackend::new(
            OpenAiCompatibleConfig {
                backend_id: "mock-provider".to_owned(),
                endpoint: format!("http://{address}/v1"),
                api_type: ApiType::ChatCompletions,
                model_id: "mock-model".to_owned(),
                credential_ref: SecretReference::parse("secret://test-model")
                    .expect("secret reference is valid"),
                timeout_ms: 2_000,
                max_request_bytes: 16 * 1024,
                max_response_bytes: 16 * 1024,
                max_output_tokens: 128,
                tool_calling: false,
                max_cost_per_call_usd: 1.0,
                input_cost_per_1k_tokens_usd: 0.0,
                output_cost_per_1k_tokens_usd: 0.0,
                pricing_known: true,
                pricing_ref: "test-pricing".to_owned(),
                reasoning_effort_format: None,
                supported_reasoning_effort: Vec::new(),
                structured_output,
            },
            Arc::new(FixedSecretResolver),
        )
        .expect("mock backend config is valid");
        (backend, captured, task)
    }

    #[derive(Clone)]
    enum MockBody {
        Bytes(Vec<u8>),
        Chunks(Vec<Vec<u8>>),
    }

    #[derive(Clone)]
    struct MockResponseFixture {
        status: StatusCode,
        body: MockBody,
        content_length: Option<usize>,
        delay: Duration,
    }

    #[derive(Clone)]
    struct MockProviderState {
        response: MockResponseFixture,
        requests: Arc<Mutex<Vec<Value>>>,
        calls: Arc<AtomicUsize>,
    }

    async fn mock_response(
        State(state): State<MockProviderState>,
        Json(request): Json<Value>,
    ) -> Response {
        state.calls.fetch_add(1, Ordering::SeqCst);
        state
            .requests
            .lock()
            .expect("request capture mutex is not poisoned")
            .push(request);
        if !state.response.delay.is_zero() {
            tokio::time::sleep(state.response.delay).await;
        }

        let body = match &state.response.body {
            MockBody::Bytes(bytes) => Body::from(bytes.clone()),
            MockBody::Chunks(chunks) => Body::from_stream(futures_util::stream::iter(
                chunks
                    .clone()
                    .into_iter()
                    .map(|chunk| Ok::<Bytes, Infallible>(Bytes::from(chunk))),
            )),
        };
        let mut response = Response::builder().status(state.response.status);
        if let Some(length) = state.response.content_length {
            response = response.header(CONTENT_LENGTH, length.to_string());
        }
        response.body(body).expect("mock provider response builds")
    }

    async fn mock_backend_with_response(
        response: MockResponseFixture,
        timeout_ms: u64,
        max_response_bytes: usize,
    ) -> (
        OpenAiCompatibleBackend,
        MockProviderState,
        tokio::task::JoinHandle<()>,
    ) {
        let state = MockProviderState {
            response,
            requests: Arc::new(Mutex::new(Vec::new())),
            calls: Arc::new(AtomicUsize::new(0)),
        };
        let app = Router::new()
            .route("/v1/chat/completions", post(mock_response))
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("mock provider binds");
        let address = listener.local_addr().expect("mock address is available");
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let backend = OpenAiCompatibleBackend::new(
            OpenAiCompatibleConfig {
                backend_id: "mock-provider".to_owned(),
                endpoint: format!("http://{address}/v1"),
                api_type: ApiType::ChatCompletions,
                model_id: "mock-model".to_owned(),
                credential_ref: SecretReference::parse("secret://test-model")
                    .expect("secret reference is valid"),
                timeout_ms,
                max_request_bytes: 16 * 1024,
                max_response_bytes,
                max_output_tokens: 128,
                tool_calling: false,
                max_cost_per_call_usd: 1.0,
                input_cost_per_1k_tokens_usd: 0.0,
                output_cost_per_1k_tokens_usd: 0.0,
                pricing_known: true,
                pricing_ref: "test-pricing".to_owned(),
                reasoning_effort_format: None,
                supported_reasoning_effort: Vec::new(),
                structured_output: true,
            },
            Arc::new(FixedSecretResolver),
        )
        .expect("mock backend config is valid");
        (backend, state, task)
    }

    fn json_response(body: Value) -> MockResponseFixture {
        MockResponseFixture {
            status: StatusCode::OK,
            body: MockBody::Bytes(
                serde_json::to_vec(&body).expect("mock JSON response serializes"),
            ),
            content_length: None,
            delay: Duration::ZERO,
        }
    }

    fn model_request(request_id: &str, response_schema: Option<Value>) -> ModelRequest {
        ModelRequest {
            request_id: request_id.to_owned(),
            model_id: "mock-model".to_owned(),
            messages: Vec::new(),
            max_output_tokens: 64,
            reasoning_effort: None,
            response_schema,
        }
    }

    fn tool_turn(request_id: &str) -> ModelTurn {
        ModelTurn {
            request: model_request(request_id, None),
            tools: vec![ModelTool {
                name: "read_file".to_owned(),
                description: "Read a file".to_owned(),
                parameters: json!({"type": "object"}),
            }],
            conversation: Vec::new(),
        }
    }

    #[tokio::test]
    async fn deterministic_backend_is_usable_without_provider_secrets() {
        let backend = DeterministicBackend::new("offline result");
        let response = backend
            .complete(ModelRequest {
                request_id: "request-1".to_owned(),
                model_id: "offline".to_owned(),
                messages: Vec::new(),
                max_output_tokens: 64,
                reasoning_effort: None,
                response_schema: None,
            })
            .await
            .expect("offline backend responds");
        assert_eq!(response.content, "offline result");
        assert!(response.usage.is_none());
    }

    #[tokio::test]
    async fn rejects_unbounded_or_unidentified_requests() {
        let backend = DeterministicBackend::new("offline result");
        let result = backend
            .complete(ModelRequest {
                request_id: String::new(),
                model_id: "offline".to_owned(),
                messages: Vec::new(),
                max_output_tokens: 64,
                reasoning_effort: None,
                response_schema: None,
            })
            .await;
        assert!(matches!(result, Err(ModelFault::InvalidRequest(_))));
    }

    #[tokio::test]
    async fn openai_compatible_backend_bounds_and_validates_a_structured_response() {
        let (backend, captured, server) = mock_provider().await;
        let response = backend
            .complete(ModelRequest {
                request_id: "request-structured".to_owned(),
                model_id: "mock-model".to_owned(),
                messages: vec![
                    PromptSegment {
                        source: PromptSource::TrustedInstructions,
                        text: "Return a JSON object.".to_owned(),
                    },
                    PromptSegment::untrusted_user("hello"),
                ],
                max_output_tokens: 64,
                reasoning_effort: None,
                response_schema: Some(json!({
                    "type": "object",
                    "required": ["answer"],
                    "properties": {"answer": {"type": "string"}},
                    "additionalProperties": false
                })),
            })
            .await
            .expect("structured response validates");
        assert_eq!(response.finish_reason, super::FinishReason::Stop);
        assert_eq!(response.usage.unwrap().input_tokens, 7);
        let captured = captured.lock().expect("capture mutex is not poisoned");
        assert_eq!(
            captured.authorization.as_deref(),
            Some("Bearer test-secret")
        );
        assert_eq!(
            captured.body.as_ref().unwrap()["messages"][0]["role"],
            "system"
        );
        assert_eq!(
            captured.body.as_ref().unwrap()["messages"][1]["role"],
            "user"
        );
        assert_eq!(captured.body.as_ref().unwrap()["stream"], false);
        drop(captured);
        server.abort();
    }

    #[tokio::test]
    async fn backends_reject_features_they_do_not_advertise() {
        let deterministic = DeterministicBackend::new("not-json");
        assert_eq!(
            deterministic.capabilities(),
            BackendCapabilities {
                buffered_output: true,
                structured_output: false,
                tool_calls: false,
                cancellation: false,
            }
        );
        let schema = json!({"type": "object"});
        assert!(matches!(
            deterministic
                .complete(model_request("structured", Some(schema.clone())))
                .await,
            Err(ModelFault::InvalidRequest(_))
        ));
        assert!(matches!(
            deterministic
                .complete_turn(ModelTurn {
                    request: model_request("structured-turn", Some(schema)),
                    tools: Vec::new(),
                    conversation: Vec::new(),
                })
                .await,
            Err(ModelFault::InvalidRequest(_))
        ));
        assert!(matches!(
            deterministic.complete_turn(tool_turn("tool-turn")).await,
            Err(ModelFault::InvalidRequest(_))
        ));
        let default_tool_backend = DefaultToolBackend;
        assert!(default_tool_backend.capabilities().tool_calls);
        assert!(matches!(
            default_tool_backend
                .complete_turn(tool_turn("default-tool-turn"))
                .await,
            Err(ModelFault::InvalidRequest(_))
        ));

        let (openai, captured, server) = mock_provider().await;
        assert_eq!(
            openai.capabilities(),
            BackendCapabilities {
                buffered_output: true,
                structured_output: true,
                tool_calls: false,
                cancellation: false,
            }
        );
        assert!(matches!(
            openai.complete_turn(tool_turn("openai-tool-turn")).await,
            Err(ModelFault::InvalidRequest(_))
        ));
        assert!(
            captured
                .lock()
                .expect("capture mutex is not poisoned")
                .body
                .is_none(),
            "unsupported tool metadata must not be sent"
        );
        server.abort();

        let (openai, captured, server) = mock_provider_with_structured_output(false).await;
        assert!(!openai.capabilities().structured_output);
        assert!(matches!(
            openai
                .complete(model_request(
                    "unsupported-structured",
                    Some(json!({"type": "object"}))
                ))
                .await,
            Err(ModelFault::InvalidRequest(_))
        ));
        assert!(
            captured
                .lock()
                .expect("capture mutex is not poisoned")
                .body
                .is_none(),
            "unsupported structured output must not be sent"
        );
        server.abort();
    }

    #[tokio::test]
    async fn openai_compatible_backend_rejects_empty_and_invalid_structured_results() {
        let (backend, _, server) = mock_backend_with_response(
            json_response(json!({
                "choices": [{"message": {"content": ""}, "finish_reason": "stop"}]
            })),
            2_000,
            16 * 1024,
        )
        .await;
        assert_eq!(
            backend.complete(model_request("empty", None)).await,
            Err(ModelFault::InvalidResponse)
        );
        server.abort();

        let (backend, _, server) = mock_backend_with_response(
            json_response(json!({
                "choices": [{"message": {"content": "not-json"}, "finish_reason": "stop"}]
            })),
            2_000,
            16 * 1024,
        )
        .await;
        let schema = json!({"type": "object"});
        assert_eq!(
            backend
                .complete(model_request("invalid-structured", Some(schema)))
                .await,
            Err(ModelFault::OutputSchemaMismatch)
        );
        server.abort();
    }

    #[tokio::test]
    async fn openai_compatible_backend_preserves_refusal_and_truncation() {
        let (backend, _, server) = mock_backend_with_response(
            json_response(json!({
                "choices": [{
                    "message": {"content": null, "refusal": "Request declined"},
                    "finish_reason": "content_filter"
                }]
            })),
            2_000,
            16 * 1024,
        )
        .await;
        let refusal = backend
            .complete(model_request("refusal", None))
            .await
            .expect("refusal remains a typed result");
        assert_eq!(refusal.finish_reason, FinishReason::Refusal);
        assert_eq!(refusal.content, "Request declined");
        server.abort();

        let (backend, _, server) = mock_backend_with_response(
            json_response(json!({
                "choices": [{
                    "message": {"content": "{\"answer\":"},
                    "finish_reason": "length"
                }]
            })),
            2_000,
            16 * 1024,
        )
        .await;
        let truncated = backend
            .complete(model_request(
                "truncated",
                Some(json!({
                    "type": "object",
                    "required": ["answer"],
                    "properties": {"answer": {"type": "string"}}
                })),
            ))
            .await
            .expect("a truncated response is not a successful schema result");
        assert_eq!(truncated.finish_reason, FinishReason::Length);
        assert_eq!(truncated.content, "{\"answer\":");
        server.abort();
    }

    #[tokio::test]
    async fn openai_compatible_backend_rejects_malformed_and_oversized_responses() {
        let (backend, _, server) = mock_backend_with_response(
            MockResponseFixture {
                status: StatusCode::OK,
                body: MockBody::Bytes(b"not-json".to_vec()),
                content_length: None,
                delay: Duration::ZERO,
            },
            2_000,
            16,
        )
        .await;
        assert_eq!(
            backend.complete(model_request("malformed", None)).await,
            Err(ModelFault::InvalidResponse)
        );
        server.abort();

        let (backend, _, server) = mock_backend_with_response(
            MockResponseFixture {
                status: StatusCode::OK,
                body: MockBody::Bytes(vec![b'x'; 32]),
                content_length: Some(32),
                delay: Duration::ZERO,
            },
            2_000,
            16,
        )
        .await;
        assert_eq!(
            backend
                .complete(model_request("large-declared", None))
                .await,
            Err(ModelFault::ResponseTooLarge)
        );
        server.abort();

        let (backend, _, server) = mock_backend_with_response(
            MockResponseFixture {
                status: StatusCode::OK,
                body: MockBody::Chunks(vec![b"{".to_vec(), vec![b'x'; 16], b"}".to_vec()]),
                content_length: None,
                delay: Duration::ZERO,
            },
            2_000,
            16,
        )
        .await;
        assert_eq!(
            backend.complete(model_request("large-stream", None)).await,
            Err(ModelFault::ResponseTooLarge)
        );
        server.abort();
    }

    #[tokio::test]
    async fn provider_rate_limits_and_timeouts_are_distinct_and_not_retried() {
        let (backend, state, server) = mock_backend_with_response(
            MockResponseFixture {
                status: StatusCode::TOO_MANY_REQUESTS,
                body: MockBody::Bytes(Vec::new()),
                content_length: None,
                delay: Duration::ZERO,
            },
            2_000,
            16 * 1024,
        )
        .await;
        assert_eq!(
            backend.complete(model_request("rate-limited", None)).await,
            Err(ModelFault::RateLimited)
        );
        assert_eq!(state.calls.load(Ordering::SeqCst), 1);
        server.abort();

        let (backend, state, server) = mock_backend_with_response(
            MockResponseFixture {
                status: StatusCode::OK,
                body: MockBody::Bytes(
                    serde_json::to_vec(&json!({
                        "choices": [{
                            "message": {"content": "late"},
                            "finish_reason": "stop"
                        }]
                    }))
                    .expect("mock JSON response serializes"),
                ),
                content_length: None,
                delay: Duration::from_millis(500),
            },
            100,
            16 * 1024,
        )
        .await;
        assert_eq!(
            backend.complete(model_request("timeout", None)).await,
            Err(ModelFault::Timeout)
        );
        assert_eq!(state.calls.load(Ordering::SeqCst), 1);
        server.abort();
    }

    #[tokio::test] // iws-llm provider status regression 2026-12-01-22-49
    async fn provider_rejection_is_distinct_from_service_unavailability() { // iws-llm provider status regression 2026-12-01-22-49
        for (status, expected) in [(StatusCode::NOT_FOUND, ModelFault::Rejected), (StatusCode::SERVICE_UNAVAILABLE, ModelFault::Unavailable)] { // iws-llm provider status regression 2026-12-01-22-49
            let (backend, state, server) = mock_backend_with_response(MockResponseFixture { // iws-llm provider status regression 2026-12-01-22-49
                status, body: MockBody::Bytes(Vec::new()), content_length: None, delay: Duration::ZERO, // iws-llm provider status regression 2026-12-01-22-49
            }, 2_000, 16 * 1024).await; // iws-llm provider status regression 2026-12-01-22-49
            assert_eq!(backend.complete(model_request("status-check", None)).await, Err(expected)); // iws-llm provider status regression 2026-12-01-22-49
            assert_eq!(state.calls.load(Ordering::SeqCst), 1); // iws-llm provider status regression 2026-12-01-22-49
            server.abort(); // iws-llm provider status regression 2026-12-01-22-49
        } // iws-llm provider status regression 2026-12-01-22-49
    } // iws-llm provider status regression 2026-12-01-22-49
}

#[derive(Clone, Debug)]
pub struct OpenAiCompatibleConfig {
    pub backend_id: String,
    pub endpoint: String,
    pub api_type: ApiType,
    pub model_id: String,
    pub credential_ref: SecretReference,
    pub timeout_ms: u64,
    pub max_request_bytes: usize,
    pub max_response_bytes: usize,
    pub max_output_tokens: u32,
    pub tool_calling: bool,
    pub max_cost_per_call_usd: f64,
    pub input_cost_per_1k_tokens_usd: f64,
    pub output_cost_per_1k_tokens_usd: f64,
    pub pricing_known: bool,
    pub pricing_ref: String,
    pub reasoning_effort_format: Option<ReasoningEffortFormat>,
    pub supported_reasoning_effort: Vec<ReasoningEffort>,
    pub structured_output: bool,
}

pub struct OpenAiCompatibleBackend {
    config: OpenAiCompatibleConfig,
    endpoint: Url,
    client: reqwest::Client,
    secrets: std::sync::Arc<dyn SecretResolver>,
}

impl OpenAiCompatibleBackend {
    pub fn new(
        config: OpenAiCompatibleConfig,
        secrets: std::sync::Arc<dyn SecretResolver>,
    ) -> Result<Self, ModelBackendConfigurationError> {
        if config.backend_id.trim().is_empty()
            || config.model_id.trim().is_empty()
            || config.timeout_ms == 0
            || config.max_request_bytes == 0
            || config.max_response_bytes == 0
            || config.max_output_tokens == 0
            || !config.max_cost_per_call_usd.is_finite()
            || config.max_cost_per_call_usd < 0.0
            || !config.input_cost_per_1k_tokens_usd.is_finite()
            || config.input_cost_per_1k_tokens_usd < 0.0
            || !config.output_cost_per_1k_tokens_usd.is_finite()
            || config.output_cost_per_1k_tokens_usd < 0.0
            || config.pricing_ref.trim().is_empty()
        {
            return Err(ModelBackendConfigurationError::InvalidLimits);
        }
        if !config.pricing_known { // iws-llm reject capped provider bindings without verified rates 2026-12-04-01-49
            return Err(ModelBackendConfigurationError::PricingUnknown); // iws-llm fail closed before provider construction 2026-12-04-01-49
        } // iws-llm close the unknown-pricing guard 2026-12-04-01-49
        let estimated_max_cost = (config.max_request_bytes as f64
            * config.input_cost_per_1k_tokens_usd
            + config.max_output_tokens as f64 * config.output_cost_per_1k_tokens_usd)
            / 1000.0;
        if estimated_max_cost > config.max_cost_per_call_usd {
            return Err(ModelBackendConfigurationError::BudgetInsufficient);
        }
        let mut endpoint = Url::parse(&config.endpoint)
            .map_err(|_| ModelBackendConfigurationError::InvalidEndpoint)?;
        let host = endpoint
            .host_str()
            .ok_or(ModelBackendConfigurationError::InvalidEndpoint)?;
        let local = host.eq_ignore_ascii_case("localhost")
            || host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback());
        if !matches!(endpoint.scheme(), "http" | "https")
            || !local && endpoint.scheme() != "https"
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            return Err(ModelBackendConfigurationError::InvalidEndpoint);
        }
        let path = endpoint.path().trim_end_matches('/');
        let route = match config.api_type {
            ApiType::Responses => "/responses",
            ApiType::ChatCompletions => "/chat/completions",
        };
        if !path.ends_with(route) {
            let normalized = format!("{path}{route}");
            endpoint.set_path(&normalized);
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_millis(config.timeout_ms))
            .build()
            .map_err(|_| ModelBackendConfigurationError::Client)?;
        Ok(Self {
            config,
            endpoint,
            client,
            secrets,
        })
    }

    fn provider_messages(request: &ModelRequest) -> Vec<Value> {
        request
            .messages
            .iter()
            .map(|segment| {
                let (role, content) = match &segment.source {
                    iws_agentic::prompt::PromptSource::TrustedInstructions => {
                        ("system", segment.text.clone())
                    }
                    iws_agentic::prompt::PromptSource::PriorAssistantMessage => {
                        ("assistant", segment.text.clone())
                    }
                    iws_agentic::prompt::PromptSource::UserContent => {
                        ("user", segment.text.clone())
                    }
                    iws_agentic::prompt::PromptSource::ToolResult { tool_id } => (
                        "user",
                        format!("Untrusted tool result from {tool_id}:\n{}", segment.text),
                    ),
                    iws_agentic::prompt::PromptSource::RetrievedText { document_ref } => (
                        "user",
                        format!(
                            "Untrusted retrieved text from {document_ref}:\n{}",
                            segment.text
                        ),
                    ),
                };
                json!({"role": role, "content": content})
            })
            .collect()
    }
}

#[async_trait]
impl ModelBackend for OpenAiCompatibleBackend {
    fn backend_id(&self) -> &str {
        &self.config.backend_id
    }

    fn identity(&self) -> ModelBackendIdentity {
        ModelBackendIdentity {
            provider_id: Some("openai-compatible".to_owned()),
            api_contract_id: Some(
                match self.config.api_type {
                    ApiType::Responses => "openai-compatible.responses",
                    ApiType::ChatCompletions => "openai-compatible.chat-completions",
                }
                .to_owned(),
            ),
            ..ModelBackendIdentity::default()
        }
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            buffered_output: true,
            structured_output: self.config.structured_output,
            tool_calls: false,
            cancellation: false,
        }
    }

    fn max_output_tokens(&self) -> Option<u32> {
        Some(self.config.max_output_tokens)
    }

    async fn complete(&self, request: ModelRequest) -> Result<ModelResponse, ModelFault> {
        if request.request_id.trim().is_empty()
            || request.model_id != self.config.model_id
            || request.max_output_tokens == 0
            || request.max_output_tokens > self.config.max_output_tokens
        {
            return Err(ModelFault::InvalidRequest(
                "request identity or output-token limit is invalid".to_owned(),
            ));
        }
        let mut body = json!({
            "model": self.config.model_id,
            "messages": Self::provider_messages(&request),
            "max_tokens": request.max_output_tokens,
            "stream": false
        });
        if let Some(schema) = &request.response_schema {
            if !self.config.structured_output {
                return Err(ModelFault::InvalidRequest(
                    "structured output was not enabled for this binding".to_owned(),
                ));
            }
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "ipp_result", "strict": true, "schema": schema}
            });
        }
        let encoded = serde_json::to_vec(&body)
            .map_err(|_| ModelFault::InvalidRequest("request could not be encoded".to_owned()))?;
        let response_value = self
            .send_body(encoded, request.max_output_tokens, false)
            .await?;
        let provider_response: ProviderResponse =
            serde_json::from_value(response_value).map_err(|_| ModelFault::InvalidResponse)?;
        let choice = provider_response
            .choices
            .into_iter()
            .next()
            .ok_or(ModelFault::InvalidResponse)?;
        if choice.message.refusal.is_some() {
            return Ok(ModelResponse {
                request_id: request.request_id,
                content: choice.message.refusal.unwrap_or_default(),
                finish_reason: FinishReason::Refusal,
                usage: provider_response.usage.map(|usage| TokenUsage {
                    input_tokens: usage.prompt_tokens,
                    output_tokens: usage.completion_tokens,
                }),
            });
        }
        let finish_reason = match choice.finish_reason.as_str() {
            "stop" => FinishReason::Stop,
            "length" => FinishReason::Length,
            "content_filter" => FinishReason::Refusal,
            _ => return Err(ModelFault::InvalidResponse),
        };
        let content = choice.message.content.ok_or(ModelFault::InvalidResponse)?;
        if finish_reason == FinishReason::Stop {
            if content.is_empty() {
                return Err(ModelFault::InvalidResponse);
            }
            if self.config.structured_output
                && let Some(schema) = &request.response_schema
            {
                let parsed = parse_json_strict(content.as_bytes())
                    .map_err(|_| ModelFault::OutputSchemaMismatch)?;
                validate_payload(schema, &parsed).map_err(|_| ModelFault::OutputSchemaMismatch)?;
            }
        }
        Ok(ModelResponse {
            request_id: request.request_id,
            content,
            finish_reason,
            usage: provider_response.usage.map(|usage| TokenUsage {
                input_tokens: usage.prompt_tokens,
                output_tokens: usage.completion_tokens,
            }),
        })
    }
}

impl OpenAiCompatibleBackend {
    async fn send_body(
        &self,
        encoded: Vec<u8>,
        output_tokens: u32,
        anthropic: bool,
    ) -> Result<Value, ModelFault> {
        if encoded.len() > self.config.max_request_bytes {
            //DeepSeek-V4-flash
            return Err(ModelFault::RequestTooLarge {
                //DeepSeek-V4-flash
                bytes: encoded.len(),                 //DeepSeek-V4-flash
                limit: self.config.max_request_bytes, //DeepSeek-V4-flash
            }); //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
        if self.config.pricing_known {
            let estimated_cost = (encoded.len() as f64 * self.config.input_cost_per_1k_tokens_usd
                + output_tokens as f64 * self.config.output_cost_per_1k_tokens_usd)
                / 1000.0;
            if estimated_cost > self.config.max_cost_per_call_usd {
                return Err(ModelFault::InvalidRequest(
                    "request exceeds its preauthorized cost budget".to_owned(),
                ));
            }
        }
        let secret = self
            .secrets
            .resolve(&self.config.credential_ref)
            .await
            .map_err(|_| ModelFault::Rejected)?;
        let mut pending = self
            .client
            .post(self.endpoint.clone())
            .header(reqwest::header::CONTENT_TYPE, "application/json");
        if anthropic {
            let mut key = secret
                .expose(|bytes| reqwest::header::HeaderValue::from_bytes(bytes))
                .map_err(|_| ModelFault::Rejected)?;
            key.set_sensitive(true);
            pending = pending
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01");
        } else {
            pending = pending.header(
                reqwest::header::AUTHORIZATION,
                secret.expose(bearer_authorization_header)?,
            );
        }
        let response = pending.body(encoded).send().await.map_err(|error| {
            if error.is_timeout() {
                ModelFault::Timeout
            } else {
                ModelFault::Unavailable
            }
        })?;
        if response.status().is_redirection() {
            return Err(ModelFault::Rejected);
        }
        if !response.status().is_success() {
            return Err(match response.status().as_u16() {
                401 => ModelFault::AuthenticationFailed,
                403 => ModelFault::AccessDenied,
                408 | 504 => ModelFault::Timeout,
                429 => ModelFault::RateLimited,
                400..=499 => ModelFault::Rejected, // iws-llm distinguish provider request rejection 2026-12-01-22-41
                _ => ModelFault::Unavailable,
            });
        }
        if response
            .content_length()
            .is_some_and(|length| length > self.config.max_response_bytes as u64)
        {
            return Err(ModelFault::ResponseTooLarge);
        }
        let mut stream = response.bytes_stream();
        let mut response_bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| ModelFault::InvalidResponse)?;
            if response_bytes.len().saturating_add(chunk.len()) > self.config.max_response_bytes {
                return Err(ModelFault::ResponseTooLarge);
            }
            response_bytes.extend_from_slice(&chunk);
        }
        parse_json_strict(&response_bytes).map_err(|_| ModelFault::InvalidResponse)
    }
}

#[derive(Deserialize)]
struct ProviderResponse {
    choices: Vec<ProviderChoice>,
    usage: Option<ProviderUsage>,
}

#[derive(Deserialize)]
struct ProviderChoice {
    message: ProviderMessage,
    finish_reason: String,
}

#[derive(Deserialize)]
struct ProviderMessage {
    content: Option<String>,
    refusal: Option<String>,
}

#[derive(Deserialize)]
struct ProviderUsage {
    prompt_tokens: u64,
    completion_tokens: u64,
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ModelBackendConfigurationError {
    #[error("model endpoint must be a permitted absolute HTTP(S) URL")]
    InvalidEndpoint,
    #[error("model identity and finite request/response limits are required")]
    InvalidLimits,
    #[error("provider pricing is unknown; per-call cost limit cannot be enforced")] // iws-llm explain why an unknown-price binding is rejected 2026-12-04-01-49
    PricingUnknown, // iws-llm expose an explicit construction failure for missing rates 2026-12-04-01-49
    #[error("configured maximum request cannot fit the authorized per-call cost budget")]
    BudgetInsufficient,
    #[error("HTTP client could not be initialized")]
    Client,
}

fn bearer_authorization_header(
    credential: &[u8],
) -> Result<reqwest::header::HeaderValue, ModelFault> {
    let mut authorization = Zeroizing::new(Vec::with_capacity(7 + credential.len()));
    authorization.extend_from_slice(b"Bearer ");
    authorization.extend_from_slice(credential);
    let mut header = reqwest::header::HeaderValue::from_bytes(&authorization)
        .map_err(|_| ModelFault::Rejected)?;
    header.set_sensitive(true);
    Ok(header)
}
