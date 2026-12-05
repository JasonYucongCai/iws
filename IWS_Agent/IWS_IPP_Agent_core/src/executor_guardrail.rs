use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io::{self, Write};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use iws_agent_tools::{ // iws-agent reuse the shared bounded schema validator 2026-12-04-04-59
    bounded_tool_schema_size, // iws-agent check schema size before allocating encoded copies 2026-12-04-04-59
    is_valid_tool_resource_segment, // iws-agent keep Agent metadata representable in IPP grant paths 2026-12-04-19-18
    ModelToolDefinitionRef, // iws-agent share the measured model tool shape with MCP preflight 2026-12-04-10-55
    ReplayPolicy, // iws-agent preserve the Agent tool replay contract 2026-12-04-04-59
    ToolDescriptor, // iws-agent preserve the shared descriptor contract 2026-12-04-04-59
    ToolProvider, // iws-agent preserve the shared provider contract 2026-12-04-04-59
    ToolSchemaBoundError, // iws-agent map common schema bounds to Agent diagnostics 2026-12-04-04-59
}; // iws-agent finish shared bounded-schema imports 2026-12-04-04-59
pub(crate) use iws_agent_tools::{ // iws-agent retain existing internal limit access paths 2026-12-04-04-59
    MAX_TOOL_DESCRIPTOR_COUNT, // iws-agent centralize Agent and provider catalog count 2026-12-04-04-59
    MAX_TOOL_ID_BYTES, // iws-agent share the validated Agent tool-ID byte limit 2026-12-04-13-08
    MAX_TOOL_RESULT_BYTES, // iws-agent use the shared tool-result ceiling 2026-12-04-12-07
    MAX_TOOL_RESOURCE_SEGMENT_BYTES, // iws-agent report the shared IPP grant component limit 2026-12-04-19-18
    MAX_TOOL_SCHEMA_BYTES, // iws-agent centralize the per-schema byte ceiling 2026-12-04-04-59
    MAX_TOOL_SCHEMA_CATALOG_BYTES, // iws-agent centralize the aggregate catalog ceiling 2026-12-04-04-59
    MAX_TOOL_SCHEMA_DEPTH, // iws-agent centralize nested schema depth validation 2026-12-04-04-59
}; // iws-agent finish shared limit re-exports 2026-12-04-04-59
use iws_agentic::manifest::{AgentManifest, UntrustedInputKind};
use iws_agentic::prompt::{PromptSegment, PromptSource};
use iws_agentic::workflow::WorkflowState;
use iws_ipp::validation::{parse_json_strict, validate_payload};
use iws_ipp_runtime::ports::{
    AgentModelRoundAuditEvent, AgentModelRoundOutcome, AgentModelTokenUsage,
    AgentModelUsageProvenance, AgentToolAuditEvent, AgentToolAuditStatus, AuditStore, ObjectFault,
};
use iws_ipp_runtime::records::InvocationContext;
use iws_llm::turns::ToolCall;
use iws_llm::{ModelBackendIdentity, TokenUsage};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    AgentConfigurationError,
    control_loop::{LoopHooks, TurnControl},
};

pub(crate) const MAX_TOOL_ARGUMENT_BYTES: usize = 65_536;
pub(crate) const MAX_TOOL_CALL_ID_BYTES: usize = 1_024;
pub(crate) const MAX_AGENT_IDENTIFIER_BYTES: usize = 1_024;
pub(crate) const MAX_AGENT_JSON_DEPTH: usize = MAX_TOOL_SCHEMA_DEPTH; // iws-agent keep Agent JSON and shared schema nesting bounds aligned 2026-12-04-04-59
pub(crate) const MAX_MODEL_CONTINUATION_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_MODEL_TOOL_DEFINITION_BYTES: usize = iws_agent_tools::MAX_MODEL_TOOL_DEFINITION_BYTES; // iws-agent use the shared model-facing definition limit 2026-12-04-10-55
pub(crate) const MAX_MODEL_CONTEXT_BYTES: usize = 8 * 1024 * 1024;
// Reserve an allowance for provider message framing not represented by text bytes.
const PROMPT_MESSAGE_OVERHEAD_TOKENS: u64 = 4;

#[derive(Debug)]
pub(crate) struct UnwindCaught;

fn discard_panic_payload(payload: Box<dyn Any + Send>) {
    if let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(payload))) {
        // Avoid recursively invoking another potentially panicking payload destructor.
        std::mem::forget(payload);
    }
}

pub(crate) fn catch_unwind_call<T>(call: impl FnOnce() -> T) -> Result<T, UnwindCaught> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(call)) {
        Ok(value) => Ok(value),
        Err(payload) => {
            discard_panic_payload(payload);
            Err(UnwindCaught)
        }
    }
}

struct FutureDropGuard<F> {
    future: Option<Pin<Box<F>>>,
}

impl<F> FutureDropGuard<F> {
    fn new(future: F) -> Self {
        Self {
            future: Some(Box::pin(future)),
        }
    }

    fn poll(&mut self, context: &mut Context<'_>) -> Result<Poll<F::Output>, UnwindCaught>
    where
        F: Future,
    {
        let Some(future) = self.future.as_mut() else {
            return Err(UnwindCaught);
        };
        catch_unwind_call(|| future.as_mut().poll(context))
    }

    fn drop_future(&mut self) -> Result<(), UnwindCaught> {
        if let Some(future) = self.future.take() {
            catch_unwind_call(|| drop(future))?;
        }
        Ok(())
    }
}

impl<F> Drop for FutureDropGuard<F> {
    fn drop(&mut self) {
        let _ = self.drop_future();
    }
}

pub(crate) async fn catch_unwind_future<C, F>(call: C) -> Result<F::Output, UnwindCaught>
where
    C: FnOnce() -> F,
    F: Future,
{
    let mut future = FutureDropGuard::new(catch_unwind_call(call)?);
    std::future::poll_fn(|context| match future.poll(context) {
        Ok(Poll::Ready(output)) => match future.drop_future() {
            Ok(()) => Poll::Ready(Ok(output)),
            Err(error) => Poll::Ready(Err(error)),
        },
        Ok(Poll::Pending) => Poll::Pending,
        Err(error) => {
            let _ = future.drop_future();
            Poll::Ready(Err(error))
        }
    })
    .await
}

pub(crate) fn validate_tool_contract_count(
    manifest: &AgentManifest,
) -> Result<(), AgentConfigurationError> {
    if manifest.tool_contracts.len() > MAX_TOOL_DESCRIPTOR_COUNT {
        return Err(AgentConfigurationError(format!(
            "tool contract count exceeds the Agent limit of {MAX_TOOL_DESCRIPTOR_COUNT}"
        )));
    }
    Ok(())
}

pub(crate) fn query_tool_descriptors<'a>(
    tools: &'a dyn ToolProvider,
) -> Result<&'a [ToolDescriptor], ObjectFault> {
    let descriptors = catch_unwind_call(|| tools.descriptors())
        .map_err(|_| fault("AGENT_TOOL_PROVIDER_PANICKED"))?;
    if descriptors.len() > MAX_TOOL_DESCRIPTOR_COUNT {
        return Err(fault("AGENT_TOOL_DESCRIPTOR_LIMIT"));
    }
    Ok(descriptors)
}

pub(crate) fn query_tool_enabled(
    tools: &dyn ToolProvider,
    tool_id: &str,
) -> Result<bool, ObjectFault> {
    catch_unwind_call(|| tools.is_enabled(tool_id))
        .map_err(|_| fault("AGENT_TOOL_PROVIDER_PANICKED"))
}

fn validate_tool_descriptor_snapshot(
    tools: &dyn ToolProvider,
    expected: &ToolDescriptor,
) -> Result<(), ObjectFault> {
    let descriptors = query_tool_descriptors(tools)?;
    let mut matching = descriptors
        .iter()
        .filter(|descriptor| descriptor.tool_id == expected.tool_id);
    let Some(current) = matching.next() else {
        return Err(fault("AGENT_TOOL_BINDING_INVALID"));
    };
    if matching.next().is_some()
        || validate_json_value_structure(
            &current.request_schema,
            MAX_TOOL_SCHEMA_BYTES,
            "AGENT_TOOL_BINDING_INVALID",
        )
        .is_err()
        || validate_json_value_structure(
            &current.result_schema,
            MAX_TOOL_SCHEMA_BYTES,
            "AGENT_TOOL_BINDING_INVALID",
        )
        .is_err()
        || current != expected
    {
        return Err(fault("AGENT_TOOL_BINDING_INVALID"));
    }
    Ok(())
}

pub(crate) fn validate_model_backend_identity(
    backend_id: &str,
    identity: &ModelBackendIdentity,
) -> Result<(), ObjectFault> {
    let valid_identifier = |value: &str| { // iws-agent reuse the bounded control-free audit ID rule 2026-12-05-15-37
        is_valid_agent_identifier_value(value, MAX_AGENT_IDENTIFIER_BYTES) // iws-agent preserve blank and UTF-8 byte checks 2026-12-05-15-37
    }; // iws-agent finish strict backend audit identifier validation 2026-12-05-15-37
    if !valid_identifier(backend_id)
        || identity
            .provider_id
            .as_deref()
            .is_some_and(|value| !valid_identifier(value))
        || identity
            .model_revision
            .as_deref()
            .is_some_and(|value| !valid_identifier(value))
        || identity
            .api_contract_id
            .as_deref()
            .is_some_and(|value| !valid_identifier(value))
        || identity
            .api_version
            .as_deref()
            .is_some_and(|value| !valid_identifier(value))
    {
        Err(fault("AGENT_MODEL_BACKEND_IDENTITY_INVALID"))
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    Ask,
    Edit,
    #[default]
    Agent,
    Plan,
}

impl AgentMode {
    pub fn as_str(self) -> &'static str { // iws-agent expose the canonical mode label for trusted System grant scopes 2026-12-02-16-34
        match self { // iws-agent map the fixed mode enum without model input 2026-12-02-15-02
            Self::Ask => "ask", // iws-agent bind Ask-mode effects 2026-12-02-15-02
            Self::Edit => "edit", // iws-agent bind Edit-mode effects 2026-12-02-15-02
            Self::Agent => "agent", // iws-agent bind Agent-mode effects 2026-12-02-15-02
            Self::Plan => "plan", // iws-agent bind Plan-mode effects 2026-12-02-15-02
        } // iws-agent finish mode mapping 2026-12-02-15-02
    } // iws-agent finish AgentMode::as_str 2026-12-02-15-02

    pub(crate) fn permits(self, descriptor: &ToolDescriptor) -> bool {
        match self {
            Self::Agent => true,
            Self::Edit => !matches!(
                descriptor.tool_id.as_str(),
                "Bash" | "shell_command" | "run_in_terminal"
            ),
            Self::Ask | Self::Plan => {
                descriptor.replay_policy == ReplayPolicy::Idempotent
                    && has_read_only_authority(&descriptor.authority_scope)
            }
        }
    }
}

pub(crate) fn has_read_only_authority(scope: &str) -> bool {
    scope == "read-only"
        || scope == "workspace_read"
        || scope
            .strip_prefix("read-only:")
            .is_some_and(|qualifier| !qualifier.trim().is_empty())
}

#[async_trait]
pub trait TurnObserver: Send + Sync {
    /// Tool-call quota is independent of the model-round limit. // iws-agent document separate operator action budgeting 2026-12-04-17-15
    /// Model rounds remain bounded by `max_model_rounds` and manifest `execution_budget.max_steps`. // iws-agent preserve the structural round budget 2026-12-04-17-15
    fn max_tool_calls(&self) -> Option<u32> {
        None
    }
    /// Model-round ceiling for this turn. The control loop uses the smaller of //DeepSeek-V4-flash
    /// this and the manifest's structural `max_steps`. //DeepSeek-V4-flash
    fn max_model_rounds(&self) -> Option<u32> {
        //DeepSeek-V4-flash
        None //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
    fn model_round(&self, _round: u32) {}
    fn model_note(&self, _round: u32, _content: &str) {}
    async fn authorize(
        &self,
        call: &ToolCall,
        authority: &str,
        read_only: bool,
    ) -> Result<(), ObjectFault>;
    fn started(&self, call: &ToolCall);
    fn finished(&self, call_id: &str, tool_id: &str, result: &serde_json::Value, failed: bool);
}

pub(crate) fn invoke_observer<T>(callback: impl FnOnce() -> T) -> Result<T, ObjectFault> {
    catch_unwind_call(callback).map_err(|_| fault("AGENT_TURN_OBSERVER_PANICKED"))
}

pub(crate) async fn invoke_observer_future<C, F>(callback: C) -> Result<F::Output, ObjectFault>
where
    C: FnOnce() -> F,
    F: std::future::Future,
{
    catch_unwind_future(callback)
        .await
        .map_err(|_| fault("AGENT_TURN_OBSERVER_PANICKED"))
}

pub(crate) async fn append_tool_audit_event(
    audit: Option<&dyn AuditStore>,
    context: Option<&InvocationContext>,
    call: &ToolCall,
    status: AgentToolAuditStatus,
    detail_code: Option<&str>,
) -> Result<Option<AgentToolAuditEvent>, ObjectFault> {
    let Some(audit) = audit else {
        return Ok(None);
    };
    if call.call_id.trim().is_empty()
        || call.call_id.len() > MAX_TOOL_CALL_ID_BYTES
        || call.tool_id.trim().is_empty()
        || call.tool_id.len() > MAX_TOOL_ID_BYTES
    {
        return Ok(None);
    }
    let context = context.ok_or_else(|| fault("AGENT_TOOL_AUDIT_FAILED"))?;
    validate_audit_context(context, "AGENT_TOOL_AUDIT_FAILED")?;
    let timestamp_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .ok_or_else(|| fault("AGENT_TOOL_AUDIT_FAILED"))?;
    let event = AgentToolAuditEvent {
        event_id: tool_audit_event_id(context, call, status, timestamp_unix_ms),
        node_id: context.node_id.clone(),
        channel_id: context.channel_id.clone(),
        invocation_id: context.invocation_id.clone(),
        session_id: context.correlation_id.clone(),
        tool_call_id: call.call_id.clone(),
        tool_id: call.tool_id.clone(),
        status,
        detail_code: detail_code
            .filter(|code| {
                !code.is_empty()
                    && code.len() <= 64
                    && code.bytes().all(|byte| {
                        byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'
                    })
            })
            .map(str::to_owned),
        timestamp_unix_ms,
    };
    event
        .validate()
        .map_err(|_| fault("AGENT_TOOL_AUDIT_FAILED"))?;
    catch_unwind_future(|| audit.append_agent_tool_event(event.clone()))
        .await
        .map_err(|_| fault("AGENT_TOOL_AUDIT_FAILED"))?
        .map_err(|_| fault("AGENT_TOOL_AUDIT_FAILED"))?;
    Ok(Some(event))
}

pub(crate) struct ModelRoundAudit<'a> {
    pub backend_id: &'a str,
    pub backend_identity: &'a ModelBackendIdentity,
    pub model_id: &'a str,
    pub model_request_id: &'a str,
    pub model_round: u32,
    pub reported_usage: Option<&'a TokenUsage>,
    pub charged_usage: Option<&'a TokenUsage>,
    pub cumulative_usage: Option<&'a TokenUsage>,
    pub usage_provenance: AgentModelUsageProvenance,
    pub outcome: AgentModelRoundOutcome,
    pub detail_code: Option<&'a str>,
}

pub(crate) async fn append_model_round_audit_event(
    audit: Option<&dyn AuditStore>,
    context: Option<&InvocationContext>,
    evidence: ModelRoundAudit<'_>,
) -> Result<(), ObjectFault> {
    let Some(audit) = audit else {
        return Ok(());
    };
    let context = context.ok_or_else(|| fault("AGENT_MODEL_AUDIT_FAILED"))?;
    validate_audit_context(context, "AGENT_MODEL_AUDIT_FAILED")?;
    let timestamp_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .ok_or_else(|| fault("AGENT_MODEL_AUDIT_FAILED"))?;
    let event = AgentModelRoundAuditEvent {
        event_id: model_round_audit_event_id(
            context,
            evidence.model_request_id,
            evidence.model_round,
            evidence.outcome,
            timestamp_unix_ms,
        ),
        node_id: context.node_id.clone(),
        channel_id: context.channel_id.clone(),
        invocation_id: context.invocation_id.clone(),
        session_id: context.correlation_id.clone(),
        model_request_id: evidence.model_request_id.to_owned(),
        model_round: evidence.model_round,
        backend_id: evidence.backend_id.to_owned(),
        provider_id: evidence.backend_identity.provider_id.clone(),
        model_id: evidence.model_id.to_owned(),
        model_revision: evidence.backend_identity.model_revision.clone(),
        api_contract_id: evidence.backend_identity.api_contract_id.clone(),
        api_version: evidence.backend_identity.api_version.clone(),
        usage_provenance: evidence.usage_provenance,
        reported_usage: evidence.reported_usage.map(agent_model_token_usage),
        charged_usage: evidence.charged_usage.map(agent_model_token_usage),
        cumulative_usage: evidence.cumulative_usage.map(agent_model_token_usage),
        outcome: evidence.outcome,
        detail_code: evidence.detail_code.map(str::to_owned),
        timestamp_unix_ms,
    };
    event
        .validate()
        .map_err(|_| fault("AGENT_MODEL_AUDIT_FAILED"))?;
    catch_unwind_future(|| audit.append_agent_model_round_event(event))
        .await
        .map_err(|_| fault("AGENT_MODEL_AUDIT_FAILED"))?
        .map_err(|_| fault("AGENT_MODEL_AUDIT_FAILED"))?;
    Ok(())
}

pub(crate) fn validate_audit_context( // iws-agent share context validation with model admission 2026-12-05-16-40
    context: &InvocationContext,
    failure_code: &'static str,
) -> Result<(), ObjectFault> {
    let required_identities = [ // iws-agent validate every identity serialized in audit records 2026-12-05-15-37
        context.node_id.as_str(), // iws-agent include the node identity 2026-12-05-15-37
        context.channel_id.as_str(), // iws-agent include the channel identity 2026-12-05-15-37
        context.invocation_id.as_str(), // iws-agent include the invocation identity 2026-12-05-15-37
    ]; // iws-agent finish required audit identity list 2026-12-05-15-37
    if required_identities // iws-agent reject malformed required audit identifiers 2026-12-05-15-37
        .into_iter() // iws-agent inspect each required identity 2026-12-05-15-37
        .any(|id| !is_valid_agent_identifier_value(id, MAX_AGENT_IDENTIFIER_BYTES)) // iws-agent enforce nonblank, bounded, control-free values 2026-12-05-15-37
        || context // iws-agent validate the optional correlation identity 2026-12-05-15-37
            .correlation_id // iws-agent read the admitted correlation identity 2026-12-05-15-37
            .as_deref() // iws-agent borrow identity without allocation 2026-12-05-15-37
            .is_some_and(|id| !is_valid_agent_identifier_value(id, MAX_AGENT_IDENTIFIER_BYTES)) // iws-agent enforce the same audit identity rules 2026-12-05-15-37
    { // iws-agent keep malformed audit context from reaching storage 2026-12-05-15-37
        Err(fault(failure_code))
    } else {
        Ok(())
    }
}

fn agent_model_token_usage(usage: &TokenUsage) -> AgentModelTokenUsage {
    AgentModelTokenUsage {
        input_tokens: usage.input_tokens,
        output_tokens: usage.output_tokens,
    }
}

fn tool_audit_event_id(
    context: &InvocationContext,
    call: &ToolCall,
    status: AgentToolAuditStatus,
    timestamp_unix_ms: u64,
) -> String {
    let mut digest = Sha256::new();
    for identity in [
        context.node_id.as_str(),
        context.channel_id.as_str(),
        context.invocation_id.as_str(),
        context.correlation_id.as_deref().unwrap_or_default(),
        call.call_id.as_str(),
        call.tool_id.as_str(),
        status.as_str(),
    ] {
        update_event_id_field(&mut digest, identity);
    }
    digest.update(timestamp_unix_ms.to_be_bytes());
    format!("{:x}", digest.finalize())
}

fn model_round_audit_event_id(
    context: &InvocationContext,
    request_id: &str,
    model_round: u32,
    outcome: AgentModelRoundOutcome,
    timestamp_unix_ms: u64,
) -> String {
    let outcome = match outcome {
        AgentModelRoundOutcome::ResponseReceived => "response_received",
        AgentModelRoundOutcome::ProviderFailed => "provider_failed",
        AgentModelRoundOutcome::BudgetRejected => "budget_rejected",
        AgentModelRoundOutcome::ResponseRejected => "response_rejected",
    };
    let mut digest = Sha256::new();
    for identity in [
        context.node_id.as_str(),
        context.channel_id.as_str(),
        context.invocation_id.as_str(),
        context.correlation_id.as_deref().unwrap_or_default(),
        request_id,
        outcome,
    ] {
        update_event_id_field(&mut digest, identity);
    }
    digest.update(model_round.to_be_bytes());
    digest.update(timestamp_unix_ms.to_be_bytes());
    format!("{:x}", digest.finalize())
}

fn update_event_id_field(digest: &mut Sha256, identity: &str) {
    digest.update((identity.len() as u64).to_be_bytes());
    digest.update(identity.as_bytes());
}

#[test]
fn agent_audit_event_ids_distinguish_identity_field_boundaries() {
    let context = |invocation_id: &str, correlation_id: &str| InvocationContext {
        node_id: "node".to_owned(),
        channel_id: "assistant".to_owned(),
        invocation_id: invocation_id.to_owned(),
        correlation_id: Some(correlation_id.to_owned()),
        source: iws_ipp_runtime::records::InputOrigin::Local,
        source_node_id: None,
        source_channel_id: None,
        edge_id: None,
    };
    let first = context("turn\0segment", "tail");
    let second = context("turn", "segment\0tail");
    let call = ToolCall {
        call_id: "call".to_owned(),
        tool_id: "tool".to_owned(),
        arguments: Value::Null,
    };
    let tool_id = |context: &InvocationContext| {
        tool_audit_event_id(
            context,
            &call,
            AgentToolAuditStatus::AuthorizationAllowed,
            42,
        )
    };
    let model_id = |context: &InvocationContext| {
        model_round_audit_event_id(
            context,
            "request",
            1,
            AgentModelRoundOutcome::ResponseReceived,
            42,
        )
    };

    assert_ne!(tool_id(&first), tool_id(&second));
    assert_ne!(model_id(&first), model_id(&second));
}

#[cfg(test)]
mod future_drop_tests {
    use super::*;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll};

    struct DropPanickingPendingFuture {
        started: Arc<AtomicBool>,
    }

    impl Future for DropPanickingPendingFuture {
        type Output = ();

        fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Self::Output> {
            self.get_mut().started.store(true, Ordering::Release);
            Poll::Pending
        }
    }

    impl Drop for DropPanickingPendingFuture {
        fn drop(&mut self) {
            panic!("simulated future destructor panic");
        }
    }

    struct DropPanickingReadyFuture;

    impl Future for DropPanickingReadyFuture {
        type Output = ();

        fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Self::Output> {
            Poll::Ready(())
        }
    }

    impl Drop for DropPanickingReadyFuture {
        fn drop(&mut self) {
            panic!("simulated future destructor panic");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancelling_a_guarded_future_contains_destructor_panics() {
        let started = Arc::new(AtomicBool::new(false));
        let future_started = Arc::clone(&started);
        let task = tokio::spawn(async move {
            catch_unwind_future(|| DropPanickingPendingFuture {
                started: future_started,
            })
            .await
        });

        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while !started.load(Ordering::Acquire) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the guarded future is polled before cancellation");
        task.abort();

        let error = tokio::time::timeout(std::time::Duration::from_secs(5), task)
            .await
            .expect("the cancelled task settles")
            .expect_err("future destruction must not panic the task");
        assert!(error.is_cancelled());
    }

    #[tokio::test]
    async fn completed_future_drop_panic_returns_unwind_error() {
        let result = catch_unwind_future(|| DropPanickingReadyFuture).await;
        assert!(result.is_err());
    }

    struct DropPanickingPanicPayload;

    impl Drop for DropPanickingPanicPayload {
        fn drop(&mut self) {
            panic!("simulated panic payload destructor panic");
        }
    }

    #[test]
    fn panic_payload_drop_panic_does_not_escape_unwind_guard() {
        let result = std::panic::catch_unwind(|| {
            catch_unwind_call(|| std::panic::panic_any(DropPanickingPanicPayload))
        });

        assert!(matches!(result, Ok(Err(_))));
    }
}

tokio::task_local! {
    pub static TURN_OBSERVER: Arc<dyn TurnObserver>;
    pub static BROWSER_TURN_CONTROL: TurnControl;
}

pub(crate) fn validate_tool_call_batch(
    calls: &[ToolCall],
    allowed: &[&ToolDescriptor],
    call_ids: &mut HashSet<String>,
    repeats: &mut HashMap<String, usize>,
    repetition_limit: usize,
) -> Result<(), ObjectFault> {
    for call in calls {
        if call.call_id.trim().is_empty() {
            return Err(fault("AGENT_TOOL_CALL_ID"));
        }
        if call.call_id.len() > MAX_TOOL_CALL_ID_BYTES {
            return Err(fault("AGENT_TOOL_CALL_ID_LIMIT"));
        }
        if contains_control_characters(&call.call_id) { // iws-agent reject ambiguous model-supplied call IDs before dispatch 2026-12-05-15-37
            return Err(fault("AGENT_TOOL_CALL_ID")); // iws-agent retain the existing invalid tool-call ID fault 2026-12-05-15-37
        } // iws-agent finish control-free tool-call ID preflight 2026-12-05-15-37
        if call.tool_id.len() > MAX_TOOL_ID_BYTES {
            return Err(fault("AGENT_TOOL_ID_LIMIT"));
        }
        if !call_ids.insert(call.call_id.clone()) {
            return Err(fault("AGENT_TOOL_CALL_ID"));
        }
        let descriptor = allowed
            .iter()
            .find(|descriptor| descriptor.tool_id == call.tool_id)
            .ok_or_else(|| fault("AGENT_TOOL_NOT_AUTHORIZED"))?;
        let arguments_json = encode_tool_arguments(&call.arguments)?;
        validate_payload(&descriptor.request_schema, &call.arguments)
            .map_err(|_| fault("AGENT_TOOL_ARGUMENTS"))?;
        let signature = format!("{}:{arguments_json}", call.tool_id);
        let repeat = repeats.entry(signature).or_default();
        *repeat += 1;
        if *repeat > repetition_limit {
            return Err(fault("AGENT_REPEATED_ACTION"));
        }
    }
    Ok(())
}

pub(crate) struct ToolRouting<'a> {
    pub scope: &'a str,
    pub mode: AgentMode, // iws-agent bind each effect to the admitted mode 2026-12-02-15-02
    pub tools: &'a dyn ToolProvider,
    pub hooks: &'a dyn LoopHooks,
    pub control: &'a TurnControl,
    pub observer: Option<&'a dyn TurnObserver>,
    pub audit: Option<&'a dyn AuditStore>,
    pub audit_context: Option<&'a InvocationContext>,
    pub pending_audit: &'a std::sync::Mutex<Option<AgentToolAuditEvent>>,
    pub allowed: &'a [&'a ToolDescriptor],
}

impl ToolRouting<'_> {
    async fn record_audit(
        &self,
        call: &ToolCall,
        status: AgentToolAuditStatus,
        detail_code: Option<&str>,
    ) -> Result<Option<AgentToolAuditEvent>, ObjectFault> {
        append_tool_audit_event(self.audit, self.audit_context, call, status, detail_code).await
    }

    fn clear_pending_audit(&self, call_id: &str) {
        let mut pending = self
            .pending_audit
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if pending
            .as_ref()
            .is_some_and(|event| event.tool_call_id == call_id)
        {
            pending.take();
        }
    }

    async fn finish_audit(
        &self,
        call: &ToolCall,
        status: AgentToolAuditStatus,
        detail_code: Option<&str>,
    ) -> Result<(), ObjectFault> {
        self.record_audit(call, status, detail_code).await?;
        self.clear_pending_audit(&call.call_id);
        Ok(())
    }

    fn notify_finished(
        &self,
        call: &ToolCall,
        result: &Value,
        failed: bool,
    ) -> Result<(), ObjectFault> {
        if let Some(observer) = self.observer {
            invoke_observer(|| observer.finished(&call.call_id, &call.tool_id, result, failed))?;
        }
        Ok(())
    }

    async fn finished_with_error(&self, call: &ToolCall, code: &str) -> Result<(), ObjectFault> {
        let result = json!({"error": code});
        self.finish_audit(call, AgentToolAuditStatus::Rejected, Some(code))
            .await?;
        self.notify_finished(call, &result, true)
    }

    async fn finished_with_unknown(&self, call: &ToolCall, code: &str) -> Result<(), ObjectFault> {
        let result = json!({"error": code});
        self.finish_audit(call, AgentToolAuditStatus::OutcomeUnknown, Some(code))
            .await?;
        self.notify_finished(call, &result, true)
    }

    async fn require_enabled(&self, call: &ToolCall) -> Result<(), ObjectFault> {
        match query_tool_enabled(self.tools, &call.tool_id) {
            Ok(true) => Ok(()),
            Ok(false) => {
                self.record_audit(
                    call,
                    AgentToolAuditStatus::AuthorizationDenied,
                    Some("AGENT_TOOL_NOT_AUTHORIZED"),
                )
                .await?;
                Err(fault("AGENT_TOOL_NOT_AUTHORIZED"))
            }
            Err(error) => {
                self.record_audit(call, AgentToolAuditStatus::Rejected, Some(&error.code))
                    .await?;
                Err(error)
            }
        }
    }

    async fn require_enabled_at_dispatch(&self, call: &ToolCall) -> Result<(), ObjectFault> { // iws-agent revalidate current tool availability at dispatch 2026-12-02-13-34
        match query_tool_enabled(self.tools, &call.tool_id) { // iws-agent check the live provider binding after start callbacks 2026-12-02-13-34
            Ok(true) => Ok(()), // iws-agent continue only while the tool remains available 2026-12-02-13-34
            Ok(false) => { // iws-agent reject a revoked tool before provider invocation 2026-12-02-13-34
                self.finish_audit( // iws-agent close the Started audit with a denial 2026-12-02-13-34
                    call, // iws-agent retain the original proposal identity 2026-12-02-13-34
                    AgentToolAuditStatus::AuthorizationDenied, // iws-agent record the late authorization denial 2026-12-02-13-34
                    Some("AGENT_TOOL_NOT_AUTHORIZED"), // iws-agent expose only a bounded denial code 2026-12-02-13-34
                ) // iws-agent finish the terminal denial audit 2026-12-02-13-34
                .await?; // iws-agent require durable denial evidence before returning 2026-12-02-13-34
                self.notify_finished( // iws-agent clear the visible running state 2026-12-02-13-34
                    call, // iws-agent bind completion to the original proposal 2026-12-02-13-34
                    &json!({"error": "AGENT_TOOL_NOT_AUTHORIZED"}), // iws-agent send a bounded failed result 2026-12-02-13-34
                    true, // iws-agent mark the denied action unsuccessful 2026-12-02-13-34
                )?; // iws-agent propagate observer failure explicitly 2026-12-02-13-34
                Err(fault("AGENT_TOOL_NOT_AUTHORIZED")) // iws-agent return the ordinary nonterminal denial 2026-12-02-13-34
            } // iws-agent finish late revocation handling 2026-12-02-13-34
            Err(error) => { // iws-agent contain provider availability failures 2026-12-02-13-34
                self.finished_with_error(call, &error.code).await?; // iws-agent close the Started audit as rejected 2026-12-02-13-34
                Err(error) // iws-agent preserve the typed availability failure 2026-12-02-13-34
            } // iws-agent finish availability failure handling 2026-12-02-13-34
        } // iws-agent finish the dispatch-time availability check 2026-12-02-13-34
    } // iws-agent finish late tool availability validation 2026-12-02-13-34

    pub async fn invoke(&self, call: ToolCall) -> Result<(Value, String, bool), ObjectFault> {
        self.control.set_state(WorkflowState::AwaitingAuthorization);
        let Some(descriptor) = self
            .allowed
            .iter()
            .find(|tool| tool.tool_id == call.tool_id)
        else {
            self.record_audit(
                &call,
                AgentToolAuditStatus::AuthorizationDenied,
                Some("AGENT_TOOL_NOT_AUTHORIZED"),
            )
            .await?;
            return Err(fault("AGENT_TOOL_NOT_AUTHORIZED"));
        };
        self.require_enabled(&call).await?;
        let hook_result =
            match catch_unwind_future(|| self.hooks.before_tool(self.scope, &call)).await {
                Ok(result) => result,
                Err(_) => Err(fault("AGENT_LOOP_HOOK_PANICKED")),
            };
        if let Err(error) = hook_result {
            self.record_audit(
                &call,
                AgentToolAuditStatus::AuthorizationDenied,
                Some(&error.code),
            )
            .await?;
            return Err(error);
        }
        if let Some(observer) = self.observer {
            let read_only = descriptor.replay_policy == ReplayPolicy::Idempotent
                && has_read_only_authority(&descriptor.authority_scope);
            let authorization = invoke_observer_future(|| {
                observer.authorize(&call, &descriptor.authority_scope, read_only)
            })
            .await
            .and_then(|result| result);
            if let Err(error) = authorization {
                self.record_audit(
                    &call,
                    AgentToolAuditStatus::AuthorizationDenied,
                    Some(&error.code),
                )
                .await?;
                return Err(error);
            }
        }
        self.require_enabled(&call).await?;
        self.record_audit(&call, AgentToolAuditStatus::AuthorizationAllowed, None)
            .await?;
        if let Err(error) = self.control.admit_action() {
            self.record_audit(&call, AgentToolAuditStatus::Rejected, Some(&error.code))
                .await?;
            return Err(error);
        }
        if let Some(event) = self
            .record_audit(&call, AgentToolAuditStatus::Started, None)
            .await?
        {
            *self
                .pending_audit
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(event);
        }
        let audit_call = ToolCall {
            call_id: call.call_id.clone(),
            tool_id: call.tool_id.clone(),
            arguments: Value::Null,
        };
        if let Some(observer) = self.observer {
            if let Err(error) = invoke_observer(|| observer.started(&call)) {
                self.finish_audit(
                    &audit_call,
                    AgentToolAuditStatus::Rejected,
                    Some(&error.code),
                )
                .await?;
                return Err(error);
            }
        }
        if let Err(error) = validate_tool_descriptor_snapshot(self.tools, descriptor) {
            self.finished_with_error(&audit_call, &error.code).await?;
            return Err(error);
        }
        self.require_enabled_at_dispatch(&audit_call).await?; // iws-agent reject tools revoked after Started but before dispatch 2026-12-02-13-34
        let encoded_arguments = match encode_tool_arguments(&call.arguments) { // iws-agent bind grant checks to bounded arguments 2026-12-02-15-02
            Ok(encoded) => encoded, // iws-agent retain the exact compact encoding used for the grant digest 2026-12-02-15-02
            Err(error) => { // iws-agent reject invalid arguments before effect reservation 2026-12-02-15-02
                self.finished_with_error(&audit_call, &error.code).await?; // iws-agent close the started audit without dispatch 2026-12-02-15-02
                return Err(error); // iws-agent preserve the bounded argument fault 2026-12-02-15-02
            } // iws-agent finish argument encoding failure 2026-12-02-15-02
        }; // iws-agent finish bounded argument encoding 2026-12-02-15-02
        if validate_payload(&descriptor.request_schema, &call.arguments).is_err() { // iws-agent revalidate the exact arguments at dispatch 2026-12-02-15-02
            let error = fault("AGENT_TOOL_ARGUMENTS"); // iws-agent use the existing typed argument rejection 2026-12-02-15-02
            self.finished_with_error(&audit_call, &error.code).await?; // iws-agent close the started audit without provider use 2026-12-02-15-02
            return Err(error); // iws-agent preserve the schema rejection 2026-12-02-15-02
        } // iws-agent finish final argument validation 2026-12-02-15-02
        let mut active_effect = match iws_ipp_runtime::agent_effect::reserve_active_agent_tool_effect( // iws-agent reserve only against the active Executor grant 2026-12-02-15-02
            &call.call_id, // iws-agent bind the reservation to the original proposal ID 2026-12-02-15-02
            &descriptor.tool_id, // iws-agent bind the manifest tool identity 2026-12-02-15-02
            &descriptor.version, // iws-agent pin the manifest descriptor version 2026-12-02-15-02
            self.mode.as_str(), // iws-agent bind the trusted execution mode 2026-12-02-15-02
            &descriptor.authority_scope, // iws-agent bind the declared resource scope 2026-12-02-15-02
            &encoded_arguments, // iws-agent bind only validated bounded argument JSON 2026-12-02-15-02
        ) // iws-agent finish trusted grant reservation request 2026-12-02-15-02
        .await { // iws-agent require the Executor's decision before dispatch 2026-12-02-15-02
            Ok(effect) => effect, // iws-agent retain the optional legacy-compatible lease 2026-12-02-15-02
            Err(iws_ipp_runtime::ports::PolicyFault::GrantDenied(_)) // iws-agent treat a scoped grant denial as a proposal-local refusal 2026-12-02-15-02
            | Err(iws_ipp_runtime::ports::PolicyFault::Denied) => { // iws-agent keep denial nonterminal for the model turn 2026-12-02-15-02
                self.finish_audit( // iws-agent close Started with a denied outcome 2026-12-02-15-02
                    &audit_call, // iws-agent retain the original call identity 2026-12-02-15-02
                    AgentToolAuditStatus::AuthorizationDenied, // iws-agent record the denied effect 2026-12-02-15-02
                    Some("AGENT_TOOL_NOT_AUTHORIZED"), // iws-agent expose only the existing bounded denial code 2026-12-02-15-02
                ) // iws-agent finish the terminal denial audit 2026-12-02-15-02
                .await?; // iws-agent require durable denial evidence 2026-12-02-15-02
                self.notify_finished( // iws-agent settle the visible tool state 2026-12-02-15-02
                    &audit_call, // iws-agent scope completion to the proposed call 2026-12-02-15-02
                    &json!({"error": "AGENT_TOOL_NOT_AUTHORIZED"}), // iws-agent return a bounded error summary 2026-12-02-15-02
                    true, // iws-agent mark the proposal as failed 2026-12-02-15-02
                )?; // iws-agent propagate observer failure explicitly 2026-12-02-15-02
                return Err(fault("AGENT_TOOL_NOT_AUTHORIZED")); // iws-agent let the control loop return this denial to the model 2026-12-02-15-02
            } // iws-agent finish ordinary grant denial handling 2026-12-02-15-02
            Err(iws_ipp_runtime::ports::PolicyFault::Unavailable) => { // iws-agent fail closed if grant state is unavailable 2026-12-02-15-02
                self.finished_with_error(&audit_call, "AGENT_TOOL_GRANT_UNAVAILABLE") // iws-agent close Started without dispatch 2026-12-02-15-02
                    .await?; // iws-agent require final audit evidence 2026-12-02-15-02
                return Err(fault("AGENT_TOOL_GRANT_UNAVAILABLE")); // iws-agent preserve the explicit grant-service failure 2026-12-02-15-02
            } // iws-agent finish unavailable grant handling 2026-12-02-15-02
        }; // iws-agent finish policy reservation result 2026-12-02-15-02
        if let Err(error) = validate_tool_descriptor_snapshot(self.tools, descriptor) { // iws-agent recheck descriptor after the grant-audit await 2026-12-02-15-02
            self.finished_with_error(&audit_call, &error.code).await?; // iws-agent release the uncommitted reservation on drift 2026-12-02-15-02
            return Err(error); // iws-agent withhold a stale descriptor from dispatch 2026-12-02-15-02
        } // iws-agent finish post-reservation descriptor validation 2026-12-02-15-02
        self.require_enabled_at_dispatch(&audit_call).await?; // iws-agent recheck availability after grant-audit awaits 2026-12-02-15-02
        if let Err(error) = self.control.admit_action() { // iws-agent recheck cancellation after grant and audit awaits 2026-12-02-15-02
            self.finish_audit(&audit_call, AgentToolAuditStatus::Rejected, Some(&error.code)).await?; // iws-agent close Started before returning cancellation 2026-12-02-15-02
            let summary = json!({"error": error.code.clone()}); // iws-agent prepare bounded observer evidence 2026-12-02-15-02
            self.notify_finished(&audit_call, &summary, true)?; // iws-agent settle the visible tool state 2026-12-02-15-02
            return Err(error); // iws-agent withhold dispatch when cancellation won admission 2026-12-02-15-02
        } // iws-agent finish final cancellation admission 2026-12-02-15-02
        if let Some(effect) = active_effect.as_mut() { // iws-agent recheck grant immediately before the provider call 2026-12-02-15-02
            if let Err(policy_fault) = effect.commit().await { // iws-agent commit the exact reservation after all local guards 2026-12-02-15-02
                match policy_fault { // iws-agent map grant changes to bounded Agent outcomes 2026-12-02-15-02
                    iws_ipp_runtime::ports::PolicyFault::GrantDenied(_) // iws-agent preserve ordinary grant denial semantics 2026-12-02-15-02
                    | iws_ipp_runtime::ports::PolicyFault::Denied => { // iws-agent return the denied proposal without tool dispatch 2026-12-02-15-02
                        self.finish_audit( // iws-agent close Started with an authorization denial 2026-12-02-15-02
                            &audit_call, // iws-agent retain the original call identity 2026-12-02-15-02
                            AgentToolAuditStatus::AuthorizationDenied, // iws-agent distinguish grant denial from execution 2026-12-02-15-02
                            Some("AGENT_TOOL_NOT_AUTHORIZED"), // iws-agent use the established denial code 2026-12-02-15-02
                        ) // iws-agent finish commit-denial audit 2026-12-02-15-02
                        .await?; // iws-agent require durable terminal evidence 2026-12-02-15-02
                        self.notify_finished( // iws-agent clear active observer state 2026-12-02-15-02
                            &audit_call, // iws-agent bind the observer result to this call 2026-12-02-15-02
                            &json!({"error": "AGENT_TOOL_NOT_AUTHORIZED"}), // iws-agent return a bounded summary 2026-12-02-15-02
                            true, // iws-agent mark the action unsuccessful 2026-12-02-15-02
                        )?; // iws-agent propagate observer errors 2026-12-02-15-02
                        return Err(fault("AGENT_TOOL_NOT_AUTHORIZED")); // iws-agent preserve proposal-local denial continuation 2026-12-02-15-02
                    } // iws-agent finish denied commit handling 2026-12-02-15-02
                    iws_ipp_runtime::ports::PolicyFault::Unavailable => { // iws-agent stop dispatch on failed grant recheck 2026-12-02-15-02
                        self.finished_with_error(&audit_call, "AGENT_TOOL_GRANT_UNAVAILABLE") // iws-agent close the pending start audit 2026-12-02-15-02
                            .await?; // iws-agent require final evidence before return 2026-12-02-15-02
                        return Err(fault("AGENT_TOOL_GRANT_UNAVAILABLE")); // iws-agent surface grant-service failure 2026-12-02-15-02
                    } // iws-agent finish unavailable commit handling 2026-12-02-15-02
                } // iws-agent finish grant-fault mapping 2026-12-02-15-02
            } // iws-agent finish grant commit check 2026-12-02-15-02
        } // iws-agent keep no synthetic reservation for legacy guards 2026-12-02-15-02
        let effect_guard = active_effect.map(Arc::new); // iws-agent retain the committed effect through provider settlement 2026-12-02-15-02 // iws-agent share its opaque lease with the bound-service task scope 2026-12-02-21-02
        let provider_effect = effect_guard.clone(); // iws-agent keep the terminal lease alive after the scoped future returns 2026-12-02-21-02
        let tools = self.tools;
        let scope = self.scope;
        let tool_id = call.tool_id.clone();
        let arguments = call.arguments;
        let provider_result = catch_unwind_future(move || async move {
            iws_ipp_runtime::agent_effect::with_active_agent_tool_effect( // iws-agent bind the committed tool grant to trusted service continuations 2026-12-02-21-02
                provider_effect, // iws-agent expose only the current Agent tool lease 2026-12-02-21-02
                tools.invoke_in(scope, &tool_id, arguments), // iws-agent keep the existing provider contract and target scope 2026-12-02-21-02
            ).await // iws-agent finish grant-scoped provider execution 2026-12-02-21-02
        })
        .await;
        let (result, is_error) = match provider_result {
            Ok(Ok(result)) => (result, false),
            Ok(Err(error)) => (json!({"error": error.to_string()}), true),
            Err(_) => {
                self.finished_with_unknown(&audit_call, "AGENT_TOOL_PROVIDER_PANICKED")
                    .await?;
                return Err(fault("AGENT_TOOL_PROVIDER_PANICKED"));
            }
        };
        let content = match encode_tool_result(&result) {
            Ok(content) => content,
            Err(error) => {
                self.finished_with_unknown(&audit_call, &error.code).await?;
                return Err(error);
            }
        };
        if !is_error && validate_payload(&descriptor.result_schema, &result).is_err() {
            let error = fault("AGENT_TOOL_RESULT_SCHEMA");
            self.finished_with_unknown(&audit_call, &error.code).await?;
            return Err(error);
        }
        let (status, detail_code) = if is_error {
            (
                AgentToolAuditStatus::OutcomeUnknown,
                Some("AGENT_TOOL_EXECUTION_FAILED"),
            )
        } else {
            (AgentToolAuditStatus::OutcomeKnown, None)
        };
        self.finish_audit(&audit_call, status, detail_code).await?;
        self.notify_finished(&audit_call, &result, is_error)?;
        drop(effect_guard); // iws-agent release the effect pin only after terminal provider audit 2026-12-02-15-02
        Ok((result, content, is_error))
    }
}

pub(crate) fn validate_tool_bindings(
    descriptors: &[ToolDescriptor],
    manifest: &AgentManifest,
) -> Result<(), AgentConfigurationError> {
    if !manifest.tool_contracts.is_empty()
        && !manifest
            .prompt_contract
            .untrusted_inputs
            .contains(&UntrustedInputKind::ToolResults)
    {
        return Err(AgentConfigurationError(
            "tool results must be declared untrusted".to_owned(),
        ));
    }
    let mut remaining_schema_bytes = MAX_TOOL_SCHEMA_CATALOG_BYTES;
    for contract in &manifest.tool_contracts {
        if !is_valid_tool_resource_segment(&contract.tool_id) // iws-agent ensure tool identities fit grant resource paths 2026-12-04-19-18
            || !is_valid_tool_resource_segment(&contract.version) // iws-agent ensure descriptor versions fit grant resource paths 2026-12-04-19-18
            || !is_valid_tool_resource_segment(&contract.authority_scope) // iws-agent ensure authority scopes fit grant resource paths 2026-12-04-19-18
        { // iws-agent reject unrepresentable bound metadata before model execution 2026-12-04-19-18
            return Err(AgentConfigurationError(format!(
                "tool identity, version, or authority scope must be a control-free IPP resource segment of at most {MAX_TOOL_RESOURCE_SEGMENT_BYTES} UTF-8 bytes" // iws-agent report the shared scoped-resource bound at configuration validation 2026-12-04-19-18
            )));
        }
        let mut matching_descriptors = descriptors
            .iter()
            .filter(|descriptor| descriptor.tool_id == contract.tool_id);
        let descriptor = matching_descriptors.next().ok_or_else(|| {
            AgentConfigurationError(format!("tool {} has no Rust binding", contract.tool_id))
        })?;
        if matching_descriptors.next().is_some() {
            return Err(AgentConfigurationError(format!(
                "tool {} has multiple bindings",
                contract.tool_id
            )));
        }
        if !local_tool_schema_reference_matches(&contract.request_schema_ref, descriptor, "input")
            || !local_tool_schema_reference_matches(
                &contract.result_schema_ref,
                descriptor,
                "output",
            )
        {
            return Err(AgentConfigurationError(format!(
                "tool {} schema references do not resolve to its bound request/result schemas",
                contract.tool_id
            )));
        }
        if descriptor.version != contract.version
            || descriptor.authority_scope != contract.authority_scope
            || serde_json::to_value(descriptor.replay_policy).ok()
                != serde_json::to_value(contract.replay_policy).ok()
        {
            return Err(AgentConfigurationError(format!(
                "tool {} contract does not match its binding",
                contract.tool_id
            )));
        }
        validate_bound_tool_schema(
            &descriptor.request_schema,
            &contract.tool_id,
            "request",
            &mut remaining_schema_bytes,
        )?;
        validate_bound_tool_schema(
            &descriptor.result_schema,
            &contract.tool_id,
            "result",
            &mut remaining_schema_bytes,
        )?;
    }
    Ok(())
}

fn local_tool_schema_reference_matches(
    reference: &str,
    descriptor: &ToolDescriptor,
    direction: &str,
) -> bool {
    let path = format!("{}/{}", descriptor.tool_id, direction);
    reference == format!("tool://{path}") || reference == format!("rust-tool://{path}")
}

fn validate_bound_tool_schema(
    schema: &serde_json::Value,
    tool_id: &str,
    direction: &str,
    remaining_catalog_bytes: &mut usize,
) -> Result<(), AgentConfigurationError> {
    let catalog_limit_applies = *remaining_catalog_bytes < MAX_TOOL_SCHEMA_BYTES;
    let schema_byte_limit = MAX_TOOL_SCHEMA_BYTES.min(*remaining_catalog_bytes);
    let schema_bytes = { // iws-agent bound schema cost without allocating a temporary string 2026-12-04-04-59
        bounded_tool_schema_size(schema, schema_byte_limit).map_err(|error| { // iws-agent share byte and depth checks with MCP configuration 2026-12-04-04-59
            let reason = match error { // iws-agent preserve actionable schema validation diagnostics 2026-12-04-04-59
                ToolSchemaBoundError::ByteLimit if catalog_limit_applies => format!( // iws-agent identify aggregate schema-budget rejection 2026-12-04-04-59
                    "exceeds the aggregate {MAX_TOOL_SCHEMA_CATALOG_BYTES}-byte limit" // iws-agent report the shared aggregate schema ceiling 2026-12-04-04-59
                ), // iws-agent finish aggregate schema-limit message 2026-12-04-04-59
                ToolSchemaBoundError::ByteLimit => format!( // iws-agent identify per-schema size rejection 2026-12-04-04-59
                    "exceeds the {MAX_TOOL_SCHEMA_BYTES}-byte limit" // iws-agent report the shared per-schema ceiling 2026-12-04-04-59
                ), // iws-agent finish individual schema-limit message 2026-12-04-04-59
                ToolSchemaBoundError::DepthLimit => format!( // iws-agent identify excessive schema nesting 2026-12-04-04-59
                    "exceeds the {MAX_AGENT_JSON_DEPTH}-container nesting limit" // iws-agent report the shared schema depth ceiling 2026-12-04-04-59
                ), // iws-agent finish schema-depth message 2026-12-04-04-59
                ToolSchemaBoundError::Encoding => "could not be encoded".to_owned(), // iws-agent preserve encoding failure diagnostics 2026-12-04-04-59
            }; // iws-agent finish shared-bound diagnostic selection 2026-12-04-04-59
            AgentConfigurationError(format!("tool {tool_id} {direction} schema {reason}")) // iws-agent retain contract-specific configuration detail 2026-12-04-04-59
        })? // iws-agent reject bounds before JSON Schema semantic validation 2026-12-04-04-59
    }; // iws-agent finish bounded schema size accounting 2026-12-04-04-59
    if let Err(issue) = validate_payload(schema, &serde_json::Value::Null)
        && issue.path == "$schema"
    {
        return Err(AgentConfigurationError(format!(
            "tool {tool_id} {direction} schema is invalid"
        )));
    }
    *remaining_catalog_bytes = (*remaining_catalog_bytes)
        .checked_sub(schema_bytes)
        .ok_or_else(|| {
            AgentConfigurationError(format!(
                "tool {tool_id} {direction} schema exceeds the aggregate \
                 {MAX_TOOL_SCHEMA_CATALOG_BYTES}-byte limit"
            ))
        })?;
    Ok(())
}

pub(crate) fn validate_structured_response(
    schema: Option<&serde_json::Value>,
    content: &str,
) -> Result<(), ObjectFault> {
    let Some(schema) = schema else {
        return Ok(());
    };
    let response =
        parse_json_strict(content.as_bytes()).map_err(|_| fault("LLM_OUTPUT_SCHEMA_MISMATCH"))?;
    validate_payload(schema, &response).map_err(|_| fault("LLM_OUTPUT_SCHEMA_MISMATCH"))
}

pub(crate) fn validate_final_response_content(content: &str) -> Result<(), ObjectFault> {
    if content.trim().is_empty() {
        Err(fault("AGENT_RESPONSE_EMPTY"))
    } else {
        Ok(())
    }
}

pub(crate) fn validate_structured_response_schema(
    schema: Option<&serde_json::Value>,
) -> Result<(), ObjectFault> {
    let Some(schema) = schema else {
        return Ok(());
    };
    // Schema compilation failures use "$schema"; a valid schema may reject this probe.
    if let Err(issue) = validate_payload(schema, &serde_json::Value::Null)
        && issue.path == "$schema"
    {
        return Err(fault("AGENT_RESPONSE_SCHEMA_INVALID"));
    }
    Ok(())
}

pub(crate) fn reserve_tool_action_batch(
    actions: u32,
    proposed_actions: usize,
    max_actions: u32,
) -> Result<u32, ObjectFault> {
    let proposed_actions =
        u32::try_from(proposed_actions).map_err(|_| fault("AGENT_ACTION_BUDGET"))?;
    actions
        .checked_add(proposed_actions)
        .filter(|next_actions| *next_actions <= max_actions)
        .ok_or_else(|| fault("AGENT_ACTION_BUDGET"))
}

pub(crate) fn validate_request_id(request_id: &str) -> Result<(), ObjectFault> {
    if request_id.trim().is_empty() {
        Err(fault("AGENT_REQUEST_ID_REQUIRED"))
    } else {
        validate_agent_identifier( // iws-agent distinguish malformed IDs from over-limit request IDs 2026-12-05-15-37
            request_id, // iws-agent check the request identity 2026-12-05-15-37
            "AGENT_REQUEST_ID_INVALID", // iws-agent report embedded control characters explicitly 2026-12-05-15-37
            "AGENT_REQUEST_ID_LIMIT", // iws-agent preserve the existing byte-limit fault 2026-12-05-15-37
        ) // iws-agent finish request-ID preflight 2026-12-05-15-37
    }
}

pub(crate) fn bounded_round_request_id(invocation_id: &str, step: u32) -> String {
    let suffix = format!(":{step}");
    if invocation_id.len().saturating_add(suffix.len()) <= MAX_AGENT_IDENTIFIER_BYTES {
        format!("{invocation_id}{suffix}")
    } else {
        let digest = Sha256::digest(invocation_id.as_bytes());
        let suffix = format!(":{step:010}:{digest:x}");
        let mut prefix_len = MAX_AGENT_IDENTIFIER_BYTES - suffix.len();
        while !invocation_id.is_char_boundary(prefix_len) {
            prefix_len -= 1;
        }
        format!("{}{suffix}", &invocation_id[..prefix_len])
    }
}

pub(crate) fn validate_model_id(model_id: &str) -> Result<(), ObjectFault> {
    if model_id.trim().is_empty() {
        Err(fault("AGENT_MODEL_ID_REQUIRED"))
    } else {
        validate_agent_identifier( // iws-agent distinguish malformed IDs from over-limit model IDs 2026-12-05-15-37
            model_id, // iws-agent check the configured model identity 2026-12-05-15-37
            "AGENT_MODEL_ID_INVALID", // iws-agent report embedded control characters explicitly 2026-12-05-15-37
            "AGENT_MODEL_ID_LIMIT", // iws-agent preserve the existing byte-limit fault 2026-12-05-15-37
        ) // iws-agent finish model-ID preflight 2026-12-05-15-37
    }
}

pub(crate) fn validate_scope(scope: &str) -> Result<(), ObjectFault> {
    if scope.trim().is_empty() {
        Err(fault("AGENT_SCOPE_ID_REQUIRED"))
    } else {
        validate_agent_identifier( // iws-agent distinguish malformed IDs from over-limit scope IDs 2026-12-05-15-37
            scope, // iws-agent check the tool/state-isolation scope 2026-12-05-15-37
            "AGENT_SCOPE_ID_INVALID", // iws-agent report embedded control characters explicitly 2026-12-05-15-37
            "AGENT_SCOPE_ID_LIMIT", // iws-agent preserve the existing byte-limit fault 2026-12-05-15-37
        ) // iws-agent finish scope-ID preflight 2026-12-05-15-37
    }
}

fn validate_agent_identifier( // iws-agent share typed malformed-ID and byte-limit validation 2026-12-05-15-37
    value: &str, // iws-agent validate the selected runtime identifier 2026-12-05-15-37
    invalid_fault_code: &'static str, // iws-agent report malformed values distinctly 2026-12-05-15-37
    limit_fault_code: &'static str, // iws-agent retain the byte-limit fault contract 2026-12-05-15-37
) -> Result<(), ObjectFault> { // iws-agent preserve typed identifier validation 2026-12-05-15-37
    if contains_control_characters(value) { // iws-agent reject control-bearing request/model/scope IDs 2026-12-05-15-37
        Err(fault(invalid_fault_code)) // iws-agent keep malformed identity errors explicit 2026-12-05-15-37
    } else if value.len() > MAX_AGENT_IDENTIFIER_BYTES { // iws-agent preserve the UTF-8 byte boundary 2026-12-05-15-37
        Err(fault(limit_fault_code)) // iws-agent retain existing length-specific errors 2026-12-05-15-37
    } else {
        Ok(())
    }
}

fn is_valid_agent_identifier_value(value: &str, max_bytes: usize) -> bool { // iws-agent share bounded identity validation with audit records 2026-12-05-15-37
    !value.trim().is_empty() // iws-agent preserve nonblank identity requirements 2026-12-05-15-37
        && value.len() <= max_bytes // iws-agent enforce UTF-8 byte limits 2026-12-05-15-37
        && !contains_control_characters(value) // iws-agent prevent ambiguous control-bearing audit metadata 2026-12-05-15-37
} // iws-agent finish bounded identity predicate 2026-12-05-15-37

fn contains_control_characters(value: &str) -> bool { // iws-agent centralize Unicode control detection 2026-12-05-15-37
    value.chars().any(char::is_control) // iws-agent reject C0, DEL, and other Unicode controls 2026-12-05-15-37
} // iws-agent finish control-character predicate 2026-12-05-15-37

struct CappedJsonWriter {
    bytes: Vec<u8>,
    max_bytes: usize,
    exceeded: bool,
}

impl CappedJsonWriter {
    fn new(max_bytes: usize) -> Self {
        Self {
            bytes: Vec::new(),
            max_bytes,
            exceeded: false,
        }
    }
}

impl Write for CappedJsonWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if buffer.len() > self.max_bytes.saturating_sub(self.bytes.len()) {
            self.exceeded = true;
            return Err(io::Error::other("JSON value exceeds its byte limit"));
        }
        self.bytes.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn capped_json_writer_does_not_buffer_past_its_limit() {
    let mut writer = CappedJsonWriter::new(8);
    let result = serde_json::to_writer(
        &mut writer,
        &serde_json::Value::String("x".repeat(MAX_TOOL_RESULT_BYTES)),
    );

    assert!(result.is_err());
    assert!(writer.exceeded);
    assert!(writer.bytes.len() <= writer.max_bytes);
}

pub(crate) fn encode_tool_arguments(arguments: &serde_json::Value) -> Result<String, ObjectFault> {
    encode_bounded_value_json(
        arguments,
        MAX_TOOL_ARGUMENT_BYTES,
        "AGENT_TOOL_ARGUMENTS_LIMIT",
    )
}

pub(crate) fn encode_tool_result(result: &serde_json::Value) -> Result<String, ObjectFault> {
    encode_bounded_value_json(result, MAX_TOOL_RESULT_BYTES, "AGENT_TOOL_RESULT_LIMIT")
}

pub(crate) fn validate_model_continuation(
    continuation: &serde_json::Value,
) -> Result<(), ObjectFault> {
    encode_bounded_value_json(
        continuation,
        MAX_MODEL_CONTINUATION_BYTES,
        "AGENT_CONTINUATION_LIMIT",
    )
    .map(|_| ())
}

pub(crate) fn encode_bounded_json(
    value: &(impl Serialize + ?Sized),
    max_bytes: usize,
    limit_fault_code: &str,
) -> Result<String, ObjectFault> {
    let mut writer = CappedJsonWriter::new(max_bytes);
    if serde_json::to_writer(&mut writer, value).is_err() {
        return Err(bounded_json_fault(&writer, limit_fault_code));
    }
    String::from_utf8(writer.bytes).map_err(|_| fault("AGENT_ENCODING"))
}

pub(crate) fn encode_bounded_value_json(
    value: &Value,
    max_bytes: usize,
    limit_fault_code: &str,
) -> Result<String, ObjectFault> {
    // Each JSON value needs at least one encoded byte, so this also bounds preflight work.
    validate_json_value_structure(value, max_bytes, limit_fault_code)?;
    encode_bounded_json(value, max_bytes, limit_fault_code)
}

fn validate_json_value_structure(
    value: &Value,
    max_nodes: usize,
    size_fault_code: &str,
) -> Result<(), ObjectFault> {
    fn visit(
        value: &Value,
        container_depth: usize,
        visited: &mut usize,
        max_nodes: usize,
        size_fault_code: &str,
    ) -> Result<(), ObjectFault> {
        *visited = visited
            .checked_add(1)
            .ok_or_else(|| fault(size_fault_code))?;
        if *visited > max_nodes {
            return Err(fault(size_fault_code));
        }

        match value {
            Value::Array(items) => {
                let depth = container_depth + 1;
                if depth > MAX_AGENT_JSON_DEPTH {
                    return Err(fault("AGENT_JSON_DEPTH_LIMIT"));
                }
                for item in items {
                    visit(item, depth, visited, max_nodes, size_fault_code)?;
                }
            }
            Value::Object(fields) => {
                let depth = container_depth + 1;
                if depth > MAX_AGENT_JSON_DEPTH {
                    return Err(fault("AGENT_JSON_DEPTH_LIMIT"));
                }
                for item in fields.values() {
                    visit(item, depth, visited, max_nodes, size_fault_code)?;
                }
            }
            _ => {}
        }

        Ok(())
    }

    let mut visited = 0;
    visit(value, 0, &mut visited, max_nodes, size_fault_code)
}

pub(crate) fn collect_model_tool_definitions<'a>(
    descriptors: &'a [ToolDescriptor],
    mut is_allowed: impl FnMut(&ToolDescriptor) -> Result<bool, ObjectFault>,
) -> Result<(Vec<&'a ToolDescriptor>, u64), ObjectFault> {
    const LIMIT_FAULT: &str = "AGENT_MODEL_CONTEXT_LIMIT";

    let mut writer = CappedJsonWriter::new(MAX_MODEL_TOOL_DEFINITION_BYTES);
    writer
        .write_all(b"[")
        .map_err(|_| bounded_json_fault(&writer, LIMIT_FAULT))?;
    let mut allowed = Vec::new();
    for descriptor in descriptors {
        if !is_allowed(descriptor)? {
            continue;
        }
        if !allowed.is_empty() {
            writer
                .write_all(b",")
                .map_err(|_| bounded_json_fault(&writer, LIMIT_FAULT))?;
        }
        let tool = ModelToolDefinitionRef { // iws-agent measure the shared model-facing definition shape 2026-12-04-10-55
            name: &descriptor.tool_id,
            description: &descriptor.description,
            parameters: &descriptor.request_schema,
        };
        serde_json::to_writer(&mut writer, &tool)
            .map_err(|_| bounded_json_fault(&writer, LIMIT_FAULT))?;
        allowed.push(descriptor);
    }
    writer
        .write_all(b"]")
        .map_err(|_| bounded_json_fault(&writer, LIMIT_FAULT))?;
    Ok((allowed, writer.bytes.len() as u64))
}

fn bounded_json_fault(writer: &CappedJsonWriter, limit_fault_code: &str) -> ObjectFault {
    fault(if writer.exceeded {
        limit_fault_code
    } else {
        "AGENT_ENCODING"
    })
}

pub(crate) fn fault(code: &str) -> ObjectFault {
    ObjectFault {
        code: code.to_owned(),
    }
}

pub(crate) fn total_token_budget(manifest: &AgentManifest) -> u64 {
    manifest.execution_budget.max_tokens.unwrap_or(65_536)
}

pub(crate) fn serialized_prompt_bytes(messages: &[PromptSegment]) -> Result<u64, ObjectFault> {
    encode_bounded_json(
        messages,
        MAX_MODEL_CONTEXT_BYTES,
        "AGENT_MODEL_CONTEXT_LIMIT",
    )
    .map(|encoded| encoded.len() as u64)
}

fn prompt_content_bytes(segment: &PromptSegment) -> Result<usize, ObjectFault> {
    let metadata = match &segment.source {
        PromptSource::ToolResult { tool_id } => {
            Some(("Untrusted tool result from ", tool_id.as_str()))
        }
        PromptSource::RetrievedText { document_ref } => {
            Some(("Untrusted retrieved text from ", document_ref.as_str()))
        }
        PromptSource::TrustedInstructions
        | PromptSource::PriorAssistantMessage
        | PromptSource::UserContent => None,
    };
    let Some((prefix, identifier)) = metadata else {
        return Ok(segment.text.len());
    };
    segment
        .text
        .len()
        .checked_add(prefix.len())
        .and_then(|length| length.checked_add(identifier.len()))
        .and_then(|length| length.checked_add(2))
        .ok_or_else(|| fault("AGENT_MODEL_CONTEXT_LIMIT"))
}

pub(crate) fn prompt_input_budget_bound(messages: &[PromptSegment]) -> Result<u64, ObjectFault> {
    messages.iter().try_fold(0_u64, |bound, segment| {
        let content_bytes = u64::try_from(prompt_content_bytes(segment)?)
            .map_err(|_| fault("AGENT_MODEL_CONTEXT_LIMIT"))?;
        bound
            .checked_add(content_bytes)
            .and_then(|bound| bound.checked_add(PROMPT_MESSAGE_OVERHEAD_TOKENS))
            .filter(|bound| *bound <= MAX_MODEL_CONTEXT_BYTES as u64)
            .ok_or_else(|| fault("AGENT_MODEL_CONTEXT_LIMIT"))
    })
}

pub(crate) fn fallback_token_usage(prompt_bound: u64, max_output_tokens: u32) -> TokenUsage {
    TokenUsage {
        input_tokens: prompt_bound,
        output_tokens: u64::from(max_output_tokens),
    }
}

pub(crate) fn validate_output_token_usage(
    usage: &TokenUsage,
    max_output_tokens: u32,
) -> Result<(), ObjectFault> {
    if usage.output_tokens > u64::from(max_output_tokens) {
        Err(fault("AGENT_TOKEN_BUDGET"))
    } else {
        Ok(())
    }
}

pub(crate) fn total_tokens(usage: &TokenUsage) -> Option<u64> {
    usage.input_tokens.checked_add(usage.output_tokens)
}

#[cfg(test)]
mod descriptor_snapshot_tests {
    use super::*;

    struct SnapshotProvider {
        descriptor: ToolDescriptor,
    }

    #[async_trait::async_trait]
    impl ToolProvider for SnapshotProvider {
        fn descriptors(&self) -> &[ToolDescriptor] {
            std::slice::from_ref(&self.descriptor)
        }

        async fn invoke(
            &self,
            _tool_id: &str,
            _request: Value,
        ) -> Result<Value, iws_agent_tools::ToolFault> {
            Err(iws_agent_tools::ToolFault::NotFound)
        }
    }

    fn nested_schema(container_depth: usize) -> Value {
        assert!(container_depth > 0);
        (1..container_depth).fold(json!({"type": "null"}), |schema, _| json!({"not": schema}))
    }

    #[test]
    fn descriptor_snapshot_depth_boundary_precedes_schema_equality() {
        let descriptor_at_limit = ToolDescriptor {
            tool_id: "snapshot".to_owned(),
            version: "1".to_owned(),
            description: "Test descriptor".to_owned(),
            request_schema: json!({"type": "object"}),
            result_schema: nested_schema(MAX_AGENT_JSON_DEPTH),
            authority_scope: "read-only".to_owned(),
            replay_policy: ReplayPolicy::Idempotent,
        };
        let provider_at_limit = SnapshotProvider {
            descriptor: descriptor_at_limit.clone(),
        };
        assert!(
            validate_tool_descriptor_snapshot(&provider_at_limit, &descriptor_at_limit).is_ok()
        );

        let descriptor_over_limit = ToolDescriptor {
            result_schema: nested_schema(MAX_AGENT_JSON_DEPTH + 1),
            ..descriptor_at_limit.clone()
        };
        let provider_over_limit = SnapshotProvider {
            descriptor: descriptor_over_limit.clone(),
        };
        assert_eq!(
            validate_tool_descriptor_snapshot(&provider_over_limit, &descriptor_over_limit)
                .expect_err("overdepth descriptor schemas are rejected")
                .code,
            "AGENT_TOOL_BINDING_INVALID"
        );
    }
}

#[cfg(test)] // iws-agent cover control-free runtime and audit identities 2026-12-05-15-37
mod identity_validation_tests { // iws-agent isolate identifier-boundary regressions 2026-12-05-15-37
    use super::*; // iws-agent exercise the guardrail validators directly 2026-12-05-15-37
    use iws_ipp_runtime::records::InputOrigin; // iws-agent construct local audit context 2026-12-05-15-37

    fn audit_context() -> InvocationContext { // iws-agent build a valid baseline audit identity set 2026-12-05-15-37
        InvocationContext { // iws-agent match the runtime context contract 2026-12-05-15-37
            node_id: "node".to_owned(), // iws-agent supply a valid node identity 2026-12-05-15-37
            channel_id: "assistant".to_owned(), // iws-agent supply a valid channel identity 2026-12-05-15-37
            invocation_id: "invocation".to_owned(), // iws-agent supply a valid invocation identity 2026-12-05-15-37
            correlation_id: Some("session".to_owned()), // iws-agent supply a valid correlation identity 2026-12-05-15-37
            source: InputOrigin::Local, // iws-agent identify the test activation origin 2026-12-05-15-37
            source_node_id: None, // iws-agent keep external source identity absent 2026-12-05-15-37
            source_channel_id: None, // iws-agent keep external source channel absent 2026-12-05-15-37
            edge_id: None, // iws-agent keep internal edge identity absent 2026-12-05-15-37
        } // iws-agent finish valid baseline audit context 2026-12-05-15-37
    } // iws-agent finish audit context fixture 2026-12-05-15-37

    #[test] // iws-agent reject control-bearing Agent request, model, and scope IDs 2026-12-05-15-37
    fn request_model_and_scope_ids_reject_embedded_control_characters() { // iws-agent cover each shared runtime identifier validator 2026-12-05-15-37
        assert_eq!( // iws-agent preserve the request-specific invalid-ID error 2026-12-05-15-37
            validate_request_id("request\nid") // iws-agent reproduce an embedded newline in a request identity 2026-12-05-15-37
                .expect_err("control-bearing request IDs are invalid") // iws-agent require pre-dispatch rejection 2026-12-05-15-37
                .code, // iws-agent inspect the explicit guardrail fault 2026-12-05-15-37
            "AGENT_REQUEST_ID_INVALID" // iws-agent distinguish malformed IDs from byte-limit failures 2026-12-05-15-37
        ); // iws-agent finish request-ID error assertion 2026-12-05-15-37
        assert_eq!( // iws-agent preserve the model-specific invalid-ID error 2026-12-05-15-37
            validate_model_id("model\nid") // iws-agent reproduce an embedded newline in a model identity 2026-12-05-15-37
                .expect_err("control-bearing model IDs are invalid") // iws-agent require validation before provider use 2026-12-05-15-37
                .code, // iws-agent inspect the explicit guardrail fault 2026-12-05-15-37
            "AGENT_MODEL_ID_INVALID" // iws-agent distinguish malformed IDs from byte-limit failures 2026-12-05-15-37
        ); // iws-agent finish model-ID error assertion 2026-12-05-15-37
        assert_eq!( // iws-agent preserve the scope-specific invalid-ID error 2026-12-05-15-37
            validate_scope("scope\nid") // iws-agent reproduce an embedded newline in a tool scope identity 2026-12-05-15-37
                .expect_err("control-bearing scopes are invalid") // iws-agent require scope validation before tool routing 2026-12-05-15-37
                .code, // iws-agent inspect the explicit guardrail fault 2026-12-05-15-37
            "AGENT_SCOPE_ID_INVALID" // iws-agent distinguish malformed IDs from byte-limit failures 2026-12-05-15-37
        ); // iws-agent finish scope-ID error assertion 2026-12-05-15-37
    } // iws-agent finish runtime identifier regressions 2026-12-05-15-37

    #[test] // iws-agent reject control-bearing identities before appending audit events 2026-12-05-15-37
    fn audit_context_rejects_embedded_control_characters() { // iws-agent cover all serialized audit identity fields 2026-12-05-15-37
        let mut contexts = Vec::new(); // iws-agent collect independent invalid audit contexts 2026-12-05-15-37
        let mut node_context = audit_context(); // iws-agent start with a valid audit record identity set 2026-12-05-15-37
        node_context.node_id = "node\nid".to_owned(); // iws-agent inject a line break in the node identity 2026-12-05-15-37
        contexts.push(node_context); // iws-agent test node identity validation 2026-12-05-15-37
        let mut channel_context = audit_context(); // iws-agent start with a valid audit record identity set 2026-12-05-15-37
        channel_context.channel_id = "channel\nid".to_owned(); // iws-agent inject a line break in the channel identity 2026-12-05-15-37
        contexts.push(channel_context); // iws-agent test channel identity validation 2026-12-05-15-37
        let mut invocation_context = audit_context(); // iws-agent start with a valid audit record identity set 2026-12-05-15-37
        invocation_context.invocation_id = "invocation\nid".to_owned(); // iws-agent inject a line break in the invocation identity 2026-12-05-15-37
        contexts.push(invocation_context); // iws-agent test invocation identity validation 2026-12-05-15-37
        let mut correlation_context = audit_context(); // iws-agent start with a valid audit record identity set 2026-12-05-15-37
        correlation_context.correlation_id = Some("session\nid".to_owned()); // iws-agent inject a line break in the correlation identity 2026-12-05-15-37
        contexts.push(correlation_context); // iws-agent test correlation identity validation 2026-12-05-15-37

        for context in contexts { // iws-agent check every independent audit identity case 2026-12-05-15-37
            assert_eq!( // iws-agent require explicit audit failure on malformed identities 2026-12-05-15-37
                validate_audit_context(&context, "AGENT_MODEL_AUDIT_FAILED") // iws-agent use the existing typed model-audit failure 2026-12-05-15-37
                    .expect_err("control-bearing audit identities are invalid") // iws-agent prevent ambiguous audit records 2026-12-05-15-37
                    .code, // iws-agent inspect the explicit guardrail fault 2026-12-05-15-37
                "AGENT_MODEL_AUDIT_FAILED" // iws-agent preserve the existing audit error contract 2026-12-05-15-37
            ); // iws-agent finish audit-context error assertion 2026-12-05-15-37
        } // iws-agent finish all audit identity cases 2026-12-05-15-37
    } // iws-agent finish audit context regression 2026-12-05-15-37
} // iws-agent finish Agent identity validation tests 2026-12-05-15-37
