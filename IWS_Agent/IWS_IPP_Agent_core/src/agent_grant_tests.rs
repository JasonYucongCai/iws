use super::*; // iws-agent reuse the validated Agent test manifest 2026-12-02-15-02
use std::collections::HashMap; // iws-agent keep test grant handles keyed by run scope 2026-12-02-15-02
use std::sync::atomic::{AtomicUsize, Ordering}; // iws-agent count mock audit records deterministically 2026-12-02-15-02
use std::sync::Mutex; // iws-agent protect test-only provider and audit records 2026-12-02-15-02
use std::time::Duration; // iws-agent bound local Executor test calls 2026-12-02-15-02

use async_trait::async_trait; // iws-agent implement deterministic local providers 2026-12-02-15-02
use iws_agent_tools::{ReplayPolicy, ToolDescriptor, ToolFault, ToolProvider}; // iws-agent test exact bound tool contracts 2026-12-02-15-02
use iws_agent_tools::{ // iws-agent share Agent and Executor grant-segment assertions 2026-12-04-19-18
    is_valid_tool_resource_segment, // iws-agent exercise the same preflight used by core and MCP 2026-12-04-19-18
    MAX_TOOL_ID_BYTES, // iws-agent verify the tool-ID alias uses the resource segment bound 2026-12-04-19-18
    MAX_TOOL_RESOURCE_SEGMENT_BYTES, // iws-agent compare the shared bound with IPP ResourcePath 2026-12-04-19-18
}; // iws-agent finish cross-layer grant segment imports 2026-12-04-19-18
use iws_agentic::manifest::{ReplayPolicy as ManifestReplay, ToolContract, UntrustedInputKind}; // iws-agent declare tool results untrusted in fixtures 2026-12-02-15-02
use iws_ipp_runtime::authorization::{ // iws-agent exercise Executor-scoped grants without granting new tools 2026-12-02-15-02
    AuthorizationRequest, BranchPath, EffectReservation, GrantDecision, GrantDecisionEvidence, // iws-agent inspect scoped grant decisions and reservations 2026-12-02-15-02
    GrantFault, // iws-agent verify root grants are removed after final settlement 2026-12-02-15-41
    GrantHandle, GrantLevel, GrantOperation, GrantPolicyGuard, GrantSpec, IncidenceId, // iws-agent bind and inspect per-incidence roots 2026-12-02-15-02
    IncidencePin, // iws-agent forward detached-route lifetime through the test policy 2026-12-02-15-41
    PolicyInvocation, ResourcePath, // iws-agent use the runtime's structured policy scope 2026-12-02-15-02
}; // iws-agent finish grant test imports 2026-12-02-15-02
use iws_ipp_runtime::executor::{Executor, ExecutorConfig}; // iws-agent invoke AgentObjects through the real Executor boundary 2026-12-02-15-02
use iws_ipp_runtime::ports::{ // iws-agent record policy, Agent, and model audit evidence 2026-12-02-15-02
    AgentModelRoundAuditEvent, AgentToolAuditEvent, AuditEvent, AuditFault, AuditReceipt, AuditStage, // iws-agent retain append-only fixture events 2026-12-02-15-02
    AuditStore, DispatchFault, ObjectFault, OutputDispatcher, PolicyFault, PolicyGuard, // iws-agent provide local Executor ports 2026-12-02-15-02
}; // iws-agent finish port imports 2026-12-02-15-02
use iws_ipp_runtime::records::{DispatchMessage, DispatchReceipt, InputOrigin, InvocationContext, InvocationInput}; // iws-agent keep incidence outside Object payload 2026-12-02-15-02
use iws_llm::turns::{ModelTurn, ToolCall, TurnMessage, TurnResponse}; // iws-agent exercise deterministic proposal continuations 2026-12-02-15-02
use iws_llm::{BackendCapabilities, FinishReason, ModelBackend, ModelFault, ModelRequest, ModelResponse, TokenUsage}; // iws-agent avoid live provider calls 2026-12-02-15-02
use crate::families::AgentKind; // iws-agent select the existing Copilot family policy 2026-12-02-15-02
use crate::control_loop::TurnControl; // iws-agent race cancellation against effect admission 2026-12-02-15-02
use sha2::Digest; // iws-agent calculate the same content-free argument digest as IPP audit 2026-12-02-15-02
use serde_json::{Value, json}; // iws-agent use bounded local test values 2026-12-02-15-02
use tokio::sync::Notify; // iws-agent hold provider settlement for lease assertions 2026-12-02-15-02

const TOOL_ID: &str = "read_data"; // iws-agent pin the tested manifested tool 2026-12-02-15-02
const TOOL_VERSION: &str = "1"; // iws-agent pin the tested descriptor contract 2026-12-02-15-02
const TOOL_SCOPE: &str = "read-only:case"; // iws-agent use an explicit read-only resource scope 2026-12-02-15-02

#[test] // iws-agent verify the Agent identifier bound fits the IPP grant segment contract 2026-12-04-19-18
fn tool_id_limit_matches_executor_grant_resource_segment_limit() { // iws-agent prevent accepted tool IDs from failing grant scope construction 2026-12-04-19-18
    let exact = "x".repeat(MAX_TOOL_ID_BYTES); // iws-agent exercise the documented Agent tool ID boundary 2026-12-04-19-18
    assert!(ResourcePath::new([exact.as_str()]).is_ok()); // iws-agent require the Executor to accept the full Agent limit 2026-12-04-19-18
    let over = format!("{exact}x"); // iws-agent test the first byte beyond the Agent tool ID limit 2026-12-04-19-18
    assert!(ResourcePath::new([over.as_str()]).is_err()); // iws-agent verify IPP rejects segments outside its scope bound 2026-12-04-19-18
} // iws-agent finish cross-layer grant segment regression 2026-12-04-19-18

#[test] // iws-agent verify Agent resource bounds match Executor grant segments 2026-12-04-19-18
fn tool_resource_segment_limit_matches_executor_grants() { // iws-agent prevent accepted metadata from failing grant scope construction 2026-12-04-19-18
    assert_eq!(MAX_TOOL_ID_BYTES, MAX_TOOL_RESOURCE_SEGMENT_BYTES); // iws-agent keep public tool IDs inside the Executor's path bound 2026-12-04-19-18
    let exact = "x".repeat(MAX_TOOL_RESOURCE_SEGMENT_BYTES); // iws-agent exercise the shared inclusive resource-segment boundary 2026-12-04-19-18
    assert!(is_valid_tool_resource_segment(&exact)); // iws-agent accept the exact IPP component limit 2026-12-04-19-18
    assert!(ResourcePath::new([exact.as_str()]).is_ok()); // iws-agent require IPP to represent the exact Agent metadata limit 2026-12-04-19-18
    let over = format!("{exact}x"); // iws-agent test the first byte beyond the shared segment limit 2026-12-04-19-18
    assert!(!is_valid_tool_resource_segment(&over)); // iws-agent reject metadata beyond the shared segment ceiling 2026-12-04-19-18
    assert!(ResourcePath::new([over.as_str()]).is_err()); // iws-agent verify IPP rejects segments outside its scope bound 2026-12-04-19-18
    assert!(!is_valid_tool_resource_segment("bad\nscope")); // iws-agent reject control characters forbidden by ResourcePath 2026-12-04-19-18
} // iws-agent finish shared grant-resource segment regression 2026-12-04-19-18

struct GrantToolProvider { // iws-agent record only dispatches that pass Executor grant checks 2026-12-02-15-02
    descriptor: ToolDescriptor, // iws-agent expose one manifest-bound descriptor 2026-12-02-15-02
    calls: Mutex<Vec<(String, String, Value)>>, // iws-agent capture exact run scope and arguments 2026-12-02-15-02
    gate_label: Option<String>, // iws-agent pause a selected provider result for interleaving tests 2026-12-02-15-02
    started: Option<Arc<Notify>>, // iws-agent signal that the provider call is in flight 2026-12-02-15-02
    release: Option<Arc<Notify>>, // iws-agent control local provider settlement 2026-12-02-15-02
} // iws-agent finish grant-aware mock provider state 2026-12-02-15-02

impl GrantToolProvider { // iws-agent build local fixtures without external tools 2026-12-02-15-02
    fn new(gate_label: Option<&str>, started: Option<Arc<Notify>>, release: Option<Arc<Notify>>) -> Self { // iws-agent configure optional deterministic provider delay 2026-12-02-15-02
        Self { // iws-agent construct the single-tool provider 2026-12-02-15-02
            descriptor: tool_descriptor(), // iws-agent bind the exact schema and authority contract 2026-12-02-15-02
            calls: Mutex::new(Vec::new()), // iws-agent start with no provider side effects 2026-12-02-15-02
            gate_label: gate_label.map(str::to_owned), // iws-agent select the request to pause 2026-12-02-15-02
            started, // iws-agent retain the optional local start signal 2026-12-02-15-02
            release, // iws-agent retain the optional local settlement signal 2026-12-02-15-02
        } // iws-agent finish provider construction 2026-12-02-15-02
    } // iws-agent finish GrantToolProvider::new 2026-12-02-15-02

    fn calls(&self) -> Vec<(String, String, Value)> { // iws-agent expose a stable test snapshot 2026-12-02-15-02
        self.calls.lock().expect("provider calls lock").clone() // iws-agent return recorded calls without sharing mutable state 2026-12-02-15-02
    } // iws-agent finish provider call snapshot 2026-12-02-15-02

    async fn record_call(&self, scope: &str, tool_id: &str, request: Value) -> Result<Value, ToolFault> { // iws-agent capture only dispatched provider work 2026-12-02-15-02
        self.calls.lock().expect("provider calls lock").push((scope.to_owned(), tool_id.to_owned(), request.clone())); // iws-agent retain exact dispatch scope and arguments 2026-12-02-15-02
        if self.gate_label.as_deref() == request.get("label").and_then(Value::as_str) { // iws-agent pause only the selected run's provider call 2026-12-02-15-02
            if let Some(started) = &self.started { // iws-agent signal provider admission 2026-12-02-15-02
                started.notify_one(); // iws-agent let the test inspect the active grant lease 2026-12-02-15-02
            } // iws-agent finish optional start notification 2026-12-02-15-02
            if let Some(release) = &self.release { // iws-agent wait for explicit local settlement 2026-12-02-15-02
                release.notified().await; // iws-agent hold the provider future without a network call 2026-12-02-15-02
            } // iws-agent finish optional provider gate 2026-12-02-15-02
        } // iws-agent finish selected provider pause 2026-12-02-15-02
        Ok(json!({"label": request.get("label").cloned().unwrap_or(Value::Null)})) // iws-agent return a schema-valid local result 2026-12-02-15-02
    } // iws-agent finish mock provider dispatch 2026-12-02-15-02
} // iws-agent finish GrantToolProvider 2026-12-02-15-02

#[async_trait] // iws-agent implement the existing bounded tool provider contract 2026-12-02-15-02
impl ToolProvider for GrantToolProvider { // iws-agent expose one deterministic local tool 2026-12-02-15-02
    fn descriptors(&self) -> &[ToolDescriptor] { // iws-agent report the registered descriptor snapshot 2026-12-02-15-02
        std::slice::from_ref(&self.descriptor) // iws-agent expose only the declared test tool 2026-12-02-15-02
    } // iws-agent finish descriptor query 2026-12-02-15-02

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> { // iws-agent retain the required legacy method 2026-12-02-15-02
        self.record_call("legacy", tool_id, request).await // iws-agent route direct calls through the same fixture recorder 2026-12-02-15-02
    } // iws-agent finish direct mock invocation 2026-12-02-15-02

    async fn invoke_in(&self, scope: &str, tool_id: &str, request: Value) -> Result<Value, ToolFault> { // iws-agent record the run-private tool scope 2026-12-02-15-02
        self.record_call(scope, tool_id, request).await // iws-agent return the same-call result to its owning Agent run 2026-12-02-15-02
    } // iws-agent finish scoped mock invocation 2026-12-02-15-02
} // iws-agent finish ToolProvider fixture 2026-12-02-15-02

struct GrantBackend { // iws-agent script one tool proposal and one final response per turn 2026-12-02-15-02
    tool_call: Option<ToolCall>, // iws-agent choose an allowed or undeclared model proposal 2026-12-02-15-02
    final_content: String, // iws-agent give each interleaved run distinct completion text 2026-12-02-15-02
    fail_first_round: bool, // iws-agent inject a typed local model-provider fault 2026-12-02-15-41
    rounds: AtomicUsize, // iws-agent advance deterministic responses per Agent turn 2026-12-02-15-02
    conversations: Mutex<Vec<Vec<TurnMessage>>>, // iws-agent capture result ownership by model round 2026-12-02-15-02
    prompts: Mutex<Vec<Vec<String>>>, // iws-agent inspect prompt data for protected incidence leakage 2026-12-02-15-02
} // iws-agent finish scripted backend state 2026-12-02-15-02

impl GrantBackend { // iws-agent construct a local model fixture 2026-12-02-15-02
    fn conversations(&self) -> Vec<Vec<TurnMessage>> { // iws-agent snapshot local model inputs 2026-12-02-15-02
        self.conversations.lock().expect("conversation lock").clone() // iws-agent avoid exposing mutable test state 2026-12-02-15-02
    } // iws-agent finish conversation snapshot 2026-12-02-15-02

    fn prompts(&self) -> Vec<Vec<String>> { // iws-agent snapshot submitted prompt segments 2026-12-02-15-02
        self.prompts.lock().expect("prompt lock").clone() // iws-agent keep each test backend's prompt record private 2026-12-02-15-02
    } // iws-agent finish prompt snapshot 2026-12-02-15-02
} // iws-agent finish GrantBackend state 2026-12-02-15-02

#[async_trait] // iws-agent implement the deterministic multi-round model boundary 2026-12-02-15-02
impl ModelBackend for GrantBackend { // iws-agent use only local scripted responses 2026-12-02-15-02
    fn backend_id(&self) -> &str { // iws-agent provide a stable backend identity 2026-12-02-15-02
        "grant-test" // iws-agent keep audit metadata deterministic 2026-12-02-15-02
    } // iws-agent finish backend identity 2026-12-02-15-02

    fn capabilities(&self) -> BackendCapabilities { // iws-agent declare the test's native tool support 2026-12-02-15-02
        BackendCapabilities { buffered_output: true, structured_output: false, tool_calls: true, cancellation: false } // iws-agent report only exercised local capabilities 2026-12-02-15-02
    } // iws-agent finish backend capabilities 2026-12-02-15-02

    async fn complete(&self, _request: ModelRequest) -> Result<ModelResponse, ModelFault> { // iws-agent reject unsupported one-shot calls in this fixture 2026-12-02-15-02
        Err(ModelFault::InvalidRequest("grant fixture requires turn calls".to_owned())) // iws-agent prevent accidental non-scripted behavior 2026-12-02-15-02
    } // iws-agent finish unsupported one-shot path 2026-12-02-15-02

    async fn complete_turn(&self, turn: ModelTurn) -> Result<TurnResponse, ModelFault> { // iws-agent return one proposal and its matching continuation 2026-12-02-15-02
        let round = self.rounds.fetch_add(1, Ordering::SeqCst); // iws-agent assign a deterministic round number 2026-12-02-15-02
        if self.fail_first_round && round == 0 { return Err(ModelFault::InvalidRequest("scripted provider fault".to_owned())); } // iws-agent surface a provider fault before any tool effect 2026-12-02-15-41
        self.conversations.lock().expect("conversation lock").push(turn.conversation.clone()); // iws-agent capture each run's own tool result 2026-12-02-15-02
        self.prompts.lock().expect("prompt lock").push(turn.request.messages.iter().map(|segment| segment.text.clone()).collect()); // iws-agent record prompt text for protected-ID checks 2026-12-02-15-02
        let (content, tool_calls) = if round == 0 { // iws-agent propose the tool only on the first round 2026-12-02-15-02
            (String::new(), self.tool_call.clone().into_iter().collect()) // iws-agent let the runtime observe the action before completion 2026-12-02-15-02
        } else { // iws-agent complete after receiving its own tool result or denial 2026-12-02-15-02
            (self.final_content.clone(), Vec::new()) // iws-agent return the configured final answer 2026-12-02-15-02
        }; // iws-agent finish deterministic response selection 2026-12-02-15-02
        Ok(TurnResponse { // iws-agent return a typed local model response 2026-12-02-15-02
            response: ModelResponse { // iws-agent preserve the exact request identity 2026-12-02-15-02
                request_id: turn.request.request_id, // iws-agent reply to the owning round 2026-12-02-15-02
                content, // iws-agent return only scripted output 2026-12-02-15-02
                finish_reason: FinishReason::Stop, // iws-agent mark the local response complete 2026-12-02-15-02
                usage: Some(TokenUsage { input_tokens: 1, output_tokens: 1 }), // iws-agent keep usage within the small fixture budget 2026-12-02-15-02
            }, // iws-agent finish response construction 2026-12-02-15-02
            tool_calls, // iws-agent return the proposal only on the first round 2026-12-02-15-02
            continuation: Value::Null, // iws-agent provide no provider-specific state 2026-12-02-15-02
        }) // iws-agent finish scripted response 2026-12-02-15-02
    } // iws-agent finish GrantBackend::complete_turn 2026-12-02-15-02
} // iws-agent finish ModelBackend fixture 2026-12-02-15-02

#[derive(Default)] // iws-agent capture both IPP and Agent evidence locally 2026-12-02-15-02
struct GrantAudit { // iws-agent make audit persistence observable in tests 2026-12-02-15-02
    ipp_events: Mutex<Vec<AuditEvent>>, // iws-agent retain incidence-scoped policy events 2026-12-02-15-02
    agent_events: Mutex<Vec<AgentToolAuditEvent>>, // iws-agent retain Agent proposal and outcome events 2026-12-02-15-02
    model_events: Mutex<Vec<AgentModelRoundAuditEvent>>, // iws-agent satisfy the shared model-round audit port 2026-12-02-15-02
    sequence: AtomicUsize, // iws-agent return deterministic receipt sequence numbers 2026-12-02-15-02
    revoke_after_effect_allow: Mutex<Option<Arc<CapturingGrantPolicy>>>, // iws-agent model revocation during the reservation audit await 2026-12-02-15-02
    cancel_after_effect_allow: Mutex<Option<TurnControl>>, // iws-agent model cancellation during the reservation audit await 2026-12-02-15-02
} // iws-agent finish recording audit store 2026-12-02-15-02

impl GrantAudit { // iws-agent expose recorded local audit snapshots 2026-12-02-15-02
    fn receipt(&self) -> AuditReceipt { // iws-agent create a deterministic test receipt 2026-12-02-15-02
        let sequence = self.sequence.fetch_add(1, Ordering::SeqCst) as u64 + 1; // iws-agent advance the shared append sequence 2026-12-02-15-02
        AuditReceipt { sequence, event_digest: format!("digest-{sequence}"), previous_digest: None } // iws-agent return a minimal valid receipt 2026-12-02-15-02
    } // iws-agent finish local receipt construction 2026-12-02-15-02

    fn ipp_events(&self) -> Vec<AuditEvent> { // iws-agent snapshot IPP policy evidence 2026-12-02-15-02
        self.ipp_events.lock().expect("IPP audit lock").clone() // iws-agent keep test assertions independent from the store 2026-12-02-15-02
    } // iws-agent finish IPP audit snapshot 2026-12-02-15-02

    fn revoke_after_allow(&self, policy: Arc<CapturingGrantPolicy>) { // iws-agent coordinate revocation after reserve but before commit 2026-12-02-15-02
        *self.revoke_after_effect_allow.lock().expect("revocation hook lock") = Some(policy); // iws-agent bind the audit callback to the test's grant manager 2026-12-02-15-02
    } // iws-agent finish post-reservation revoke setup 2026-12-02-15-02

    fn cancel_after_allow(&self, control: TurnControl) { // iws-agent coordinate cancellation after reserve but before commit 2026-12-02-15-02
        *self.cancel_after_effect_allow.lock().expect("cancellation hook lock") = Some(control); // iws-agent bind the audit callback to the active Agent control 2026-12-02-15-02
    } // iws-agent finish post-reservation cancellation setup 2026-12-02-15-02
} // iws-agent finish GrantAudit helpers 2026-12-02-15-02

#[async_trait] // iws-agent implement only deterministic in-memory audit methods 2026-12-02-15-02
impl AuditStore for GrantAudit { // iws-agent share audit state with Executor and Agent 2026-12-02-15-02
    async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> { // iws-agent record scoped grant and Executor events 2026-12-02-15-02
        let revoke_scope = if event.detail_code.as_deref() == Some("IPP_AGENT_TOOL_GRANT_ALLOWED") { // iws-agent target only the per-tool reservation audit event 2026-12-02-15-02
            event.correlation_id.clone() // iws-agent select the owning run without using model data 2026-12-02-15-02
        } else { // iws-agent leave channel policy and other events untouched 2026-12-02-15-02
            None // iws-agent do not revoke for unrelated audit stages 2026-12-02-15-02
        }; // iws-agent finish deterministic revocation target selection 2026-12-02-15-02
        self.ipp_events.lock().map_err(|_| AuditFault::Unavailable)?.push(event); // iws-agent append without holding a lock across await 2026-12-02-15-02
        if let Some(scope) = revoke_scope.as_deref() { // iws-agent revoke after the grant is reserved and allow evidence is appended 2026-12-02-15-02
            if let Some(policy) = self.revoke_after_effect_allow.lock().map_err(|_| AuditFault::Unavailable)?.clone() { // iws-agent read the test-only one-shot policy hook 2026-12-02-15-02
                policy.revoke(&scope); // iws-agent force the final commit check to observe revocation 2026-12-02-15-02
            } // iws-agent finish optional post-reservation revocation 2026-12-02-15-02
        } // iws-agent finish audit-triggered revocation 2026-12-02-15-02
        if revoke_scope.is_some() { // iws-agent apply cancellation only to the scoped Agent-grant event 2026-12-02-15-02
            if let Some(control) = self.cancel_after_effect_allow.lock().map_err(|_| AuditFault::Unavailable)?.clone() { // iws-agent read the test-only cancellation hook 2026-12-02-15-02
                control.cancel(); // iws-agent accept cancellation while grant audit is awaited 2026-12-02-15-02
            } // iws-agent finish optional cancellation injection 2026-12-02-15-02
        } // iws-agent finish audit-triggered cancellation 2026-12-02-15-02
        Ok(self.receipt()) // iws-agent acknowledge durable fixture append 2026-12-02-15-02
    } // iws-agent finish IPP audit append 2026-12-02-15-02

    async fn append_agent_tool_event(&self, event: AgentToolAuditEvent) -> Result<AuditReceipt, AuditFault> { // iws-agent record Agent authorization and settlement 2026-12-02-15-02
        event.validate()?; // iws-agent enforce the production audit event bounds 2026-12-02-15-02
        self.agent_events.lock().map_err(|_| AuditFault::Unavailable)?.push(event); // iws-agent keep Agent events in the test chain 2026-12-02-15-02
        Ok(self.receipt()) // iws-agent acknowledge the Agent event append 2026-12-02-15-02
    } // iws-agent finish Agent tool audit append 2026-12-02-15-02

    async fn append_agent_model_round_event(&self, event: AgentModelRoundAuditEvent) -> Result<AuditReceipt, AuditFault> { // iws-agent satisfy mandatory Agent model evidence 2026-12-02-15-02
        event.validate()?; // iws-agent enforce the production model audit bounds 2026-12-02-15-02
        self.model_events.lock().map_err(|_| AuditFault::Unavailable)?.push(event); // iws-agent record model evidence locally 2026-12-02-15-02
        Ok(self.receipt()) // iws-agent acknowledge the model event append 2026-12-02-15-02
    } // iws-agent finish model-round audit append 2026-12-02-15-02
} // iws-agent finish GrantAudit implementation 2026-12-02-15-02

struct NoDispatch; // iws-agent exercise an Executor with no external routes 2026-12-02-15-02

#[async_trait] // iws-agent provide a local no-route dispatcher 2026-12-02-15-02
impl OutputDispatcher for NoDispatch { // iws-agent keep the test profile disconnected 2026-12-02-15-02
    async fn dispatch(&self, _message: DispatchMessage) -> Result<Vec<DispatchReceipt>, DispatchFault> { // iws-agent implement the bounded routing port 2026-12-02-15-02
        Ok(Vec::new()) // iws-agent report no external delivery 2026-12-02-15-02
    } // iws-agent finish no-route dispatch 2026-12-02-15-02
} // iws-agent finish NoDispatch 2026-12-02-15-02

struct CapturingGrantPolicy { // iws-agent observe separate roots while delegating decisions to IPP 2026-12-02-15-02
    inner: Arc<GrantPolicyGuard>, // iws-agent use the production grant manager 2026-12-02-15-02
    roots: Mutex<HashMap<String, GrantHandle>>, // iws-agent map test sessions to opaque handles, not prompts 2026-12-02-15-02
} // iws-agent finish test policy wrapper state 2026-12-02-15-02

impl CapturingGrantPolicy { // iws-agent inspect or revoke one test run's root 2026-12-02-15-02
    fn new(budget: u64) -> Arc<Self> { // iws-agent configure a finite independent effect budget per root 2026-12-02-15-02
        let channel = ResourcePath::new(["channel", "node", "assistant"]).expect("channel scope"); // iws-agent allow the admitted Object invocation 2026-12-02-15-02
        let tool = ResourcePath::new(["channel", "node", "assistant", "tool", TOOL_ID, "descriptor", TOOL_VERSION, "mode", "agent", "scope", TOOL_SCOPE]).expect("tool scope"); // iws-agent allow exactly the bound tool descriptor, mode, and authority 2026-12-02-15-02
        let spec = GrantSpec::new(GrantLevel::Execute, [GrantOperation::Invoke], [channel, tool], BranchPath::root(), None, Some(budget)).expect("valid root and local grants"); // iws-agent retain explicit operation/resource/budget limits 2026-12-02-15-02
        let inner = Arc::new(GrantPolicyGuard::new(spec.clone(), spec).expect("compatible grant policies")); // iws-agent bind the same trusted ceiling at root and receiver 2026-12-02-15-02
        Arc::new(Self { inner, roots: Mutex::new(HashMap::new()) }) // iws-agent create a test-only identity index 2026-12-02-15-02
    } // iws-agent finish CapturingGrantPolicy::new 2026-12-02-15-02

    fn root_for(&self, scope: &str) -> GrantHandle { // iws-agent retrieve only the test's opaque run handle 2026-12-02-15-02
        self.roots.lock().expect("root map lock").get(scope).expect("admitted root").clone() // iws-agent keep grant IDs out of Agent inputs 2026-12-02-15-02
    } // iws-agent finish root handle lookup 2026-12-02-15-02

    fn budget_for(&self, scope: &str) -> iws_ipp_runtime::authorization::GrantBudgetSnapshot { // iws-agent inspect a run-private budget snapshot 2026-12-02-15-02
        self.inner.budget_snapshot(&self.root_for(scope)).expect("root budget") // iws-agent query the selected root's budget only 2026-12-02-15-02
    } // iws-agent finish budget snapshot lookup 2026-12-02-15-02

    fn revoke(&self, scope: &str) { // iws-agent revoke one admitted root in the deterministic race fixture 2026-12-02-15-02
        self.inner.revoke(&self.root_for(scope)).expect("root revocation"); // iws-agent exercise the production ancestor-revocation check 2026-12-02-15-02
    } // iws-agent finish root revocation fixture 2026-12-02-15-02
} // iws-agent finish CapturingGrantPolicy methods 2026-12-02-15-02

#[async_trait] // iws-agent delegate all decisions to the shared grant manager 2026-12-02-15-02
impl PolicyGuard for CapturingGrantPolicy { // iws-agent add only test observability around production grants 2026-12-02-15-02
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> { // iws-agent preserve the legacy adapter boundary 2026-12-02-15-02
        self.inner.authorize(context).await // iws-agent defer policy semantics to GrantPolicyGuard 2026-12-02-15-02
    } // iws-agent finish legacy authorize forwarding 2026-12-02-15-02

    async fn admit_root(&self, incidence: IncidenceId, context: &InvocationContext) -> Result<(), PolicyFault> { // iws-agent record an opaque handle for test assertions 2026-12-02-15-02
        self.inner.admit_root(incidence, context).await?; // iws-agent bind the actual Executor-assigned incidence 2026-12-02-15-02
        let handle = self.inner.root_handle(incidence).map_err(|_| PolicyFault::Unavailable)?; // iws-agent capture only the grant handle, not a caller-selected ID 2026-12-02-15-02
        let scope = context.correlation_id.as_deref().unwrap_or(&context.invocation_id).to_owned(); // iws-agent use the trusted test run label 2026-12-02-15-02
        self.roots.lock().map_err(|_| PolicyFault::Unavailable)?.insert(scope, handle); // iws-agent isolate handles by the admitted request 2026-12-02-15-02
        Ok(()) // iws-agent finish root admission 2026-12-02-15-02
    } // iws-agent finish grant root observation 2026-12-02-15-02

    async fn authorize_request(&self, invocation: &PolicyInvocation<'_>) -> Result<Option<GrantDecisionEvidence>, PolicyFault> { // iws-agent use the scoped Executor authorization path 2026-12-02-15-02
        self.inner.authorize_request(invocation).await // iws-agent preserve production decision and evidence 2026-12-02-15-02
    } // iws-agent finish scoped authorization forwarding 2026-12-02-15-02

    fn pin_incidence(&self, incidence: IncidenceId) -> Result<Option<IncidencePin>, PolicyFault> { // iws-agent forward route lifetime to the production grant manager 2026-12-02-15-41
        self.inner.retain_incidence(incidence).map(Some).map_err(|fault| match fault { // iws-agent retain only the admitted root's route lease 2026-12-02-15-41
            GrantFault::Unavailable => PolicyFault::Unavailable, // iws-agent preserve grant-state service failures 2026-12-02-15-41
            _ => PolicyFault::Denied, // iws-agent fail closed on invalid or closed route grants 2026-12-02-15-41
        }) // iws-agent finish route-pin fault mapping 2026-12-02-15-41
    } // iws-agent finish route-pin forwarding 2026-12-02-15-41

    fn finish_incidence(&self, incidence: IncidenceId) { // iws-agent forward root lifecycle to the production grant manager 2026-12-02-15-41
        self.inner.finish_incidence(incidence); // iws-agent request deferred cleanup after the root settles 2026-12-02-15-41
    } // iws-agent finish root lifecycle forwarding 2026-12-02-15-41

    fn reserve_agent_tool_effect(&self, incidence: IncidenceId, request: AuthorizationRequest, cost: u64) -> Result<Option<EffectReservation>, PolicyFault> { // iws-agent keep reservations in the current incidence root 2026-12-02-15-02
        self.inner.reserve_agent_tool_effect(incidence, request, cost) // iws-agent use the production atomic budget reservation 2026-12-02-15-02
    } // iws-agent finish effect reservation forwarding 2026-12-02-15-02
} // iws-agent finish CapturingGrantPolicy adapter 2026-12-02-15-02

struct BoundServiceGrantProvider { // iws-agent exercise allowed and revoked committed grants at service admission 2026-12-02-21-36
    service: Arc<iws_agent_tools::ipp_node::BasicToolNode>, // iws-agent route the Agent proposal through the real bound-service adapter 2026-12-02-21-36
    policy: Arc<CapturingGrantPolicy>, // iws-agent inspect and optionally revoke the Executor-owned test grant 2026-12-02-21-36
    revoke_scope: Option<String>, // iws-agent select only the root whose grant changes before service admission 2026-12-02-21-36
    budget_at_service: Arc<Mutex<HashMap<String, (iws_ipp_runtime::authorization::GrantBudgetSnapshot, iws_ipp_runtime::authorization::GrantBudgetSnapshot)>>>, // iws-agent compare effect accounting before and after service recheck 2026-12-02-21-36
} // iws-agent finish bound-service grant fixture 2026-12-02-21-36

#[async_trait] // iws-agent keep the bound-service grant regression fully offline 2026-12-02-21-36
impl ToolProvider for BoundServiceGrantProvider { // iws-agent wrap a real ServiceCaller-backed Agent tool 2026-12-02-21-36
    fn descriptors(&self) -> &[ToolDescriptor] { // iws-agent expose only the existing bound tool contract 2026-12-02-21-36
        self.service.descriptors() // iws-agent preserve the descriptor used by the Agent grant 2026-12-02-21-36
    } // iws-agent finish bound tool descriptor query 2026-12-02-21-36

    fn is_enabled(&self, tool_id: &str) -> bool { // iws-agent retain the service provider's existing availability 2026-12-02-21-36
        self.service.is_enabled(tool_id) // iws-agent do not widen target exposure in the test wrapper 2026-12-02-21-36
    } // iws-agent finish bound tool availability query 2026-12-02-21-36

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> { // iws-agent preserve direct provider compatibility 2026-12-02-21-36
        self.service.invoke(tool_id, request).await // iws-agent keep direct calls on the existing service path 2026-12-02-21-36
    } // iws-agent finish direct bound tool invocation 2026-12-02-21-36

    async fn invoke_in(&self, scope: &str, tool_id: &str, request: Value) -> Result<Value, ToolFault> { // iws-agent change one root only after Agent effect commit and before ServiceCaller 2026-12-02-21-36
        if self.revoke_scope.as_deref() == Some(scope) { // iws-agent target the designated revocation case only 2026-12-02-21-36
            self.policy.revoke(scope); // iws-agent simulate revocation at the exact service boundary 2026-12-02-21-36
        } // iws-agent finish optional post-commit revocation 2026-12-02-21-36
        let before = self.policy.budget_for(scope); // iws-agent snapshot the committed Agent effect before service admission 2026-12-02-21-36
        let result = self.service.invoke_in(scope, tool_id, request).await; // iws-agent enter the existing trusted ServiceCaller continuation 2026-12-02-21-36
        let after = self.policy.budget_for(scope); // iws-agent snapshot the same grant after service settlement but before Agent release 2026-12-02-21-36
        self.budget_at_service.lock().expect("service budget lock").insert(scope.to_owned(), (before, after)); // iws-agent retain both snapshots for no-double-charge assertions 2026-12-02-21-36
        result // iws-agent preserve the actual bound-service outcome 2026-12-02-21-36
    } // iws-agent finish bound-service invocation 2026-12-02-21-36
} // iws-agent finish bound-service provider wrapper 2026-12-02-21-36

struct RevokeBeforeTool { // iws-agent revoke only the current run before its tool reservation 2026-12-02-15-02
    policy: Arc<CapturingGrantPolicy>, // iws-agent keep revocation control outside model input 2026-12-02-15-02
} // iws-agent finish revocation hook state 2026-12-02-15-02

#[async_trait] // iws-agent use the existing trusted pre-tool hook 2026-12-02-15-02
impl crate::control_loop::LoopHooks for RevokeBeforeTool { // iws-agent simulate an operator revocation between rounds and dispatch 2026-12-02-15-02
    async fn before_tool(&self, scope: &str, _call: &ToolCall) -> Result<(), ObjectFault> { // iws-agent bind revocation to the owning run scope 2026-12-02-15-02
        self.policy.revoke(scope); // iws-agent revoke the Executor-bound root before effect admission 2026-12-02-15-02
        Ok(()) // iws-agent let the normal grant guard make the decision 2026-12-02-15-02
    } // iws-agent finish deterministic revocation hook 2026-12-02-15-02
} // iws-agent finish RevokeBeforeTool 2026-12-02-15-02

fn tool_descriptor() -> ToolDescriptor { // iws-agent define the one permitted fixture tool contract 2026-12-02-15-02
    ToolDescriptor { // iws-agent pin request/result schemas and authority metadata 2026-12-02-15-02
        tool_id: TOOL_ID.to_owned(), // iws-agent bind the public tool name 2026-12-02-15-02
        version: TOOL_VERSION.to_owned(), // iws-agent bind the contract revision 2026-12-02-15-02
        description: "Read a scoped test value".to_owned(), // iws-agent keep the test capability read-only 2026-12-02-15-02
        request_schema: json!({"type":"object","properties":{"label":{"type":"string"}},"required":["label"],"additionalProperties":false}), // iws-agent validate every proposed argument 2026-12-02-15-02
        result_schema: json!({"type":"object","properties":{"label":{"type":"string"}},"required":["label"],"additionalProperties":false}), // iws-agent validate provider results before continuation 2026-12-02-15-02
        authority_scope: TOOL_SCOPE.to_owned(), // iws-agent declare a precise read-only resource 2026-12-02-15-02
        replay_policy: ReplayPolicy::Idempotent, // iws-agent declare the fixture operation idempotent 2026-12-02-15-02
    } // iws-agent finish descriptor fixture 2026-12-02-15-02
} // iws-agent finish tool_descriptor 2026-12-02-15-02

fn tool_call(label: &str, tool_id: &str) -> ToolCall { // iws-agent build deterministic model proposals 2026-12-02-15-02
    ToolCall { // iws-agent preserve call identity across deliberately reused roots 2026-12-02-15-02
        call_id: "shared-call".to_owned(), // iws-agent reuse the same local call ID across runs 2026-12-02-15-02
        tool_id: tool_id.to_owned(), // iws-agent choose a manifested or undeclared capability 2026-12-02-15-02
        arguments: json!({"label": label}), // iws-agent keep per-run arguments distinguishable 2026-12-02-15-02
    } // iws-agent finish tool proposal 2026-12-02-15-02
} // iws-agent finish tool_call helper 2026-12-02-15-02

fn contract() -> ToolContract { // iws-agent bind the fixture descriptor into the Agent manifest 2026-12-02-15-02
    ToolContract { // iws-agent pin all authorization-relevant manifest fields 2026-12-02-15-02
        tool_id: TOOL_ID.to_owned(), // iws-agent bind exact tool identity 2026-12-02-15-02
        version: TOOL_VERSION.to_owned(), // iws-agent bind exact descriptor version 2026-12-02-15-02
        request_schema_ref: format!("tool://{TOOL_ID}/input"), // iws-agent bind the local request schema 2026-12-02-15-02
        result_schema_ref: format!("tool://{TOOL_ID}/output"), // iws-agent bind the local result schema 2026-12-02-15-02
        authority_scope: TOOL_SCOPE.to_owned(), // iws-agent preserve declared resource scope 2026-12-02-15-02
        replay_policy: ManifestReplay::Idempotent, // iws-agent retain the matching replay policy 2026-12-02-15-02
    } // iws-agent finish manifest tool contract 2026-12-02-15-02
} // iws-agent finish contract helper 2026-12-02-15-02

fn make_agent( // iws-agent compose a real AgentObject with an injected tool provider 2026-12-02-15-02
    provider: Arc<dyn ToolProvider>, // iws-agent admit concrete and bound-service providers through the same fixture 2026-12-02-21-02
    backend: Arc<GrantBackend>, // iws-agent isolate each model transcript 2026-12-02-15-02
    audit: Arc<GrantAudit>, // iws-agent write Agent and Executor evidence to one store 2026-12-02-15-02
    declared: bool, // iws-agent select whether the descriptor is in the manifest 2026-12-02-15-02
    hooks: Option<Arc<dyn crate::control_loop::LoopHooks>>, // iws-agent optionally inject trusted operator-side revocation 2026-12-02-15-02
) -> AgentObject { // iws-agent return a validated Object for Executor construction 2026-12-02-15-02
    let mut manifest = super::manifest(); // iws-agent start from the existing valid Agent test contract 2026-12-02-15-02
    manifest.execution_budget.max_steps = 3; // iws-agent leave a bounded observation round after the tool 2026-12-02-15-02
    manifest.execution_budget.timeout_ms = 10_000; // iws-agent bound the local test turn 2026-12-02-15-02
    manifest.execution_budget.max_tokens = Some(65_536); // iws-agent keep scripted usage below the budget 2026-12-02-15-02
    if declared { // iws-agent add only the explicitly selected tool binding 2026-12-02-15-02
        manifest.tool_contracts.push(contract()); // iws-agent bind manifest identity, schema, mode scope and replay policy 2026-12-02-15-02
        manifest.prompt_contract.untrusted_inputs.push(UntrustedInputKind::ToolResults); // iws-agent keep tool results untrusted 2026-12-02-15-02
    } // iws-agent finish manifest binding 2026-12-02-15-02
    let tools: Arc<dyn ToolProvider> = provider; // iws-agent expose only the configured provider catalog 2026-12-02-15-02
    let mut runtime = AgentRuntime::new(AgentKind::Copilot, AgentMode::Agent, tools).with_audit_store(audit); // iws-agent attach durable tool/model audit to the turn 2026-12-02-15-02
    if let Some(hooks) = hooks { // iws-agent apply only an explicitly supplied local test hook 2026-12-02-15-02
        runtime = runtime.with_hooks(hooks); // iws-agent keep revocation outside model-controlled data 2026-12-02-15-02
    } // iws-agent finish optional hook binding 2026-12-02-15-02
    let backend: Arc<dyn ModelBackend> = backend; // iws-agent bind the deterministic local backend 2026-12-02-15-02
    AgentObject::new(manifest, "grant-test-model", backend) // iws-agent build the processing Object 2026-12-02-15-02
        .expect("Agent manifest is valid") // iws-agent require valid declared input contracts 2026-12-02-15-02
        .with_runtime(runtime) // iws-agent bind the tested Agent runtime 2026-12-02-15-02
        .expect("Agent tool binding is valid") // iws-agent require descriptor/schema agreement before invocation 2026-12-02-15-02
} // iws-agent finish AgentObject construction 2026-12-02-15-02

fn make_executor(agent: AgentObject, policy: Arc<CapturingGrantPolicy>, audit: Arc<GrantAudit>) -> Executor { // iws-agent install the same grant guard and audit store used by Agent 2026-12-02-15-02
    let object: Arc<dyn ProcessingObject> = Arc::new(agent); // iws-agent bind the actual AgentObject behind the IPP port 2026-12-02-15-02
    let policy: Arc<dyn PolicyGuard> = policy; // iws-agent pass the trusted scoped grant guard to Executor 2026-12-02-15-02
    let audit_port: Arc<dyn AuditStore> = audit; // iws-agent share one append-only test audit boundary 2026-12-02-15-02
    Executor::new( // iws-agent exercise real root admission and Object task-local context 2026-12-02-15-02
        ExecutorConfig { // iws-agent configure a local channel with no external requirements 2026-12-02-15-02
            node_id: "node".to_owned(), // iws-agent bind the test node 2026-12-02-15-02
            channel_id: "assistant".to_owned(), // iws-agent match the Agent manifest owner channel 2026-12-02-15-02
            input_schema: json!({}), // iws-agent leave domain payload validation to the Object fixture 2026-12-02-15-02
            output_schema: json!({}), // iws-agent accept the Agent's versioned response envelope 2026-12-02-15-02
            checksum_algorithm: iws_ipp::definition::ChecksumAlgorithm::Sha256, // iws-agent use the existing supported digest 2026-12-02-15-02
            max_latency: Duration::from_secs(30), // iws-agent bound every Executor stage 2026-12-02-15-02
        }, // iws-agent finish local Executor configuration 2026-12-02-15-02
        object, // iws-agent pass the Agent Object to the Executor 2026-12-02-15-02
        policy, // iws-agent keep grant ownership inside the Executor 2026-12-02-15-02
        audit_port, // iws-agent require audit before effects 2026-12-02-15-02
        Arc::new(NoDispatch), // iws-agent keep this fixture disconnected 2026-12-02-15-02
    ) // iws-agent construct the real Executor boundary 2026-12-02-15-02
    .expect("Executor configuration is valid") // iws-agent fail the fixture if construction is invalid 2026-12-02-15-02
} // iws-agent finish Executor builder 2026-12-02-15-02

fn input(invocation_id: &str, scope: &str, message: &str) -> InvocationInput { // iws-agent construct an Executor-admitted local turn 2026-12-02-15-02
    InvocationInput { // iws-agent provide only declared Agent business input 2026-12-02-15-02
        context: InvocationContext { // iws-agent use validated transport context without incidence claims 2026-12-02-15-02
            node_id: "node".to_owned(), // iws-agent identify the receiving Executor 2026-12-02-15-02
            channel_id: "assistant".to_owned(), // iws-agent identify the bound Agent channel 2026-12-02-15-02
            invocation_id: invocation_id.to_owned(), // iws-agent deliberately allow reused local IDs across roots 2026-12-02-15-02
            correlation_id: Some(scope.to_owned()), // iws-agent isolate per-turn provider state 2026-12-02-15-02
            source: InputOrigin::Local, // iws-agent mark the trusted local activation 2026-12-02-15-02
            source_node_id: None, // iws-agent do not claim a foreign source 2026-12-02-15-02
            source_channel_id: None, // iws-agent do not claim a foreign channel 2026-12-02-15-02
            edge_id: None, // iws-agent do not invent an internal route 2026-12-02-15-02
        }, // iws-agent finish invocation context 2026-12-02-15-02
        payload: json!({"message": message, "history": []}), // iws-agent pass only declared Object input 2026-12-02-15-02
        expected_digest: None, // iws-agent let Executor compute the input digest 2026-12-02-15-02
    } // iws-agent finish local invocation input 2026-12-02-15-02
} // iws-agent finish input helper 2026-12-02-15-02

fn backend(label: &str, tool_id: &str, final_content: &str) -> Arc<GrantBackend> { // iws-agent create one isolated scripted model instance 2026-12-02-15-02
    Arc::new(GrantBackend { // iws-agent allocate fresh per-run response state 2026-12-02-15-02
        tool_call: Some(tool_call(label, tool_id)), // iws-agent propose the requested tool with run-specific arguments 2026-12-02-15-02
        final_content: final_content.to_owned(), // iws-agent keep final response ownership distinguishable 2026-12-02-15-02
        fail_first_round: false, // iws-agent keep ordinary scripted model runs successful 2026-12-02-15-41
        rounds: AtomicUsize::new(0), // iws-agent start at the first scripted round 2026-12-02-15-02
        conversations: Mutex::new(Vec::new()), // iws-agent capture this run's own continuation 2026-12-02-15-02
        prompts: Mutex::new(Vec::new()), // iws-agent capture prompt segments without external logging 2026-12-02-15-02
    }) // iws-agent finish scripted backend construction 2026-12-02-15-02
} // iws-agent finish backend helper 2026-12-02-15-02

fn tool_result(backend: &GrantBackend) -> String { // iws-agent extract the result observed by one model run 2026-12-02-15-02
    backend.conversations().iter().flatten().find_map(|message| match message { // iws-agent inspect recorded local conversation turns 2026-12-02-15-02
        TurnMessage::ToolResult { content, .. } => Some(content.clone()), // iws-agent select only a tool result message 2026-12-02-15-02
        _ => None, // iws-agent ignore unrelated conversation entries 2026-12-02-15-02
    }).expect("scripted model observes a tool result") // iws-agent require a settled result for the tested proposal 2026-12-02-15-02
} // iws-agent finish tool-result extraction 2026-12-02-15-02

#[tokio::test] // iws-agent verify the positive effect lease and argument/resource binding 2026-12-02-15-02
async fn executor_grant_pins_allowed_tool_effect_until_provider_settlement() { // iws-agent test the real Object/Executor dispatch path 2026-12-02-15-02
    let started = Arc::new(Notify::new()); // iws-agent pause the local provider after dispatch 2026-12-02-15-02
    let release = Arc::new(Notify::new()); // iws-agent release the provider deterministically 2026-12-02-15-02
    let provider = Arc::new(GrantToolProvider::new(Some("allowed"), Some(started.clone()), Some(release.clone()))); // iws-agent hold one tool result while its effect is active 2026-12-02-15-02
    let audit = Arc::new(GrantAudit::default()); // iws-agent record both Agent and IPP policy events 2026-12-02-15-02
    let policy = CapturingGrantPolicy::new(1); // iws-agent grant one effect unit per admitted root 2026-12-02-15-02
    let backend = backend("allowed", TOOL_ID, "allowed-final"); // iws-agent script one declared proposal 2026-12-02-15-02
    let agent = make_agent(provider.clone(), backend.clone(), audit.clone(), true, None); // iws-agent bind manifest, descriptor, mode, and audit 2026-12-02-15-02
    let executor = make_executor(agent, policy.clone(), audit.clone()); // iws-agent attach the Executor-owned GrantPolicyGuard 2026-12-02-15-02
    let task = tokio::spawn(async move { executor.execute_traced(input("turn", "allowed", "inspect")).await }); // iws-agent run through root admission and the active task local 2026-12-02-15-02
    started.notified().await; // iws-agent wait until the provider is in flight 2026-12-02-15-02
    let active_budget = policy.budget_for("allowed"); // iws-agent observe the protected run's live grant state 2026-12-02-15-02
    assert_eq!(active_budget.active_effects, 1); // iws-agent prove the committed reservation pins its grant 2026-12-02-15-02
    assert_eq!(active_budget.spent, 1); // iws-agent charge exactly one effect unit 2026-12-02-15-02
    let allow_event = audit.ipp_events().into_iter().find(|event| event.detail_code.as_deref() == Some("IPP_AGENT_TOOL_GRANT_ALLOWED")).expect("scoped allow event"); // iws-agent verify append-only policy evidence exists before settlement 2026-12-02-15-02
    assert_eq!(allow_event.stage, AuditStage::PolicyAllowed); // iws-agent distinguish grant authorization from tool result 2026-12-02-15-02
    assert_eq!(allow_event.policy_evidence.as_ref().unwrap().decision, GrantDecision::Allowed); // iws-agent verify the exact policy decision 2026-12-02-15-02
    assert_eq!(allow_event.policy_evidence.as_ref().unwrap().resource, vec!["channel", "node", "assistant", "tool", TOOL_ID, "descriptor", TOOL_VERSION, "mode", "agent", "scope", TOOL_SCOPE]); // iws-agent prove descriptor, mode, and scope bind the decision 2026-12-02-15-02
    let expected_digest = format!("{:x}", sha2::Sha256::digest(br#"{"label":"allowed"}"#)); // iws-agent compute the compact validated-argument digest 2026-12-02-15-02
    assert_eq!(allow_event.input_digest.as_deref(), Some(expected_digest.as_str())); // iws-agent prove raw arguments are represented only by their digest 2026-12-02-15-02
    release.notify_one(); // iws-agent allow provider settlement to continue 2026-12-02-15-02
    let (result, snapshot) = task.await.expect("Executor task joins"); // iws-agent await terminal provider settlement 2026-12-02-15-02
    assert_eq!(result.expect("authorized tool turn completes").output["message"], "allowed-final"); // iws-agent preserve the owning Agent's final response 2026-12-02-15-02
    let snapshot = snapshot.expect("root incidence snapshot"); // iws-agent recover the Executor-assigned root identity 2026-12-02-15-02
    assert_eq!(allow_event.incidence_number, Some(snapshot.id.number())); // iws-agent verify grant evidence uses the admitted incidence 2026-12-02-15-02
    let protected_id = snapshot.id.number().to_string(); // iws-agent retain the private ID only inside the test 2026-12-02-15-02
    assert!(!backend.prompts().iter().flatten().any(|text| text.contains(&protected_id) || text.contains("IPP_incidence"))); // iws-agent prove protected identity stays out of prompts 2026-12-02-15-02
    assert_eq!(policy.inner.root_handle(snapshot.id).err(), Some(GrantFault::UnknownGrant)); // iws-agent prove the settled Agent root grant is automatically removed 2026-12-02-15-41
    assert_eq!(provider.calls().len(), 1); // iws-agent prove the allowed tool dispatches exactly once 2026-12-02-15-02
    assert!(provider.calls().iter().all(|(_, _, arguments)| arguments.get("IPP_incidence").is_none())); // iws-agent prove protected identity stays out of tool JSON 2026-12-02-15-02
    assert_eq!(tool_result(&backend), r#"{"label":"allowed"}"#); // iws-agent prove the result returns to its originating turn 2026-12-02-15-02
} // iws-agent finish allowed effect lease regression 2026-12-02-15-02

#[tokio::test] // iws-agent verify root cleanup after a typed model-provider failure 2026-12-02-15-41
async fn model_provider_fault_releases_admitted_root_grant() { // iws-agent cover Agent failure settlement under the real Executor 2026-12-02-15-41
    let provider = Arc::new(GrantToolProvider::new(None, None, None)); // iws-agent keep tool dispatch local and observable 2026-12-02-15-50
    let audit = Arc::new(GrantAudit::default()); // iws-agent preserve the required failure audit path 2026-12-02-15-50
    let policy = CapturingGrantPolicy::new(1); // iws-agent bind one finite root grant 2026-12-02-15-50
    let mut backend = backend("model-fault", TOOL_ID, "unused"); // iws-agent start with the deterministic model fixture 2026-12-02-15-50
    Arc::get_mut(&mut backend).expect("backend is uniquely owned").fail_first_round = true; // iws-agent fail before proposing a tool effect 2026-12-02-15-50
    let agent = make_agent(provider.clone(), backend, audit.clone(), true, None); // iws-agent bind the manifested tool without dispatching it 2026-12-02-15-50
    let executor = make_executor(agent, policy.clone(), audit.clone()); // iws-agent execute through root grant admission 2026-12-02-15-50
    let (result, snapshot) = executor.execute_traced(input("turn", "model-fault", "inspect")).await; // iws-agent settle the provider fault through IPP 2026-12-02-15-50
    assert!(result.is_err()); // iws-agent preserve the typed model failure 2026-12-02-15-50
    let snapshot = snapshot.expect("admitted root snapshot"); // iws-agent recover the Executor-assigned root identity 2026-12-02-15-50
    assert_eq!(policy.inner.root_handle(snapshot.id).err(), Some(GrantFault::UnknownGrant)); // iws-agent prove failed Agent runs release their root 2026-12-02-15-50
} // iws-agent finish provider-fault grant cleanup regression 2026-12-02-15-41

#[tokio::test] // iws-agent verify timeout drops active Agent effects before root reclamation 2026-12-02-15-41
async fn timed_out_tool_future_releases_root_after_active_effect_drops() { // iws-agent exercise in-flight provider timeout cleanup 2026-12-02-15-41
    let started = Arc::new(Notify::new()); // iws-agent observe when the effect lease is committed 2026-12-02-15-50
    let release = Arc::new(Notify::new()); // iws-agent keep the local provider pending through timeout 2026-12-02-15-50
    let provider = Arc::new(GrantToolProvider::new(Some("tool-timeout"), Some(started.clone()), Some(release))); // iws-agent gate one declared tool call 2026-12-02-15-50
    let audit = Arc::new(GrantAudit::default()); // iws-agent retain bounded policy and outcome evidence 2026-12-02-15-50
    let policy = CapturingGrantPolicy::new(1); // iws-agent scope the one effect to this admitted root 2026-12-02-15-50
    let backend = backend("tool-timeout", TOOL_ID, "unused"); // iws-agent script the allowed tool proposal 2026-12-02-15-50
    let agent = make_agent(provider, backend, audit.clone(), true, None); // iws-agent bind the real Agent control loop 2026-12-02-15-50
    let executor = make_executor(agent, policy.clone(), audit); // iws-agent bind root cleanup to Executor completion 2026-12-02-15-50
    let (timed_out, active_effects) = tokio::time::timeout(Duration::from_secs(2), async { // iws-agent bound the deterministic setup wait 2026-12-02-15-50
        let execution = executor.execute_traced(input("turn", "tool-timeout", "inspect")); // iws-agent retain the execution future for cancellation 2026-12-02-15-50
        tokio::pin!(execution); // iws-agent keep the future movable only through its pinned handle 2026-12-02-15-50
        tokio::select! { // iws-agent wait for dispatch without hiding an early completion 2026-12-02-15-50
            _ = started.notified() => {}, // iws-agent continue once the provider holds the committed effect 2026-12-02-15-50
            _ = &mut execution => panic!("provider call completed before the timeout fixture"), // iws-agent reject an invalid timing fixture 2026-12-02-15-50
        } // iws-agent finish the controlled provider-wait selection 2026-12-02-15-50
        let active_effects = policy.budget_for("tool-timeout").active_effects; // iws-agent snapshot the still-running effect 2026-12-02-15-50
        let timed_out = tokio::time::timeout(Duration::from_millis(10), &mut execution).await.is_err(); // iws-agent cancel the held execution through a real timeout 2026-12-02-15-50
        (timed_out, active_effects) // iws-agent return evidence after the pinned future is dropped 2026-12-02-15-50
    }).await.expect("provider dispatch reached the controlled wait"); // iws-agent fail if the local path never reaches its effect 2026-12-02-15-50
    assert!(timed_out); // iws-agent prove the running provider call exceeded the test deadline 2026-12-02-15-50
    assert_eq!(active_effects, 1); // iws-agent prove the grant remained pinned before cancellation 2026-12-02-15-50
    assert_eq!(policy.inner.budget_snapshot(&policy.root_for("tool-timeout")).err(), Some(GrantFault::UnknownGrant)); // iws-agent prove cancellation drops the effect before root cleanup 2026-12-02-15-50
} // iws-agent finish timed-out effect cleanup regression 2026-12-02-15-41

#[tokio::test] // iws-agent verify revocation at the tool-effect boundary 2026-12-02-15-02
async fn revoked_executor_grant_withholds_tool_dispatch() { // iws-agent ensure a revoked root cannot authorize a provider call 2026-12-02-15-02
    let provider = Arc::new(GrantToolProvider::new(None, None, None)); // iws-agent record zero calls on denial 2026-12-02-15-02
    let audit = Arc::new(GrantAudit::default()); // iws-agent record the policy denial and Agent result 2026-12-02-15-02
    let policy = CapturingGrantPolicy::new(1); // iws-agent create a run-private grant with one unit 2026-12-02-15-02
    audit.revoke_after_allow(policy.clone()); // iws-agent revoke after reservation and allow audit but before effect commit 2026-12-02-15-02
    let backend = backend("revoked", TOOL_ID, "denial-observed"); // iws-agent continue after the failed tool result 2026-12-02-15-02
    let agent = make_agent(provider.clone(), backend.clone(), audit.clone(), true, None); // iws-agent let Executor grant state change during the audit await 2026-12-02-15-02
    let executor = make_executor(agent, policy.clone(), audit.clone()); // iws-agent route the call through GrantPolicyGuard 2026-12-02-15-02
    let (result, snapshot) = executor.execute_traced(input("turn", "revoked", "inspect")).await; // iws-agent run a root whose grant changes before effect reservation 2026-12-02-15-02
    assert_eq!(result.expect("denial is returned as a tool result").output["message"], "denial-observed"); // iws-agent keep ordinary denial proposal-local 2026-12-02-15-02
    let snapshot = snapshot.expect("revoked root snapshot"); // iws-agent read the admitted incidence 2026-12-02-15-02
    assert!(provider.calls().is_empty()); // iws-agent prove the revoked effect makes zero provider calls 2026-12-02-15-02
    assert_eq!(tool_result(&backend), r#"{"error":"AGENT_TOOL_NOT_AUTHORIZED"}"#); // iws-agent prove denial reaches only its original call ID 2026-12-02-15-02
    let denied = audit.ipp_events().into_iter().find(|event| event.detail_code.as_deref() == Some("IPP_AGENT_TOOL_GRANT_DENIED")).expect("scoped denial event"); // iws-agent require append-only grant denial evidence 2026-12-02-15-02
    assert_eq!(denied.stage, AuditStage::PolicyDenied); // iws-agent keep denial distinct from provider execution 2026-12-02-15-02
    assert_eq!(denied.policy_evidence.as_ref().unwrap().reason_code.as_deref(), Some("revoked")); // iws-agent confirm ancestor revocation is rechecked at use 2026-12-02-15-02
    assert_eq!(denied.incidence_number, Some(snapshot.id.number())); // iws-agent prevent a sibling root's grant from authorizing this call 2026-12-02-15-02
    assert_eq!(policy.inner.root_handle(snapshot.id).err(), Some(GrantFault::UnknownGrant)); // iws-agent prove failed grant commit refunds and closes the root 2026-12-02-15-41
} // iws-agent finish revoked-grant regression 2026-12-02-15-02

#[tokio::test] // iws-agent verify bound services recheck committed grants without recharging effects 2026-12-02-21-36
async fn bound_service_rechecks_committed_agent_grant_without_recharging() { // iws-agent cover revoked denial and permitted service admission 2026-12-02-21-36
    let audit = Arc::new(GrantAudit::default()); // iws-agent retain parent and service-boundary evidence 2026-12-02-21-36
    let policy = CapturingGrantPolicy::new(1); // iws-agent allow exactly one Agent effect unit per root 2026-12-02-21-36
    let service_provider = Arc::new(GrantToolProvider::new(None, None, None)); // iws-agent count target Object effects without external services 2026-12-02-21-36
    let service = Arc::new(iws_agent_tools::ipp_node::BasicToolNode::bind_for( // iws-agent exercise the production BasicToolNode continuation 2026-12-02-21-36
        service_provider.clone(), // iws-agent bind the target Object to a deterministic local provider 2026-12-02-21-36
        audit.clone(), // iws-agent write target audit records to the local recorder 2026-12-02-21-36
        Some(iws_ipp_runtime::routing::ServiceCaller::new("node".to_owned(), "assistant".to_owned())), // iws-agent bind the caller to the admitted Agent Object 2026-12-02-21-36
    ).expect("bound service constructs")); // iws-agent require a valid local service node 2026-12-02-21-36
    let budget_at_service = Arc::new(Mutex::new(HashMap::new())); // iws-agent compare budget before and after each grant recheck 2026-12-02-21-36
    let provider = Arc::new(BoundServiceGrantProvider { // iws-agent install one revoked and one allowed service run 2026-12-02-21-36
        service, // iws-agent keep the existing target node and exposure policy 2026-12-02-21-36
        policy: policy.clone(), // iws-agent use the same Executor grant manager for both roots 2026-12-02-21-36
        revoke_scope: Some("revoked-service".to_owned()), // iws-agent revoke only the first root after effect commit 2026-12-02-21-36
        budget_at_service: budget_at_service.clone(), // iws-agent retain per-root before/after accounting snapshots 2026-12-02-21-36
    }); // iws-agent finish bound-service provider fixture 2026-12-02-21-36
    let revoked_backend = backend("revoked-service", TOOL_ID, "denial-observed"); // iws-agent continue the first turn after a proposal-local denial 2026-12-02-21-48
    let agent = make_agent(provider.clone(), revoked_backend.clone(), audit.clone(), true, None); // iws-agent run the real Agent guardrail dispatch path 2026-12-02-21-48
    let executor = make_executor(agent, policy.clone(), audit.clone()); // iws-agent bind the real root grant and service audit 2026-12-02-21-36
    let (result, snapshot) = executor.execute_traced(input("turn", "revoked-service", "inspect")).await; // iws-agent revoke after tool commit and observe target admission 2026-12-02-21-36
    assert_eq!(result.expect("service denial remains proposal-local").output["message"], "denial-observed"); // iws-agent preserve the enclosing Agent turn after denial 2026-12-02-21-36
    let revoked_snapshot = snapshot.expect("revoked root snapshot"); // iws-agent retain the first Executor-assigned incidence 2026-12-02-21-36
    assert!(service_provider.calls().is_empty()); // iws-agent prove the denied service Object never called its provider 2026-12-02-21-36
    let (revoked_before, revoked_after) = budget_at_service.lock().expect("service budget lock").get("revoked-service").cloned().expect("revoked service reached"); // iws-agent inspect budget on both sides of the target recheck 2026-12-02-21-36
    assert_eq!(revoked_before.spent, 1); // iws-agent prove the Agent effect was charged once before the service 2026-12-02-21-36
    assert_eq!(revoked_after.spent, 1); // iws-agent prove the revoked service recheck does not charge again 2026-12-02-21-36
    assert_eq!(revoked_after.reserved_effects, 0); // iws-agent prove no second effect reservation remains 2026-12-02-21-36
    assert_eq!(revoked_after.active_effects, 1); // iws-agent retain the original effect lease through service settlement 2026-12-02-21-36
    let events = audit.ipp_events(); // iws-agent inspect trusted Agent and target Executor records for the revoked root 2026-12-02-21-36
    let denied = events.iter().find(|event| event.detail_code.as_deref() == Some("IPP_AGENT_TOOL_SERVICE_GRANT_DENIED")).expect("service grant denial evidence"); // iws-agent require the exact effect scope to be rechecked 2026-12-02-21-36
    assert_eq!(denied.stage, AuditStage::PolicyDenied); // iws-agent distinguish revocation from target execution 2026-12-02-21-36
    assert_eq!(denied.channel_id, TOOL_ID); // iws-agent attribute grant rejection to the target service boundary 2026-12-02-21-51
    assert_eq!(denied.policy_evidence.as_ref().unwrap().reason_code.as_deref(), Some("revoked")); // iws-agent verify the current grant state won admission 2026-12-02-21-36
    assert_eq!(denied.incidence_number, Some(revoked_snapshot.id.number())); // iws-agent bind the denial to this admitted root 2026-12-02-21-36
    assert!(events.iter().any(|event| event.channel_id == TOOL_ID && event.stage == AuditStage::PolicyDenied && event.detail_code.as_deref() == Some("IPP_AGENT_TOOL_SERVICE_GRANT_DENIED") && event.incidence_number == Some(revoked_snapshot.id.number()))); // iws-agent prove the target service boundary records the same denied incidence 2026-12-02-21-36
    assert_eq!(tool_result(&revoked_backend), r#"{"error":"tool action requires deployment permission or human approval"}"#); // iws-agent preserve the existing public denial result for this proposal 2026-12-02-21-48
    let allowed_backend = backend("allowed-service", TOOL_ID, "allowed-final"); // iws-agent script an unchanged live grant through the same ServiceCaller 2026-12-02-21-36
    let allowed_agent = make_agent(provider, allowed_backend.clone(), audit.clone(), true, None); // iws-agent reuse the same bound provider without changing target exposure 2026-12-02-21-36
    let allowed_executor = make_executor(allowed_agent, policy.clone(), audit.clone()); // iws-agent admit a second independent root under the shared policy 2026-12-02-21-36
    let (allowed_result, allowed_snapshot) = allowed_executor.execute_traced(input("turn", "allowed-service", "inspect")).await; // iws-agent confirm the exact current tool grant still permits service use 2026-12-02-21-36
    assert_eq!(allowed_result.expect("authorized service completes").output["message"], "allowed-final"); // iws-agent preserve normal Agent completion after target execution 2026-12-02-21-36
    let allowed_snapshot = allowed_snapshot.expect("allowed root snapshot"); // iws-agent retain the second Executor-assigned incidence 2026-12-02-21-36
    let (allowed_before, allowed_after) = budget_at_service.lock().expect("service budget lock").get("allowed-service").cloned().expect("allowed service reached"); // iws-agent inspect budget on both sides of successful admission 2026-12-02-21-36
    assert_eq!(allowed_before.spent, 1); // iws-agent prove the Agent effect was charged exactly once 2026-12-02-21-36
    assert_eq!(allowed_after.spent, 1); // iws-agent prove successful service recheck does not reset or charge the budget 2026-12-02-21-36
    assert_eq!(allowed_after.reserved_effects, 0); // iws-agent prove successful admission leaves no duplicate reservation 2026-12-02-21-36
    assert_eq!(allowed_after.active_effects, 1); // iws-agent retain the same single effect lease through target settlement 2026-12-02-21-36
    assert_eq!(service_provider.calls().len(), 1); // iws-agent prove only the permitted target Object ran 2026-12-02-21-36
    assert_eq!(service_provider.calls()[0].0, "allowed-service"); // iws-agent prove the revoked root did not reach target execution 2026-12-02-21-36
    let allowed_events = audit.ipp_events(); // iws-agent inspect the successful root's service grant evidence 2026-12-02-21-36
    let allowed_event = allowed_events.iter().find(|event| event.detail_code.as_deref() == Some("IPP_AGENT_TOOL_SERVICE_GRANT_ALLOWED") && event.incidence_number == Some(allowed_snapshot.id.number())).expect("bound-service allow evidence"); // iws-agent retain the exact scope at the successful service boundary 2026-12-02-21-36
    assert_eq!(allowed_event.channel_id, TOOL_ID); // iws-agent attribute successful grant evidence to the target service 2026-12-02-21-51
    assert_eq!(allowed_event.policy_evidence.as_ref().unwrap().decision, GrantDecision::Allowed); // iws-agent verify the grant remained valid through final admission 2026-12-02-21-36
    assert_ne!(revoked_snapshot.id.number(), allowed_snapshot.id.number()); // iws-agent keep both service outcomes isolated by incidence 2026-12-02-21-36
    assert_eq!(policy.inner.root_handle(revoked_snapshot.id).err(), Some(GrantFault::UnknownGrant)); // iws-agent release the revoked root after denial settlement 2026-12-02-21-36
    assert_eq!(policy.inner.root_handle(allowed_snapshot.id).err(), Some(GrantFault::UnknownGrant)); // iws-agent release the allowed root after provider settlement 2026-12-02-21-36
} // iws-agent finish bound-service grant recheck regression 2026-12-02-21-36

#[tokio::test] // iws-agent verify cancellation while grant evidence is persisted 2026-12-02-15-02
async fn cancellation_during_grant_audit_releases_uncommitted_effect() { // iws-agent withhold a provider call when cancellation wins final admission 2026-12-02-15-02
    let provider = Arc::new(GrantToolProvider::new(None, None, None)); // iws-agent record any prohibited invocation 2026-12-02-15-02
    let audit = Arc::new(GrantAudit::default()); // iws-agent inject cancellation during the grant-audit append 2026-12-02-15-02
    let policy = CapturingGrantPolicy::new(1); // iws-agent reserve one unit for the admitted root 2026-12-02-15-02
    let control = TurnControl::default(); // iws-agent retain the control state for the assertion 2026-12-02-15-02
    audit.cancel_after_allow(control.clone()); // iws-agent accept cancellation after grant reservation but before dispatch 2026-12-02-15-02
    let backend = backend("cancelled", TOOL_ID, "must-not-complete"); // iws-agent propose a tool then stop if cancellation wins 2026-12-02-15-02
    let agent = make_agent(provider.clone(), backend, audit.clone(), true, None); // iws-agent bind the standard Agent dispatch path 2026-12-02-15-02
    let executor = make_executor(agent, policy.clone(), audit.clone()); // iws-agent bind the active Executor grant 2026-12-02-15-02
    let execution = crate::control_loop::BROWSER_TURN_CONTROL.scope(control.clone(), executor.execute_traced(input("turn", "cancelled", "inspect"))).await; // iws-agent deliver the same control used by the Agent object 2026-12-02-15-02
    assert!(execution.0.is_err()); // iws-agent preserve the cancelled Executor outcome 2026-12-02-15-02
    assert_eq!(control.state(), WorkflowState::Cancelled); // iws-agent settle local control as cancelled 2026-12-02-15-02
    assert!(provider.calls().is_empty()); // iws-agent prove cancellation prevents provider dispatch 2026-12-02-15-02
    assert_eq!(policy.inner.budget_snapshot(&policy.root_for("cancelled")).err(), Some(GrantFault::UnknownGrant)); // iws-agent prove cancellation refunds and closes the settled root grant 2026-12-02-15-41
} // iws-agent finish cancellation reservation regression 2026-12-02-15-02

#[tokio::test] // iws-agent verify undeclared proposals never receive a grant reservation 2026-12-02-15-02
async fn undeclared_tool_proposal_never_reserves_or_dispatches() { // iws-agent keep model text from selecting a grant resource 2026-12-02-15-02
    let provider = Arc::new(GrantToolProvider::new(None, None, None)); // iws-agent record any accidental provider invocation 2026-12-02-15-02
    let audit = Arc::new(GrantAudit::default()); // iws-agent observe whether a tool grant was considered 2026-12-02-15-02
    let policy = CapturingGrantPolicy::new(1); // iws-agent admit a root whose budget must remain untouched 2026-12-02-15-02
    let backend = backend("undeclared", "unlisted_tool", "must-not-complete"); // iws-agent propose an identity absent from the manifest 2026-12-02-15-02
    let agent = make_agent(provider.clone(), backend, audit.clone(), false, None); // iws-agent leave the tool catalog undeclared 2026-12-02-15-02
    let executor = make_executor(agent, policy.clone(), audit.clone()); // iws-agent route the invalid proposal through the Executor 2026-12-02-15-02
    let (result, _snapshot) = executor.execute_traced(input("turn", "undeclared", "inspect")).await; // iws-agent execute the proposal under a real root grant 2026-12-02-15-02
    assert!(result.is_err()); // iws-agent reject the unmanifested tool call 2026-12-02-15-02
    assert!(provider.calls().is_empty()); // iws-agent prove the undeclared call makes zero provider calls 2026-12-02-15-02
    assert_eq!(policy.inner.budget_snapshot(&policy.root_for("undeclared")).err(), Some(GrantFault::UnknownGrant)); // iws-agent prove the no-effect root is reclaimed after rejection 2026-12-02-15-41
    assert!(!audit.ipp_events().iter().any(|event| event.detail_code.as_deref() == Some("IPP_AGENT_TOOL_GRANT_ALLOWED"))); // iws-agent prove prompt text cannot create a grant-bound offer 2026-12-02-15-02
} // iws-agent finish undeclared proposal regression 2026-12-02-15-02

#[tokio::test] // iws-agent verify interleaved roots cannot borrow one another's grants or results 2026-12-02-15-02
async fn interleaved_agent_roots_keep_tool_grants_and_results_separate() { // iws-agent test identical local IDs under independent incidences 2026-12-02-15-02
    let started = Arc::new(Notify::new()); // iws-agent pause run B after its authorized provider dispatch 2026-12-02-15-02
    let release = Arc::new(Notify::new()); // iws-agent settle run B only after run A is denied 2026-12-02-15-02
    let provider = Arc::new(GrantToolProvider::new(Some("run-b"), Some(started.clone()), Some(release.clone()))); // iws-agent distinguish provider effects by run-specific arguments 2026-12-02-15-02
    let audit = Arc::new(GrantAudit::default()); // iws-agent retain both roots' policy events 2026-12-02-15-02
    let policy = CapturingGrantPolicy::new(1); // iws-agent give each admitted root one independent effect unit 2026-12-02-15-02
    let backend_b = backend("run-b", TOOL_ID, "run-b-final"); // iws-agent script B's own tool result and final response 2026-12-02-15-02
    let agent_b = make_agent(provider.clone(), backend_b.clone(), audit.clone(), true, None); // iws-agent compose B with the shared policy adapter 2026-12-02-15-02
    let executor_b = make_executor(agent_b, policy.clone(), audit.clone()); // iws-agent preserve B's Executor-owned grant context 2026-12-02-15-02
    let task_b = tokio::spawn(async move { executor_b.execute_traced(input("same-turn", "run-b", "inspect B")).await }); // iws-agent start B and hold its provider result in flight 2026-12-02-15-02
    started.notified().await; // iws-agent wait until B owns an active effect lease 2026-12-02-15-02
    assert_eq!(policy.budget_for("run-b").active_effects, 1); // iws-agent prove B's grant remains pinned while pending 2026-12-02-15-02
    let hooks: Arc<dyn crate::control_loop::LoopHooks> = Arc::new(RevokeBeforeTool { policy: policy.clone() }); // iws-agent revoke only A's root during its own tool proposal 2026-12-02-15-02
    let backend_a = backend("run-a", TOOL_ID, "run-a-final"); // iws-agent reuse B's invocation and call IDs for A 2026-12-02-15-02
    let agent_a = make_agent(provider.clone(), backend_a.clone(), audit.clone(), true, Some(hooks)); // iws-agent bind A's local revocation hook 2026-12-02-15-02
    let executor_a = make_executor(agent_a, policy.clone(), audit.clone()); // iws-agent use the same policy manager with another root 2026-12-02-15-02
    let (result_a, snapshot_a) = executor_a.execute_traced(input("same-turn", "run-a", "inspect A")).await; // iws-agent process A while B remains suspended in its provider call 2026-12-02-15-02
    assert_eq!(result_a.expect("A observes its own denial").output["message"], "run-a-final"); // iws-agent allow A to complete without borrowing B's effect 2026-12-02-15-02
    assert_eq!(provider.calls().len(), 1); // iws-agent prove only B reached the provider while A's grant was revoked 2026-12-02-15-02
    assert_eq!(provider.calls()[0].0, "run-b"); // iws-agent prove dispatch retains B's provider scope 2026-12-02-15-02
    assert_eq!(provider.calls()[0].2["label"], "run-b"); // iws-agent prove A's arguments did not replace B's request 2026-12-02-15-02
    assert_eq!(tool_result(&backend_a), r#"{"error":"AGENT_TOOL_NOT_AUTHORIZED"}"#); // iws-agent route denial only to A's same-call continuation 2026-12-02-15-02
    assert_eq!(policy.budget_for("run-b").active_effects, 1); // iws-agent keep B's in-flight lease alive during A's settlement 2026-12-02-15-02
    release.notify_one(); // iws-agent settle B after A completes 2026-12-02-15-02
    let (result_b, snapshot_b) = task_b.await.expect("B Executor task joins"); // iws-agent await B's independent result 2026-12-02-15-02
    assert_eq!(result_b.expect("B's authorized tool completes").output["message"], "run-b-final"); // iws-agent retain B's own final response 2026-12-02-15-02
    assert_eq!(tool_result(&backend_b), r#"{"label":"run-b"}"#); // iws-agent prove B observed only its own provider result 2026-12-02-15-02
    let snapshot_a = snapshot_a.expect("A root snapshot"); // iws-agent retrieve A's Executor-assigned incidence 2026-12-02-15-02
    let snapshot_b = snapshot_b.expect("B root snapshot"); // iws-agent retrieve B's Executor-assigned incidence 2026-12-02-15-02
    assert_ne!(snapshot_a.id.number(), snapshot_b.id.number()); // iws-agent prove reused local IDs still identify separate roots 2026-12-02-15-02
    let allow = audit.ipp_events().into_iter().find(|event| event.detail_code.as_deref() == Some("IPP_AGENT_TOOL_GRANT_ALLOWED")).expect("B grant event"); // iws-agent retain B's scoped allow evidence 2026-12-02-15-02
    assert_eq!(allow.incidence_number, Some(snapshot_b.id.number())); // iws-agent bind B's tool grant to B's root only 2026-12-02-15-02
    assert!(!provider.calls().iter().any(|call| call.2["label"] == "run-a")); // iws-agent prove A cannot borrow B's live reservation 2026-12-02-15-02
    assert_eq!(policy.inner.root_handle(snapshot_a.id).err(), Some(GrantFault::UnknownGrant)); // iws-agent prove the denied A root was automatically released 2026-12-02-15-41
    assert_eq!(policy.inner.root_handle(snapshot_b.id).err(), Some(GrantFault::UnknownGrant)); // iws-agent prove B's grant closed only after its effect settled 2026-12-02-15-41
} // iws-agent finish cross-run grant and result isolation regression 2026-12-02-15-02
