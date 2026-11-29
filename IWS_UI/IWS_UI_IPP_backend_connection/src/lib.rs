#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use iws_agent_history::{
    ChatHistoryStore, ChatMessage, HistoryError, Project, SessionId, SessionSummary, SessionUpdate,
    TurnEnvelope,
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use thiserror::Error;
use tower_http::cors::CorsLayer;
use url::Url;

const SESSION_COOKIE: &str = "iws_session";
const BOOTSTRAP_TTL: Duration = Duration::from_secs(120);
const SESSION_TTL_SECONDS: u64 = 8 * 60 * 60;

#[derive(Clone, Debug)]
pub struct UiConnectionConfig {
    pub authority: String,
    pub allowed_origins: HashSet<String>,
    pub max_request_bytes: usize,
    pub max_message_bytes: usize,
}

impl UiConnectionConfig {
    pub fn loopback(host: &str, port: u16) -> Self {
        let authority = format!("{host}:{port}");
        let mut allowed_origins = HashSet::new();
        allowed_origins.insert(format!("http://{authority}"));
        Self {
            authority,
            allowed_origins,
            max_request_bytes: 1024 * 1024,
            max_message_bytes: 64 * 1024,
        }
    }

    pub fn allow_loopback_origin(&mut self, origin: &str) -> Result<(), UiConfigurationError> {
        let parsed = Url::parse(origin)
            .map_err(|_| UiConfigurationError::InvalidOrigin(origin.to_owned()))?;
        let host = parsed
            .host_str()
            .ok_or_else(|| UiConfigurationError::InvalidOrigin(origin.to_owned()))?;
        let is_loopback = host.eq_ignore_ascii_case("localhost")
            || host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback());
        if !matches!(parsed.scheme(), "http" | "https")
            || !is_loopback
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.path() != "/"
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(UiConfigurationError::InvalidOrigin(origin.to_owned()));
        }
        self.allowed_origins
            .insert(parsed.origin().ascii_serialization());
        Ok(())
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum UiConfigurationError {
    #[error("UI origin must be an absolute loopback HTTP(S) origin: {0}")]
    InvalidOrigin(String),
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum UiApplicationError {
    #[error("session was not found")]
    NotFound,
    #[error("request is invalid")]
    InvalidRequest,
    #[error("application service is unavailable")]
    Unavailable,
    #[error("application task capacity is exhausted")]
    CapacityExceeded,
    #[error("request conflicts with current state")]
    Conflict,
}

#[async_trait::async_trait]
pub trait UiApplication: Send + Sync {
    async fn readiness(&self) -> bool;
    fn history_store(&self) -> Option<&dyn ChatHistoryStore> {
        None
    }
    fn capabilities(&self) -> serde_json::Value {
        json!([])
    }
    async fn set_capability(
        &self,
        _id: String,
        _enabled: bool,
    ) -> Result<serde_json::Value, UiApplicationError> {
        Err(UiApplicationError::NotFound)
    }
    fn automations(&self) -> Option<&iws_agent_automations::AutomationStore> {
        None
    }
    async fn automation_folders(&self) -> Result<Vec<String>, UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }
    async fn begin_automation_run(
        &self,
        _id: String,
    ) -> Result<iws_agent_automations::AutomationRun, UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }
    async fn finish_automation_run(
        &self,
        _id: String,
        _run_id: String,
        _status: iws_agent_automations::AutomationRunStatus,
        _session_id: Option<String>,
        _summary: Option<String>,
    ) -> Result<iws_agent_automations::AutomationRun, UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }
    async fn run_automation(
        &self,
        _id: String,
        _session_id: String,
        _turn_id: uuid::Uuid,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }
    fn backend_settings(&self) -> Result<Vec<serde_json::Value>, UiApplicationError> {
        Ok(Vec::new())
    }
    async fn save_backend(
        &self,
        _id: Option<String>,
        _edit: iws_system_settings::BackendEdit,
    ) -> Result<serde_json::Value, UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }
    async fn delete_backend(&self, _id: String) -> Result<(), UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }
    async fn runtime_info(&self) -> serde_json::Value {
        json!({"channels": [], "default_channel": "", "provider": "unavailable", "model": "unavailable"})
    }
    async fn create_session(&self) -> Result<SessionSummary, UiApplicationError>;
    async fn list_sessions(&self, limit: u32) -> Result<Vec<SessionSummary>, UiApplicationError>;
    async fn get_messages(
        &self,
        session_id: &SessionId,
        limit: u32,
    ) -> Result<Vec<ChatMessage>, UiApplicationError>;
    async fn send_message(
        &self,
        session_id: &SessionId,
        content: String,
    ) -> Result<ChatMessage, UiApplicationError>;

    async fn send_message_to(
        &self,
        session_id: &SessionId,
        content: String,
        channel: Option<String>,
    ) -> Result<ChatMessage, UiApplicationError> {
        if channel.is_some() {
            return Err(UiApplicationError::InvalidRequest);
        }
        self.send_message(session_id, content).await
    }

    async fn send_message_with_selection(
        &self,
        session_id: &SessionId,
        content: String,
        channel: Option<String>,
        model_profile_id: Option<String>,
    ) -> Result<ChatMessage, UiApplicationError> {
        if model_profile_id.is_some() {
            return Err(UiApplicationError::InvalidRequest);
        }
        self.send_message_to(session_id, content, channel).await
    }

    async fn send_turn_with_selection(
        &self,
        _session_id: &SessionId,
        _content: String,
        _channel: Option<String>,
        _model_profile_id: Option<String>,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }

    async fn send_turn_with_effort(
        &self,
        session_id: &SessionId,
        content: String,
        channel: Option<String>,
        model_profile_id: Option<String>,
        reasoning_effort: Option<String>,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        let _ = reasoning_effort;
        self.send_turn_with_selection(session_id, content, channel, model_profile_id)
            .await
    }

    async fn send_guarded_turn(
        &self,
        session_id: &SessionId,
        content: String,
        options: TurnOptions,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        if options.attachment.is_some() {
            return Err(UiApplicationError::InvalidRequest);
        }
        self.send_turn_with_effort(
            session_id,
            content,
            options.channel,
            options.model_profile_id,
            options.reasoning_effort,
        )
        .await
    }

    fn turn_activity(&self, _session_id: &SessionId) -> serde_json::Value {
        json!({"active": false, "events": [], "approval": null})
    }

    async fn turn_diagnostics(
        //DeepSeek-V4-flash
        &self,                   //DeepSeek-V4-flash
        _session_id: &SessionId, //DeepSeek-V4-flash
        _limit: u32,             //DeepSeek-V4-flash
    ) -> Result<Vec<iws_agent_history::TurnDiagnostics>, UiApplicationError> {
        //DeepSeek-V4-flash
        Ok(Vec::new()) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    fn cancel_turn(
        &self,
        _session_id: &SessionId,
        _id: uuid::Uuid,
    ) -> Result<(), UiApplicationError> {
        Err(UiApplicationError::NotFound)
    }

    fn guardrails(&self) -> Result<iws_system_settings::GuardrailSettings, UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }

    async fn save_guardrails(
        &self,
        _settings: iws_system_settings::GuardrailSettings,
    ) -> Result<iws_system_settings::GuardrailSettings, UiApplicationError> {
        Err(UiApplicationError::Unavailable)
    }

    fn decide_tool(
        &self,
        _session_id: &SessionId,
        _id: uuid::Uuid,
        _allow: bool,
    ) -> Result<(), UiApplicationError> {
        Err(UiApplicationError::NotFound)
    }

    async fn run_capability(
        &self,
        _id: String,
        _input: String,
    ) -> Result<serde_json::Value, UiApplicationError> {
        Err(UiApplicationError::NotFound)
    }
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    Manual,
    AllowAll,
    #[default]
    Assisted,
}

pub struct TurnOptions {
    pub turn_id: Option<uuid::Uuid>,
    pub channel: Option<String>,
    pub model_profile_id: Option<String>,
    pub reasoning_effort: Option<String>,
    pub permission: PermissionMode,
    pub attachment: Option<WorkbenchAttachment>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkbenchTool {
    ArsenalOcr,
    SpearCatalog,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkbenchAttachment {
    pub tool: WorkbenchTool,
    pub input: Option<String>,
}

impl WorkbenchAttachment {
    fn is_valid(&self) -> bool {
        self.input.as_deref().is_none_or(|input| match self.tool {
            WorkbenchTool::ArsenalOcr => {
                !input.trim().is_empty()
                    && input.chars().count() <= 200
                    && !input.chars().any(char::is_control)
            }
            WorkbenchTool::SpearCatalog => {
                matches!(input, "overview" | "usa" | "china" | "global" | "realtime")
            }
        })
    }
}

#[derive(Clone)]
struct ApiState {
    application: Arc<dyn UiApplication>,
    auth: Arc<AuthManager>,
    config: Arc<UiConnectionConfig>,
}

#[derive(Clone)]
struct AuthManager {
    bootstrap: Arc<Mutex<Option<BootstrapGrant>>>,
    sign_in_digest: Option<[u8; 32]>,
    sessions: Arc<Mutex<HashMap<String, Instant>>>,
}

struct BootstrapGrant {
    digest: [u8; 32],
    expires_at: Instant,
}

impl AuthManager {
    fn new(token: &str, sign_in_token: Option<&str>) -> Self {
        Self {
            bootstrap: Arc::new(Mutex::new(Some(BootstrapGrant {
                digest: Sha256::digest(token.as_bytes()).into(),
                expires_at: Instant::now() + BOOTSTRAP_TTL,
            }))),
            sign_in_digest: sign_in_token.map(|token| Sha256::digest(token.as_bytes()).into()),
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn consume_bootstrap(&self, candidate: &str) -> Option<String> {
        let candidate_digest: [u8; 32] = Sha256::digest(candidate.as_bytes()).into();
        let configured = self
            .sign_in_digest
            .as_ref()
            .is_some_and(|digest| bool::from(digest.ct_eq(&candidate_digest)));
        if !configured {
            let mut grant = self.bootstrap.lock().ok()?;
            let current = grant.as_ref()?;
            if Instant::now() >= current.expires_at {
                grant.take();
                return None;
            }
            if !bool::from(current.digest.ct_eq(&candidate_digest)) {
                return None;
            }
            grant.take();
        }
        let session = uuid::Uuid::new_v4().to_string();
        let expires_at = Instant::now() + Duration::from_secs(SESSION_TTL_SECONDS);
        let mut sessions = self.sessions.lock().ok()?;
        sessions.retain(|_, expires_at| Instant::now() < *expires_at);
        sessions.insert(session.clone(), expires_at);
        Some(session)
    }

    fn is_authenticated(&self, headers: &HeaderMap) -> bool {
        let Some(cookie) = headers.get(COOKIE).and_then(|value| value.to_str().ok()) else {
            return false;
        };
        let Some(session) = cookie.split(';').find_map(|cookie| {
            let (name, value) = cookie.trim().split_once('=')?;
            (name == SESSION_COOKIE).then_some(value)
        }) else {
            return false;
        };
        self.sessions.lock().is_ok_and(|mut sessions| {
            sessions.retain(|_, expires_at| Instant::now() < *expires_at);
            sessions.contains_key(session)
        })
    }

    fn revoke(&self, headers: &HeaderMap) {
        if let Some(cookie) = headers.get(COOKIE).and_then(|value| value.to_str().ok())
            && let Some(session) = cookie.split(';').find_map(|cookie| {
                let (name, value) = cookie.trim().split_once('=')?;
                (name == SESSION_COOKIE).then_some(value)
            })
            && let Ok(mut sessions) = self.sessions.lock()
        {
            sessions.remove(session);
        }
    }
}

pub fn issue_bootstrap_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn router(
    application: Arc<dyn UiApplication>,
    config: UiConnectionConfig,
    bootstrap_token: &str,
) -> Result<Router, UiConfigurationError> {
    router_with_sign_in_token(application, config, bootstrap_token, None)
}

pub fn router_with_sign_in_token(
    application: Arc<dyn UiApplication>,
    config: UiConnectionConfig,
    bootstrap_token: &str,
    sign_in_token: Option<&str>,
) -> Result<Router, UiConfigurationError> {
    let allowed_origins = config
        .allowed_origins
        .iter()
        .map(|origin| {
            HeaderValue::from_str(origin)
                .map_err(|_| UiConfigurationError::InvalidOrigin(origin.clone()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let state = ApiState {
        application,
        auth: Arc::new(AuthManager::new(bootstrap_token, sign_in_token)),
        config: Arc::new(config),
    };

    let protected = Router::new()
        .route("/api/v1/runtime", get(runtime_info))
        .route(
            "/api/v1/settings/guardrails",
            get(get_guardrails).patch(update_guardrails),
        )
        .route(
            "/api/v2/sessions/{session_id}/turns/{turn_id}/cancel",
            post(cancel_turn),
        )
        .route("/api/v1/capabilities", get(get_capabilities))
        .route(
            "/api/v1/capabilities/{id}",
            axum::routing::patch(set_capability),
        )
        .route(
            "/api/v1/automations",
            get(list_automations).post(create_automation),
        )
        .route("/api/v1/automation-folders", get(list_automation_folders))
        .route(
            "/api/v1/automations/{id}",
            delete(delete_automation).patch(edit_automation),
        )
        .route(
            "/api/v1/automations/{id}/runs",
            post(begin_automation_run),
        )
        .route(
            "/api/v1/automations/{id}/runs/{run_id}",
            axum::routing::patch(finish_automation_run),
        )
        .route("/api/v1/automations/{id}/run", post(run_automation))
        .route(
            "/api/v1/settings/backends",
            get(list_backends).post(create_backend),
        )
        .route(
            "/api/v1/settings/backends/{id}",
            delete(delete_backend).patch(edit_backend),
        )
        .route("/api/v1/sessions", get(list_sessions).post(create_session))
        .route(
            "/api/v1/sessions/{id}",
            delete(delete_session).patch(update_session),
        )
        .route("/api/v1/projects", get(list_projects).post(create_project))
        .route(
            "/api/v1/projects/{id}",
            delete(delete_project).patch(rename_project),
        )
        .route("/api/v1/projects/{id}/sessions", get(project_sessions))
        .route(
            "/api/v1/sessions/{session_id}/messages",
            get(get_messages).post(send_message),
        )
        .route(
            "/api/v2/sessions/{session_id}/messages",
            get(get_turn_messages).post(send_turn_message),
        )
        .route(
            "/api/v2/sessions/{session_id}/activity",
            get(turn_activity).post(decide_tool),
        )
        .route(
            //DeepSeek-V4-flash
            "/api/v2/sessions/{session_id}/diagnostics", //DeepSeek-V4-flash
            get(turn_diagnostics),                       //DeepSeek-V4-flash
        ) //DeepSeek-V4-flash
        .route("/api/v1/capabilities/{id}/run", post(run_capability))
        .route("/api/v1/auth/logout", post(logout))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            authorize_request,
        ));

    let cors = CorsLayer::new()
        .allow_origin(allowed_origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([CONTENT_TYPE])
        .allow_credentials(true);

    Ok(Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/auth/bootstrap", post(bootstrap))
        .merge(protected)
        .layer(axum::extract::DefaultBodyLimit::max(
            state.config.max_request_bytes,
        ))
        .layer(cors)
        .with_state(state))
}

async fn health(State(state): State<ApiState>) -> impl IntoResponse {
    let ready = state.application.readiness().await;
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(json!({"status": if ready { "ready" } else { "not_ready" }})),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BootstrapRequest {
    token: String,
}

async fn bootstrap(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Json(request): Json<BootstrapRequest>,
) -> Response {
    if !valid_local_request(&headers, &state.config) {
        return api_error(
            StatusCode::FORBIDDEN,
            "UI_ORIGIN_REJECTED",
            "local origin required",
        );
    }
    let Some(session) = state.auth.consume_bootstrap(&request.token) else {
        return api_error(
            StatusCode::UNAUTHORIZED,
            "UI_BOOTSTRAP_INVALID",
            "sign-in token is invalid or the launch link has expired",
        );
    };
    let cookie = format!(
        "{SESSION_COOKIE}={session}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_TTL_SECONDS}"
    );
    let mut response = Json(json!({"authenticated": true})).into_response();
    response.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie).expect("cookie value is generated from a UUID"),
    );
    response
}

async fn authorize_request(
    State(state): State<ApiState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if !valid_local_request(request.headers(), &state.config) {
        return api_error(
            StatusCode::FORBIDDEN,
            "UI_ORIGIN_REJECTED",
            "local origin required",
        );
    }
    if !state.auth.is_authenticated(request.headers()) {
        return api_error(
            StatusCode::UNAUTHORIZED,
            "UI_AUTH_REQUIRED",
            "bootstrap authentication is required",
        );
    }
    next.run(request).await
}

fn valid_local_request(headers: &HeaderMap, config: &UiConnectionConfig) -> bool {
    let host_matches = headers
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|host| {
            host.eq_ignore_ascii_case(&config.authority)
                || host.eq_ignore_ascii_case(&config.authority.replace("127.0.0.1", "localhost"))
                || host.eq_ignore_ascii_case(&config.authority.replace("[::1]", "localhost"))
        });
    if !host_matches {
        return false;
    }
    let Some(origin) = headers.get(ORIGIN) else {
        return true;
    };
    origin
        .to_str()
        .is_ok_and(|origin| config.allowed_origins.contains(origin))
}

async fn list_sessions(
    State(state): State<ApiState>,
    Query(query): Query<Pagination>,
) -> Result<Json<Vec<SessionSummary>>, ApiResponseError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    state
        .application
        .list_sessions(limit)
        .await
        .map(Json)
        .map_err(ApiResponseError::from)
}

async fn create_session(
    State(state): State<ApiState>,
) -> Result<Json<SessionSummary>, ApiResponseError> {
    state
        .application
        .create_session()
        .await
        .map(Json)
        .map_err(ApiResponseError::from)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pagination {
    limit: Option<u32>,
}

fn history_store(state: &ApiState) -> Result<&dyn ChatHistoryStore, ApiResponseError> {
    state
        .application
        .history_store()
        .ok_or_else(|| UiApplicationError::Unavailable.into())
}

fn history_id(id: String) -> Result<SessionId, ApiResponseError> {
    SessionId::parse(id).map_err(|error| UiApplicationError::from(error).into())
}

impl From<HistoryError> for ApiResponseError {
    fn from(error: HistoryError) -> Self {
        UiApplicationError::from(error).into()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NameRequest {
    name: String,
}

async fn list_projects(
    State(state): State<ApiState>,
) -> Result<Json<Vec<Project>>, ApiResponseError> {
    Ok(Json(history_store(&state)?.list_projects().await?))
}

async fn create_project(
    State(state): State<ApiState>,
    Json(request): Json<NameRequest>,
) -> Result<Json<Project>, ApiResponseError> {
    Ok(Json(
        history_store(&state)?.create_project(request.name).await?,
    ))
}

async fn rename_project(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(request): Json<NameRequest>,
) -> Result<StatusCode, ApiResponseError> {
    history_store(&state)?
        .rename_project(&history_id(id)?, request.name)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_project(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiResponseError> {
    history_store(&state)?
        .delete_project(&history_id(id)?)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn project_sessions(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Query(query): Query<Pagination>,
) -> Result<Json<Vec<SessionSummary>>, ApiResponseError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    Ok(Json(
        history_store(&state)?
            .project_sessions(&history_id(id)?, limit)
            .await?,
    ))
}

async fn update_session(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(update): Json<SessionUpdate>,
) -> Result<StatusCode, ApiResponseError> {
    history_store(&state)?
        .update_session(&history_id(id)?, update)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_session(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiResponseError> {
    history_store(&state)?
        .delete_session(&history_id(id)?)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_messages(
    State(state): State<ApiState>,
    Path(session_id): Path<String>,
    Query(query): Query<Pagination>,
) -> Result<Json<Vec<ChatMessage>>, ApiResponseError> {
    let session_id = SessionId::parse(session_id)
        .map_err(|_| ApiResponseError::new(StatusCode::BAD_REQUEST, "UI_SESSION_ID_INVALID"))?;
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    state
        .application
        .get_messages(&session_id, limit)
        .await
        .map(|messages| Json(messages.into_iter().map(legacy_chat_message).collect()))
        .map_err(ApiResponseError::from)
}

async fn get_turn_messages(
    State(state): State<ApiState>,
    Path(session_id): Path<String>,
    Query(query): Query<Pagination>,
) -> Result<Json<Vec<ChatMessage>>, ApiResponseError> {
    let session_id = SessionId::parse(session_id)
        .map_err(|_| ApiResponseError::new(StatusCode::BAD_REQUEST, "UI_SESSION_ID_INVALID"))?;
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    state
        .application
        .get_messages(&session_id, limit)
        .await
        .map(Json)
        .map_err(ApiResponseError::from)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendMessageRequest {
    content: String,
    #[serde(default)]
    channel_id: Option<String>,
    #[serde(default)]
    model_profile_id: Option<String>,
    #[serde(default)]
    reasoning_effort: Option<String>,
    #[serde(default)]
    permission: PermissionMode,
    #[serde(default)]
    attachment: Option<WorkbenchAttachment>,
    #[serde(default)]
    turn_id: Option<String>,
}

fn validate_message_request(
    state: &ApiState,
    session_id: String,
    request: &SendMessageRequest,
) -> Result<SessionId, ApiResponseError> {
    let session_id = SessionId::parse(session_id)
        .map_err(|_| ApiResponseError::new(StatusCode::BAD_REQUEST, "UI_SESSION_ID_INVALID"))?;
    if request.content.trim().is_empty()
        || request.content.len() > state.config.max_message_bytes
        || request
            .model_profile_id
            .as_ref()
            .is_some_and(|profile| profile.trim().is_empty() || profile.len() > 128)
        || request
            .reasoning_effort
            .as_deref()
            .is_some_and(|effort| !matches!(effort, "minimal" | "low" | "medium" | "high" | "max"))
        || request
            .attachment
            .as_ref()
            .is_some_and(|attachment| !attachment.is_valid())
    {
        return Err(ApiResponseError::new(
            StatusCode::BAD_REQUEST,
            "UI_MESSAGE_INVALID",
        ));
    }
    Ok(session_id)
}

async fn send_message(
    State(state): State<ApiState>,
    Path(session_id): Path<String>,
    Json(request): Json<SendMessageRequest>,
) -> Result<Json<ChatMessage>, ApiResponseError> {
    let session_id = validate_message_request(&state, session_id, &request)?;
    if request.attachment.is_some() {
        return Err(UiApplicationError::InvalidRequest.into());
    }
    state
        .application
        .send_message_with_selection(
            &session_id,
            request.content,
            request.channel_id,
            request.model_profile_id,
        )
        .await
        .map(legacy_chat_message)
        .map(Json)
        .map_err(ApiResponseError::from)
}

async fn send_turn_message(
    State(state): State<ApiState>,
    Path(session_id): Path<String>,
    Json(request): Json<SendMessageRequest>,
) -> Result<Json<TurnEnvelope>, ApiResponseError> {
    let session_id = validate_message_request(&state, session_id, &request)?;
    let response = state
        .application
        .send_guarded_turn(
            &session_id,
            request.content,
            TurnOptions {
                turn_id: request
                    .turn_id
                    .as_deref()
                    .map(uuid::Uuid::parse_str)
                    .transpose()
                    .map_err(|_| UiApplicationError::InvalidRequest)?,
                channel: request.channel_id,
                model_profile_id: request.model_profile_id,
                reasoning_effort: request.reasoning_effort,
                permission: request.permission,
                attachment: request.attachment,
            },
        )
        .await?;
    if !response.is_valid() {
        return Err(ApiResponseError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "UI_TURN_RESPONSE_INVALID",
        ));
    }
    Ok(Json(response))
}

fn legacy_chat_message(mut message: ChatMessage) -> ChatMessage {
    message.outcome = None;
    message
}

async fn cancel_turn(
    State(state): State<ApiState>,
    Path((session_id, turn_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiResponseError> {
    let session_id =
        SessionId::parse(session_id).map_err(|_| UiApplicationError::InvalidRequest)?;
    let turn_id =
        uuid::Uuid::parse_str(&turn_id).map_err(|_| UiApplicationError::InvalidRequest)?;
    state.application.cancel_turn(&session_id, turn_id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_guardrails(
    State(state): State<ApiState>,
) -> Result<Json<iws_system_settings::GuardrailSettings>, ApiResponseError> {
    Ok(Json(state.application.guardrails()?))
}

async fn update_guardrails(
    State(state): State<ApiState>,
    Json(settings): Json<iws_system_settings::GuardrailSettings>,
) -> Result<Json<iws_system_settings::GuardrailSettings>, ApiResponseError> {
    Ok(Json(state.application.save_guardrails(settings).await?))
}

async fn turn_activity(
    State(state): State<ApiState>,
    Path(session_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiResponseError> {
    let session_id = SessionId::parse(session_id)
        .map_err(|_| ApiResponseError::new(StatusCode::BAD_REQUEST, "UI_SESSION_ID_INVALID"))?;
    Ok(Json(state.application.turn_activity(&session_id)))
}

async fn turn_diagnostics(
    //DeepSeek-V4-flash
    State(state): State<ApiState>,   //DeepSeek-V4-flash
    Path(session_id): Path<String>,  //DeepSeek-V4-flash
    Query(query): Query<Pagination>, //DeepSeek-V4-flash
) -> Result<Json<Vec<iws_agent_history::TurnDiagnostics>>, ApiResponseError> {
    //DeepSeek-V4-flash
    let session_id = SessionId::parse(session_id) //DeepSeek-V4-flash
        .map_err(|_| ApiResponseError::new(StatusCode::BAD_REQUEST, "UI_SESSION_ID_INVALID"))?; //DeepSeek-V4-flash
    let limit = query
        .limit
        .unwrap_or(iws_agent_history::DEFAULT_TURN_DIAGNOSTICS_LIMIT)
        .clamp(1, iws_agent_history::MAX_TURN_DIAGNOSTICS_LIMIT);
    state //DeepSeek-V4-flash
        .application //DeepSeek-V4-flash
        .turn_diagnostics(&session_id, limit) //DeepSeek-V4-flash
        .await //DeepSeek-V4-flash
        .map(Json) //DeepSeek-V4-flash
        .map_err(ApiResponseError::from) //DeepSeek-V4-flash
} //DeepSeek-V4-flash

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolDecision {
    id: String,
    allow: bool,
}

async fn decide_tool(
    State(state): State<ApiState>,
    Path(session_id): Path<String>,
    Json(request): Json<ToolDecision>,
) -> Result<StatusCode, ApiResponseError> {
    let session_id = SessionId::parse(session_id)
        .map_err(|_| ApiResponseError::new(StatusCode::BAD_REQUEST, "UI_SESSION_ID_INVALID"))?;
    let id = uuid::Uuid::parse_str(&request.id).map_err(|_| UiApplicationError::InvalidRequest)?;
    state
        .application
        .decide_tool(&session_id, id, request.allow)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CapabilityInput {
    input: String,
}

async fn run_capability(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(request): Json<CapabilityInput>,
) -> Result<Json<serde_json::Value>, ApiResponseError> {
    if request.input.is_empty() || request.input.len() > 200 {
        return Err(UiApplicationError::InvalidRequest.into());
    }
    Ok(Json(
        state.application.run_capability(id, request.input).await?,
    ))
}

async fn runtime_info(State(state): State<ApiState>) -> Json<serde_json::Value> {
    Json(state.application.runtime_info().await)
}

async fn get_capabilities(State(state): State<ApiState>) -> Json<serde_json::Value> {
    Json(state.application.capabilities())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CapabilityRequest {
    enabled: bool,
}

async fn set_capability(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(request): Json<CapabilityRequest>,
) -> Result<Json<serde_json::Value>, ApiResponseError> {
    Ok(Json(
        state
            .application
            .set_capability(id, request.enabled)
            .await?,
    ))
}

use iws_agent_automations::{Automation, AutomationError, AutomationInput, AutomationStore};

impl From<AutomationError> for UiApplicationError {
    fn from(error: AutomationError) -> Self {
        match error {
            AutomationError::Invalid => Self::InvalidRequest,
            AutomationError::NotFound => Self::NotFound,
            AutomationError::Unavailable => Self::Unavailable,
        }
    }
}

fn automation_store(state: &ApiState) -> Result<&AutomationStore, UiApplicationError> {
    state
        .application
        .automations()
        .ok_or(UiApplicationError::Unavailable)
}

async fn list_automations(
    State(state): State<ApiState>,
) -> Result<Json<Vec<Automation>>, ApiResponseError> {
    Ok(Json(
        automation_store(&state)?
            .list()
            .await
            .map_err(UiApplicationError::from)?,
    ))
}

async fn list_automation_folders(
    State(state): State<ApiState>,
) -> Result<Json<Vec<String>>, ApiResponseError> {
    Ok(Json(state.application.automation_folders().await?))
}

async fn begin_automation_run(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Json<iws_agent_automations::AutomationRun>, ApiResponseError> {
    Ok(Json(state.application.begin_automation_run(id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FinishAutomationRunRequest {
    status: iws_agent_automations::AutomationRunStatus,
    session_id: Option<String>,
    summary: Option<String>,
}

async fn finish_automation_run(
    State(state): State<ApiState>,
    Path((id, run_id)): Path<(String, String)>,
    Json(request): Json<FinishAutomationRunRequest>,
) -> Result<Json<iws_agent_automations::AutomationRun>, ApiResponseError> {
    Ok(Json(
        state
            .application
            .finish_automation_run(
                id,
                run_id,
                request.status,
                request.session_id,
                request.summary,
            )
            .await?,
    ))
}

async fn create_automation(
    State(state): State<ApiState>,
    Json(input): Json<AutomationInput>,
) -> Result<Json<Automation>, ApiResponseError> {
    Ok(Json(
        automation_store(&state)?
            .save(None, input)
            .await
            .map_err(UiApplicationError::from)?,
    ))
}

async fn edit_automation(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(input): Json<AutomationInput>,
) -> Result<Json<Automation>, ApiResponseError> {
    Ok(Json(
        automation_store(&state)?
            .save(Some(id), input)
            .await
            .map_err(UiApplicationError::from)?,
    ))
}

async fn delete_automation(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiResponseError> {
    automation_store(&state)?
        .delete(id)
        .await
        .map_err(UiApplicationError::from)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn run_automation(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(request): Json<AutomationRunRequest>,
) -> Result<Json<TurnEnvelope>, ApiResponseError> {
    let turn_id = uuid::Uuid::parse_str(&request.turn_id)
        .map_err(|_| UiApplicationError::InvalidRequest)?;
    Ok(Json(
        state
            .application
            .run_automation(id, request.session_id, turn_id)
            .await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AutomationRunRequest {
    session_id: String,
    turn_id: String,
}

async fn list_backends(
    State(state): State<ApiState>,
) -> Result<Json<Vec<serde_json::Value>>, ApiResponseError> {
    Ok(Json(state.application.backend_settings()?))
}

async fn create_backend(
    State(state): State<ApiState>,
    Json(edit): Json<iws_system_settings::BackendEdit>,
) -> Result<Json<serde_json::Value>, ApiResponseError> {
    Ok(Json(state.application.save_backend(None, edit).await?))
}

async fn edit_backend(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(edit): Json<iws_system_settings::BackendEdit>,
) -> Result<Json<serde_json::Value>, ApiResponseError> {
    Ok(Json(state.application.save_backend(Some(id), edit).await?))
}

async fn delete_backend(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiResponseError> {
    state.application.delete_backend(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn logout(State(state): State<ApiState>, headers: HeaderMap) -> Response {
    state.auth.revoke(&headers);
    let mut response = Json(json!({"authenticated": false})).into_response();
    response.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_static("iws_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"),
    );
    response
}

#[derive(Clone, Debug)]
struct ApiResponseError {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
}

impl ApiResponseError {
    fn new(status: StatusCode, code: &'static str) -> Self {
        Self::with_message(status, code, "request could not be completed")
    }

    fn with_message(status: StatusCode, code: &'static str, message: &'static str) -> Self {
        Self {
            status,
            code,
            message,
        }
    }
}

impl From<UiApplicationError> for ApiResponseError {
    fn from(error: UiApplicationError) -> Self {
        match error {
            UiApplicationError::NotFound => Self::new(StatusCode::NOT_FOUND, "UI_NOT_FOUND"),
            UiApplicationError::InvalidRequest => {
                Self::new(StatusCode::BAD_REQUEST, "UI_REQUEST_INVALID")
            }
            UiApplicationError::Unavailable => {
                Self::new(StatusCode::SERVICE_UNAVAILABLE, "UI_SERVICE_UNAVAILABLE")
            }
            UiApplicationError::CapacityExceeded => Self::with_message(
                StatusCode::TOO_MANY_REQUESTS,
                "UI_CAPACITY_EXCEEDED",
                "task capacity is full; retry when an active task completes",
            ),
            UiApplicationError::Conflict => Self::new(StatusCode::CONFLICT, "UI_CONFLICT"),
        }
    }
}

impl From<HistoryError> for UiApplicationError {
    fn from(error: HistoryError) -> Self {
        match error {
            HistoryError::SessionNotFound => Self::NotFound,
            HistoryError::InvalidSessionId | HistoryError::Rejected => Self::InvalidRequest,
            HistoryError::Unavailable => Self::Unavailable,
        }
    }
}

impl IntoResponse for ApiResponseError {
    fn into_response(self) -> Response {
        api_error(self.status, self.code, self.message)
    }
}

fn api_error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"error": {"code": code, "message": message}})),
    )
        .into_response()
}

pub fn unix_time_ms() -> Result<u64, std::time::SystemTimeError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis().min(u64::MAX as u128) as u64)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::body::{Body, to_bytes};
    use axum::http::header::{CONTENT_TYPE, COOKIE, HOST, ORIGIN};
    use axum::http::{Request, StatusCode};
    use iws_agent_history::{
        ChatMessage, SessionId, SessionSummary, TurnEnvelope, TurnOutcome, TurnOutcomeStatus,
    };
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::{
        ApiResponseError, UiApplication, UiApplicationError, UiConnectionConfig,
        issue_bootstrap_token, router,
    };

    #[test]
    fn task_capacity_errors_are_reported_as_too_many_requests() {
        let error = ApiResponseError::from(UiApplicationError::CapacityExceeded);
        assert_eq!(error.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(error.code, "UI_CAPACITY_EXCEEDED");
        assert_eq!(
            error.message,
            "task capacity is full; retry when an active task completes"
        );
    }

    struct TestApplication;

    struct SelectionApplication {
        selected: Arc<Mutex<Option<(Option<String>, Option<String>, Option<String>)>>>,
    }

    #[async_trait::async_trait]
    impl UiApplication for TestApplication {
        async fn readiness(&self) -> bool {
            true
        }

        async fn create_session(&self) -> Result<SessionSummary, UiApplicationError> {
            Err(UiApplicationError::Unavailable)
        }

        async fn list_sessions(
            &self,
            _limit: u32,
        ) -> Result<Vec<SessionSummary>, UiApplicationError> {
            Ok(Vec::new())
        }

        async fn get_messages(
            &self,
            _session_id: &SessionId,
            _limit: u32,
        ) -> Result<Vec<ChatMessage>, UiApplicationError> {
            Err(UiApplicationError::NotFound)
        }

        async fn send_message(
            &self,
            _session_id: &SessionId,
            _content: String,
        ) -> Result<ChatMessage, UiApplicationError> {
            Err(UiApplicationError::InvalidRequest)
        }
    }

    fn request(method: &str, uri: &str, body: &str) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(HOST, "127.0.0.1:8787")
            .header(ORIGIN, "http://127.0.0.1:8787")
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .expect("request builds")
    }

    async fn response_json(response: axum::response::Response) -> Value {
        let bytes = to_bytes(response.into_body(), 1024 * 1024)
            .await
            .expect("response body reads");
        serde_json::from_slice(&bytes).expect("response is JSON")
    }

    #[async_trait::async_trait]
    impl UiApplication for SelectionApplication {
        async fn readiness(&self) -> bool {
            true
        }

        async fn create_session(&self) -> Result<SessionSummary, UiApplicationError> {
            Err(UiApplicationError::Unavailable)
        }

        async fn list_sessions(
            &self,
            _limit: u32,
        ) -> Result<Vec<SessionSummary>, UiApplicationError> {
            Ok(Vec::new())
        }

        async fn get_messages(
            &self,
            _session_id: &SessionId,
            _limit: u32,
        ) -> Result<Vec<ChatMessage>, UiApplicationError> {
            Err(UiApplicationError::NotFound)
        }

        async fn send_message(
            &self,
            _session_id: &SessionId,
            _content: String,
        ) -> Result<ChatMessage, UiApplicationError> {
            Err(UiApplicationError::InvalidRequest)
        }

        async fn send_message_with_selection(
            &self,
            session_id: &SessionId,
            content: String,
            channel: Option<String>,
            model_profile_id: Option<String>,
        ) -> Result<ChatMessage, UiApplicationError> {
            *self.selected.lock().expect("selection lock is available") =
                Some((channel, model_profile_id, None));
            Ok(ChatMessage {
                message_id: "assistant-message".to_owned(),
                session_id: session_id.clone(),
                role: iws_agent_history::MessageRole::Assistant,
                content,
                created_at_unix_ms: 1,
                outcome: Some(TurnOutcome::completed()),
            })
        }

        async fn send_turn_with_selection(
            &self,
            session_id: &SessionId,
            _content: String,
            channel: Option<String>,
            model_profile_id: Option<String>,
        ) -> Result<TurnEnvelope, UiApplicationError> {
            *self.selected.lock().expect("selection lock is available") =
                Some((channel, model_profile_id, None));
            let message = ChatMessage {
                message_id: "budget-message".to_owned(),
                session_id: session_id.clone(),
                role: iws_agent_history::MessageRole::Assistant,
                content: "budget exhausted".to_owned(),
                created_at_unix_ms: 1,
                outcome: None,
            };
            Ok(TurnEnvelope::new(
                TurnOutcome::new(
                    TurnOutcomeStatus::BudgetExhausted,
                    Some("AGENT_TOKEN_BUDGET".to_owned()),
                ),
                message,
            )
            .expect("valid outcome creates a turn envelope"))
        }

        async fn send_turn_with_effort(
            &self,
            session_id: &SessionId,
            _content: String,
            channel: Option<String>,
            model_profile_id: Option<String>,
            reasoning_effort: Option<String>,
        ) -> Result<TurnEnvelope, UiApplicationError> {
            *self.selected.lock().expect("selection lock is available") =
                Some((channel, model_profile_id, reasoning_effort));
            let message = ChatMessage {
                message_id: "budget-message".to_owned(),
                session_id: session_id.clone(),
                role: iws_agent_history::MessageRole::Assistant,
                content: "budget exhausted".to_owned(),
                created_at_unix_ms: 1,
                outcome: None,
            };
            Ok(TurnEnvelope::new(
                TurnOutcome::new(
                    TurnOutcomeStatus::BudgetExhausted,
                    Some("AGENT_TOKEN_BUDGET".to_owned()),
                ),
                message,
            )
            .expect("valid outcome creates a turn envelope"))
        }
    }

    #[tokio::test]
    async fn bootstrap_token_is_one_time_and_cookie_authorizes_protected_api() {
        let token = issue_bootstrap_token();
        let application: Arc<dyn UiApplication> = Arc::new(TestApplication);
        let service = router(
            application,
            UiConnectionConfig::loopback("127.0.0.1", 8787),
            &token,
        )
        .expect("default same-origin configuration is valid");
        let response = service
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/auth/bootstrap",
                &json!({"token": token}).to_string(),
            ))
            .await
            .expect("bootstrap response");
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response
            .headers()
            .get("set-cookie")
            .expect("session cookie is issued")
            .to_str()
            .expect("cookie is valid header");
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Strict"));
        let cookie_value = cookie.split(';').next().expect("cookie pair exists");

        let mut protected_request = request("GET", "/api/v1/sessions?limit=20", "");
        protected_request.headers_mut().insert(
            COOKIE,
            cookie_value.parse().expect("generated cookie is valid"),
        );
        let protected = service
            .clone()
            .oneshot(protected_request)
            .await
            .expect("protected response");
        assert_eq!(protected.status(), StatusCode::OK);
        assert_eq!(response_json(protected).await, json!([]));

        let replay = service
            .oneshot(request(
                "POST",
                "/api/v1/auth/bootstrap",
                &json!({"token": token}).to_string(),
            ))
            .await
            .expect("replayed bootstrap response");
        assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn configured_token_is_reusable_but_still_requires_an_allowed_origin() {
        let token = "test_configured_sign_in_token";
        let service = super::router_with_sign_in_token(
            Arc::new(TestApplication),
            UiConnectionConfig::loopback("127.0.0.1", 8787),
            &issue_bootstrap_token(),
            Some(token),
        )
        .unwrap();
        let body = json!({"token": token}).to_string();
        let mut foreign = request("POST", "/api/v1/auth/bootstrap", &body);
        foreign
            .headers_mut()
            .insert(ORIGIN, "https://attacker.example".parse().unwrap());
        assert_eq!(
            service.clone().oneshot(foreign).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        for candidate in ["incorrect", token, token] {
            let response = service
                .clone()
                .oneshot(request(
                    "POST",
                    "/api/v1/auth/bootstrap",
                    &json!({"token": candidate}).to_string(),
                ))
                .await
                .unwrap();
            if candidate == token {
                assert_eq!(response.status(), StatusCode::OK);
                assert!(response.headers().contains_key("set-cookie"));
            } else {
                assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            }
        }
    }

    #[tokio::test]
    async fn rejects_unapproved_origin_and_unauthenticated_history_reads() {
        let application: Arc<dyn UiApplication> = Arc::new(TestApplication);
        let service = router(
            application,
            UiConnectionConfig::loopback("127.0.0.1", 8787),
            &issue_bootstrap_token(),
        )
        .expect("default same-origin configuration is valid");
        let mut wrong_origin = request(
            "POST",
            "/api/v1/auth/bootstrap",
            &json!({"token": "wrong"}).to_string(),
        );
        wrong_origin.headers_mut().insert(
            ORIGIN,
            "https://attacker.example"
                .parse()
                .expect("origin header parses"),
        );
        let rejected = service
            .clone()
            .oneshot(wrong_origin)
            .await
            .expect("origin rejection response");
        assert_eq!(rejected.status(), StatusCode::FORBIDDEN);

        for (method, path) in [
            ("GET", "/api/v1/sessions"),
            ("DELETE", "/api/v1/sessions/test"),
            ("DELETE", "/api/v1/projects/test"),
            ("POST", "/api/v1/automations/test/run"),
            ("PATCH", "/api/v1/capabilities/arsenal_ocr"),
            ("POST", "/api/v1/settings/backends"),
        ] {
            let unauthenticated = service
                .clone()
                .oneshot(request(method, path, ""))
                .await
                .expect("auth rejection response");
            assert_eq!(
                unauthenticated.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {path}"
            );
        }
    }

    #[tokio::test]
    async fn allows_only_explicit_loopback_origins_for_development_preflight() {
        let mut config = UiConnectionConfig::loopback("127.0.0.1", 8787);
        config
            .allow_loopback_origin("http://127.0.0.1:5173")
            .expect("Vite loopback origin is valid");
        assert!(
            config
                .allow_loopback_origin("https://attacker.example")
                .is_err()
        );
        let application: Arc<dyn UiApplication> = Arc::new(TestApplication);
        let service = router(application, config, &issue_bootstrap_token())
            .expect("explicit local origins are valid");
        let preflight = Request::builder()
            .method("OPTIONS")
            .uri("/api/v1/auth/bootstrap")
            .header(HOST, "127.0.0.1:8787")
            .header(ORIGIN, "http://127.0.0.1:5173")
            .header("access-control-request-method", "POST")
            .header("access-control-request-headers", "content-type")
            .body(Body::empty())
            .expect("preflight request builds");
        let response = service
            .oneshot(preflight)
            .await
            .expect("preflight response");
        assert!(response.status().is_success());
        assert_eq!(
            response
                .headers()
                .get("access-control-allow-origin")
                .expect("allowed origin is echoed")
                .to_str()
                .expect("allow-origin is valid"),
            "http://127.0.0.1:5173"
        );
        assert_eq!(
            response
                .headers()
                .get("access-control-allow-credentials")
                .expect("credentialed session is enabled")
                .to_str()
                .expect("allow-credentials is valid"),
            "true"
        );
    }

    #[tokio::test]
    async fn forwards_agent_and_model_profile_selection_with_message() {
        let token = issue_bootstrap_token();
        let selected = Arc::new(Mutex::new(None));
        let application: Arc<dyn UiApplication> = Arc::new(SelectionApplication {
            selected: Arc::clone(&selected),
        });
        let service = router(
            application,
            UiConnectionConfig::loopback("127.0.0.1", 8787),
            &token,
        )
        .expect("default same-origin configuration is valid");
        let bootstrap = service
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/auth/bootstrap",
                &json!({"token": token}).to_string(),
            ))
            .await
            .expect("bootstrap response");
        let cookie = bootstrap
            .headers()
            .get("set-cookie")
            .expect("session cookie is issued")
            .to_str()
            .expect("cookie is valid header")
            .split(';')
            .next()
            .expect("cookie pair exists")
            .to_owned();
        let mut message = request(
            "POST",
            "/api/v1/sessions/550e8400-e29b-41d4-a716-446655440000/messages",
            &json!({
                "content": "hello",
                "channel_id": "copilot",
                "model_profile_id": "local-deepseek"
            })
            .to_string(),
        );
        message
            .headers_mut()
            .insert(COOKIE, cookie.parse().expect("generated cookie is valid"));

        let response = service.oneshot(message).await.expect("message response");

        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response_json(response).await.get("outcome").is_none(),
            "legacy message responses keep their original shape"
        );
        assert_eq!(
            *selected.lock().expect("selection lock is available"),
            Some((
                Some("copilot".to_owned()),
                Some("local-deepseek".to_owned()),
                None
            ))
        );
    }

    #[tokio::test]
    async fn v2_message_route_returns_a_versioned_terminal_outcome() {
        let token = issue_bootstrap_token();
        let selected = Arc::new(Mutex::new(None));
        let application: Arc<dyn UiApplication> = Arc::new(SelectionApplication {
            selected: Arc::clone(&selected),
        });
        let service = router(
            application,
            UiConnectionConfig::loopback("127.0.0.1", 8787),
            &token,
        )
        .expect("default same-origin configuration is valid");
        let bootstrap = service
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/auth/bootstrap",
                &json!({"token": token}).to_string(),
            ))
            .await
            .expect("bootstrap response");
        let cookie = bootstrap
            .headers()
            .get("set-cookie")
            .expect("session cookie is issued")
            .to_str()
            .expect("cookie is valid header")
            .split(';')
            .next()
            .expect("cookie pair exists")
            .to_owned();
        let mut message = request(
            "POST",
            "/api/v2/sessions/550e8400-e29b-41d4-a716-446655440000/messages",
            &json!({
                "content": "hello",
                "channel_id": "copilot",
                "model_profile_id": "local-deepseek",
                "reasoning_effort": "high"
            })
            .to_string(),
        );
        message
            .headers_mut()
            .insert(COOKIE, cookie.parse().expect("generated cookie is valid"));

        let response = service.oneshot(message).await.expect("turn response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response_json(response).await,
            json!({
                "version": 1,
                "outcome": {
                    "version": 1,
                    "status": "budget_exhausted",
                    "reason_code": "AGENT_TOKEN_BUDGET"
                },
                "message": {
                    "message_id": "budget-message",
                    "session_id": "550e8400-e29b-41d4-a716-446655440000",
                    "role": "assistant",
                    "content": "budget exhausted",
                    "created_at_unix_ms": 1
                },
                "error": {
                    "code": "AGENT_TOKEN_BUDGET",
                    "message": "budget exhausted"
                }
            })
        );
        assert_eq!(
            *selected.lock().expect("selection lock is available"),
            Some((
                Some("copilot".to_owned()),
                Some("local-deepseek".to_owned()),
                Some("high".to_owned())
            ))
        );
    }
}
