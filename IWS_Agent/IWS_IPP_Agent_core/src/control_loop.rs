use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use iws_agent_tools::ToolProvider;
use iws_agentic::manifest::{AgentManifest, UntrustedInputKind};
use iws_agentic::prompt::{PromptSegment, PromptSource, manifest_declares_untrusted_input};
use iws_agentic::workflow::WorkflowState;
use iws_ipp_runtime::ports::{
    AgentModelRoundOutcome, AgentModelUsageProvenance, AgentToolAuditEvent, AgentToolAuditStatus,
    AuditStore, ObjectFault,
};
use iws_ipp_runtime::records::InvocationContext;
use iws_llm::turns::{ModelTool, ModelTurn, ToolCall, TurnMessage};
use iws_llm::{
    FinishReason, ModelBackend, ModelBackendIdentity, ModelRequest, ModelResponse, TokenUsage,
};
use tokio::sync::watch;
use tokio::time::{Instant, timeout_at};

pub(crate) use crate::executor_guardrail::MAX_AGENT_IDENTIFIER_BYTES;
pub use crate::executor_guardrail::{AgentMode, BROWSER_TURN_CONTROL, TURN_OBSERVER, TurnObserver};
use crate::executor_guardrail::{
    MAX_MODEL_CONTEXT_BYTES,
    MAX_MODEL_TOOL_DEFINITION_BYTES,
    MAX_TOOL_DESCRIPTOR_COUNT,
    ModelRoundAudit,
    ToolRouting,
    append_model_round_audit_event,
    append_tool_audit_event,
    bounded_round_request_id,
    catch_unwind_call,
    catch_unwind_future,
    collect_model_tool_definitions,
    encode_bounded_json,
    encode_bounded_value_json,
    fault,
    invoke_observer,
    query_tool_descriptors,
    query_tool_enabled,
    reserve_tool_action_batch,
    validate_audit_context, // iws-agent preflight persisted invocation identities before provider calls 2026-12-05-16-40
    validate_model_backend_identity,
    validate_model_continuation,
    validate_model_id,
    validate_structured_response,
    validate_structured_response_schema,
    validate_tool_bindings,
    validate_tool_call_batch, //DeepSeek-V4-flash
    validate_tool_contract_count,
}; //DeepSeek-V4-flash
#[cfg(test)]
use crate::executor_guardrail::{
    MAX_MODEL_CONTINUATION_BYTES,
    MAX_TOOL_ARGUMENT_BYTES,
    MAX_TOOL_CALL_ID_BYTES,
    MAX_TOOL_ID_BYTES,
    MAX_TOOL_RESULT_BYTES,
    MAX_TOOL_SCHEMA_BYTES,
    encode_tool_arguments,
    encode_tool_result,
    has_read_only_authority, //DeepSeek-V4-flash
}; //DeepSeek-V4-flash
pub(crate) use crate::executor_guardrail::{
    fallback_token_usage, prompt_input_budget_bound, serialized_prompt_bytes, total_token_budget,
    total_tokens, validate_output_token_usage, validate_request_id, validate_scope,
};
use crate::{AgentConfigurationError, instruction_pointer::AgentKind};

const MAX_TOOL_CALLS_PER_RESPONSE: usize = 16;

#[derive(Clone, Copy)]
pub(crate) struct FamilyLoopPolicy {
    pub(crate) instructions: &'static str,
    pub(crate) repetition_limit: usize,
    pub(crate) require_completion_after_tool_use: bool,
    pub(crate) max_stop_blocks: usize,
}

fn step_budget_rejection_audit<'a>(
    backend_id: &'a str,
    backend_identity: &'a ModelBackendIdentity,
    request: &'a ModelRequest,
    model_round: u32,
    cumulative_usage: &'a TokenUsage,
) -> ModelRoundAudit<'a> {
    ModelRoundAudit {
        backend_id,
        backend_identity,
        model_id: &request.model_id,
        model_request_id: &request.request_id,
        model_round,
        reported_usage: None,
        charged_usage: None,
        cumulative_usage: Some(cumulative_usage),
        usage_provenance: AgentModelUsageProvenance::Unavailable,
        outcome: AgentModelRoundOutcome::BudgetRejected,
        detail_code: Some("AGENT_STEP_BUDGET"),
    }
}

#[test]
fn bounded_round_request_id_preserves_short_invocation_suffixes() {
    assert_eq!(bounded_round_request_id("invocation", 3), "invocation:3");
}

#[test]
fn bounded_round_request_id_keeps_long_ids_distinct_and_bounded() {
    let invocation_id = "\u{1f4a1}".repeat(MAX_AGENT_IDENTIFIER_BYTES / 4);
    let first_round = bounded_round_request_id(&invocation_id, 7);
    let second_round = bounded_round_request_id(&invocation_id, 8);
    let final_round = bounded_round_request_id(&invocation_id, u32::MAX);

    assert_ne!(first_round, second_round);
    assert_ne!(first_round, final_round);
    assert!(first_round.len() <= MAX_AGENT_IDENTIFIER_BYTES);
    assert!(second_round.len() <= MAX_AGENT_IDENTIFIER_BYTES);
    assert!(final_round.len() <= MAX_AGENT_IDENTIFIER_BYTES);

    let shared_prefix = "x".repeat(MAX_AGENT_IDENTIFIER_BYTES - 1);
    let first_invocation = format!("{shared_prefix}a");
    let second_invocation = format!("{shared_prefix}b");
    assert_ne!(
        bounded_round_request_id(&first_invocation, 7),
        bounded_round_request_id(&second_invocation, 7)
    );
}

#[derive(Clone)]
pub struct TurnControl {
    cancelled: watch::Sender<bool>,
    steering: Arc<std::sync::Mutex<VecDeque<String>>>,
    state: watch::Sender<WorkflowState>,
    lifecycle: Arc<TurnLifecycle>,
}

struct TurnLifecycle {
    transition: std::sync::Mutex<()>,
    active: AtomicBool,
}

impl Default for TurnControl {
    fn default() -> Self {
        Self {
            cancelled: watch::channel(false).0,
            steering: Arc::new(std::sync::Mutex::new(VecDeque::new())),
            state: watch::channel(WorkflowState::Admitted).0,
            lifecycle: Arc::new(TurnLifecycle {
                transition: std::sync::Mutex::new(()),
                active: AtomicBool::new(false),
            }),
        }
    }
}

pub(crate) struct TurnAdmissionGuard {
    lifecycle: Arc<TurnLifecycle>,
    cancelled: watch::Sender<bool>,
    state: watch::Sender<WorkflowState>,
    steering: Arc<std::sync::Mutex<VecDeque<String>>>,
}

impl Drop for TurnAdmissionGuard {
    fn drop(&mut self) {
        let mut steering = self
            .steering
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _transition = self
            .lifecycle
            .transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !self.state.borrow().is_terminal() {
            let state = if *self.cancelled.borrow() {
                WorkflowState::Cancelled
            } else {
                WorkflowState::Failed
            };
            self.state.send_replace(state);
        }
        steering.clear();
        self.cancelled.send_replace(false);
        self.lifecycle.active.store(false, Ordering::Release);
    }
}

impl TurnControl {
    pub fn cancel(&self) {
        let _transition = self
            .lifecycle
            .transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !self.state().is_terminal() {
            self.cancelled.send_replace(true);
        }
    }
    pub fn cancellation_requested(&self) -> bool { // iws-agent expose Stop state to the trusted approval boundary 2026-12-03-12-18
        *self.cancelled.borrow() // iws-agent read the turn-local cancellation signal 2026-12-03-12-18
    } // iws-agent finish the cancellation query 2026-12-03-12-18
    pub fn state(&self) -> WorkflowState {
        *self.state.borrow()
    }
    pub(crate) fn set_state(&self, state: WorkflowState) {
        self.state.send_replace(state);
    }
    pub(crate) fn admit_action(&self) -> Result<(), ObjectFault> {
        let _transition = self
            .lifecycle
            .transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *self.cancelled.borrow() {
            return Err(fault("AGENT_CANCELLED"));
        }
        self.state.send_replace(WorkflowState::ExecutingAction);
        Ok(())
    }
    pub(crate) fn admit_model_request(&self) -> Result<(), ObjectFault> {
        let _transition = self
            .lifecycle
            .transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *self.cancelled.borrow() {
            return Err(fault("AGENT_CANCELLED"));
        }
        self.state.send_replace(WorkflowState::Interpreting);
        Ok(())
    }
    pub(crate) fn enter_invocation(&self) -> Result<TurnAdmissionGuard, ObjectFault> {
        let _transition = self
            .lifecycle
            .transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.lifecycle
            .active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| fault("AGENT_TURN_ALREADY_ACTIVE"))?;
        if self.state().is_terminal() {
            self.cancelled.send_replace(false);
        }
        self.state.send_replace(WorkflowState::Admitted);
        Ok(TurnAdmissionGuard {
            lifecycle: Arc::clone(&self.lifecycle),
            cancelled: self.cancelled.clone(),
            state: self.state.clone(),
            steering: Arc::clone(&self.steering),
        })
    }
    pub(crate) fn fail_if_unsettled(&self) -> bool {
        let state = {
            let _transition = self
                .lifecycle
                .transition
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let current = self.state();
            if current.is_terminal() {
                current
            } else {
                let state = if *self.cancelled.borrow() {
                    WorkflowState::Cancelled
                } else {
                    WorkflowState::Failed
                };
                self.state.send_replace(state);
                state
            }
        };
        self.clear_steering();
        state == WorkflowState::Cancelled
    }
    pub(crate) async fn run_bounded<T, F>(
        &self,
        timeout_ms: u64,
        future: F,
    ) -> Result<T, ObjectFault>
    where
        F: Future<Output = Result<T, ObjectFault>>,
    {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let mut cancelled = self.cancelled.subscribe();
        let mut outcome = tokio::select! {
            biased;
            _ = cancelled.wait_for(|cancelled| *cancelled) => Err(fault("AGENT_CANCELLED")),
            outcome = timeout_at(deadline, future) => outcome.unwrap_or_else(|_| Err(fault("AGENT_TIMEOUT"))),
        };
        {
            let _transition = self
                .lifecycle
                .transition
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if *cancelled.borrow() {
                outcome = Err(fault("AGENT_CANCELLED"));
            }
            let state = match &outcome {
                Ok(_) => {
                    let state = self.state();
                    if state.is_terminal() {
                        state
                    } else {
                        WorkflowState::Completed
                    }
                }
                Err(error) if error.code == "AGENT_CANCELLED" => WorkflowState::Cancelled,
                Err(_) => WorkflowState::Failed,
            };
            self.state.send_replace(state);
        }
        self.clear_steering();
        outcome
    }
    fn clear_steering(&self) {
        self.steering
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
    fn complete_if_no_pending_steering(
        &self,
        validate_final_response: impl FnOnce() -> Result<(), ObjectFault>,
    ) -> Result<bool, ObjectFault> {
        {
            let steering = self
                .steering
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let _transition = self
                .lifecycle
                .transition
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if *self.cancelled.borrow() {
                return Err(fault("AGENT_CANCELLED"));
            }
            if !steering.is_empty() {
                return Ok(false);
            }
        }

        let validation = validate_final_response();
        let steering = self
            .steering
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _transition = self
            .lifecycle
            .transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *self.cancelled.borrow() {
            return Err(fault("AGENT_CANCELLED"));
        }
        if !steering.is_empty() {
            return Ok(false);
        }
        if let Err(error) = validation {
            self.state.send_replace(WorkflowState::Failed);
            return Err(error);
        }
        self.state.send_replace(WorkflowState::Completed);
        Ok(true)
    }
    pub async fn steer(&self, text: String) -> Result<(), ObjectFault> {
        let mut queue = self
            .steering
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _transition = self
            .lifecycle
            .transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !self.lifecycle.active.load(Ordering::Acquire) || self.state().is_terminal() {
            return Err(fault("AGENT_STEERING_NOT_ACTIVE"));
        }
        if *self.cancelled.borrow() {
            return Err(fault("AGENT_CANCELLED"));
        }
        if text.len() > 8192 || text.trim().is_empty() || queue.len() >= 16 {
            return Err(fault("AGENT_STEERING_LIMIT"));
        }
        queue.push_back(text);
        Ok(())
    }
}

pub enum StopDecision {
    Complete,
    Continue(String),
}

#[async_trait]
pub trait LoopHooks: Send + Sync {
    async fn before_tool(&self, _scope: &str, _call: &ToolCall) -> Result<(), ObjectFault> {
        Ok(())
    }
    async fn stop(
        &self,
        _scope: &str,
        _response: &ModelResponse,
    ) -> Result<StopDecision, ObjectFault> {
        Ok(StopDecision::Complete)
    }
}

struct DefaultHooks;
#[async_trait]
impl LoopHooks for DefaultHooks {}

pub struct AgentRuntime {
    pub kind: AgentKind,
    pub mode: AgentMode,
    policy: FamilyLoopPolicy,
    instructions: Option<String>,
    tools: Arc<dyn ToolProvider>,
    hooks: Arc<dyn LoopHooks>,
    audit: Option<Arc<dyn AuditStore>>,
}

pub(crate) fn validate_child_task_budget( // iws-agent validate supported child-task execution 2026-12-03-16-55
    manifest: &AgentManifest, // iws-agent inspect the declared child-task budget 2026-12-03-16-55
) -> Result<(), AgentConfigurationError> { // iws-agent return explicit construction compatibility 2026-12-03-16-55
    if manifest.execution_budget.max_child_tasks != 0 { // iws-agent reject budgets this runtime cannot enforce 2026-12-03-16-55
        return Err(AgentConfigurationError( // iws-agent fail construction without implying child-task support 2026-12-03-16-55
            "positive max_child_tasks is unsupported by this Agent runtime".to_owned(), // iws-agent report the precise unsupported capability 2026-12-03-16-55
        )); // iws-agent finish explicit child-budget rejection 2026-12-03-16-55
    } // iws-agent retain only the implemented zero-child budget 2026-12-03-16-55
    Ok(()) // iws-agent accept currently supported Agent budgets 2026-12-03-16-55
} // iws-agent finish child-budget compatibility validation 2026-12-03-16-55

impl AgentRuntime {
    pub(crate) fn begin_tool_turn(
        &self,
        session: &str,
    ) -> Result<Option<iws_agent_tools::ToolTurn>, ObjectFault> {
        catch_unwind_call(|| self.tools.begin_turn(session))
            .map_err(|_| fault("AGENT_TOOL_PROVIDER_PANICKED"))?
            .map_err(|_| fault("AGENT_TOOL_SCOPE_UNAVAILABLE"))
    }

    pub fn new(kind: AgentKind, mode: AgentMode, tools: Arc<dyn ToolProvider>) -> Self {
        let policy = match kind {
            AgentKind::Claude => crate::claude::control_loop::POLICY,
            AgentKind::Codex => crate::codex::control_loop::POLICY,
            AgentKind::Copilot => crate::copilot::control_loop::POLICY,
            AgentKind::Grok => crate::grok::control_loop::POLICY,
        };
        Self::new_with_policy(kind, mode, tools, policy)
    }

    pub(crate) fn new_with_policy(
        kind: AgentKind,
        mode: AgentMode,
        tools: Arc<dyn ToolProvider>,
        policy: FamilyLoopPolicy,
    ) -> Self {
        Self {
            kind,
            mode,
            policy,
            instructions: None,
            tools,
            hooks: Arc::new(DefaultHooks),
            audit: None,
        }
    }
    pub fn with_hooks(mut self, hooks: Arc<dyn LoopHooks>) -> Self {
        self.hooks = hooks;
        self
    }

    pub fn with_instructions(mut self, instructions: String) -> Self {
        self.instructions = Some(instructions);
        self
    }

    pub fn with_audit_store(mut self, audit: Arc<dyn AuditStore>) -> Self {
        self.audit = Some(audit);
        self
    }

    pub fn validate(&self, manifest: &AgentManifest) -> Result<(), AgentConfigurationError> {
        validate_tool_contract_count(manifest)?;
        manifest
            .validate()
            .map_err(|error| AgentConfigurationError(error.to_string()))?;
        validate_child_task_budget(manifest)?; // iws-agent reject unsupported child-task budgets before descriptor queries 2026-12-03-16-55
        let descriptors = query_tool_descriptors(self.tools.as_ref()).map_err(|error| {
            let message = if error.code == "AGENT_TOOL_DESCRIPTOR_LIMIT" {
                format!(
                    "tool provider descriptor count exceeds the Agent limit of {MAX_TOOL_DESCRIPTOR_COUNT}"
                )
            } else {
                "tool provider panicked while reporting descriptors".to_owned()
            };
            AgentConfigurationError(message)
        })?;
        validate_tool_bindings(descriptors, manifest)
    }

    pub async fn run(
        &self,
        request: ModelRequest,
        manifest: &AgentManifest,
        backend: &dyn ModelBackend,
        scope: &str,
        control: TurnControl,
    ) -> Result<ModelResponse, ObjectFault> {
        let admission = control.enter_invocation()?;
        self.run_admitted(request, manifest, backend, scope, control, None, &admission)
            .await
    }

    pub async fn run_with_context(
        &self,
        request: ModelRequest,
        manifest: &AgentManifest,
        backend: &dyn ModelBackend,
        scope: &str,
        control: TurnControl,
        context: &InvocationContext,
    ) -> Result<ModelResponse, ObjectFault> {
        let admission = control.enter_invocation()?;
        self.run_admitted(
            request,
            manifest,
            backend,
            scope,
            control,
            Some(context),
            &admission,
        )
        .await
    }

    pub(crate) async fn run_admitted(
        &self,
        request: ModelRequest,
        manifest: &AgentManifest,
        backend: &dyn ModelBackend,
        scope: &str,
        control: TurnControl,
        audit_context: Option<&InvocationContext>,
        _admission: &TurnAdmissionGuard,
    ) -> Result<ModelResponse, ObjectFault> {
        if validate_tool_contract_count(manifest).is_err() || manifest.validate().is_err() {
            let code = if control.fail_if_unsettled() {
                "AGENT_CANCELLED"
            } else {
                "AGENT_MANIFEST_INVALID"
            };
            return Err(fault(code));
        }
        if validate_child_task_budget(manifest).is_err() { // iws-agent block direct execution for unsupported child-task budgets 2026-12-03-16-55
            let code = if control.fail_if_unsettled() { // iws-agent preserve accepted cancellation precedence 2026-12-03-16-55
                "AGENT_CANCELLED" // iws-agent report cancellation when it wins admission 2026-12-03-16-55
            } else { // iws-agent otherwise report unsupported runtime capability 2026-12-03-16-55
                "AGENT_CHILD_TASKS_UNSUPPORTED" // iws-agent identify the unsupported child-task path 2026-12-03-16-55
            }; // iws-agent finish terminal child-budget code selection 2026-12-03-16-55
            return Err(fault(code)); // iws-agent settle before model or tool dispatch 2026-12-03-16-55
        } // iws-agent finish direct child-budget admission guard 2026-12-03-16-55
        let pending_audit = Arc::new(Mutex::new(None));
        let outcome = control
            .run_bounded(
                manifest.execution_budget.timeout_ms,
                self.run_inner(
                    request,
                    manifest,
                    backend,
                    scope,
                    &control,
                    audit_context,
                    Arc::clone(&pending_audit),
                ),
            )
            .await;
        let pending_event = {
            pending_audit
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
        };
        if let Some(event) = pending_event {
            let call = ToolCall {
                call_id: event.tool_call_id,
                tool_id: event.tool_id,
                arguments: serde_json::Value::Null,
            };
            tokio::time::timeout(
                Duration::from_secs(1),
                append_tool_audit_event(
                    self.audit.as_deref(),
                    audit_context,
                    &call,
                    AgentToolAuditStatus::OutcomeUnknown,
                    Some("AGENT_TOOL_OUTCOME_UNKNOWN"),
                ),
            )
            .await
            .map_err(|_| fault("AGENT_TOOL_AUDIT_FAILED"))??;
        }
        outcome
    }

    async fn run_inner(
        &self,
        mut request: ModelRequest,
        manifest: &AgentManifest,
        backend: &dyn ModelBackend,
        scope: &str,
        control: &TurnControl,
        audit_context: Option<&InvocationContext>,
        pending_audit: Arc<Mutex<Option<AgentToolAuditEvent>>>,
    ) -> Result<ModelResponse, ObjectFault> {
        validate_request_id(&request.request_id)?;
        validate_model_id(&request.model_id)?;
        validate_scope(scope)?;
        if self.audit.is_some() { // iws-agent require a valid identity context before audited model dispatch 2026-12-05-16-40
            let context = audit_context.ok_or_else(|| fault("AGENT_MODEL_AUDIT_FAILED"))?; // iws-agent reject audited calls without their record identity 2026-12-05-16-40
            validate_audit_context(context, "AGENT_MODEL_AUDIT_FAILED")?; // iws-agent reject malformed audit identities before backend access 2026-12-05-16-40
        } // iws-agent finish audited invocation preflight 2026-12-05-16-40
        let backend_id = catch_unwind_call(|| backend.backend_id())
            .map_err(|_| fault("AGENT_MODEL_BACKEND_PANICKED"))?;
        let backend_identity = catch_unwind_call(|| backend.identity())
            .map_err(|_| fault("AGENT_MODEL_BACKEND_PANICKED"))?;
        validate_model_backend_identity(backend_id, &backend_identity)?;
        let backend_output_limit = catch_unwind_call(|| backend.max_output_tokens())
            .map_err(|_| fault("AGENT_MODEL_BACKEND_PANICKED"))?;
        request.max_output_tokens = request
            .max_output_tokens
            .min(backend_output_limit.unwrap_or(u32::MAX));
        if request.max_output_tokens == 0 {
            return Err(fault("AGENT_OUTPUT_BUDGET_INVALID"));
        }
        let response_schema_bytes = request
            .response_schema
            .as_ref()
            .map(|schema| {
                encode_bounded_value_json(
                    schema,
                    MAX_MODEL_TOOL_DEFINITION_BYTES,
                    "AGENT_MODEL_CONTEXT_LIMIT",
                )
                .map(|encoded| encoded.len() as u64)
            })
            .transpose()?
            .unwrap_or_default();
        validate_structured_response_schema(request.response_schema.as_ref())?;
        let backend_capabilities = catch_unwind_call(|| backend.capabilities())
            .map_err(|_| fault("AGENT_MODEL_BACKEND_PANICKED"))?;
        if request.response_schema.is_some() && !backend_capabilities.structured_output {
            return Err(fault("LLM_INVALID_REQUEST"));
        }
        let descriptors = query_tool_descriptors(self.tools.as_ref())?;
        validate_tool_bindings(descriptors, manifest)
            .map_err(|_| fault("AGENT_TOOL_BINDING_INVALID"))?;
        if request.messages.len() > crate::MAX_INITIAL_PROMPT_SEGMENTS {
            return Err(fault("AGENT_INPUT_MESSAGE_COUNT_LIMIT"));
        }
        if request
            .messages
            .iter()
            .any(|segment| segment.text.len() > crate::MAX_PROMPT_MESSAGE_BYTES)
        {
            return Err(fault("AGENT_INPUT_MESSAGE_LIMIT"));
        }
        if request.messages.iter().any(|segment| {
            !manifest_declares_untrusted_input(&manifest.prompt_contract.untrusted_inputs, segment)
        }) {
            return Err(fault("AGENT_PROMPT_TRUST_CONTRACT_MISMATCH"));
        }
        let supports_tool_calls = backend_capabilities.tool_calls;
        let observer = TURN_OBSERVER.try_with(Arc::clone).ok();
        let instruction_source = self
            .instructions
            .as_deref()
            .unwrap_or(self.policy.instructions);
        if instruction_source.len() > crate::MAX_PROMPT_MESSAGE_BYTES {
            return Err(fault("AGENT_INPUT_MESSAGE_LIMIT"));
        }
        let mut instructions = instruction_source.to_owned();
        if supports_tool_calls && observer.is_some() {
            instructions.push_str("\n\nFor tool permissions, submit the available tool call. The browser shows any required Guardrail approval. Do not ask for chat approval or claim that a chat reply grants access to an unavailable tool.");
        }
        if instructions.len() > crate::MAX_PROMPT_MESSAGE_BYTES {
            return Err(fault("AGENT_INPUT_MESSAGE_LIMIT"));
        }
        request.messages.insert(
            0,
            PromptSegment {
                source: PromptSource::TrustedInstructions,
                text: instructions,
            },
        );
        let _prompt_context_bytes = serialized_prompt_bytes(&request.messages)?;
        let prompt_input_bound = prompt_input_budget_bound(&request.messages)?;
        let completion_tool_required = self.policy.require_completion_after_tool_use
            && supports_tool_calls
            && query_tool_descriptors(self.tools.as_ref())?
                .iter()
                .any(|descriptor| {
                    descriptor.tool_id == "task_complete"
                        && self.mode.permits(descriptor)
                        && manifest
                            .tool_contracts
                            .iter()
                            .any(|contract| contract.tool_id == descriptor.tool_id)
                });
        let mut conversation = Vec::new();
        let mut repeats = HashMap::<String, usize>::new();
        let mut call_ids = HashSet::new();
        let mut actions = 0_u32;
        let mut stop_blocks = 0;
        let mut completed = false;
        let mut used_tools = false;
        let mut usage = TokenUsage {
            input_tokens: 0,
            output_tokens: 0,
        };
        let token_budget = total_token_budget(manifest);
        let action_limit = match observer.as_ref() {
            Some(observer) => invoke_observer(|| observer.max_tool_calls())?
                .unwrap_or(manifest.execution_budget.max_steps),
            None => manifest.execution_budget.max_steps,
        };
        let round_limit = match observer.as_ref() {
            Some(observer) => invoke_observer(|| observer.max_model_rounds())?
                .map_or(manifest.execution_budget.max_steps, |rounds| {
                    rounds.min(manifest.execution_budget.max_steps)
                }),
            None => manifest.execution_budget.max_steps,
        };
        for step in 0..round_limit {
            //DeepSeek-V4-flash
            if step > 0 {
                let mut steering = control
                    .steering
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if !steering.is_empty()
                    && !manifest
                        .prompt_contract
                        .untrusted_inputs
                        .contains(&UntrustedInputKind::UserContent)
                {
                    return Err(fault("AGENT_PROMPT_TRUST_CONTRACT_MISMATCH"));
                }
                if !steering.is_empty() {
                    completed = false;
                }
                for content in steering.drain(..) {
                    conversation.push(TurnMessage::User { content });
                }
            }
            let descriptors = query_tool_descriptors(self.tools.as_ref())?;
            validate_tool_bindings(descriptors, manifest)
                .map_err(|_| fault("AGENT_TOOL_BINDING_INVALID"))?;
            let (allowed, tool_definition_bytes) =
                collect_model_tool_definitions(descriptors, |descriptor| {
                    if !supports_tool_calls
                        || !self.mode.permits(descriptor)
                        || !manifest
                            .tool_contracts
                            .iter()
                            .any(|contract| contract.tool_id == descriptor.tool_id)
                    {
                        return Ok(false);
                    }
                    query_tool_enabled(self.tools.as_ref(), &descriptor.tool_id)
                })?;
            let tools: Vec<_> = allowed
                .iter()
                .map(|descriptor| ModelTool {
                    name: descriptor.tool_id.clone(),
                    description: descriptor.description.clone(),
                    parameters: descriptor.request_schema.clone(),
                })
                .collect();
            let remaining =
                token_budget.saturating_sub(usage.input_tokens.saturating_add(usage.output_tokens));
            let conversation_bytes = encode_bounded_json(
                &conversation,
                MAX_MODEL_CONTEXT_BYTES,
                "AGENT_MODEL_CONTEXT_LIMIT",
            )?
            .len() as u64;
            let prompt_bound = prompt_input_bound
                .saturating_add(conversation_bytes)
                .saturating_add(tool_definition_bytes)
                .saturating_add(response_schema_bytes);
            if remaining <= prompt_bound {
                return Err(fault("AGENT_TOKEN_BUDGET"));
            }
            let mut sampling = request.clone();
            sampling.request_id = bounded_round_request_id(&request.request_id, step);
            sampling.max_output_tokens = sampling
                .max_output_tokens
                .min((remaining - prompt_bound).min(u32::MAX as u64) as u32);
            control.admit_model_request()?;
            if let Some(observer) = &observer {
                invoke_observer(|| observer.model_round(step + 1))?;
            }
            let backend_result = match catch_unwind_future(|| {
                backend.complete_turn(ModelTurn {
                    request: sampling.clone(),
                    tools: tools.clone(),
                    conversation: conversation.clone(),
                })
            })
            .await
            {
                Ok(result) => {
                    result.map_err(|error| format!("LLM_{}", crate::llm_fault_code(&error)))
                }
                Err(_) => Err("AGENT_MODEL_BACKEND_PANICKED".to_owned()),
            };
            let turn = match backend_result {
                Ok(turn) => turn,
                Err(detail_code) => {
                    append_model_round_audit_event(
                        self.audit.as_deref(),
                        audit_context,
                        ModelRoundAudit {
                            backend_id,
                            backend_identity: &backend_identity,
                            model_id: &sampling.model_id,
                            model_request_id: &sampling.request_id,
                            model_round: step + 1,
                            reported_usage: None,
                            charged_usage: None,
                            cumulative_usage: Some(&usage),
                            usage_provenance: AgentModelUsageProvenance::Unavailable,
                            outcome: AgentModelRoundOutcome::ProviderFailed,
                            detail_code: Some(&detail_code),
                        },
                    )
                    .await?;
                    return Err(fault(&detail_code));
                }
            };
            if turn.response.request_id != sampling.request_id {
                append_model_round_audit_event(
                    self.audit.as_deref(),
                    audit_context,
                    ModelRoundAudit {
                        backend_id,
                        backend_identity: &backend_identity,
                        model_id: &sampling.model_id,
                        model_request_id: &sampling.request_id,
                        model_round: step + 1,
                        reported_usage: None,
                        charged_usage: None,
                        cumulative_usage: Some(&usage),
                        usage_provenance: AgentModelUsageProvenance::Unavailable,
                        outcome: AgentModelRoundOutcome::ResponseRejected,
                        detail_code: Some("AGENT_RESPONSE_IDENTITY"),
                    },
                )
                .await?;
                return Err(fault("AGENT_RESPONSE_IDENTITY"));
            }
            let reported_usage = turn.response.usage.clone();
            let usage_provenance = if reported_usage.is_some() {
                AgentModelUsageProvenance::ProviderReported
            } else {
                AgentModelUsageProvenance::ConservativeFallback
            };
            let charged = reported_usage
                .clone()
                .unwrap_or_else(|| fallback_token_usage(prompt_bound, sampling.max_output_tokens));
            let next_usage = usage
                .input_tokens
                .checked_add(charged.input_tokens)
                .and_then(|input_tokens| {
                    usage
                        .output_tokens
                        .checked_add(charged.output_tokens)
                        .map(|output_tokens| TokenUsage {
                            input_tokens,
                            output_tokens,
                        })
                });
            let budget_exceeded = validate_output_token_usage(&charged, sampling.max_output_tokens)
                .is_err()
                || next_usage
                    .as_ref()
                    .and_then(total_tokens)
                    .is_none_or(|tokens| tokens > token_budget);
            let continuation_error = if !budget_exceeded
                && turn.response.content.len() <= crate::MAX_MODEL_RESPONSE_BYTES
                && (supports_tool_calls || turn.tool_calls.is_empty())
                && matches!(turn.response.finish_reason, FinishReason::Stop)
            {
                validate_model_continuation(&turn.continuation).err()
            } else {
                None
            };
            let response_detail_code =
                if turn.response.content.len() > crate::MAX_MODEL_RESPONSE_BYTES {
                    Some("AGENT_RESPONSE_LIMIT")
                } else if !supports_tool_calls && !turn.tool_calls.is_empty() {
                    Some("AGENT_UNSUPPORTED_BACKEND_TOOL_CALL")
                } else {
                    match turn.response.finish_reason {
                        FinishReason::Length => Some("LLM_OUTPUT_TRUNCATED"),
                        FinishReason::Refusal => Some("LLM_OUTPUT_REFUSED"),
                        FinishReason::Stop => continuation_error
                            .as_ref()
                            .map(|error| error.code.as_str())
                            .or_else(|| {
                                (turn.tool_calls.len() > MAX_TOOL_CALLS_PER_RESPONSE)
                                    .then_some("AGENT_TOOL_BATCH_LIMIT")
                            }),
                    }
                };
            let next_actions =
                reserve_tool_action_batch(actions, turn.tool_calls.len(), action_limit);
            let tool_call_error = if !budget_exceeded
                && response_detail_code.is_none()
                && !turn.tool_calls.is_empty()
                && turn.tool_calls.len() <= MAX_TOOL_CALLS_PER_RESPONSE
                && next_actions.is_ok()
            {
                validate_tool_call_batch(
                    &turn.tool_calls,
                    &allowed,
                    &mut call_ids,
                    &mut repeats,
                    self.policy.repetition_limit,
                )
                .err()
            } else {
                None
            };
            let response_detail_code = response_detail_code
                .or_else(|| tool_call_error.as_ref().map(|error| error.code.as_str()));
            let action_budget_error = next_actions.as_ref().err().map(|error| error.code.as_str());
            let observation_step_budget_error = (!turn.tool_calls.is_empty()
                && step + 1 == round_limit)
                .then_some("AGENT_STEP_BUDGET");
            let budget_rejection_code = action_budget_error.or(observation_step_budget_error);
            let outcome = if budget_exceeded {
                AgentModelRoundOutcome::BudgetRejected
            } else if response_detail_code.is_some() {
                AgentModelRoundOutcome::ResponseRejected
            } else if budget_rejection_code.is_some() {
                AgentModelRoundOutcome::BudgetRejected
            } else {
                AgentModelRoundOutcome::ResponseReceived
            };
            let detail_code = if budget_exceeded {
                Some("AGENT_TOKEN_BUDGET")
            } else {
                response_detail_code.or(budget_rejection_code)
            };
            append_model_round_audit_event(
                self.audit.as_deref(),
                audit_context,
                ModelRoundAudit {
                    backend_id,
                    backend_identity: &backend_identity,
                    model_id: &sampling.model_id,
                    model_request_id: &sampling.request_id,
                    model_round: step + 1,
                    reported_usage: reported_usage.as_ref(),
                    charged_usage: Some(&charged),
                    cumulative_usage: next_usage.as_ref(),
                    usage_provenance,
                    outcome,
                    detail_code,
                },
            )
            .await?;
            if budget_exceeded {
                return Err(fault("AGENT_TOKEN_BUDGET"));
            }
            if turn.response.content.len() > crate::MAX_MODEL_RESPONSE_BYTES {
                return Err(fault("AGENT_RESPONSE_LIMIT"));
            }
            if !supports_tool_calls && !turn.tool_calls.is_empty() {
                return Err(fault("AGENT_UNSUPPORTED_BACKEND_TOOL_CALL"));
            }
            let next_usage = next_usage.ok_or_else(|| fault("AGENT_TOKEN_BUDGET"))?;
            usage = next_usage;
            match turn.response.finish_reason {
                FinishReason::Length => return Err(fault("LLM_OUTPUT_TRUNCATED")),
                FinishReason::Refusal => return Err(fault("LLM_OUTPUT_REFUSED")),
                FinishReason::Stop => {}
            }
            if let Some(error) = continuation_error {
                return Err(error);
            }
            if turn.tool_calls.is_empty() {
                let ready = match catch_unwind_future(|| self.tools.completion_ready(scope)).await {
                    Ok(ready) => ready,
                    Err(_) => return Err(fault("AGENT_TOOL_PROVIDER_PANICKED")),
                };
                let completion_tool_available =
                    tools.iter().any(|tool| tool.name == "task_complete");
                let must_complete = completion_tool_required && used_tools && !completed;
                if must_complete && !completion_tool_available {
                    return Err(fault("AGENT_REQUIRED_TOOL_UNAVAILABLE"));
                }
                let decision = if !ready || must_complete {
                    StopDecision::Continue("Finish or explicitly escalate outstanding work; task_complete requires verification evidence.".to_owned())
                } else {
                    match catch_unwind_future(|| self.hooks.stop(scope, &turn.response)).await {
                        Ok(result) => result?,
                        Err(_) => return Err(fault("AGENT_LOOP_HOOK_PANICKED")),
                    }
                };
                match decision {
                    StopDecision::Complete => {
                        let mut final_validation_error = None;
                        let completion = control.complete_if_no_pending_steering(|| {
                            let validation = validate_structured_response(
                                request.response_schema.as_ref(),
                                &turn.response.content,
                            )
                            .and_then(|()| {
                                crate::executor_guardrail::validate_final_response_content(
                                    &turn.response.content,
                                )
                            });
                            if let Err(error) = &validation {
                                final_validation_error = Some(error.code.clone());
                            }
                            validation
                        });
                        if let Err(error) = &completion {
                            if final_validation_error.as_deref() == Some(error.code.as_str()) {
                                // Preserve the append-only receipt without charging usage twice.
                                append_model_round_audit_event(
                                    self.audit.as_deref(),
                                    audit_context,
                                    ModelRoundAudit {
                                        backend_id,
                                        backend_identity: &backend_identity,
                                        model_id: &sampling.model_id,
                                        model_request_id: &sampling.request_id,
                                        model_round: step + 1,
                                        reported_usage: None,
                                        charged_usage: None,
                                        cumulative_usage: Some(&usage),
                                        usage_provenance: AgentModelUsageProvenance::Unavailable,
                                        outcome: AgentModelRoundOutcome::ResponseRejected,
                                        detail_code: Some(&error.code),
                                    },
                                )
                                .await?;
                            }
                        }
                        if !completion? {
                            if step + 1 == round_limit {
                                if control.fail_if_unsettled() {
                                    return Err(fault("AGENT_CANCELLED"));
                                }
                                append_model_round_audit_event(
                                    self.audit.as_deref(),
                                    audit_context,
                                    step_budget_rejection_audit(
                                        backend_id,
                                        &backend_identity,
                                        &sampling,
                                        step + 1,
                                        &usage,
                                    ),
                                )
                                .await?;
                                return Err(fault("AGENT_STEP_BUDGET"));
                            }
                            conversation.push(TurnMessage::Assistant {
                                content: turn.response.content,
                                tool_calls: Vec::new(),
                                continuation: turn.continuation,
                            });
                            continue;
                        }
                        let mut response = turn.response;
                        response.usage = Some(usage);
                        return Ok(response);
                    }
                    StopDecision::Continue(content) => {
                        stop_blocks += 1;
                        if stop_blocks > self.policy.max_stop_blocks || content.len() > 8192 {
                            return Err(fault("AGENT_STOP_GATE_LIMIT"));
                        }
                        if !manifest
                            .prompt_contract
                            .untrusted_inputs
                            .contains(&UntrustedInputKind::UserContent)
                        {
                            return Err(fault("AGENT_PROMPT_TRUST_CONTRACT_MISMATCH"));
                        }
                        if step + 1 == round_limit {
                            if control.fail_if_unsettled() {
                                return Err(fault("AGENT_CANCELLED"));
                            }
                            append_model_round_audit_event(
                                self.audit.as_deref(),
                                audit_context,
                                step_budget_rejection_audit(
                                    backend_id,
                                    &backend_identity,
                                    &sampling,
                                    step + 1,
                                    &usage,
                                ),
                            )
                            .await?;
                            return Err(fault("AGENT_STEP_BUDGET"));
                        }
                        conversation.push(TurnMessage::Assistant {
                            content: turn.response.content,
                            tool_calls: Vec::new(),
                            continuation: turn.continuation,
                        });
                        conversation.push(TurnMessage::User { content });
                        continue;
                    }
                }
            }
            if turn.tool_calls.len() > MAX_TOOL_CALLS_PER_RESPONSE {
                for call in turn.tool_calls.iter().take(MAX_TOOL_CALLS_PER_RESPONSE) {
                    append_tool_audit_event(
                        self.audit.as_deref(),
                        audit_context,
                        call,
                        AgentToolAuditStatus::Rejected,
                        Some("AGENT_TOOL_BATCH_LIMIT"),
                    )
                    .await?;
                }
                return Err(fault("AGENT_TOOL_BATCH_LIMIT"));
            }
            let next_actions = match next_actions {
                Ok(next_actions) => next_actions,
                Err(error) => {
                    for call in &turn.tool_calls {
                        append_tool_audit_event(
                            self.audit.as_deref(),
                            audit_context,
                            call,
                            AgentToolAuditStatus::Rejected,
                            Some(&error.code),
                        )
                        .await?;
                    }
                    return Err(error);
                }
            };
            if let Some(error) = tool_call_error {
                let status = if error.code == "AGENT_TOOL_NOT_AUTHORIZED" {
                    AgentToolAuditStatus::AuthorizationDenied
                } else {
                    AgentToolAuditStatus::Rejected
                };
                for call in &turn.tool_calls {
                    append_tool_audit_event(
                        self.audit.as_deref(),
                        audit_context,
                        call,
                        status,
                        Some(&error.code),
                    )
                    .await?;
                }
                return Err(error);
            }
            if step + 1 == round_limit {
                //DeepSeek-V4-flash
                for call in &turn.tool_calls {
                    append_tool_audit_event(
                        self.audit.as_deref(),
                        audit_context,
                        call,
                        AgentToolAuditStatus::Rejected,
                        Some("AGENT_STEP_BUDGET"),
                    )
                    .await?;
                }
                return Err(fault("AGENT_STEP_BUDGET")); //DeepSeek-V4-flash
            } //DeepSeek-V4-flash
            actions = next_actions;
            if let Some(observer) = &observer {
                if let Err(error) =
                    invoke_observer(|| observer.model_note(step + 1, &turn.response.content))
                {
                    for call in &turn.tool_calls {
                        append_tool_audit_event(
                            self.audit.as_deref(),
                            audit_context,
                            call,
                            AgentToolAuditStatus::Rejected,
                            Some(&error.code),
                        )
                        .await?;
                    }
                    return Err(error);
                }
            }
            conversation.push(TurnMessage::Assistant {
                content: turn.response.content,
                tool_calls: turn.tool_calls.clone(),
                continuation: turn.continuation,
            });
            let routing = ToolRouting {
                scope,
                mode: self.mode, // iws-agent keep mode inside trusted tool routing state 2026-12-02-15-02
                tools: self.tools.as_ref(),
                hooks: self.hooks.as_ref(),
                control,
                observer: observer.as_deref(),
                audit: self.audit.as_deref(),
                audit_context,
                pending_audit: pending_audit.as_ref(),
                allowed: &allowed,
            };
            for call in turn.tool_calls {
                let is_completion_tool = call.tool_id == "task_complete";
                let call_id = call.call_id.clone();
                let (result, content, is_error) = match routing.invoke(call).await { // iws-agent preserve the turn on tool denial 2026-12-02-00-03
                    Ok(outcome) => outcome, // iws-agent preserve normal tool results 2026-12-02-00-03
                    Err(error) if matches!(error.code.as_str(), "AGENT_TOOL_NOT_AUTHORIZED" | "AGENT_PLAN_ONLY") => { // iws-agent report operator and read-only mode denials as tool results 2026-12-02-00-44
                        control.set_state(WorkflowState::Observing); // iws-agent observe a blocked tool without dispatch 2026-12-02-00-03
                        conversation.push(TurnMessage::ToolResult { // iws-agent return the denial to the model 2026-12-02-00-03
                            call_id, // iws-agent correlate the denial to its proposal 2026-12-02-00-03
                            content: serde_json::json!({"error": error.code}).to_string(), // iws-agent encode only the bounded denial code 2026-12-02-00-03
                            is_error: true, // iws-agent mark the tool call unsuccessful 2026-12-02-00-03
                        }); // iws-agent complete the denied call result 2026-12-02-00-03
                        continue; // iws-agent leave completion evidence unchanged and route remaining calls 2026-12-02-00-03
                    } // iws-agent limit recovery to the denied call 2026-12-02-00-03
                    Err(error) => return Err(error), // iws-agent preserve terminal handling for other faults 2026-12-02-00-03
                }; // iws-agent resume normal observation for dispatched tools 2026-12-02-00-03
                completed = false;
                used_tools = true;
                if result["requires_input"] == true {
                    control.state.send_replace(WorkflowState::Escalated);
                    return Ok(ModelResponse {
                        request_id: request.request_id,
                        content: format!(
                            "Human input required: {}",
                            result["question"].as_str().unwrap_or("approval")
                        ),
                        finish_reason: FinishReason::Stop,
                        usage: Some(usage),
                    });
                }
                if is_completion_tool && result["completed"] == true && !is_error {
                    completed = true;
                }
                control.state.send_replace(WorkflowState::Observing);
                conversation.push(TurnMessage::ToolResult {
                    call_id,
                    content,
                    is_error,
                });
            }
        }
        Err(fault("AGENT_STEP_BUDGET"))
    }
}

#[cfg(test)]
#[path = "control_loop_tests.rs"]
mod tests;
