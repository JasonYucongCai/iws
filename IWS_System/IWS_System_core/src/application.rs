use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use iws_agent_automations::{
    Automation, AutomationMode, AutomationPermissionMode, AutomationRun, AutomationRunStatus,
    AutomationStore,
};
use iws_agent_history::{
    ChatHistoryStore, ChatMessage, HistoryError, MessageRole, SessionId, SessionSummary,
    TurnEnvelope, TurnOutcome, TurnOutcomeStatus,
};
use iws_ipp_runtime::executor::{ExecuteFault, Executor};
use iws_ipp_runtime::records::{InputOrigin, InvocationContext, InvocationInput};
use iws_ui_connection::{
    PermissionMode, TurnOptions, UiApplication, UiApplicationError, WorkbenchTool,
};
use serde_json::json;
use thiserror::Error;

pub(crate) const MAX_MODEL_PROFILE_DIAGNOSTICS: usize = 64;
const DEFAULT_MAX_CONCURRENT_TASKS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ModelProfileDiagnosticCode {
    ReadFailed,
    InvalidConfiguration,
    DuplicateProfileId,
    CredentialUnavailable,
    ConstructionFailed,
    ChannelMismatch,
    ProfileLimitReached,
    DirectoryUnavailable,
    DirectoryScanIncomplete,
    DiscoveryLimitReached,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub(crate) struct ModelProfileDiagnostic {
    pub(crate) profile_file: String,
    pub(crate) reason_code: ModelProfileDiagnosticCode,
}

#[derive(Clone)]
pub struct SystemApplication {
    history: Arc<dyn ChatHistoryStore>,
    executor: Arc<Executor>,
    task_admission: Arc<tokio::sync::Semaphore>,
    active_sessions: Arc<Mutex<BTreeSet<String>>>,
    node_id: Arc<str>,
    channel_id: Arc<str>,
    max_history_messages: u32,
    runtime_node: Option<iws_ipp_runtime::routing::RuntimeNode>,
    model_profiles: Arc<BTreeMap<String, ModelProfileRuntime>>,
    model_profile_diagnostics: Arc<Vec<ModelProfileDiagnostic>>,
    default_model_profile_id: Option<Arc<str>>,
    provider: Arc<str>,
    model: Arc<str>,
    capabilities: Option<Arc<crate::capabilities::Capabilities>>,
    automations: Option<Arc<AutomationStore>>,
    automation_catalog: Option<Arc<iws_agent_automations::ipp_node::AutomationCatalogNode>>,
    system_node: Option<iws_ipp_runtime::routing::RuntimeNode>,
    backend_settings: Option<Arc<crate::backend_settings::BackendSettings>>,
    turn_activities: Arc<crate::turn_activity::TurnActivities>,
    system_settings_path: Option<Arc<std::path::PathBuf>>,
    guardrail_updates: Arc<tokio::sync::Mutex<()>>,
}

struct SessionAdmission {
    active_sessions: Arc<Mutex<BTreeSet<String>>>,
    session_id: String,
}

impl Drop for SessionAdmission {
    fn drop(&mut self) {
        if let Ok(mut active) = self.active_sessions.lock() {
            active.remove(&self.session_id);
        }
    }
}

#[derive(Clone)]
struct ModelProfileRuntime {
    node: iws_ipp_runtime::routing::RuntimeNode,
    provider: String,
    model: String,
}

impl SystemApplication {
    pub fn new(
        history: Arc<dyn ChatHistoryStore>,
        executor: Arc<Executor>,
        node_id: impl Into<String>,
        channel_id: impl Into<String>,
    ) -> Result<Self, ApplicationConfigurationError> {
        let node_id = node_id.into();
        let channel_id = channel_id.into();
        if node_id.trim().is_empty() || channel_id.trim().is_empty() {
            return Err(ApplicationConfigurationError::MissingIdentity);
        }
        Ok(Self {
            history,
            executor,
            task_admission: Arc::new(tokio::sync::Semaphore::new(DEFAULT_MAX_CONCURRENT_TASKS)),
            active_sessions: Arc::default(),
            node_id: Arc::from(node_id),
            channel_id: Arc::from(channel_id),
            max_history_messages: 20,
            runtime_node: None,
            model_profiles: Arc::new(BTreeMap::new()),
            model_profile_diagnostics: Arc::new(Vec::new()),
            default_model_profile_id: None,
            provider: Arc::from("deterministic"),
            model: Arc::from("offline"),
            capabilities: None,
            automations: None,
            automation_catalog: None,
            system_node: None,
            backend_settings: None,
            turn_activities: Arc::default(),
            system_settings_path: None,
            guardrail_updates: Arc::default(),
        })
    }

    pub(crate) fn with_capabilities(
        mut self,
        capabilities: Arc<crate::capabilities::Capabilities>,
    ) -> Self {
        self.capabilities = Some(capabilities);
        self
    }

    pub(crate) fn with_automations(mut self, store: AutomationStore) -> Self {
        self.automations = Some(Arc::new(store));
        self
    }

    pub(crate) fn with_service_nodes(
        mut self,
        audit: Arc<dyn iws_ipp_runtime::ports::AuditStore>,
    ) -> Result<Self, iws_ipp_runtime::routing::ConstructionError> {
        if let Some(store) = &self.automations {
            self.automation_catalog = Some(Arc::new(iws_agent_automations::ipp_node::AutomationCatalogNode::bind(store.clone(), audit.clone())?));
        }
        self.system_node = Some(crate::ipp_node::bind(self.capabilities.clone(), audit)?);
        Ok(self)
    }

    pub(crate) fn with_backend_settings(
        mut self,
        settings: crate::backend_settings::BackendSettings,
    ) -> Self {
        self.backend_settings = Some(Arc::new(settings));
        self
    }

    pub(crate) fn with_system_settings(mut self, path: std::path::PathBuf) -> Self {
        self.system_settings_path = Some(Arc::new(path));
        self
    }

    pub(crate) fn with_max_concurrent_tasks(
        mut self,
        limit: usize,
    ) -> Result<Self, ApplicationConfigurationError> {
        if !(1..=tokio::sync::Semaphore::MAX_PERMITS).contains(&limit) {
            return Err(ApplicationConfigurationError::InvalidConcurrencyLimit);
        }
        self.task_admission = Arc::new(tokio::sync::Semaphore::new(limit));
        Ok(self)
    }

    fn admit_task(&self) -> Result<tokio::sync::OwnedSemaphorePermit, UiApplicationError> {
        Arc::clone(&self.task_admission)
            .try_acquire_owned()
            .map_err(|_| UiApplicationError::CapacityExceeded)
    }

    fn admit_session(&self, session_id: &SessionId) -> Result<SessionAdmission, UiApplicationError> {
        let session_id = session_id.as_str().to_owned();
        let mut active = self.active_sessions.lock().map_err(|_| UiApplicationError::Unavailable)?;
        if !active.insert(session_id.clone()) {
            return Err(UiApplicationError::CapacityExceeded);
        }
        Ok(SessionAdmission {
            active_sessions: Arc::clone(&self.active_sessions),
            session_id,
        })
    }

    pub fn with_runtime(
        self,
        node: iws_ipp_runtime::routing::RuntimeNode,
        provider: String,
        model: String,
    ) -> Self {
        let profile_id = format!("{provider}:{model}");
        self.with_runtime_profiles(
            profile_id.clone(),
            BTreeMap::from([(profile_id, (node, provider, model))]),
        )
        .expect("the default runtime profile is present")
    }

    pub(crate) fn with_runtime_profiles(
        mut self,
        default_profile_id: String,
        profiles: BTreeMap<String, (iws_ipp_runtime::routing::RuntimeNode, String, String)>,
    ) -> Result<Self, ApplicationConfigurationError> {
        let default = profiles
            .get(&default_profile_id)
            .ok_or(ApplicationConfigurationError::MissingModelProfile)?;
        self.runtime_node = Some(default.0.clone());
        self.provider = Arc::from(default.1.clone());
        self.model = Arc::from(default.2.clone());
        self.default_model_profile_id = Some(Arc::from(default_profile_id));
        self.model_profiles = Arc::new(
            profiles
                .into_iter()
                .map(|(profile_id, (node, provider, model))| {
                    (
                        profile_id,
                        ModelProfileRuntime {
                            node,
                            provider,
                            model,
                        },
                    )
                })
                .collect(),
        );
        Ok(self)
    }

    pub(crate) fn with_model_profile_diagnostics(
        mut self,
        diagnostics: Vec<ModelProfileDiagnostic>,
    ) -> Self {
        self.model_profile_diagnostics = Arc::new(diagnostics);
        self
    }

    async fn now_unix_ms() -> Result<u64, UiApplicationError> {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| UiApplicationError::Unavailable)?
            .as_millis()
            .try_into()
            .map_err(|_| UiApplicationError::Unavailable)
    }
}

#[async_trait]
impl UiApplication for SystemApplication {
    async fn readiness(&self) -> bool {
        true
    }

    fn history_store(&self) -> Option<&dyn ChatHistoryStore> {
        Some(self.history.as_ref())
    }

    fn capabilities(&self) -> serde_json::Value {
        self.capabilities
            .as_ref()
            .map_or_else(|| json!([]), |capabilities| capabilities.status())
    }

    fn arsenal_inventory(&self) -> Result<serde_json::Value, UiApplicationError> {
        self.capabilities.as_ref().ok_or(UiApplicationError::Unavailable)?.arsenal_inventory()
    }

    async fn set_capability(
        &self,
        id: String,
        enabled: bool,
    ) -> Result<serde_json::Value, UiApplicationError> {
        self.capabilities
            .as_ref()
            .ok_or(UiApplicationError::Unavailable)?
            .set(id, enabled)
            .await
    }

    fn automations(&self) -> Option<&AutomationStore> {
        self.automations.as_deref()
    }

    async fn list_automation_catalog(&self) -> Result<Vec<Automation>, UiApplicationError> {
        match &self.automation_catalog {
            Some(catalog) => catalog.list().await.map_err(|_| UiApplicationError::Unavailable),
            None => self.automations().ok_or(UiApplicationError::Unavailable)?.list().await.map_err(Into::into),
        }
    }

    async fn automation_folders(&self) -> Result<Vec<String>, UiApplicationError> {
        self.automations()
            .ok_or(UiApplicationError::Unavailable)?
            .folders()
            .await
            .map_err(Into::into)
    }

    fn backend_settings(&self) -> Result<Vec<serde_json::Value>, UiApplicationError> {
        self.backend_settings
            .as_ref()
            .ok_or(UiApplicationError::Unavailable)?
            .list()
    }

    async fn save_backend(
        &self,
        id: Option<String>,
        edit: iws_system_settings::BackendEdit,
    ) -> Result<serde_json::Value, UiApplicationError> {
        self.backend_settings
            .as_ref()
            .ok_or(UiApplicationError::Unavailable)?
            .save(id, edit)
            .await
    }

    async fn delete_backend(&self, id: String) -> Result<(), UiApplicationError> {
        self.backend_settings
            .as_ref()
            .ok_or(UiApplicationError::Unavailable)?
            .delete(id)
            .await
    }

    async fn run_automation(
        &self,
        id: String,
        session_id: String,
        turn_id: uuid::Uuid,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        let store = self.automations().ok_or(UiApplicationError::Unavailable)?;
        let session_id =
            SessionId::parse(session_id).map_err(|_| UiApplicationError::InvalidRequest)?;
        let admission = self.admit_task()?;
        let (task, run) = store.begin_run(id).await?;
        self.execute_automation(store, task, run, Some(session_id), turn_id, admission)
            .await
    }

    async fn runtime_info(&self) -> serde_json::Value {
        let mut profiles = self
            .model_profiles
            .iter()
            .map(|(id, profile)| {
                json!({"id": id, "provider": profile.provider, "model": profile.model})
            })
            .collect::<Vec<_>>();
        if let Ok(managed) = self.backend_settings() {
            for profile in managed {
                if profile["provider"] != "offline" && profile["key_configured"] != true {
                    continue;
                }
                let entry = json!({
                    "id": profile["id"],
                    "name": profile["name"],
                    "provider": profile["provider"],
                    "model": profile["model"],
                    "model_name": profile["backend"]["model_name"],
                    "api_type": profile["backend"]["api_type"],
                    "supports_reasoning_effort": profile["backend"]["supports_reasoning_effort"],
                    "default_reasoning_effort": profile["backend"]["default_reasoning_effort"]
                });
                if !profiles
                    .iter()
                    .any(|existing| existing["id"] == entry["id"])
                {
                    profiles.push(entry);
                }
            }
        }
        let ipp_nodes = match &self.system_node {
            Some(node) => node.invoke("status", uuid::Uuid::new_v4().to_string(), None, serde_json::Value::Null)
                .await.ok().map(|execution| execution.output),
            None => None,
        };
        json!({
            "channels": self.runtime_node.as_ref().map(|node| node.channel_ids()).unwrap_or_else(|| vec![self.channel_id.to_string()]),
            "default_channel": self.channel_id.as_ref(),
            "provider": self.provider.as_ref(),
            "model": self.model.as_ref(),
            "model_profiles": profiles,
            "default_model_profile_id": self.default_model_profile_id.as_deref().unwrap_or(""),
            "unavailable_model_profiles": self.model_profile_diagnostics.as_ref(),
            "ipp_nodes": ipp_nodes
        })
    }

    async fn create_session(&self) -> Result<SessionSummary, UiApplicationError> {
        self.history
            .create_session(Self::now_unix_ms().await?)
            .await
            .map_err(history_error)
    }

    async fn list_sessions(&self, limit: u32) -> Result<Vec<SessionSummary>, UiApplicationError> {
        self.history
            .list_sessions(limit)
            .await
            .map_err(history_error)
    }

    async fn get_messages(
        &self,
        session_id: &SessionId,
        limit: u32,
    ) -> Result<Vec<ChatMessage>, UiApplicationError> {
        self.history
            .get_messages(session_id, limit)
            .await
            .map_err(history_error)
    }

    async fn send_message(
        &self,
        session_id: &SessionId,
        content: String,
    ) -> Result<ChatMessage, UiApplicationError> {
        self.send_message_to(session_id, content, None).await
    }

    async fn send_message_to(
        &self,
        session_id: &SessionId,
        content: String,
        channel: Option<String>,
    ) -> Result<ChatMessage, UiApplicationError> {
        self.send_message_with_selection(session_id, content, channel, None)
            .await
    }

    async fn send_message_with_selection(
        &self,
        session_id: &SessionId,
        content: String,
        channel: Option<String>,
        model_profile_id: Option<String>,
    ) -> Result<ChatMessage, UiApplicationError> {
        let channel_id = channel.as_deref().unwrap_or(&self.channel_id);
        let executor = self.selected_executor(channel.as_deref(), model_profile_id.as_deref())?;
        let admission = self.admit_task()?;
        let _session = self.admit_session(session_id)?;
        self.send_message_admitted(session_id, content, channel_id, executor, admission)
            .await
    }

    async fn send_turn_with_selection(
        &self,
        session_id: &SessionId,
        content: String,
        channel: Option<String>,
        model_profile_id: Option<String>,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        self.send_turn_with_effort(session_id, content, channel, model_profile_id, None)
            .await
    }

    async fn send_turn_with_effort(
        &self,
        session_id: &SessionId,
        content: String,
        channel: Option<String>,
        model_profile_id: Option<String>,
        reasoning_effort: Option<String>,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        let channel_id = channel.as_deref().unwrap_or(&self.channel_id);
        let executor = self.selected_executor(channel.as_deref(), model_profile_id.as_deref())?;
        let admission = self.admit_task()?;
        let _session = self.admit_session(session_id)?;
        self.execute_turn(
            session_id,
            content,
            channel_id,
            executor,
            reasoning_effort,
            uuid::Uuid::new_v4(),
            admission,
        )
        .await
    }

    async fn send_guarded_turn(
        &self,
        session_id: &SessionId,
        content: String,
        options: TurnOptions,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        let turn_id = options.turn_id.unwrap_or_else(uuid::Uuid::new_v4);
        let channel_id = options.channel.as_deref().unwrap_or(&self.channel_id);
        let executor = self.selected_executor(
            options.channel.as_deref(),
            options.model_profile_id.as_deref(),
        )?;
        let guardrails = self.guardrails()?; //DeepSeek-V4-flash
        let admission = self.admit_task()?;
        let _session = self.admit_session(session_id)?;
        let turn = self.turn_activities.begin(
            //DeepSeek-V4-flash
            session_id.as_str(),       //DeepSeek-V4-flash
            options.permission,        //DeepSeek-V4-flash
            turn_id,                   //DeepSeek-V4-flash
            guardrails.max_tool_calls, //DeepSeek-V4-flash
            guardrails.max_rounds,     //DeepSeek-V4-flash
        )?; //DeepSeek-V4-flash
        let workbench = options.attachment.map(|attachment| {
            let (name, tool_id, input_label) = match attachment.tool {
                WorkbenchTool::ArsenalOcr => ("Arsenal: OCR", "arsenal_ocr", "OCR inbox filename"),
                WorkbenchTool::SpearCatalog => (
                    "Spear: Data source catalog",
                    "spear_catalog",
                    "Source catalog",
                ),
            };
            iws_agent_core::WorkbenchContext {
                name,
                tool_id,
                input_label,
                input: attachment.input,
                exposed: self
                    .capabilities
                    .as_ref()
                    .is_some_and(|state| state.enabled(tool_id)),
            }
        });
        iws_agent_core::control_loop::TURN_OBSERVER
            .scope(
                turn.0.clone(),
                iws_agent_core::control_loop::BROWSER_TURN_CONTROL.scope(
                    turn.0.control.clone(),
                    iws_agent_core::TURN_WORKBENCH.scope(
                        workbench,
                        self.execute_turn(
                            session_id,
                            content,
                            channel_id,
                            executor,
                            options.reasoning_effort,
                            turn_id,
                            admission,
                        ),
                    ),
                ),
            )
            .await
    }

    fn turn_activity(&self, session_id: &SessionId) -> serde_json::Value {
        self.turn_activities.snapshot(session_id.as_str())
    }

    async fn turn_diagnostics(
        //DeepSeek-V4-flash
        &self,                  //DeepSeek-V4-flash
        session_id: &SessionId, //DeepSeek-V4-flash
        limit: u32,             //DeepSeek-V4-flash
    ) -> Result<Vec<iws_agent_history::TurnDiagnostics>, UiApplicationError> {
        //DeepSeek-V4-flash
        self.history //DeepSeek-V4-flash
            .turn_diagnostics(session_id, limit) //DeepSeek-V4-flash
            .await //DeepSeek-V4-flash
            .map_err(history_error) //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    fn cancel_turn(
        &self,
        session_id: &SessionId,
        id: uuid::Uuid,
    ) -> Result<(), UiApplicationError> {
        self.turn_activities.cancel(session_id.as_str(), id)
    }

    fn guardrails(&self) -> Result<iws_system_settings::GuardrailSettings, UiApplicationError> {
        self.system_settings_path
            .as_ref()
            .map(|path| {
                iws_system_settings::SystemEnvironment::load(path)
                    .map(|settings| settings.guardrails)
                    .map_err(|_| UiApplicationError::Unavailable)
            })
            .unwrap_or_else(|| Ok(Default::default()))
    }

    async fn save_guardrails(
        &self,
        settings: iws_system_settings::GuardrailSettings,
    ) -> Result<iws_system_settings::GuardrailSettings, UiApplicationError> {
        if !settings.is_valid() {
            return Err(UiApplicationError::InvalidRequest);
        }
        let path = self
            .system_settings_path
            .clone()
            .ok_or(UiApplicationError::Unavailable)?;
        let _update = self.guardrail_updates.lock().await;
        tokio::task::spawn_blocking(move || {
            iws_system_settings::SystemEnvironment::save_guardrails(&path, settings)
        })
        .await
        .map_err(|_| UiApplicationError::Unavailable)?
        .map_err(|_| UiApplicationError::Unavailable)?;
        Ok(settings)
    }

    fn decide_tool(
        &self,
        session_id: &SessionId,
        turn_id: uuid::Uuid, // iws-system pass the expected turn to approval settlement 2026-12-03-15-58
        id: uuid::Uuid,
        allow: bool,
    ) -> Result<(), UiApplicationError> {
        self.turn_activities // iws-system select the active turn registry 2026-12-03-16-01
            .decide(session_id.as_str(), turn_id, id, allow) // iws-system bind the action to its owner 2026-12-03-16-01
    }

    async fn run_capability(
        &self,
        id: String,
        input: String,
    ) -> Result<serde_json::Value, UiApplicationError> {
        let capabilities = self
            .capabilities
            .as_ref()
            .ok_or(UiApplicationError::Unavailable)?;
        let _admission = self.admit_task()?;
        capabilities.run(&id, &input).await
    }
}

impl SystemApplication {
    async fn execute_automation(
        &self,
        store: &AutomationStore,
        task: Automation,
        run: AutomationRun,
        mut session_id: Option<SessionId>,
        turn_id: uuid::Uuid,
        admission: tokio::sync::OwnedSemaphorePermit,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        let id = task.id.clone();
        let result = async {
            store // iws-system validate current saved folder context before creating session and history side effects 2026-12-24-11-19
                .validate_working_folder(&task) // iws-system check the persisted selection against its configured workspace 2026-12-24-11-01
                .await // iws-system finish current folder validation before executor selection or history writes 2026-12-24-11-01
                .map_err(|_| UiApplicationError::Unavailable)?; // iws-system expose stale automation context as unavailable 2026-12-24-11-01
            let channel_id = task.input.channel_id.as_deref().unwrap_or(&self.channel_id);
            let executor = self.selected_executor(
                task.input.channel_id.as_deref(),
                task.input.model_profile_id.as_deref(),
            )?;
            let session_id = match &mut session_id {
                Some(session_id) => session_id,
                missing => missing.insert(self.create_session().await?.session_id),
            };
            let _session = self.admit_session(session_id)?;
            let projects = self.history.list_projects().await.map_err(history_error)?;
            let project_id = if let Some(project_id) =
                task.project_id.as_ref().filter(|project_id| {
                    projects.iter().any(|project| project.project_id.as_str() == project_id.as_str())
                }) {
                project_id.clone()
            } else {
                let project = self.history.create_project(task.input.name.clone()).await.map_err(history_error)?;
                let project_id = project.project_id.as_str().to_owned();
                store.set_project_id(id.clone(), project_id.clone()).await?;
                project_id
            };
            let guardrails = self.guardrails()?;
            let permission = match task.input.permission_mode {
                AutomationPermissionMode::Manual => PermissionMode::Manual,
                AutomationPermissionMode::Assisted => PermissionMode::Assisted,
                AutomationPermissionMode::AllowAll => PermissionMode::AllowAll,
            };
            let turn = self.turn_activities.begin_with_tool_policy(
                session_id.as_str(), permission, turn_id, guardrails.max_tool_calls,
                guardrails.max_rounds, task.input.mode != AutomationMode::Plan,
            )?;
            self.history.update_session(session_id, iws_agent_history::SessionUpdate::Rename {
                name: task.input.name.clone(),
            }).await.map_err(history_error)?;
            self.history.update_session(session_id, iws_agent_history::SessionUpdate::Move {
                project_id: Some(project_id),
            }).await.map_err(history_error)?;
            iws_agent_core::control_loop::TURN_OBSERVER.scope(
                turn.0.clone(),
                iws_agent_core::control_loop::BROWSER_TURN_CONTROL.scope(
                    turn.0.control.clone(),
                    self.execute_turn(session_id, automation_prompt(&task), channel_id, executor, None, turn_id, admission),
                ),
            ).await
        }.await;
        let session_id = session_id.map(|session| session.as_str().to_owned());
        match result {
            Ok(envelope) => {
                let (status, label) = match envelope.outcome.status {
                    TurnOutcomeStatus::Completed => (AutomationRunStatus::Completed, "Completed"),
                    TurnOutcomeStatus::Cancelled => (AutomationRunStatus::Cancelled, "Cancelled"),
                    TurnOutcomeStatus::Escalated => (AutomationRunStatus::Failed, "Needs input"),
                    TurnOutcomeStatus::BudgetExhausted => (AutomationRunStatus::Failed, "Budget exhausted"),
                    TurnOutcomeStatus::Failed => (AutomationRunStatus::Failed, "Failed"),
                };
                let summary = envelope.outcome.reason_code.as_ref()
                    .map_or_else(|| label.to_owned(), |reason| format!("{label} ({reason})"));
                store.finish_run(id, run.id, status, session_id, Some(summary)).await?;
                Ok(envelope)
            }
            Err(error) => {
                if let Err(record_error) = store.finish_run(
                    id, run.id, AutomationRunStatus::Failed, session_id,
                    Some("The automation could not complete its run.".to_owned()),
                ).await {
                    eprintln!("iws: automation failure could not be recorded: {record_error:?}");
                }
                Err(error)
            }
        }
    }

    pub(crate) async fn start_automation_scheduler(
        application: Arc<Self>,
    ) -> tokio::task::JoinHandle<()> {
        if let Some(store) = application.automations.as_ref()
            && let Err(error) = store.recover_interrupted_runs().await
        {
            eprintln!("iws: automation run recovery failed: {error:?}");
        }
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(30));
            let mut active = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    _ = interval.tick() => {},
                    Some(result) = active.join_next(), if !active.is_empty() => {
                        if let Err(error) = result {
                            eprintln!("iws: daily automation task stopped unexpectedly: {error}");
                        }
                    }
                }
                let Some(store) = application.automations.as_ref() else {
                    return;
                };
                let now = chrono::Local::now();
                let date = now.format("%Y-%m-%d").to_string();
                let time = now.format("%H:%M").to_string();
                while let Ok(admission) = application.admit_task() {
                    let (task, run) = match store.claim_next_daily_due(date.clone(), time.clone()).await {
                        Ok(Some(reservation)) => reservation,
                        Ok(None) => break,
                        Err(error) => {
                            eprintln!("iws: daily automation scan failed: {error:?}");
                            break;
                        }
                    };
                    let application = Arc::clone(&application);
                    active.spawn(async move {
                        if let Some(store) = application.automations.as_deref()
                            && let Err(error) = application.execute_automation(
                                store, task, run, None, uuid::Uuid::new_v4(), admission,
                            ).await
                        {
                            eprintln!("iws: daily automation run failed: {error}");
                        }
                    });
                }
            }
        })
    }

    async fn send_message_admitted(
        &self,
        session_id: &SessionId,
        content: String,
        channel_id: &str,
        executor: Arc<Executor>,
        admission: tokio::sync::OwnedSemaphorePermit,
    ) -> Result<ChatMessage, UiApplicationError> {
        let response = self
            .execute_turn(
                session_id,
                content,
                channel_id,
                executor,
                None,
                uuid::Uuid::new_v4(),
                admission,
            )
            .await?;
        if !response.outcome.status.is_success() {
            return Err(UiApplicationError::Unavailable);
        }
        Ok(response.message)
    }

    fn selected_executor(
        &self,
        channel: Option<&str>,
        model_profile_id: Option<&str>,
    ) -> Result<Arc<Executor>, UiApplicationError> {
        let channel_id = channel.unwrap_or(&self.channel_id);
        if let Some(node) = model_profile_id.and_then(|id| self.backend_settings.as_ref()?.node(id))
        {
            return node
                .executor(channel_id)
                .ok_or(UiApplicationError::InvalidRequest);
        }
        let selected_profile = model_profile_id
            .map(|profile_id| {
                self.model_profiles
                    .get(profile_id)
                    .ok_or(UiApplicationError::InvalidRequest)
            })
            .transpose()?;
        let node = selected_profile
            .map(|profile| &profile.node)
            .or_else(|| {
                self.default_model_profile_id
                    .as_deref()
                    .and_then(|profile_id| self.model_profiles.get(profile_id))
                    .map(|profile| &profile.node)
            })
            .or(self.runtime_node.as_ref());
        if let Some(node) = node {
            node.executor(channel_id)
                .ok_or(UiApplicationError::InvalidRequest)
        } else if channel_id == self.channel_id.as_ref() {
            Ok(Arc::clone(&self.executor))
        } else {
            Err(UiApplicationError::InvalidRequest)
        }
    }

    async fn execute_turn(
        &self,
        session_id: &SessionId,
        content: String,
        channel_id: &str,
        executor: Arc<Executor>,
        reasoning_effort: Option<String>,
        turn_id: uuid::Uuid,
        _admission: tokio::sync::OwnedSemaphorePermit,
    ) -> Result<TurnEnvelope, UiApplicationError> {
        let previous_messages = self
            .history
            .get_messages(session_id, self.max_history_messages)
            .await
            .map_err(history_error)?;
        let user_message = ChatMessage {
            message_id: turn_id.to_string(),
            session_id: session_id.clone(),
            role: MessageRole::User,
            content: content.clone(),
            created_at_unix_ms: Self::now_unix_ms().await?,
            outcome: None,
        };
        self.history
            .append_message(user_message)
            .await
            .map_err(history_error)?;

        let history = previous_messages
            .iter()
            .map(|message| json!({"role": message.role, "content": message.content}))
            .collect::<Vec<_>>();
        let mut payload = json!({"message": content, "history": history});
        if let Some(reasoning_effort) = reasoning_effort {
            payload["reasoning_effort"] = json!(reasoning_effort);
        }
        let (execution, incidence) = executor
            .execute_traced(InvocationInput {
                context: InvocationContext {
                    node_id: self.node_id.to_string(),
                    channel_id: channel_id.to_owned(),
                    invocation_id: uuid::Uuid::new_v4().to_string(),
                    correlation_id: Some(session_id.as_str().to_owned()),
                    source: InputOrigin::Local,
                    source_node_id: None,
                    source_channel_id: None,
                    edge_id: None,
                },
                payload,
                expected_digest: None,
            })
            .await;
        let (response_text, outcome) = match execution {
            Ok(execution) => match agent_response(&execution.output) {
                Some((message, outcome)) => (message, outcome),
                None => (
                    turn_outcome_message(TurnOutcomeStatus::Failed),
                    TurnOutcome::new(
                        TurnOutcomeStatus::Failed,
                        Some("AGENT_OUTCOME_INVALID".to_owned()),
                    ),
                ),
            },
            Err(error) => {
                let outcome = turn_outcome_for_execution(error);
                let message = match outcome.reason_code.as_deref() {
                    Some("AGENT_ACTION_BUDGET") => "The turn reached its tool-call budget. Change it in Local profile settings > Guardrails. Earlier authorized actions may already have taken effect.".to_owned(),
                    Some("AGENT_TOOL_BATCH_LIMIT") => "The model requested more than 16 tools in one round. Ask for fewer actions at once. Earlier authorized actions may already have taken effect.".to_owned(),
                    Some("LLM_REQUEST_TOO_LARGE") => "This turn's conversation outgrew the model's input limit because earlier tool output is re-sent each round. Start a new conversation or ask for smaller outputs (for example a narrower search scope). Earlier authorized actions may already have taken effect.".to_owned(), //DeepSeek-V4-flash
                    Some("LLM_AUTHENTICATION_FAILED") => "The model provider did not accept the API key. Replace the key for this backend in Local profile settings.".to_owned(),
                    Some("LLM_ACCESS_DENIED") => "The model provider denied access. Check that the API key has access to this endpoint and model.".to_owned(),
                    Some("LLM_UNAVAILABLE") => "The selected model backend did not respond successfully. Check its endpoint, network, or service status, or choose Offline and send again. IWS did not retry the turn.".to_owned(), // iws-llm failure recovery 2026-12-01-22-10
                    Some("LLM_REJECTED") => "The selected provider rejected the request. Check the endpoint, model name, account access, and billing, or choose Offline for a local turn. IWS did not retry.".to_owned(), // iws-llm distinguish provider request rejection 2026-12-01-22-41
                    _ => turn_outcome_message(outcome.status),
                };
                (message, outcome)
            }
        };
        let history_message = ChatMessage {
            message_id: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.clone(),
            role: MessageRole::Assistant,
            content: response_text,
            created_at_unix_ms: Self::now_unix_ms().await?,
            outcome: Some(outcome.clone()),
        };
        let response = TurnEnvelope::new(outcome, history_message.clone())
            .map_err(|_| UiApplicationError::Unavailable)?;
        self.history
            .append_message(history_message.clone())
            .await
            .map_err(history_error)?;
        // Persist the turn's thinking/tool trace against the assistant message so //DeepSeek-V4-flash
        // the UI can still expand it after the run finishes. //DeepSeek-V4-flash
        let mut diagnostics = self.turn_activities.diagnostics(session_id.as_str(), turn_id);
        if let Some(incidence) = incidence {
            diagnostics["incidence"] = json!(incidence);
        }
        if let Err(error) =
            self //DeepSeek-V4-flash
                .history //DeepSeek-V4-flash
                .record_turn_diagnostics(iws_agent_history::TurnDiagnostics {
                    //DeepSeek-V4-flash
                    message_id: history_message.message_id, //DeepSeek-V4-flash
                    diagnostics,                            //DeepSeek-V4-flash
                }) //DeepSeek-V4-flash
                .await
        //DeepSeek-V4-flash
        {
            //DeepSeek-V4-flash
            eprintln!("iws: turn diagnostics could not be persisted: {error}"); //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
        Ok(response)
    }
}

fn automation_prompt(automation: &Automation) -> String {
    let mode_instruction = match automation.input.mode {
        AutomationMode::Interactive => {
            "Work interactively. Request approval for actions according to the selected tool permission mode."
        }
        AutomationMode::Plan => "Produce a plan only. Do not invoke tools or make changes.",
        AutomationMode::Autopilot => {
            "Complete the task end to end using only the tools and deployment permissions available to this agent."
        }
    };
    format!(
        "Automation: {}\nWorking folder (relative to the configured workspace): {}\n{}\n\nInstructions:\n{}",
        automation.input.name,
        automation.input.folder_path.as_deref().unwrap_or("."),
        mode_instruction,
        automation.input.prompt,
    )
}

fn history_error(error: HistoryError) -> UiApplicationError {
    match error {
        HistoryError::SessionNotFound => UiApplicationError::NotFound,
        HistoryError::InvalidSessionId | HistoryError::Rejected => {
            UiApplicationError::InvalidRequest
        }
        HistoryError::Unavailable => UiApplicationError::Unavailable,
    }
}

fn agent_response(output: &serde_json::Value) -> Option<(String, TurnOutcome)> {
    let message = output.get("message")?.as_str()?.to_owned();
    let outcome = serde_json::from_value::<TurnOutcome>(output.get("outcome")?.clone()).ok()?;
    (outcome.is_valid() && outcome.status.is_success()).then_some((message, outcome))
}

fn turn_outcome_for_execution(error: ExecuteFault) -> TurnOutcome {
    let (status, reason_code) = match error {
        ExecuteFault::Object(fault) => {
            let reason_code = safe_agent_reason_code(&fault.code);
            let status = match reason_code.as_str() {
                "AGENT_CANCELLED" => TurnOutcomeStatus::Cancelled,
                "AGENT_ACTION_BUDGET"
                | "AGENT_MODEL_CONTEXT_LIMIT"
                | "AGENT_STEP_BUDGET"
                | "AGENT_TOOL_BATCH_LIMIT"
                | "AGENT_STOP_GATE_LIMIT"
                | "AGENT_TIMEOUT"
                | "AGENT_TOKEN_BUDGET"
                | "LLM_REQUEST_TOO_LARGE" => TurnOutcomeStatus::BudgetExhausted, //DeepSeek-V4-flash
                _ => TurnOutcomeStatus::Failed,
            };
            (status, reason_code)
        }
        ExecuteFault::ForeignChannel | ExecuteFault::InvalidContext(_) => (
            TurnOutcomeStatus::Failed,
            "IPP_INVOCATION_INVALID".to_owned(),
        ),
        ExecuteFault::InputDigestMismatch => {
            (TurnOutcomeStatus::Failed, "IPP_INPUT_INTEGRITY".to_owned())
        }
        ExecuteFault::InputSchema(_) => (TurnOutcomeStatus::Failed, "IPP_INPUT_SCHEMA".to_owned()),
        ExecuteFault::OutputSchema(_) => {
            (TurnOutcomeStatus::Failed, "IPP_OUTPUT_SCHEMA".to_owned())
        }
        ExecuteFault::Policy(_) => (TurnOutcomeStatus::Failed, "IPP_POLICY_DENIED".to_owned()),
        ExecuteFault::Dispatch(_) => (TurnOutcomeStatus::Failed, "IPP_DISPATCH_FAILED".to_owned()),
        ExecuteFault::Audit(_) => (TurnOutcomeStatus::Failed, "IPP_AUDIT_FAILED".to_owned()),
        ExecuteFault::IntegrityEncoding => (
            TurnOutcomeStatus::Failed,
            "IPP_INTEGRITY_ENCODING".to_owned(),
        ),
        ExecuteFault::Timeout => (TurnOutcomeStatus::Failed, "IPP_TIMEOUT".to_owned()),
        ExecuteFault::FailureFinalizationTimeout => (
            TurnOutcomeStatus::Failed,
            "IPP_AUDIT_FINALIZATION_TIMEOUT".to_owned(),
        ),
        ExecuteFault::ClockBeforeEpoch => {
            (TurnOutcomeStatus::Failed, "IPP_CLOCK_INVALID".to_owned())
        }
        ExecuteFault::ClockRange => (TurnOutcomeStatus::Failed, "IPP_CLOCK_RANGE".to_owned()),
    };
    TurnOutcome::new(status, Some(reason_code))
}

fn safe_agent_reason_code(code: &str) -> String {
    match code {
        "AGENT_ACTION_BUDGET"
        | "AGENT_CANCELLED"
        | "AGENT_MODEL_CONTEXT_LIMIT"
        | "AGENT_STEP_BUDGET"
        | "AGENT_TOOL_AUDIT_FAILED"
        | "AGENT_TOOL_BATCH_LIMIT"
        | "AGENT_STOP_GATE_LIMIT"
        | "AGENT_TIMEOUT"
        | "AGENT_TOKEN_BUDGET"
        | "LLM_ACCESS_DENIED"
        | "LLM_AUTHENTICATION_FAILED"
        | "LLM_INVALID_REQUEST"
        | "LLM_INVALID_RESPONSE"
        | "LLM_OUTPUT_REFUSED"
        | "LLM_OUTPUT_SCHEMA_MISMATCH"
        | "LLM_OUTPUT_TRUNCATED"
        | "LLM_RATE_LIMITED"
        | "LLM_REJECTED" //DeepSeek-V4-flash
        | "LLM_REQUEST_TOO_LARGE" //DeepSeek-V4-flash
        | "LLM_RESPONSE_TOO_LARGE" //DeepSeek-V4-flash
        | "LLM_TIMEOUT"
        | "LLM_UNAVAILABLE" => code.to_owned(),
        _ => "AGENT_EXECUTION_FAILED".to_owned(),
    }
}

fn turn_outcome_message(status: TurnOutcomeStatus) -> String {
    match status {
        TurnOutcomeStatus::Cancelled => {
            "The agent turn was cancelled; earlier authorized tool actions may already have taken effect."
                .to_owned()
        }
        TurnOutcomeStatus::BudgetExhausted => {
            "The agent turn reached its configured execution budget; earlier authorized tool actions may already have taken effect."
                .to_owned()
        }
        TurnOutcomeStatus::Failed => {
            "The agent turn failed; earlier authorized tool actions may already have taken effect."
                .to_owned()
        }
        TurnOutcomeStatus::Completed | TurnOutcomeStatus::Escalated => {
            "The agent turn ended without a response.".to_owned()
        }
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ApplicationConfigurationError {
    #[error("system node and channel identities must not be empty")]
    MissingIdentity,
    #[error("default model profile is missing from the runtime profile set")]
    MissingModelProfile,
    #[error("max_concurrent_tasks is outside the supported semaphore range")]
    InvalidConcurrencyLimit,
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use async_trait::async_trait;
    use iws_agent_automations::{
        AutomationInput, AutomationMode, AutomationPermissionMode, AutomationRunStatus,
        AutomationStore, AutomationTrigger,
    };
    use iws_agent_core::AgentObject;
    use iws_agent_history::{ChatHistoryStore, MessageRole, TurnOutcomeStatus};
    use iws_agentic::manifest::{
        AgentManifest, CompletionContract, CrossAgentAccess, EvaluationPolicy, ExecutionBudget,
        MemoryOwner, MemoryPersistence, MemoryPolicy, MemoryScope, PromptContract,
        UntrustedInputKind,
    };
    use iws_ipp::definition::{ChecksumAlgorithm, NodeDefinition};
    use iws_ipp_runtime::executor::{ExecuteFault, Executor, ExecutorConfig};
    use iws_ipp_runtime::ports::{
        AuditEvent, AuditStage, AuditStore, DispatchFault, OutputDispatcher, PolicyFault, PolicyGuard, // iws-system characterize offline admission audit 2026-12-02-03-53
    };
    use iws_ipp_runtime::records::{DispatchMessage, DispatchReceipt, InvocationContext};
    use iws_ipp_runtime::routing::{ChannelBinding, RoutingLimits, RuntimeNode};
    use iws_llm::{
        BackendCapabilities, DeterministicBackend, FinishReason, ModelBackend, ModelFault,
        ModelRequest, ModelResponse, TokenUsage,
    };
    use iws_system_utility::audit::SqliteAuditStore;
    use iws_ui_connection::{PermissionMode, TurnOptions, UiApplication, UiApplicationError};
    use serde_json::json;

    use crate::application::{
        ModelProfileDiagnostic, ModelProfileDiagnosticCode, SystemApplication,
    };

    struct LocalPolicy;

    #[async_trait]
    impl PolicyGuard for LocalPolicy {
        async fn authorize(&self, _context: &InvocationContext) -> Result<(), PolicyFault> {
            Ok(())
        }
    }

    struct NoRoute;

    #[async_trait]
    impl OutputDispatcher for NoRoute {
        async fn dispatch(
            &self,
            _message: DispatchMessage,
        ) -> Result<Vec<DispatchReceipt>, DispatchFault> {
            Ok(Vec::new())
        }
    }

    struct FixedResponseBackend {
        finish_reason: FinishReason,
        usage: Option<TokenUsage>,
        requests: Mutex<Vec<ModelRequest>>,
        pause: Option<Arc<tokio::sync::Notify>>,
    }

    #[async_trait]
    impl ModelBackend for FixedResponseBackend {
        fn backend_id(&self) -> &str {
            "fixed-response"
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
            let response = ModelResponse {
                request_id: request.request_id.clone(),
                content: "fixed response".to_owned(),
                finish_reason: self.finish_reason,
                usage: self.usage.clone(),
            };
            self.requests.lock().unwrap().push(request);
            if let Some(started) = &self.pause {
                started.notify_one();
                std::future::pending::<()>().await;
            }
            Ok(response)
        }
    }

    struct AdmissionBackend {
        started: Arc<tokio::sync::Notify>,
        release_first: Arc<tokio::sync::Notify>,
        calls: AtomicUsize,
        fault_first: bool,
        first_finish_reason: FinishReason,
    }

    #[async_trait]
    impl ModelBackend for AdmissionBackend {
        fn backend_id(&self) -> &str {
            "admission-test"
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
            let call_index = self.calls.fetch_add(1, Ordering::SeqCst); // iws-system distinguish concurrent offline responses 2026-12-02-03-53
            let finish_reason = if call_index == 0 { // iws-system preserve first-call pause and finish behavior 2026-12-02-03-53
                self.started.notify_one();
                self.release_first.notified().await;
                if self.fault_first {
                    return Err(ModelFault::Timeout);
                }
                self.first_finish_reason
            } else {
                FinishReason::Stop
            };
            let content = if call_index == 0 { // iws-system identify the first admitted response 2026-12-02-03-53
                "first run response" // iws-system identify the first admitted response 2026-12-02-03-53
            } else { // iws-system identify the later admitted response 2026-12-02-03-53
                "second run response" // iws-system identify the later admitted response 2026-12-02-03-53
            }; // iws-system identify offline response ownership 2026-12-02-03-53
            Ok(ModelResponse {
                request_id: request.request_id,
                content: content.to_owned(), // iws-system return the response for its admitted call 2026-12-02-03-53
                finish_reason,
                usage: None,
            })
        }
    }

    async fn admission_application(
        first_finish_reason: FinishReason,
        fault_first: bool,
    ) -> (tempfile::TempDir, SystemApplication, Arc<AdmissionBackend>) {
        admission_application_with_manifest(first_finish_reason, fault_first, agent_manifest()).await
    }

    async fn admission_application_with_manifest(
        first_finish_reason: FinishReason,
        fault_first: bool,
        manifest: AgentManifest,
    ) -> (tempfile::TempDir, SystemApplication, Arc<AdmissionBackend>) {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(
            SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
                .await
                .unwrap(),
        );
        let backend = Arc::new(AdmissionBackend {
            started: Arc::new(tokio::sync::Notify::new()),
            release_first: Arc::new(tokio::sync::Notify::new()),
            calls: AtomicUsize::new(0),
            fault_first,
            first_finish_reason,
        });
        let history: Arc<dyn ChatHistoryStore> = store.clone();
        let audit: Arc<dyn AuditStore> = store;
        let application = SystemApplication::new(
            history,
            executor_with_manifest(audit, backend.clone(), manifest),
            "node",
            "assistant",
        )
        .unwrap()
        .with_max_concurrent_tasks(1)
        .expect("one concurrent task is a supported limit");
        (directory, application, backend)
    }

    fn turn_options(turn_id: uuid::Uuid) -> TurnOptions {
        TurnOptions {
            turn_id: Some(turn_id),
            channel: None,
            model_profile_id: None,
            reasoning_effort: None,
            permission: PermissionMode::Manual,
            attachment: None,
        }
    }

    #[tokio::test]
    async fn mixed_turn_ingress_rejects_same_session_and_releases_on_abort() {
        let (_directory, application, backend) = admission_application(FinishReason::Stop, false).await;
        let application = application.with_max_concurrent_tasks(2).unwrap();
        let session = application.create_session().await.unwrap().session_id;
        let other_session = application.create_session().await.unwrap().session_id;
        let first = tokio::spawn({
            let application = application.clone();
            let session = session.clone();
            async move { application.send_message(&session, "first".to_owned()).await }
        });
        tokio::time::timeout(Duration::from_secs(2), backend.started.notified()).await.unwrap();
        let rejected = application
            .send_guarded_turn(&session, "overlap".to_owned(), turn_options(uuid::Uuid::new_v4()))
            .await;
        assert!(matches!(rejected, Err(UiApplicationError::CapacityExceeded)));
        assert_eq!(application.get_messages(&session, 10).await.unwrap().len(), 1);
        assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
        assert!(application.send_message(&other_session, "independent".to_owned()).await.is_ok());
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());
        assert!(application.send_message(&session, "after abort".to_owned()).await.is_ok());
    }

    #[tokio::test]
    async fn concurrent_chat_turns_settle_with_distinct_incidences() { // iws-system verify request scoped incidence isolation 2026-12-02-00-44
        let (directory, application, backend) = admission_application(FinishReason::Stop, false).await; // iws-system inspect temporary admission audit evidence 2026-12-02-03-53
        let application = application.with_max_concurrent_tasks(2).unwrap(); // iws-system allow unrelated admitted work to proceed 2026-12-02-00-44
        let first = application.create_session().await.unwrap().session_id; // iws-system create the waiting conversation 2026-12-02-00-44
        let second = application.create_session().await.unwrap().session_id; // iws-system create an independent conversation 2026-12-02-00-44
        let pending = tokio::spawn({ // iws-system keep the first executor request in flight 2026-12-02-00-44
            let application = application.clone(); // iws-system exercise the shared system instance 2026-12-02-00-44
            let first = first.clone(); // iws-system retain the first session for its diagnostics 2026-12-02-00-44
            async move { application.send_message(&first, "first".to_owned()).await } // iws-system submit the paused request 2026-12-02-00-44
        }); // iws-system finish starting the first request 2026-12-02-00-44
        tokio::time::timeout(Duration::from_secs(2), backend.started.notified()).await.unwrap(); // iws-system wait for first model dispatch 2026-12-02-00-44
        let second_message = tokio::time::timeout( // iws-system capture the later run's completed response 2026-12-02-03-53
            Duration::from_secs(2), // iws-system bound the later run's completion wait 2026-12-02-03-53
            application.send_message(&second, "second".to_owned()), // iws-system run the independent second session 2026-12-02-03-53
        ) // iws-system finish configuring the later completion wait 2026-12-02-03-53
        .await // iws-system wait for the later run before releasing the first 2026-12-02-03-53
        .unwrap() // iws-system require the second run not to time out 2026-12-02-03-53
        .unwrap(); // iws-system require the second run to succeed 2026-12-02-03-53
        assert_eq!(second_message.content, "second run response"); // iws-system prove reverse-order result ownership 2026-12-02-03-53
        assert_eq!(second_message.session_id, second); // iws-system bind output to the second conversation 2026-12-02-03-53
        backend.release_first.notify_one(); // iws-system release only the paused request 2026-12-02-00-44
        let first_message = pending.await.unwrap().unwrap(); // iws-system capture the first run's eventual response 2026-12-02-03-53
        assert_eq!(first_message.content, "first run response"); // iws-system prove the delayed result remains with its run 2026-12-02-03-53
        assert_eq!(first_message.session_id, first); // iws-system bind output to the first conversation 2026-12-02-03-53
        let first_trace = application.turn_diagnostics(&first, 1).await.unwrap(); // iws-system read the first persisted settlement 2026-12-02-00-44
        let second_trace = application.turn_diagnostics(&second, 1).await.unwrap(); // iws-system read the independent persisted settlement 2026-12-02-00-44
        let first_incidence = first_trace[0].diagnostics["incidence"]["IPP_incidence"].as_u64().unwrap(); // iws-system require an actual first incidence number 2026-12-02-00-44
        let second_incidence = second_trace[0].diagnostics["incidence"]["IPP_incidence"].as_u64().unwrap(); // iws-system require an actual second incidence number 2026-12-02-00-44
        assert_ne!(first_incidence, second_incidence); // iws-system prevent two independent roots from sharing an incidence 2026-12-02-00-44
        let audit_connection = rusqlite::Connection::open(directory.path().join("profile.sqlite3")).unwrap(); // iws-system inspect persisted root audit events in temporary storage 2026-12-02-03-53
        let mut audit_statement = audit_connection // iws-system read audit events in append order 2026-12-02-03-53
            .prepare("SELECT event_json FROM audit_events WHERE json_extract(CAST(event_json AS TEXT), '$.origin') = 'local' ORDER BY sequence") // iws-system select only local IPP root records 2026-12-02-03-53
            .unwrap(); // iws-system require the temporary audit schema 2026-12-02-03-53
        let audit_events = audit_statement // iws-system deserialize persisted audit records 2026-12-02-03-53
            .query_map([], |row| row.get::<_, Vec<u8>>(0)) // iws-system load canonical event JSON 2026-12-02-03-53
            .unwrap() // iws-system require an available temporary audit database 2026-12-02-03-53
            .map(|row| serde_json::from_slice::<AuditEvent>(&row.unwrap()).unwrap()) // iws-system parse typed IPP events 2026-12-02-03-53
            .collect::<Vec<_>>(); // iws-system retain observed root audit order 2026-12-02-03-53
        assert_eq!(audit_events.len(), 4); // iws-system require prepare and completion evidence for each root 2026-12-02-03-53
        assert_eq!(audit_events[0].correlation_id.as_deref(), Some(second.as_str())); // iws-system confirm the second root settled first 2026-12-02-03-53
        assert_eq!(audit_events[1].correlation_id.as_deref(), Some(second.as_str())); // iws-system keep the second root's audit pair together 2026-12-02-03-53
        assert_eq!(audit_events[2].correlation_id.as_deref(), Some(first.as_str())); // iws-system confirm the first root settled later 2026-12-02-03-53
        assert_eq!(audit_events[3].correlation_id.as_deref(), Some(first.as_str())); // iws-system keep the first root's audit pair together 2026-12-02-03-53
        assert_eq!(audit_events[0].stage, AuditStage::PreparedForDispatch); // iws-system verify audit preparation precedes dispatch completion 2026-12-02-03-53
        assert_eq!(audit_events[1].stage, AuditStage::DispatchCompleted); // iws-system verify the second root completed after preparation 2026-12-02-03-53
        assert_eq!(audit_events[2].stage, AuditStage::PreparedForDispatch); // iws-system verify the first root prepared after the second settled 2026-12-02-03-53
        assert_eq!(audit_events[3].stage, AuditStage::DispatchCompleted); // iws-system verify the first root completed after preparation 2026-12-02-03-53
        assert!(audit_events.iter().all(|event| event.origin == "local")); // iws-system preserve local root source qualifiers 2026-12-02-03-53
        assert!(audit_events.iter().all(|event| event.source_node_id.is_none())); // iws-system exclude an invented source node 2026-12-02-03-53
        assert!(audit_events.iter().all(|event| event.source_channel_id.is_none())); // iws-system exclude an invented source channel 2026-12-02-03-53
        assert!(audit_events.iter().all(|event| event.edge_id.is_none())); // iws-system exclude an invented internal edge 2026-12-02-03-53
        assert!(audit_events.iter().all(|event| event.incidence_number == Some(second_incidence) || event.incidence_number == Some(first_incidence))); // iws-system tie every audit event to one admitted root 2026-12-02-03-53
        let first_events = audit_events // iws-system isolate persisted evidence by the first session qualifier 2026-12-02-03-53
            .iter() // iws-system inspect the first root's audit slice 2026-12-02-03-53
            .filter(|event| event.correlation_id.as_deref() == Some(first.as_str())) // iws-system select only the first root 2026-12-02-03-53
            .collect::<Vec<_>>(); // iws-system retain the first root's ordered events 2026-12-02-03-53
        let second_events = audit_events // iws-system isolate persisted evidence by the second session qualifier 2026-12-02-03-53
            .iter() // iws-system inspect the second root's audit slice 2026-12-02-03-53
            .filter(|event| event.correlation_id.as_deref() == Some(second.as_str())) // iws-system select only the second root 2026-12-02-03-53
            .collect::<Vec<_>>(); // iws-system retain the second root's ordered events 2026-12-02-03-53
        assert_eq!(first_events.len(), 2); // iws-system require one audit pair for the first root 2026-12-02-03-53
        assert_eq!(second_events.len(), 2); // iws-system require one audit pair for the second root 2026-12-02-03-53
        assert!(first_events.iter().all(|event| event.incidence_number == Some(first_incidence))); // iws-system bind the first audit pair to its incidence 2026-12-02-03-53
        assert!(second_events.iter().all(|event| event.incidence_number == Some(second_incidence))); // iws-system bind the second audit pair to its incidence 2026-12-02-03-53
    } // iws-system finish the concurrent settlement regression 2026-12-02-00-44

    #[tokio::test] // iws-system characterize legacy chat capacity and permit cleanup 2026-12-02-03-53
    async fn send_message_admission_rejects_saturation_before_history_and_releases_capacity() { // iws-system exercise send_message_admitted through the offline System path 2026-12-02-03-53
        let (_directory, application, backend) = admission_application(FinishReason::Stop, false).await; // iws-system create an isolated offline admission fixture 2026-12-02-03-53
        let first = application.create_session().await.unwrap().session_id; // iws-system create the held session 2026-12-02-03-53
        let second = application.create_session().await.unwrap().session_id; // iws-system create an independent saturated session 2026-12-02-03-53
        let pending = tokio::spawn({ // iws-system keep the first legacy chat request in flight 2026-12-02-03-53
            let application = application.clone(); // iws-system share the same bounded application 2026-12-02-03-53
            let first = first.clone(); // iws-system retain the owning session handle 2026-12-02-03-53
            async move { application.send_message(&first, "first".to_owned()).await } // iws-system enter send_message_admitted 2026-12-02-03-53
        }); // iws-system start the first admitted chat request 2026-12-02-03-53
        tokio::time::timeout(Duration::from_secs(2), backend.started.notified()).await.unwrap(); // iws-system wait until the first request occupies capacity 2026-12-02-03-53
        let rejected = application.send_message(&second, "must not start".to_owned()).await; // iws-system probe saturation through the legacy chat entry 2026-12-02-03-53
        assert!(matches!(rejected, Err(UiApplicationError::CapacityExceeded))); // iws-system require an explicit non-queuing rejection 2026-12-02-03-53
        assert!(application.get_messages(&second, 10).await.unwrap().is_empty()); // iws-system prove rejection precedes history writes 2026-12-02-03-53
        assert_eq!(backend.calls.load(Ordering::SeqCst), 1); // iws-system prove rejected work never reached the backend 2026-12-02-03-53
        backend.release_first.notify_one(); // iws-system release the admitted first request 2026-12-02-03-53
        let first_message = tokio::time::timeout(Duration::from_secs(2), pending).await.unwrap().unwrap().unwrap(); // iws-system require settlement and release after success 2026-12-02-03-53
        assert_eq!(first_message.content, "first run response"); // iws-system check the first offline result 2026-12-02-03-53
        let retry = application.send_message(&second, "second".to_owned()).await.unwrap(); // iws-system retry after capacity becomes available 2026-12-02-03-53
        assert_eq!(retry.content, "second run response"); // iws-system prove the System permit was released 2026-12-02-03-53
        assert_eq!(backend.calls.load(Ordering::SeqCst), 2); // iws-system account for only admitted backend calls 2026-12-02-03-53
    } // iws-system finish direct chat saturation regression 2026-12-02-03-53

    #[tokio::test] // iws-system preserve the independent automation test registration 2026-12-02-00-44
    async fn daily_automations_do_not_wait_for_an_unrelated_run() {
        let mut manifest = agent_manifest();
        manifest.execution_budget.max_tokens = Some(1024);
        let (directory, application, backend) =
            admission_application_with_manifest(FinishReason::Stop, false, manifest).await;
        let store = AutomationStore::new(directory.path().join("automations.json"));
        for name in ["Daily notes", "Daily outline"] {
            store.save(None, AutomationInput {
                name: name.to_owned(),
                prompt: "Draft an outline.".to_owned(),
                enabled: true,
                trigger: AutomationTrigger::Daily,
                schedule_time: Some("00:00".to_owned()),
                mode: AutomationMode::Autopilot,
                permission_mode: AutomationPermissionMode::AllowAll,
                ..AutomationInput::default()
            }).await.unwrap();
        }
        let application = Arc::new(application.with_max_concurrent_tasks(2).unwrap().with_automations(store));
        let scheduler = SystemApplication::start_automation_scheduler(Arc::clone(&application)).await;
        let store = application.automations().unwrap();
        tokio::time::timeout(Duration::from_secs(3), backend.started.notified())
            .await.expect("the first automation reaches its model");
        let records = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let records = store.list().await.unwrap();
                if records.iter().any(|task| task.run_history.last().is_some_and(|run| run.status == AutomationRunStatus::Completed)) {
                    break records;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.expect("another automation finishes while the first model call is waiting");
        assert!(records.iter().any(|task| task.run_history.last().is_some_and(|run| run.status == AutomationRunStatus::Running)));
        assert_eq!(backend.calls.load(Ordering::SeqCst), 2);
        scheduler.abort();
        let _ = scheduler.await;
    }

    fn agent_manifest() -> AgentManifest {
        AgentManifest {
            supplement_id: iws_ipp::definition::SupplementId::Agentic,
            version: "0.01".to_owned(),
            ipp_version: "0.3.0".to_owned(),
            owner_channel_id: "assistant".to_owned(),
            agent_id: "offline-assistant".to_owned(),
            agent_revision: "1".to_owned(),
            role: "Reply deterministically.".to_owned(),
            workflow_id: "chat".to_owned(),
            workflow_revision: "1".to_owned(),
            prompt_contract: PromptContract {
                prompt_id: "role".to_owned(),
                revision: "1".to_owned(),
                template_ref: "deployment://prompt/role".to_owned(),
                untrusted_inputs: vec![
                    UntrustedInputKind::UserContent,
                    UntrustedInputKind::AssistantMessages,
                ],
            },
            tool_contracts: Vec::new(),
            memory_policy: MemoryPolicy {
                owner: MemoryOwner::Object,
                scope: MemoryScope::PrivateSession,
                persistence: MemoryPersistence::DeploymentPolicy,
                cross_agent_access: CrossAgentAccess::Disabled,
            },
            execution_budget: ExecutionBudget {
                max_steps: 1,
                max_child_tasks: 0,
                timeout_ms: 5_000,
                max_tokens: Some(128),
                max_cost_per_call_usd: Some(0.0),
            },
            completion_contract: CompletionContract {
                result_schema_ref: "deployment://schema/result".to_owned(),
                stop_conditions: vec!["answer_ready".to_owned()],
            },
            evaluation_policy: EvaluationPolicy {
                policy_ref: "deployment://evaluation/offline".to_owned(),
                non_regression_gate: false,
            },
        }
    }

    fn executor(audit: Arc<dyn AuditStore>) -> Arc<Executor> {
        executor_with_backend(
            audit,
            Arc::new(DeterministicBackend::echo_user("Offline response: ")),
        )
    }

    #[tokio::test]
    async fn saved_automation_runs_without_arsenal_capabilities() {
        let directory = tempfile::tempdir().unwrap();
        let audit = Arc::new(
            SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
                .await
                .unwrap(),
        );
        let workspace_root = directory.path().join("workspace"); // iws-system exercise successful run-time folder revalidation 2026-12-24-11-07
        let selected_folder = workspace_root.join("notes"); // iws-system select a valid saved automation context 2026-12-24-11-07
        std::fs::create_dir_all(&selected_folder).unwrap(); // iws-system keep the configured folder available during the run 2026-12-24-11-07
        let store = AutomationStore::new(directory.path().join("automations.json")) // iws-system configure the isolated automation store 2026-12-24-11-07
            .with_workspace_root(workspace_root); // iws-system use the same root for save and run validation 2026-12-24-11-07
        let task = store
            .save(
                None,
                AutomationInput {
                    name: "Offline automation".to_owned(),
                    prompt: "Summarize the test notes.".to_owned(),
                    folder_path: Some("notes".to_owned()), // iws-system preserve valid selected folder context during execution 2026-12-24-11-07
                    ..AutomationInput::default()
                },
            )
            .await
            .unwrap();
        let mut manifest = agent_manifest();
        manifest.execution_budget.max_tokens = Some(1024);
        let executor = executor_with_manifest(
            audit.clone(),
            Arc::new(DeterministicBackend::echo_user("Offline response: ")),
            manifest,
        );
        let application = SystemApplication::new(audit.clone(), executor, "node", "assistant")
            .unwrap()
            .with_automations(store)
            .with_service_nodes(audit)
            .unwrap();
        let catalog = application.list_automation_catalog().await.unwrap();
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].id, task.id);
        assert!(catalog[0].run_history.is_empty());
        assert_eq!(application.runtime_info().await["ipp_nodes"], json!([]));
        let session = application.create_session().await.unwrap();
        let result = application
            .run_automation(
                task.id,
                session.session_id.as_str().to_owned(),
                uuid::Uuid::new_v4(),
            )
            .await
            .unwrap();

        assert_eq!(
            result.outcome.status,
            TurnOutcomeStatus::Completed,
            "automation outcome: {:?}",
            result.outcome
        );
        let record = application
            .list_automation_catalog()
            .await
            .unwrap()
            .remove(0);
        assert!(record.project_id.is_some());
        let [run] = record.run_history.as_slice() else {
            panic!("expected one recorded automation run");
        };
        assert_eq!(run.status, AutomationRunStatus::Completed);
        assert_eq!(run.session_id.as_deref(), Some(session.session_id.as_str()));
    }

    #[tokio::test] // iws-system reproduce a stale saved automation folder before model dispatch 2026-12-24-11-38
    async fn automation_with_removed_folder_fails_before_model_dispatch() { // iws-system require current folder context before executing saved work 2026-12-24-11-38
        let (directory, application, backend) = admission_application(FinishReason::Stop, false).await; // iws-system use the deterministic backend call counter 2026-12-24-11-38
        let workspace_root = directory.path().join("workspace"); // iws-system isolate automation folders from the application database 2026-12-24-11-38
        std::fs::create_dir_all(&workspace_root).unwrap(); // iws-system create the configured workspace root 2026-12-24-11-38
        let selected_folder = workspace_root.join("notes"); // iws-system choose a valid folder before persistence 2026-12-24-11-38
        std::fs::create_dir_all(&selected_folder).unwrap(); // iws-system make the selected task context resolve during save 2026-12-24-11-38
        let store = AutomationStore::new(directory.path().join("automations.json")) // iws-system persist the automation beside its isolated test database 2026-12-24-11-38
            .with_workspace_root(workspace_root); // iws-system bind the same root used by the folder picker 2026-12-24-11-38
        let task = store.save( // iws-system persist a valid folder before simulating workspace change 2026-12-24-11-38
            None, // iws-system create rather than update an automation 2026-12-24-11-38
            AutomationInput { // iws-system declare the folder as task context 2026-12-24-11-38
                name: "Stale folder".to_owned(), // iws-system provide a valid automation name 2026-12-24-11-38
                prompt: "Summarize the notes.".to_owned(), // iws-system provide a bounded model task 2026-12-24-11-38
                folder_path: Some("notes".to_owned()), // iws-system select the temporary workspace folder 2026-12-24-11-38
                ..AutomationInput::default() // iws-system keep unrelated settings at their defaults 2026-12-24-11-38
            }, // iws-system finish the valid automation input 2026-12-24-11-38
        ) // iws-system finish the save request 2026-12-24-11-38
        .await // iws-system wait for the persisted automation 2026-12-24-11-38
        .unwrap(); // iws-system require the initial folder selection to save successfully 2026-12-24-11-38
        std::fs::remove_dir(&selected_folder).unwrap(); // iws-system make the previously valid persisted folder stale 2026-12-24-11-38
        let application = application.with_automations(store); // iws-system exercise the normal System automation entry 2026-12-24-11-38
        backend.release_first.notify_one(); // iws-system allow any unexpected model dispatch to finish deterministically 2026-12-24-11-38
        let session = application.create_session().await.unwrap().session_id; // iws-system provide the owning session for the manual run 2026-12-24-11-38
        let result = application // iws-system start the saved task after its selected folder disappears 2026-12-24-11-38
            .run_automation(task.id, session.as_str().to_owned(), uuid::Uuid::new_v4()) // iws-system call the public manual automation entry 2026-12-24-11-38
            .await; // iws-system wait for run validation and terminal settlement 2026-12-24-11-38

        assert!(matches!(result, Err(UiApplicationError::Unavailable))); // iws-system fail closed when saved task context no longer resolves 2026-12-24-11-38
        assert_eq!(backend.calls.load(Ordering::SeqCst), 0); // iws-system prove the model was not invoked with stale folder context 2026-12-24-11-38
        let records = application.list_automation_catalog().await.unwrap(); // iws-system inspect the terminal run record after rejection 2026-12-24-11-38
        let [record] = records.as_slice() else { // iws-system require the isolated collection to retain its automation 2026-12-24-11-38
            panic!("expected one automation record"); // iws-system fail explicitly if the task disappeared 2026-12-24-11-38
        }; // iws-system finish automation record lookup 2026-12-24-11-38
        let [run] = record.run_history.as_slice() else { // iws-system require the attempted execution to be settled 2026-12-24-11-38
            panic!("expected one failed automation run"); // iws-system expose missing terminal run history 2026-12-24-11-38
        }; // iws-system finish failed run lookup 2026-12-24-11-38
        assert_eq!(run.status, AutomationRunStatus::Failed); // iws-system persist a terminal failure for stale task context 2026-12-24-11-38
    } // iws-system finish stale-folder execution regression 2026-12-24-11-38

    fn executor_with_backend(
        audit: Arc<dyn AuditStore>,
        backend: Arc<dyn ModelBackend>,
    ) -> Arc<Executor> {
        executor_with_manifest(audit, backend, agent_manifest())
    }

    fn executor_with_manifest(
        audit: Arc<dyn AuditStore>,
        backend: Arc<dyn ModelBackend>,
        manifest: AgentManifest,
    ) -> Arc<Executor> {
        let object = Arc::new(AgentObject::new(manifest, "offline", backend).expect("Agent binds"));
        Arc::new(
            Executor::new(
                ExecutorConfig {
                    node_id: "node".to_owned(),
                    channel_id: "assistant".to_owned(),
                    input_schema: json!({
                        "type": "object",
                        "required": ["message", "history"],
                        "properties": {
                            "message": {"type": "string"},
                            "history": {"type": "array", "maxItems": 20}
                        },
                        "additionalProperties": false
                    }),
                    output_schema: json!({
                        "type": "object",
                        "required": ["message", "finish_reason", "usage", "outcome"],
                        "properties": {
                            "message": {"type": "string"},
                            "finish_reason": {"enum": ["stop", "length", "refusal"]},
                            "outcome": {
                                "type": "object",
                                "required": ["version", "status"],
                                "properties": {
                                    "version": {"const": 1},
                                    "status": {"enum": ["completed", "escalated"]},
                                    "reason_code": {"type": "string", "pattern": "^[A-Z0-9_]{1,64}$"}
                                },
                                "additionalProperties": false
                            },
                            "usage": {"type": ["object", "null"]}
                        },
                        "additionalProperties": false
                    }),
                    checksum_algorithm: ChecksumAlgorithm::Sha256,
                    max_latency: Duration::from_secs(5),
                },
                object,
                Arc::new(LocalPolicy),
                audit,
                Arc::new(NoRoute),
            )
            .expect("Executor binds"),
        )
    }

    fn profile_node(
        definition: &NodeDefinition,
        audit: Arc<dyn AuditStore>,
        prefix: &str,
    ) -> RuntimeNode {
        let object = Arc::new(
            AgentObject::new(
                agent_manifest(),
                "test-model",
                Arc::new(DeterministicBackend::echo_user(prefix)),
            )
            .expect("test agent binds"),
        );
        let bindings = BTreeMap::from([(
            "assistant".to_owned(),
            ChannelBinding {
                object,
                policy: Arc::new(LocalPolicy),
            },
        )]);
        RuntimeNode::build(
            definition,
            bindings,
            audit,
            RoutingLimits {
                max_pending: 8,
                timeout: Duration::from_secs(5),
            },
        )
        .expect("test model profile composes")
    }

    #[tokio::test]
    async fn selected_model_profile_routes_to_its_backend_and_rejects_unknown_profiles() {
        let root = tempfile::tempdir().expect("temporary profile directory is available");
        let store = Arc::new(
            SqliteAuditStore::open(root.path().join("profile.sqlite3"))
                .await
                .expect("profile store opens"),
        );
        let history: Arc<dyn ChatHistoryStore> = store.clone();
        let audit: Arc<dyn AuditStore> = store;
        let definition: NodeDefinition =
            serde_json::from_str(include_str!("../../../examples/ipp.offline.json"))
                .expect("offline node definition decodes");
        let offline_node = profile_node(&definition, audit.clone(), "offline: ");
        let deepseek_node = profile_node(&definition, audit, "deepseek: ");
        let executor = offline_node
            .executor("assistant")
            .expect("default channel is bound");
        let profiles = BTreeMap::from([
            (
                "offline".to_owned(),
                (
                    offline_node,
                    "deterministic".to_owned(),
                    "offline".to_owned(),
                ),
            ),
            (
                "deepseek".to_owned(),
                (
                    deepseek_node,
                    "deepseek".to_owned(),
                    "test-model".to_owned(),
                ),
            ),
        ]);
        let application =
            SystemApplication::new(history, executor, definition.node_id, "assistant")
                .expect("application composes")
                .with_runtime_profiles("offline".to_owned(), profiles)
                .expect("default profile exists")
                .with_model_profile_diagnostics(vec![ModelProfileDiagnostic {
                    profile_file: "deployment.missing.toml".to_owned(),
                    reason_code: ModelProfileDiagnosticCode::CredentialUnavailable,
                }]);
        let session = application
            .create_session()
            .await
            .expect("session is created");

        let response = application
            .send_message_with_selection(
                &session.session_id,
                "hello".to_owned(),
                Some("assistant".to_owned()),
                Some("deepseek".to_owned()),
            )
            .await
            .expect("selected profile runs");
        assert_eq!(response.content, "deepseek: hello");
        let diagnostics = application.turn_diagnostics(&session.session_id, 10).await.unwrap(); // iws-incidence chat regression 2026-12-01-22-17
        assert_eq!(diagnostics[0].message_id, response.message_id); // iws-incidence chat regression 2026-12-01-22-17
        assert!(diagnostics[0].diagnostics["incidence"]["IPP_incidence"].as_u64().unwrap() >= 1_000_000_000_000); // iws-incidence chat regression 2026-12-01-22-17
        let runtime = application.runtime_info().await;
        assert_eq!(runtime["default_model_profile_id"], "offline");
        assert_eq!(runtime["model_profiles"].as_array().unwrap().len(), 2);
        assert_eq!(
            runtime["unavailable_model_profiles"],
            json!([{
                "profile_file": "deployment.missing.toml",
                "reason_code": "credential_unavailable"
            }])
        );

        let unknown = application
            .send_message_with_selection(
                &session.session_id,
                "not sent".to_owned(),
                Some("assistant".to_owned()),
                Some("missing".to_owned()),
            )
            .await;
        assert!(matches!(unknown, Err(UiApplicationError::InvalidRequest)));
    }

    #[tokio::test]
    async fn attached_workbench_reaches_the_model_but_not_the_transcript() {
        use iws_agentic::prompt::PromptSource;
        use iws_ui_connection::{PermissionMode, TurnOptions, WorkbenchAttachment, WorkbenchTool};

        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(
            SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
                .await
                .unwrap(),
        );
        let backend = Arc::new(FixedResponseBackend {
            finish_reason: FinishReason::Stop,
            usage: Some(TokenUsage {
                input_tokens: 16,
                output_tokens: 4,
            }),
            requests: Mutex::default(),
            pause: None,
        });
        let mut manifest = agent_manifest();
        manifest.execution_budget.max_tokens = Some(1024);
        let application = SystemApplication::new(
            store.clone(),
            executor_with_manifest(store, backend.clone(), manifest),
            "node",
            "assistant",
        )
        .unwrap();
        let session = application.create_session().await.unwrap();
        let options = |attachment| TurnOptions {
            turn_id: None,
            channel: None,
            model_profile_id: None,
            reasoning_effort: None,
            permission: PermissionMode::Manual,
            attachment,
        };
        let turn = application
            .send_guarded_turn(
                &session.session_id,
                "Did you see my attachment?".into(),
                options(Some(WorkbenchAttachment {
                    tool: WorkbenchTool::ArsenalOcr,
                    input: Some("scan.png".into()),
                })),
            )
            .await
            .unwrap();
        assert_eq!(turn.outcome.status, TurnOutcomeStatus::Completed);
        application
            .send_guarded_turn(&session.session_id, "Thanks".into(), options(None))
            .await
            .unwrap();
        let messages = application
            .get_messages(&session.session_id, 10)
            .await
            .unwrap();
        assert_eq!(messages[0].content, "Did you see my attachment?");
        assert!(
            messages
                .iter()
                .all(|message| !message.content.contains("scan.png"))
        );
        let requests = backend.requests.lock().unwrap();
        let attached = &requests[0].messages;
        assert_eq!(attached[0].source, PromptSource::TrustedInstructions);
        assert!(
            attached[0].text.contains("Arsenal: OCR") && attached[0].text.contains("not exposed")
        );
        assert!(!attached[0].text.contains("scan.png"));
        assert!(
            attached
                .iter()
                .any(|segment| segment.source == PromptSource::UserContent
                    && segment.text.contains("scan.png"))
        );
        assert!(
            requests[1]
                .messages
                .iter()
                .all(|segment| !segment.text.contains("scan.png")
                    && !segment.text.contains("Arsenal: OCR"))
        );
    }

    #[tokio::test]
    async fn cancelling_browser_turn_interrupts_the_model_and_persists_outcome() {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(
            SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
                .await
                .unwrap(),
        );
        let started = Arc::new(tokio::sync::Notify::new());
        let backend = Arc::new(FixedResponseBackend {
            finish_reason: FinishReason::Stop,
            usage: None,
            requests: Mutex::default(),
            pause: Some(started.clone()),
        });
        let application = SystemApplication::new(
            store.clone(),
            executor_with_backend(store, backend),
            "node",
            "assistant",
        )
        .unwrap();
        let session = application.create_session().await.unwrap().session_id;
        let turn_id = uuid::Uuid::new_v4();
        let processing = application.send_guarded_turn(
            &session,
            "Stop test".into(),
            super::TurnOptions {
                turn_id: Some(turn_id),
                channel: None,
                model_profile_id: None,
                reasoning_effort: None,
                permission: iws_ui_connection::PermissionMode::Assisted,
                attachment: None,
            },
        );
        let stop = async {
            started.notified().await;
            assert!(
                application
                    .cancel_turn(&session, uuid::Uuid::new_v4())
                    .is_err()
            );
            application.cancel_turn(&session, turn_id).unwrap();
        };
        let (outcome, ()) = tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(processing, stop)
        })
        .await
        .unwrap();
        assert_eq!(
            outcome.unwrap().outcome.status,
            TurnOutcomeStatus::Cancelled
        );
        let messages = application.get_messages(&session, 10).await.unwrap();
        assert_eq!(messages[0].message_id, turn_id.to_string());
        assert_eq!(
            messages[1].outcome.as_ref().unwrap().status,
            TurnOutcomeStatus::Cancelled
        );
    }

    #[tokio::test]
    async fn task_admission_rejects_saturation_before_side_effects_and_releases_on_success() {
        let (_directory, application, backend) =
            admission_application(FinishReason::Stop, false).await;
        let first = application.create_session().await.unwrap().session_id;
        let second = application.create_session().await.unwrap().session_id;
        let first_turn = uuid::Uuid::new_v4();
        let processing = {
            let application = application.clone();
            let first = first.clone();
            tokio::spawn(async move {
                application
                    .send_guarded_turn(&first, "slow turn".into(), turn_options(first_turn))
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), backend.started.notified())
            .await
            .expect("first turn reaches the backend");

        assert!(application.readiness().await);
        assert!(
            application.turn_activity(&first)["active"]
                .as_bool()
                .unwrap()
        );
        let rejected_turn = application
            .send_guarded_turn(
                &second,
                "must not start".into(),
                turn_options(uuid::Uuid::new_v4()),
            )
            .await;
        assert!(matches!(
            rejected_turn,
            Err(UiApplicationError::CapacityExceeded)
        ));
        assert!(
            !application.turn_activity(&second)["active"]
                .as_bool()
                .unwrap()
        );
        assert!(
            application
                .get_messages(&second, 10)
                .await
                .unwrap()
                .is_empty()
        );

        backend.release_first.notify_one();
        let completed = tokio::time::timeout(Duration::from_secs(2), processing)
            .await
            .expect("first turn settles")
            .unwrap()
            .unwrap();
        assert_eq!(completed.outcome.status, TurnOutcomeStatus::Completed);

        let retried = application
            .send_guarded_turn(
                &second,
                "capacity is available".into(),
                turn_options(uuid::Uuid::new_v4()),
            )
            .await
            .unwrap();
        assert_eq!(retried.outcome.status, TurnOutcomeStatus::Completed);
    }

    #[tokio::test]
    async fn task_admission_releases_after_a_failed_turn() {
        let (_directory, application, backend) =
            admission_application(FinishReason::Stop, true).await;
        let first = application.create_session().await.unwrap().session_id;
        let second = application.create_session().await.unwrap().session_id;
        let processing = {
            let application = application.clone();
            let first = first.clone();
            tokio::spawn(async move {
                application
                    .send_turn_with_selection(&first, "truncated turn".into(), None, None)
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), backend.started.notified())
            .await
            .expect("first turn reaches the backend");

        let rejected = application
            .send_turn_with_selection(&second, "must not start".into(), None, None)
            .await;
        assert!(matches!(
            rejected,
            Err(UiApplicationError::CapacityExceeded)
        ));
        assert!(
            application
                .get_messages(&second, 10)
                .await
                .unwrap()
                .is_empty()
        );

        backend.release_first.notify_one();
        let failed = tokio::time::timeout(Duration::from_secs(2), processing)
            .await
            .expect("failed turn settles")
            .unwrap()
            .unwrap();
        assert_eq!(failed.outcome.status, TurnOutcomeStatus::Failed);
        assert_eq!(failed.outcome.reason_code.as_deref(), Some("LLM_TIMEOUT"));

        let retried = application
            .send_turn_with_selection(&second, "capacity is available".into(), None, None)
            .await
            .unwrap();
        assert_eq!(retried.outcome.status, TurnOutcomeStatus::Completed);
    }

    #[tokio::test]
    async fn task_admission_releases_after_turn_cancellation() {
        let (_directory, application, backend) =
            admission_application(FinishReason::Stop, false).await;
        let first = application.create_session().await.unwrap().session_id;
        let second = application.create_session().await.unwrap().session_id;
        let first_turn = uuid::Uuid::new_v4();
        let processing = {
            let application = application.clone();
            let first = first.clone();
            tokio::spawn(async move {
                application
                    .send_guarded_turn(&first, "cancel this turn".into(), turn_options(first_turn))
                    .await
            })
        };
        tokio::time::timeout(Duration::from_secs(2), backend.started.notified())
            .await
            .expect("first turn reaches the backend");

        let rejected_turn = uuid::Uuid::new_v4();
        let rejected = application
            .send_guarded_turn(
                &second,
                "must not start".into(),
                turn_options(rejected_turn),
            )
            .await;
        assert!(matches!(
            rejected,
            Err(UiApplicationError::CapacityExceeded)
        ));
        assert!(
            !application.turn_activity(&second)["active"]
                .as_bool()
                .unwrap()
        );
        application.cancel_turn(&first, first_turn).unwrap();

        let cancelled = tokio::time::timeout(Duration::from_secs(2), processing)
            .await
            .expect("cancelled turn settles")
            .unwrap()
            .unwrap();
        assert_eq!(cancelled.outcome.status, TurnOutcomeStatus::Cancelled);

        let retried = application
            .send_turn_with_selection(&second, "capacity is available".into(), None, None)
            .await
            .unwrap();
        assert_eq!(retried.outcome.status, TurnOutcomeStatus::Completed);
    }

    #[tokio::test]
    async fn two_chat_turns_are_guarded_audited_and_persisted_across_restart() {
        let directory = tempfile::tempdir().expect("temporary profile directory is available");
        let database_path = directory.path().join("profile.sqlite3");
        let store = Arc::new(
            SqliteAuditStore::open(&database_path)
                .await
                .expect("profile store opens"),
        );
        let history: Arc<dyn ChatHistoryStore> = store.clone();
        let audit: Arc<dyn AuditStore> = store.clone();
        let executor = executor(audit);
        let application = SystemApplication::new(history, executor, "node", "assistant")
            .expect("application composes");
        let session = application
            .create_session()
            .await
            .expect("session is created");
        let first = application
            .send_message(&session.session_id, "hello".to_owned())
            .await
            .expect("first guarded turn completes");
        let second = application
            .send_message(&session.session_id, "next".to_owned())
            .await
            .expect("second guarded turn completes");
        assert_eq!(first.content, "Offline response: hello");
        assert_eq!(second.content, "Offline response: next");
        assert_eq!(
            application
                .list_sessions(10)
                .await
                .expect("session list is available")[0]
                .title,
            "hello"
        );
        drop(application);
        drop(store);

        let reopened = SqliteAuditStore::open(&database_path)
            .await
            .expect("profile store reopens");
        let messages = reopened
            .get_messages(&session.session_id, 10)
            .await
            .expect("conversation persists");
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0].role, MessageRole::User);
        assert_eq!(messages[1].role, MessageRole::Assistant);
        assert_eq!(messages[3].content, "Offline response: next");
        assert_eq!(
            messages[1].outcome.as_ref().map(|outcome| outcome.status),
            Some(TurnOutcomeStatus::Completed)
        );
        assert_eq!(
            messages[3].outcome.as_ref().map(|outcome| outcome.status),
            Some(TurnOutcomeStatus::Completed)
        );
        let audit_head = reopened
            .verify_chain()
            .await
            .expect("audit chain verifies after restart");
        assert_eq!(audit_head.sequence, 4);
    }

    #[tokio::test]
    async fn truncated_agent_output_is_a_failed_turn_and_persists_its_reason() {
        let directory = tempfile::tempdir().expect("temporary profile directory is available");
        let database_path = directory.path().join("profile.sqlite3");
        let store = Arc::new(
            SqliteAuditStore::open(&database_path)
                .await
                .expect("profile store opens"),
        );
        let history: Arc<dyn ChatHistoryStore> = store.clone();
        let audit: Arc<dyn AuditStore> = store.clone();
        let backend: Arc<dyn ModelBackend> = Arc::new(FixedResponseBackend {
            requests: Mutex::default(),
            pause: None,
            finish_reason: FinishReason::Length,
            usage: Some(TokenUsage {
                input_tokens: 1,
                output_tokens: 1,
            }),
        });
        let executor = executor_with_backend(audit, backend);
        let application = SystemApplication::new(history, executor, "node", "assistant")
            .expect("application composes");
        let session = application
            .create_session()
            .await
            .expect("session is created");

        let response = application
            .send_turn_with_selection(&session.session_id, "hello".to_owned(), None, None)
            .await
            .expect("terminal Agent outcomes are returned as a versioned result");

        assert_eq!(response.version, 1);
        assert_eq!(response.outcome.status, TurnOutcomeStatus::Failed);
        assert_eq!(
            response.outcome.reason_code.as_deref(),
            Some("LLM_OUTPUT_TRUNCATED")
        );
        assert_eq!(
            response.error.as_ref().map(|error| error.code.as_str()),
            Some("LLM_OUTPUT_TRUNCATED")
        );
        assert!(response.is_valid());
        assert!(!response.message.content.contains("fixed response"));
        let messages = application
            .get_messages(&session.session_id, 10)
            .await
            .expect("history remains available");
        assert_eq!(
            messages[1].outcome.as_ref().map(|outcome| outcome.status),
            Some(TurnOutcomeStatus::Failed)
        );
        assert_eq!(
            messages[1]
                .outcome
                .as_ref()
                .and_then(|outcome| outcome.reason_code.as_deref()),
            Some("LLM_OUTPUT_TRUNCATED")
        );
    }

    #[test]
    fn execution_faults_preserve_only_safe_terminal_reason_codes() {
        let cancelled = super::turn_outcome_for_execution(ExecuteFault::Object(
            iws_ipp_runtime::ports::ObjectFault {
                code: "AGENT_CANCELLED".to_owned(),
            },
        ));
        assert_eq!(cancelled.status, TurnOutcomeStatus::Cancelled);
        assert_eq!(cancelled.reason_code.as_deref(), Some("AGENT_CANCELLED"));

        let budget_exhausted = super::turn_outcome_for_execution(ExecuteFault::Object(
            iws_ipp_runtime::ports::ObjectFault {
                code: "AGENT_TOKEN_BUDGET".to_owned(),
            },
        ));
        assert_eq!(budget_exhausted.status, TurnOutcomeStatus::BudgetExhausted);
        assert_eq!(
            budget_exhausted.reason_code.as_deref(),
            Some("AGENT_TOKEN_BUDGET")
        );

        for reason_code in ["LLM_OUTPUT_REFUSED", "LLM_OUTPUT_TRUNCATED"] {
            let outcome = super::turn_outcome_for_execution(ExecuteFault::Object(
                iws_ipp_runtime::ports::ObjectFault {
                    code: reason_code.to_owned(),
                },
            ));
            assert_eq!(outcome.status, TurnOutcomeStatus::Failed);
            assert_eq!(outcome.reason_code.as_deref(), Some(reason_code));
        }

        let unsafe_code = super::turn_outcome_for_execution(ExecuteFault::Object(
            iws_ipp_runtime::ports::ObjectFault {
                code: "PRIVATE PATH: C:\\secret".to_owned(),
            },
        ));
        assert_eq!(unsafe_code.status, TurnOutcomeStatus::Failed);
        assert_eq!(
            unsafe_code.reason_code.as_deref(),
            Some("AGENT_EXECUTION_FAILED")
        );

        let audit_timeout =
            super::turn_outcome_for_execution(ExecuteFault::FailureFinalizationTimeout);
        assert_eq!(audit_timeout.status, TurnOutcomeStatus::Failed);
        assert_eq!(
            audit_timeout.reason_code.as_deref(),
            Some("IPP_AUDIT_FINALIZATION_TIMEOUT")
        );
    }
}
