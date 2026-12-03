use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iws_ipp::canonical::canonical_json;
use iws_ipp::definition::ChecksumAlgorithm;
use iws_ipp::validation::validate_payload;
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};
use thiserror::Error;

use crate::authorization::{ // iws-ipp use typed Executor authorization context 2026-12-02-12-27
    AuthorizationRequest, GrantOperation, PolicyInvocation, ResourcePath, // iws-ipp keep scoped request types in the Executor module 2026-12-02-17-41
}; // iws-ipp pass typed runtime authority context to PolicyGuard 2026-12-02-12-27
use crate::ports::{
    AuditEvent, AuditFault, AuditStage, AuditStore, DispatchFault, ObjectFault, OutputDispatcher,
    PolicyFault, PolicyGuard, ProcessingObject,
};
use crate::records::{
    DispatchMessage, ExecutionResult, Incidence, InputOrigin, InvocationContext, InvocationInput,
    ObjectRequest, IncidenceRoutingMetadata, FlowIdentity, // iws-ipp retain trusted flow identity on outflows 2026-12-02-17-41
};

const FAILURE_FINALIZATION_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub(crate) struct ActiveObjectCall {
    pub(crate) node: String,
    pub(crate) channel: String,
    pub(crate) incidence: Incidence,
    pub(crate) flow: FlowIdentity, // iws-ipp bind policy and tool effects to the current branch 2026-12-02-17-41
    pub(crate) deadline: tokio::time::Instant,
    pub(crate) context: InvocationContext, // iws-ipp retain trusted source metadata for scoped tool audit 2026-12-02-15-02
    pub(crate) policy: Arc<dyn PolicyGuard>, // iws-ipp bind effects to the current Executor policy instance 2026-12-02-15-02
    pub(crate) audit: Arc<dyn AuditStore>, // iws-ipp persist per-effect policy decisions in the same chain 2026-12-02-15-02
}

struct RootIncidenceFinalizer { // iws-ipp close root grants on every Executor exit path 2026-12-02-15-41
    policy: Arc<dyn PolicyGuard>, // iws-ipp retain the root's trusted policy owner 2026-12-02-15-41
    incidence: iws_ipp_incidence::IncidenceId, // iws-ipp identify only the Executor-admitted incidence 2026-12-02-15-41
} // iws-ipp finish root grant finalizer state 2026-12-02-15-41

impl Drop for RootIncidenceFinalizer { // iws-ipp request grant cleanup on success, error, timeout, or cancellation 2026-12-02-15-41
    fn drop(&mut self) { // iws-ipp make the lifecycle transition independent of async completion 2026-12-02-15-41
        self.policy.finish_incidence(self.incidence); // iws-ipp defer reclamation until owned work releases its pins 2026-12-02-15-41
    } // iws-ipp finish root finalizer drop 2026-12-02-15-41
} // iws-ipp finish root grant finalizer 2026-12-02-15-41

tokio::task_local! {
    pub(crate) static ACTIVE_OBJECT_CALL: ActiveObjectCall;
    static AUDIT_INCIDENCE: Option<u64>; // iws-incidence audit identity 2026-12-01-22-16
}

#[derive(Clone, Debug)]
pub struct ExecutorConfig {
    pub node_id: String,
    pub channel_id: String,
    pub input_schema: Value,
    pub output_schema: Value,
    pub checksum_algorithm: ChecksumAlgorithm,
    pub max_latency: Duration,
}

#[derive(Clone)]
pub struct Executor {
    config: Arc<ExecutorConfig>,
    object: Arc<dyn ProcessingObject>,
    policy: Arc<dyn PolicyGuard>,
    audit: Arc<dyn AuditStore>,
    dispatcher: Arc<dyn OutputDispatcher>,
    installed_graph: Option<Arc<iws_ipp_incidence::InstalledGraph>>,
}

impl Executor {
    pub fn new(
        config: ExecutorConfig,
        object: Arc<dyn ProcessingObject>,
        policy: Arc<dyn PolicyGuard>,
        audit: Arc<dyn AuditStore>,
        dispatcher: Arc<dyn OutputDispatcher>,
    ) -> Result<Self, ExecutorConfigurationError> {
        if config.node_id.trim().is_empty() || config.channel_id.trim().is_empty() {
            return Err(ExecutorConfigurationError::MissingIdentity);
        }
        if config.max_latency.is_zero() {
            return Err(ExecutorConfigurationError::ZeroLatencyBudget);
        }
        if tokio::time::Instant::now()
            .checked_add(config.max_latency)
            .is_none()
        {
            return Err(ExecutorConfigurationError::LatencyBudgetOutOfRange);
        }
        jsonschema::validator_for(&config.input_schema)
            .map_err(|error| ExecutorConfigurationError::InvalidInputSchema(error.to_string()))?;
        jsonschema::validator_for(&config.output_schema)
            .map_err(|error| ExecutorConfigurationError::InvalidOutputSchema(error.to_string()))?;
        Ok(Self {
            config: Arc::new(config),
            object,
            policy,
            audit,
            dispatcher,
            installed_graph: None,
        })
    }

    pub(crate) fn with_installed_graph(mut self, graph: Arc<iws_ipp_incidence::InstalledGraph>) -> Self {
        self.installed_graph = Some(graph);
        self
    }

    /// Runs one invocation with a shared deadline for all awaited execution stages.
    ///
    /// Dropping this future or reaching its deadline does not roll back work already
    /// accepted by the audit store or dispatcher.
    pub async fn execute(&self, input: InvocationInput) -> Result<ExecutionResult, ExecuteFault> {
        self.execute_traced(input).await.0
    }

    pub async fn execute_traced(&self, input: InvocationInput) -> (Result<ExecutionResult, ExecuteFault>, Option<iws_ipp_incidence::Snapshot>) {
        let mut trace = None;
        let result = self.execute_with_incidence(input, None, None, None, None, &mut trace).await; // iws-ipp initialize root flow identity only after trusted admission 2026-12-02-17-41 // iws-ipp keep service-only authorization out of root activation 2026-12-02-21-02
        (result, trace.map(|trace| {
            let mut snapshot = trace.snapshot();
            snapshot.graph = self.installed_graph.clone();
            snapshot
        }))
    }

    pub(crate) async fn execute_continuation(&self, input: InvocationInput, incidence: Incidence, flow: FlowIdentity) -> Result<ExecutionResult, ExecuteFault> { // iws-ipp require trusted route-return state for every continuation 2026-12-02-17-41
        self.execute_with_incidence(input, Some(incidence), Some(flow), None, None, &mut None).await // iws-ipp preserve the saved branch and parent return contract 2026-12-02-17-41 // iws-ipp reserve effect rechecks for bound service continuations 2026-12-02-21-02
    } // iws-ipp finish guarded continuation admission 2026-12-02-17-41

    pub(crate) async fn execute_bound_service(&self, input: InvocationInput, caller: ActiveObjectCall) -> Result<ExecutionResult, ExecuteFault> { // iws-ipp retain the caller's trusted flow identity across bound service calls 2026-12-02-17-41
        let service_effect = crate::agent_effect::current_active_agent_tool_effect(); // iws-ipp bind the current committed tool scope to this trusted service call 2026-12-02-21-02
        self.execute_with_incidence(input, Some(caller.incidence), Some(caller.flow), Some(caller.deadline), service_effect, &mut None).await // iws-ipp prevent nested service calls from resetting branch context 2026-12-02-17-41 // iws-ipp carry the exact active Agent effect to target admission 2026-12-02-21-02
    } // iws-ipp finish bound service continuation 2026-12-02-17-41

    async fn execute_with_incidence(
        &self,
        input: InvocationInput,
        incidence: Option<Incidence>,
        flow: Option<FlowIdentity>, // iws-ipp distinguish trusted continuation identity from caller input 2026-12-02-17-41
        parent_deadline: Option<tokio::time::Instant>,
        service_effect: Option<Arc<crate::agent_effect::ActiveAgentToolEffect>>, // iws-ipp retain only the tool authority bound by trusted ServiceCaller 2026-12-02-21-02
        observed: &mut Option<Incidence>,
    ) -> Result<ExecutionResult, ExecuteFault> {
        let deadline = tokio::time::Instant::now()
            .checked_add(self.config.max_latency)
            .ok_or(ExecuteFault::Timeout)?;
        let deadline = parent_deadline.map_or(deadline, |parent| parent.min(deadline));
        if deadline <= tokio::time::Instant::now() { return Err(ExecuteFault::Timeout); }
        if input.context.node_id != self.config.node_id
            || input.context.channel_id != self.config.channel_id
        {
            return Err(ExecuteFault::ForeignChannel);
        }
        if let Err(error) = input.context.validate() {
            return self
                .finalize_failure(
                    &input.context,
                    AuditStage::Rejected,
                    "IPP_CONTROL_INVALID_ORIGIN",
                    None,
                    None,
                    ExecuteFault::InvalidContext(error.to_string()),
                )
                .await;
        }
        let expects_continuation = input.context.source == InputOrigin::Internal || parent_deadline.is_some();
        if expects_continuation != incidence.is_some() || incidence.is_some() != flow.is_some() { // iws-ipp reject continuations without their saved branch and return contract 2026-12-02-17-41
            return self
                .finalize_failure(
                    &input.context,
                    AuditStage::Rejected,
                    "IPP_INCIDENCE_MISMATCH",
                    None,
                    None,
                    ExecuteFault::InvalidContext("incidence_mismatch".to_owned()),
                )
                .await;
        }
        let is_root = incidence.is_none(); // iws-ipp bind grants only for independently admitted roots 2026-12-02-12-27
        let incidence = match incidence { // iws-incidence durable allocation 2026-12-01-22-14
            Some(admitted) => admitted, // iws-incidence durable allocation 2026-12-01-22-14
            None => tokio::time::timeout_at(deadline, self.audit.reserve_incidence()).await // iws-incidence durable allocation 2026-12-01-22-14
                .map_err(|_| ExecuteFault::Timeout)?.map_err(ExecuteFault::Audit)?, // iws-incidence durable allocation 2026-12-01-22-14
        }; // iws-incidence durable allocation 2026-12-01-22-14
        let flow = flow.unwrap_or_else(FlowIdentity::root); // iws-ipp assign root branch only after trusted root admission 2026-12-02-17-41
        *observed = Some(incidence.clone());
        let context = input.context.clone();
        let record = |stage| incidence.record(&context.node_id, &context.channel_id, stage,
            context.source_channel_id.as_deref(), context.edge_id.as_deref());
        use iws_ipp_incidence::Stage;
        record(Stage::Received);
        let result = AUDIT_INCIDENCE.scope(Some(incidence.id().number()), self.run_guarded(input, incidence.clone(), flow, is_root, deadline, service_effect, &record)).await; /* iws-ipp retain the admitted flow and root-grant scope 2026-12-02-17-41 */ // iws-incidence audit identity 2026-12-01-22-16 // iws-ipp deliver bound effect context to the final service gate 2026-12-02-21-02
        record(if result.is_ok() { Stage::Completed } else { Stage::Failed });
        result
    }

    async fn run_guarded(
        &self,
        input: InvocationInput,
        incidence: Incidence,
        flow: FlowIdentity, // iws-ipp retain the Executor-bound branch and return state through processing 2026-12-02-17-41
        is_root: bool, // iws-ipp distinguish root-grant binding from continuation 2026-12-02-12-27
        deadline: tokio::time::Instant,
        service_effect: Option<Arc<crate::agent_effect::ActiveAgentToolEffect>>, // iws-ipp enforce the active tool grant at service Object admission 2026-12-02-21-02
        record: &(impl Fn(iws_ipp_incidence::Stage) + Sync),
    ) -> Result<ExecutionResult, ExecuteFault> {
        use iws_ipp_incidence::Stage;
        if (input.context.source == InputOrigin::Internal && flow.parent_return.is_none()) // iws-ipp require every internal continuation to carry a return contract 2026-12-02-17-44
            || flow.parent_return.as_ref().is_some_and(|return_contract| { // iws-ipp validate the saved return contract before Object processing 2026-12-02-17-44
                return_contract.incidence != incidence.id() // iws-ipp reject a return from another admitted flow 2026-12-02-17-44
                    || (flow.branch != return_contract.source_branch && flow.branch != return_contract.target_branch) // iws-ipp reject branches outside the saved parent/target pair 2026-12-02-17-44
        }) { // iws-ipp fail closed on a foreign return identity 2026-12-02-17-41
            return self.finalize_failure( // iws-ipp audit return-binding rejection under the admitted incidence 2026-12-02-17-41
                &input.context, // iws-ipp retain the validated invocation context 2026-12-02-17-41
                AuditStage::Rejected, // iws-ipp classify the mismatched binding before Object execution 2026-12-02-17-41
                "IPP_RETURN_IDENTITY_MISMATCH", // iws-ipp distinguish invalid saved return state from root admission mismatch 2026-12-02-17-44
                None, // iws-ipp do not compute a business payload digest on identity rejection 2026-12-02-17-41
                None, // iws-ipp record no Object output for a rejected return 2026-12-02-17-41
                ExecuteFault::InvalidContext("return_identity_mismatch".to_owned()), // iws-ipp surface the typed foreign-return failure 2026-12-02-17-44
            ).await; // iws-ipp prevent mismatched continuations from reaching the Object 2026-12-02-17-41
        } // iws-ipp finish saved return contract validation 2026-12-02-17-41
        let input_bytes =
            canonical_json(&input.payload).map_err(|_| ExecuteFault::IntegrityEncoding)?;
        let input_digest = digest(self.config.checksum_algorithm, &input_bytes);
        if input
            .expected_digest
            .as_ref()
            .is_some_and(|expected| !expected.eq_ignore_ascii_case(&input_digest))
        {
            return self
                .finalize_failure(
                    &input.context,
                    AuditStage::Rejected,
                    "IPP_INTEGRITY_DIGEST_MISMATCH",
                    Some(input_digest),
                    None,
                    ExecuteFault::InputDigestMismatch,
                )
                .await;
        }
        if let Err(issue) = validate_payload(&self.config.input_schema, &input.payload) {
            return self
                .finalize_failure(
                    &input.context,
                    AuditStage::Rejected,
                    "IPP_INTEGRITY_INPUT_SCHEMA",
                    Some(input_digest),
                    None,
                    ExecuteFault::InputSchema(issue.message),
                )
                .await;
        }

        if is_root { // iws-ipp bind a trusted grant only for an independent root 2026-12-02-12-27
            match tokio::time::timeout_at( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                deadline, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                self.policy.admit_root(incidence.id(), &input.context), // iws-ipp create the run-private root grant 2026-12-02-12-27
            ) // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            .await // iws-ipp keep root policy admission within the invocation deadline 2026-12-02-12-27
            { // iws-ipp handle root grant admission outcomes 2026-12-02-12-27
                Ok(Ok(())) => {} // iws-ipp proceed after trusted root grant binding 2026-12-02-12-27
                Ok(Err(fault)) => { // iws-ipp reject a root whose grant cannot be bound 2026-12-02-12-27
                    record(Stage::PolicyDenied); // iws-ipp trace root grant admission denial 2026-12-02-12-27
                    let code = match &fault { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                        PolicyFault::Denied | PolicyFault::GrantDenied(_) => "IPP_POLICY_DENIED", // iws-ipp use a stable policy-denial code 2026-12-02-12-27
                        PolicyFault::Unavailable => "IPP_POLICY_UNAVAILABLE", // iws-ipp distinguish policy availability failures 2026-12-02-12-27
                    }; // iws-ipp finish root policy error mapping 2026-12-02-12-27
                    return self // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                        .finalize_failure( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                            &input.context, // iws-ipp audit the rejected root admission 2026-12-02-12-27
                            AuditStage::PolicyDenied, // iws-ipp record the root grant denial stage 2026-12-02-12-27
                            code, // iws-ipp preserve the mapped policy fault 2026-12-02-12-27
                            Some(input_digest), // iws-ipp retain the validated input digest 2026-12-02-12-27
                            None, // iws-ipp record no Object output on admission failure 2026-12-02-12-27
                            ExecuteFault::Policy(fault), // iws-ipp return the typed policy failure 2026-12-02-12-27
                        ) // iws-ipp finalize root grant denial 2026-12-02-12-27
                        .await; // iws-ipp wait for bounded failure evidence 2026-12-02-12-27
                } // iws-ipp finish root grant denial handling 2026-12-02-12-27
                Err(_) => { // iws-ipp reject root admission that exceeded its deadline 2026-12-02-12-27
                    return self // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                        .finalize_failure( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                            &input.context, // iws-ipp audit the timed-out root admission 2026-12-02-12-27
                            AuditStage::PolicyDenied, // iws-ipp record the root grant timeout stage 2026-12-02-12-27
                            "IPP_POLICY_TIMEOUT", // iws-ipp preserve a stable timeout reason 2026-12-02-12-27
                            Some(input_digest), // iws-ipp retain the validated input digest 2026-12-02-12-27
                            None, // iws-ipp record no Object output on admission timeout 2026-12-02-12-27
                            ExecuteFault::Timeout, // iws-ipp return the typed execution timeout 2026-12-02-12-27
                        ) // iws-ipp finalize root grant timeout 2026-12-02-12-27
                        .await; // iws-ipp wait for bounded failure evidence 2026-12-02-12-27
                } // iws-ipp finish root grant timeout handling 2026-12-02-12-27
            } // iws-ipp finish root grant admission 2026-12-02-12-27
        } // iws-ipp finish root-only grant binding 2026-12-02-12-27

        let _root_finalizer = is_root.then(|| RootIncidenceFinalizer { // iws-ipp scope automatic cleanup to newly admitted root flows 2026-12-02-15-41
            policy: Arc::clone(&self.policy), // iws-ipp keep the same guard that admitted the root grant 2026-12-02-15-41
            incidence: incidence.id(), // iws-ipp use the saved Executor-owned incidence 2026-12-02-15-41
        }); // iws-ipp release root grants after dispatch and all local failure handling 2026-12-02-15-41

        let authorization = AuthorizationRequest::new( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            flow.branch.clone(), // iws-ipp authorize the exact Executor-bound branch 2026-12-02-17-41
            GrantOperation::Invoke, // iws-ipp authorize the current Object invocation 2026-12-02-12-27
            ResourcePath::runtime_channel(&input.context.node_id, &input.context.channel_id), // iws-ipp scope invocation to its bound channel 2026-12-02-12-27
        ); // iws-ipp build the trusted channel authorization request 2026-12-02-12-27
        let policy_invocation = PolicyInvocation { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            context: &input.context, // iws-ipp retain validated source context for compatible policies 2026-12-02-12-27
            incidence: incidence.id(), // iws-ipp pass the Executor-owned incidence, not Object data 2026-12-02-12-27
            authorization, // iws-ipp attach the typed operation and resource scope 2026-12-02-12-27
        }; // iws-ipp build the trusted policy invocation for scoped grant checks 2026-12-02-12-27
        let policy_evidence = match tokio::time::timeout_at( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            deadline, // iws-ipp share the invocation deadline with policy checks 2026-12-02-12-27
            self.policy.authorize_request(&policy_invocation), // iws-ipp recheck the effective grant at use 2026-12-02-12-27
        ) // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        .await // iws-ipp bound the scoped authorization wait 2026-12-02-12-27
        { // iws-ipp map the scoped policy decision 2026-12-02-12-27
            Ok(Ok(evidence)) => evidence, // iws-ipp preserve optional audit evidence for an allowed request 2026-12-02-12-27
            Ok(Err(fault)) => { // iws-ipp prevent Object invocation after a denied grant 2026-12-02-12-27
                record(Stage::PolicyDenied); // iws-ipp trace policy denial before returning 2026-12-02-12-27
                let code = match &fault {
                    PolicyFault::Denied | PolicyFault::GrantDenied(_) => "IPP_POLICY_DENIED", // iws-ipp preserve the public denial code 2026-12-02-12-27
                    PolicyFault::Unavailable => "IPP_POLICY_UNAVAILABLE", // iws-ipp expose policy unavailability separately 2026-12-02-12-27
                }; // iws-ipp finish policy error mapping 2026-12-02-12-27
                return self
                    .finalize_failure(
                        &input.context, // iws-ipp persist the denied grant evidence 2026-12-02-12-27
                        AuditStage::PolicyDenied, // iws-ipp record the policy denial stage 2026-12-02-12-27
                        code, // iws-ipp preserve the stable policy failure code 2026-12-02-12-27
                        Some(input_digest), // iws-ipp retain the validated input digest 2026-12-02-12-27
                        None, // iws-ipp record no Object output on policy denial 2026-12-02-12-27
                        ExecuteFault::Policy(fault), // iws-ipp return the typed policy failure 2026-12-02-12-27
                    ) // iws-ipp finalize policy denial before Object processing 2026-12-02-12-27
                    .await; // iws-ipp wait for bounded failure evidence 2026-12-02-12-27
            } // iws-ipp finish scoped policy denial handling 2026-12-02-12-27
            Err(_) => { // iws-ipp reject policy checks that exceed the deadline 2026-12-02-12-27
                return self
                    .finalize_failure(
                        &input.context, // iws-ipp audit the policy timeout 2026-12-02-12-27
                        AuditStage::PolicyDenied, // iws-ipp record the policy timeout stage 2026-12-02-12-27
                        "IPP_POLICY_TIMEOUT", // iws-ipp use the stable timeout code 2026-12-02-12-27
                        Some(input_digest), // iws-ipp retain the validated input digest 2026-12-02-12-27
                        None, // iws-ipp record no Object output on timeout 2026-12-02-12-27
                        ExecuteFault::Timeout, // iws-ipp return the typed execution timeout 2026-12-02-12-27
                    ) // iws-ipp finalize policy timeout 2026-12-02-12-27
                    .await; // iws-ipp wait for bounded failure evidence 2026-12-02-12-27
            } // iws-ipp finish policy timeout handling 2026-12-02-12-27
        }; // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        if let Some(evidence) = policy_evidence { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            let mut event = self.event( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                &input.context, // iws-ipp identify the authorized invocation 2026-12-02-12-27
                AuditStage::PolicyAllowed, // iws-ipp append successful authorization evidence 2026-12-02-12-27
                Some(input_digest.clone()), // iws-ipp link policy evidence to the input digest 2026-12-02-12-27
                None, // iws-ipp record no Object output before authorization completes 2026-12-02-12-27
                Some("IPP_GRANT_ALLOWED".to_owned()), // iws-ipp store a bounded stable allow code 2026-12-02-12-27
            )?; // iws-ipp build the allow evidence event 2026-12-02-12-27
            event.policy_evidence = Some(evidence); // iws-ipp persist policy version, scope, decision and reason 2026-12-02-12-27
            if let Err(fault) = self.append_until(deadline, event).await { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                let code = match &fault { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                    ExecuteFault::Timeout => "IPP_POLICY_AUDIT_TIMEOUT", // iws-ipp distinguish bounded audit timeout 2026-12-02-12-27
                    _ => "IPP_POLICY_AUDIT_FAILED", // iws-ipp fail closed on policy audit failure 2026-12-02-12-27
                }; // iws-ipp finish authorization audit failure mapping 2026-12-02-12-27
                return self // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                    .finalize_failure( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                        &input.context, // iws-ipp audit the aborted authorization path 2026-12-02-12-27
                        AuditStage::Rejected, // iws-ipp record failure before Object invocation 2026-12-02-12-27
                        code, // iws-ipp preserve the stable audit failure code 2026-12-02-12-27
                        Some(input_digest), // iws-ipp retain the validated input digest 2026-12-02-12-27
                        None, // iws-ipp record no Object output when authorization audit fails 2026-12-02-12-27
                        fault, // iws-ipp return the audit failure without dispatch 2026-12-02-12-27
                    ) // iws-ipp finalize policy audit failure 2026-12-02-12-27
                    .await; // iws-ipp wait for bounded failure evidence 2026-12-02-12-27
            } // iws-ipp finish mandatory allow-event persistence 2026-12-02-12-27
        } // iws-ipp finish optional grant evidence persistence 2026-12-02-12-27
        record(Stage::Authorized); // iws-ipp mark authorization only after required audit 2026-12-02-12-27

        let object_request = ObjectRequest {
            context: input.context.clone(),
            payload: input.payload,
        };
        let caller = ActiveObjectCall { // iws-ipp bind the Agent call to trusted Executor state 2026-12-02-15-02
            node: input.context.node_id.clone(), // iws-ipp retain the Executor-bound node 2026-12-02-15-02
            channel: input.context.channel_id.clone(), // iws-ipp retain the Executor-bound channel 2026-12-02-15-02
            incidence: incidence.clone(), // iws-ipp keep incidence out of Object payload and prompt 2026-12-02-15-02
            flow: flow.clone(), // iws-ipp bind Agent effects to the current branch and return contract 2026-12-02-17-41
            deadline, // iws-ipp keep nested effects under the original invocation deadline 2026-12-02-15-02
            context: input.context.clone(), // iws-ipp preserve validated source qualifiers for tool audit 2026-12-02-15-02
            policy: Arc::clone(&self.policy), // iws-ipp pass only the active Executor's policy guard 2026-12-02-15-02
            audit: Arc::clone(&self.audit), // iws-ipp preserve the shared append-only audit boundary 2026-12-02-15-02
        }; // iws-ipp finish the trusted Agent execution binding 2026-12-02-15-02
        if let Some(effect) = service_effect.as_ref() { // iws-ipp gate target processing on the current Agent tool grant 2026-12-02-21-02
            match tokio::time::timeout_at(deadline, effect.authorize_bound_service(&input.context, Arc::clone(&self.audit))).await { // iws-ipp recheck after target policy and persist scope evidence to the target audit 2026-12-02-21-51
                Ok(Ok(())) => {} // iws-ipp proceed only while the exact committed scope remains live 2026-12-02-21-02
                Ok(Err(fault)) => { // iws-ipp reject revoked, expired, or unavailable service authority 2026-12-02-21-02
                    record(Stage::PolicyDenied); // iws-ipp keep the service denial in the incidence trace 2026-12-02-21-02
                    let code = match &fault { // iws-ipp preserve typed grant failure distinctions 2026-12-02-21-02
                        PolicyFault::Denied | PolicyFault::GrantDenied(_) => "IPP_AGENT_TOOL_SERVICE_GRANT_DENIED", // iws-ipp expose only a bounded denial code 2026-12-02-21-02
                        PolicyFault::Unavailable => "IPP_AGENT_TOOL_SERVICE_GRANT_UNAVAILABLE", // iws-ipp fail closed when grant or audit state is unavailable 2026-12-02-21-02
                    }; // iws-ipp finish bound-service fault mapping 2026-12-02-21-02
                    return self.finalize_failure( // iws-ipp audit the target-boundary denial before returning 2026-12-02-21-02
                        &input.context, // iws-ipp identify the exact target service invocation 2026-12-02-21-02
                        AuditStage::PolicyDenied, // iws-ipp distinguish grant rejection from target execution 2026-12-02-21-02
                        code, // iws-ipp record the bounded service decision 2026-12-02-21-02
                        Some(input_digest), // iws-ipp preserve the validated service input digest 2026-12-02-21-02
                        None, // iws-ipp record no target output on denial 2026-12-02-21-02
                        ExecuteFault::Policy(fault), // iws-ipp return the structured grant denial evidence 2026-12-02-21-02
                    ) // iws-ipp finish target service denial finalization 2026-12-02-21-02
                    .await; // iws-ipp require target-boundary denial evidence before return 2026-12-02-21-02
                } // iws-ipp finish bound-service grant denial branch 2026-12-02-21-02
                Err(_) => { // iws-ipp reject a service grant check beyond the inherited deadline 2026-12-02-21-02
                    record(Stage::PolicyDenied); // iws-ipp trace the timed-out service authorization 2026-12-02-21-02
                    return self.finalize_failure( // iws-ipp withhold target Object invocation after timeout 2026-12-02-21-02
                        &input.context, // iws-ipp retain the target invocation identity 2026-12-02-21-02
                        AuditStage::PolicyDenied, // iws-ipp classify the admission timeout as policy-gated 2026-12-02-21-02
                        "IPP_AGENT_TOOL_SERVICE_GRANT_TIMEOUT", // iws-ipp preserve a bounded timeout detail 2026-12-02-21-02
                        Some(input_digest), // iws-ipp retain the validated service input digest 2026-12-02-21-02
                        None, // iws-ipp record no target output on timeout 2026-12-02-21-02
                        ExecuteFault::Timeout, // iws-ipp preserve the standard Executor timeout 2026-12-02-21-02
                    ) // iws-ipp finish timed-out service authorization 2026-12-02-21-02
                    .await; // iws-ipp require the failure audit before returning 2026-12-02-21-02
                } // iws-ipp finish bound-service grant timeout branch 2026-12-02-21-02
            } // iws-ipp finish active tool grant recheck 2026-12-02-21-02
        } // iws-ipp finish optional bound-service authorization gate 2026-12-02-21-02
        let output =
            match tokio::time::timeout_at(deadline, ACTIVE_OBJECT_CALL.scope(caller, self.object.process(object_request))).await {
                Ok(Ok(output)) => output,
                Ok(Err(fault)) => {
                    let code = fault.code.clone();
                    return self
                        .finalize_failure(
                            &input.context,
                            AuditStage::ObjectFailed,
                            &code,
                            Some(input_digest),
                            None,
                            ExecuteFault::Object(fault),
                        )
                        .await;
                }
                Err(_) => {
                    return self
                        .finalize_failure(
                            &input.context,
                            AuditStage::ObjectFailed,
                            "IPP_EXECUTION_TIMEOUT",
                            Some(input_digest),
                            None,
                            ExecuteFault::Timeout,
                        )
                        .await;
                }
            };

        if let Err(issue) = validate_payload(&self.config.output_schema, &output) {
            return self
                .finalize_failure(
                    &input.context,
                    AuditStage::OutputRejected,
                    "IPP_INTEGRITY_OUTPUT_SCHEMA",
                    Some(input_digest),
                    None,
                    ExecuteFault::OutputSchema(issue.message),
                )
                .await;
        }

        let encoded_output =
            canonical_json(&output).map_err(|_| ExecuteFault::IntegrityEncoding)?;
        let output_digest = digest(self.config.checksum_algorithm, &encoded_output);
        let prepared_event = self.event(
            &input.context,
            AuditStage::PreparedForDispatch,
            Some(input_digest.clone()),
            Some(output_digest.clone()),
            None,
        )?;
        if let Err(fault) = self.append_until(deadline, prepared_event).await {
            let code = match &fault {
                ExecuteFault::Timeout => "IPP_PRE_DISPATCH_AUDIT_TIMEOUT",
                _ => "IPP_PRE_DISPATCH_AUDIT_FAILED",
            };
            return self
                .finalize_failure(
                    &input.context,
                    AuditStage::Rejected,
                    code,
                    Some(input_digest),
                    Some(output_digest),
                    fault,
                )
                .await;
        }

        record(Stage::Dispatched);
        let routing = IncidenceRoutingMetadata { incidence_id: incidence.id() }; // iws-ipp derive the wire header from the saved root admission 2026-12-02-05-01
        let dispatch = match tokio::time::timeout_at(
            deadline,
            self.dispatcher.dispatch(DispatchMessage {
                incidence,
                routing, // iws-ipp keep incidence metadata outside context and payload 2026-12-02-05-01
                flow, // iws-ipp pass only trusted branch and return state to the dispatcher 2026-12-02-17-41
                context: input.context.clone(),
                payload: output.clone(),
                encoded_payload: encoded_output,
                digest_algorithm: self.config.checksum_algorithm,
                output_digest: output_digest.clone(),
                deadline, // iws-ipp bind downstream settlement to the admitted invocation deadline 2026-12-02-18-53
            }),
        )
        .await
        {
            Ok(dispatch) => dispatch,
            Err(_) => {
                return self
                    .finalize_failure(
                        &input.context,
                        AuditStage::DispatchFailed,
                        "IPP_DISPATCH_TIMEOUT",
                        Some(input_digest),
                        Some(output_digest),
                        ExecuteFault::Timeout,
                    )
                    .await;
            }
        };

        match dispatch {
            Ok(receipts) => {
                let detail_code = receipts
                    .is_empty()
                    .then(|| "IPP_ROUTING_NO_DESTINATION".to_owned());
                if let Err(fault) = self
                    .record_event_until(
                        deadline,
                        &input.context,
                        AuditStage::DispatchCompleted,
                        Some(input_digest.clone()),
                        Some(output_digest.clone()),
                        detail_code,
                    )
                    .await
                {
                    let code = match &fault {
                        ExecuteFault::Timeout => "IPP_DISPATCH_COMPLETION_AUDIT_TIMEOUT",
                        _ => "IPP_DISPATCH_COMPLETION_AUDIT_FAILED",
                    };
                    return self
                        .finalize_failure(
                            &input.context,
                            AuditStage::DispatchFailed,
                            code,
                            Some(input_digest),
                            Some(output_digest.clone()),
                            fault,
                        )
                        .await;
                }
                Ok(ExecutionResult {
                    invocation_id: input.context.invocation_id,
                    output,
                    output_digest,
                    dispatch_receipts: receipts,
                })
            }
            Err(fault) => {
                let code = match &fault {
                    DispatchFault::Rejected => "IPP_DISPATCH_REJECTED",
                    DispatchFault::Unavailable => "IPP_DISPATCH_UNAVAILABLE",
                };
                self.finalize_failure(
                    &input.context,
                    AuditStage::DispatchFailed,
                    code,
                    Some(input_digest),
                    Some(output_digest),
                    ExecuteFault::Dispatch(fault),
                )
                .await
            }
        }
    }

    async fn finalize_failure(
        &self,
        context: &InvocationContext,
        stage: AuditStage,
        detail_code: &str,
        input_digest: Option<String>,
        output_digest: Option<String>,
        fault: ExecuteFault,
    ) -> Result<ExecutionResult, ExecuteFault> {
        let mut event = self.event( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            context,
            stage,
            input_digest,
            output_digest,
            Some(detail_code.to_owned()),
        )?;
        if let ExecuteFault::Policy(PolicyFault::GrantDenied(evidence)) = &fault { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            event.policy_evidence = Some(evidence.clone()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        } // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        match tokio::time::timeout(FAILURE_FINALIZATION_TIMEOUT, self.audit.append(event)).await {
            Ok(Ok(_)) => Err(fault),
            Ok(Err(error)) => Err(ExecuteFault::Audit(error)),
            Err(_) => Err(ExecuteFault::FailureFinalizationTimeout),
        }
    }

    async fn record_event_until(
        &self,
        deadline: tokio::time::Instant,
        context: &InvocationContext,
        stage: AuditStage,
        input_digest: Option<String>,
        output_digest: Option<String>,
        detail_code: Option<String>,
    ) -> Result<(), ExecuteFault> {
        let event = self.event(context, stage, input_digest, output_digest, detail_code)?;
        self.append_until(deadline, event).await
    }

    async fn append_until(
        &self,
        deadline: tokio::time::Instant,
        event: AuditEvent,
    ) -> Result<(), ExecuteFault> {
        match tokio::time::timeout_at(deadline, self.audit.append(event)).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(error)) => Err(ExecuteFault::Audit(error)),
            Err(_) => Err(ExecuteFault::Timeout),
        }
    }

    fn event(
        &self,
        context: &InvocationContext,
        stage: AuditStage,
        input_digest: Option<String>,
        output_digest: Option<String>,
        detail_code: Option<String>,
    ) -> Result<AuditEvent, ExecuteFault> {
        let timestamp_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| ExecuteFault::ClockBeforeEpoch)?
            .as_millis()
            .try_into()
            .map_err(|_| ExecuteFault::ClockRange)?;
        Ok(AuditEvent {
            incidence_number: AUDIT_INCIDENCE.try_with(|number| *number).ok().flatten(), // iws-incidence audit identity 2026-12-01-22-16
            event_id: format!("{}:{stage:?}", context.invocation_id),
            node_id: context.node_id.clone(),
            channel_id: context.channel_id.clone(),
            invocation_id: context.invocation_id.clone(),
            correlation_id: context.correlation_id.clone(),
            origin: format!("{:?}", context.source).to_lowercase(),
            source_node_id: context.source_node_id.clone(),
            source_channel_id: context.source_channel_id.clone(),
            edge_id: context.edge_id.clone(),
            stage,
            input_digest,
            output_digest,
            detail_code,
            policy_evidence: None, // iws-ipp initialize optional policy evidence for audit records 2026-12-02-12-27
            timestamp_unix_ms,
        })
    }
}

fn digest(algorithm: ChecksumAlgorithm, bytes: &[u8]) -> String {
    let digest = match algorithm {
        ChecksumAlgorithm::Sha256 => Sha256::digest(bytes).to_vec(),
        ChecksumAlgorithm::Sha512 => Sha512::digest(bytes).to_vec(),
        ChecksumAlgorithm::Blake3 => blake3::hash(bytes).as_bytes().to_vec(),
    };
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ExecutorConfigurationError {
    #[error("node_id and channel_id must not be empty")]
    MissingIdentity,
    #[error("max_latency must be greater than zero")]
    ZeroLatencyBudget,
    #[error("max_latency cannot be represented as a monotonic deadline")]
    LatencyBudgetOutOfRange,
    #[error("input schema is invalid: {0}")]
    InvalidInputSchema(String),
    #[error("output schema is invalid: {0}")]
    InvalidOutputSchema(String),
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ExecuteFault {
    #[error("invocation was addressed to another channel")]
    ForeignChannel,
    #[error("invocation context is invalid: {0}")]
    InvalidContext(String),
    #[error("input digest does not match the canonical payload")]
    InputDigestMismatch,
    #[error("input payload violates its schema: {0}")]
    InputSchema(String),
    #[error("output payload violates its schema: {0}")]
    OutputSchema(String),
    #[error("invocation was denied by policy: {0}")]
    Policy(PolicyFault),
    #[error(transparent)]
    Object(ObjectFault),
    #[error(transparent)]
    Dispatch(DispatchFault),
    #[error("durable provenance could not be recorded: {0}")]
    Audit(AuditFault),
    #[error("canonical message encoding failed")]
    IntegrityEncoding,
    /// An awaited stage exceeded the shared deadline; already accepted work may persist.
    #[error("execution exceeded its invocation deadline")]
    Timeout,
    #[error("failure audit finalization exceeded its separate deadline")]
    FailureFinalizationTimeout,
    #[error("system clock is before the Unix epoch")]
    ClockBeforeEpoch,
    #[error("system clock exceeds the supported timestamp range")]
    ClockRange,
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use async_trait::async_trait;
    use iws_ipp::definition::ChecksumAlgorithm;
    use serde_json::{Value, json};

    use crate::authorization::{ // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        BranchPath, GrantDecision, GrantLevel, GrantOperation, GrantPolicyGuard, GrantSpec, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        ResourcePath, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
    }; // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
    use crate::executor::{ExecuteFault, Executor, ExecutorConfig};
    use crate::ports::{
        AuditEvent, AuditFault, AuditReceipt, AuditStage, AuditStore, DispatchFault, ObjectFault,
        OutputDispatcher, PolicyFault, PolicyGuard, ProcessingObject,
    };
    use crate::records::{
        DispatchMessage, DispatchReceipt, InputOrigin, InvocationContext, InvocationInput,
        ObjectRequest, IncidenceRoutingMetadata, // iws-ipp test validated wire incidence headers 2026-12-02-05-01
    };

    struct EchoObject;

    #[async_trait]
    impl ProcessingObject for EchoObject {
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
            Ok(request.payload)
        }
    }

    struct TestPolicy;

    #[async_trait]
    impl PolicyGuard for TestPolicy {
        async fn authorize(&self, _context: &InvocationContext) -> Result<(), PolicyFault> {
            Ok(())
        }
    }

    struct DenyPolicy;

    #[async_trait]
    impl PolicyGuard for DenyPolicy {
        async fn authorize(&self, _context: &InvocationContext) -> Result<(), PolicyFault> {
            Err(PolicyFault::Denied)
        }
    }

    struct StallingPolicy;

    #[async_trait]
    impl PolicyGuard for StallingPolicy {
        async fn authorize(&self, _context: &InvocationContext) -> Result<(), PolicyFault> {
            std::future::pending::<Result<(), PolicyFault>>().await
        }
    }

    struct PausedPolicy {
        started: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    }

    #[async_trait]
    impl PolicyGuard for PausedPolicy {
        async fn authorize(&self, _context: &InvocationContext) -> Result<(), PolicyFault> {
            self.started.notify_one();
            self.release.notified().await;
            Ok(())
        }
    }

    struct PausedObject {
        started: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    }

    #[async_trait]
    impl ProcessingObject for PausedObject {
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
            self.started.notify_one();
            self.release.notified().await;
            Ok(request.payload)
        }
    }

    #[derive(Default)]
    struct TestAudit {
        events: Mutex<Vec<AuditEvent>>,
        fail_pre_dispatch: AtomicBool,
        stalled_stage: Mutex<Option<AuditStage>>,
    }

    #[async_trait]
    impl AuditStore for TestAudit {
        async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> {
            let stalled_stage = *self
                .stalled_stage
                .lock()
                .expect("audit stall configuration is not poisoned");
            if stalled_stage == Some(event.stage) {
                std::future::pending::<()>().await;
            }
            if self.fail_pre_dispatch.load(Ordering::SeqCst)
                && event.stage == AuditStage::PreparedForDispatch
            {
                return Err(AuditFault::Unavailable);
            }
            let mut events = self.events.lock().expect("audit mutex is not poisoned");
            let sequence = events.len() as u64 + 1;
            events.push(event);
            Ok(AuditReceipt {
                sequence,
                event_digest: format!("event-{sequence}"),
                previous_digest: sequence
                    .checked_sub(1)
                    .map(|value| format!("event-{value}")),
            })
        }
    }

    #[derive(Default)]
    struct TestDispatcher {
        calls: Mutex<Vec<DispatchMessage>>,
        stall: bool,
    }

    #[async_trait]
    impl OutputDispatcher for TestDispatcher {
        async fn dispatch(
            &self,
            message: DispatchMessage,
        ) -> Result<Vec<DispatchReceipt>, DispatchFault> {
            self.calls
                .lock()
                .expect("dispatch mutex is not poisoned")
                .push(message);
            if self.stall {
                std::future::pending::<()>().await;
            }
            Ok(Vec::new())
        }
    }

    fn context() -> InvocationContext {
        InvocationContext {
            node_id: "node".to_owned(),
            channel_id: "echo".to_owned(),
            invocation_id: "invocation-1".to_owned(),
            correlation_id: Some("correlation-1".to_owned()),
            source: InputOrigin::Local,
            source_node_id: None,
            source_channel_id: None,
            edge_id: None,
        }
    }

    fn executor(
        audit: Arc<TestAudit>,
        dispatcher: Arc<TestDispatcher>,
        input_schema: Value,
        output_schema: Value,
    ) -> Executor {
        Executor::new(
            ExecutorConfig {
                node_id: "node".to_owned(),
                channel_id: "echo".to_owned(),
                input_schema,
                output_schema,
                checksum_algorithm: ChecksumAlgorithm::Sha256,
                max_latency: Duration::from_secs(1),
            },
            Arc::new(EchoObject),
            Arc::new(TestPolicy),
            audit,
            dispatcher,
        )
        .expect("executor configuration is valid")
    }

    fn executor_with_policy(
        audit: Arc<TestAudit>,
        dispatcher: Arc<TestDispatcher>,
        policy: Arc<dyn PolicyGuard>,
        max_latency: Duration,
    ) -> Executor {
        Executor::new(
            ExecutorConfig {
                node_id: "node".to_owned(),
                channel_id: "echo".to_owned(),
                input_schema: json!({"type": "object"}),
                output_schema: json!({"type": "object"}),
                checksum_algorithm: ChecksumAlgorithm::Sha256,
                max_latency,
            },
            Arc::new(EchoObject),
            policy,
            audit,
            dispatcher,
        )
        .expect("executor configuration is valid")
    }

    fn invocation() -> InvocationInput {
        InvocationInput {
            context: context(),
            payload: json!({"value": "request"}),
            expected_digest: None,
        }
    }

    fn grant_policy(resource: ResourcePath) -> Arc<GrantPolicyGuard> { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let root = GrantSpec::new( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            GrantLevel::Execute, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            [GrantOperation::Invoke], // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            [resource], // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            BranchPath::root(), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            None, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            None, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        ) // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        .unwrap(); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let local = GrantSpec::new( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            GrantLevel::Manage, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            [ // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                GrantOperation::View, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                GrantOperation::Invoke, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                GrantOperation::Dispatch, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                GrantOperation::SetRoutes, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                GrantOperation::Delegate, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            ], // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            [ResourcePath::root()], // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            BranchPath::root(), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            None, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            None, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        ) // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        .unwrap(); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        Arc::new(GrantPolicyGuard::new(root, local).unwrap()) // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
    } // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27

    #[tokio::test] // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
    async fn scoped_policy_binds_and_audits_an_allowed_root() { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let audit = Arc::new(TestAudit::default()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let dispatcher = Arc::new(TestDispatcher::default()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let policy = grant_policy(ResourcePath::new(["channel", "node", "echo"]).unwrap()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let executor = executor_with_policy( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            audit.clone(), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            dispatcher.clone(), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            policy.clone(), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            Duration::from_secs(1), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        ); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let (result, snapshot) = executor.execute_traced(invocation()).await; // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert!(result.is_ok()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let incidence = snapshot.unwrap().id; // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let events = audit.events.lock().unwrap(); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!(events[0].stage, AuditStage::PolicyAllowed); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let evidence = events[0].policy_evidence.as_ref().unwrap(); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!(evidence.policy_version, 1); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!(evidence.decision, GrantDecision::Allowed); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!(evidence.operation, GrantOperation::Invoke); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!(dispatcher.calls.lock().unwrap().len(), 1); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        drop(events); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!(policy.root_handle(incidence).err(), Some(crate::authorization::GrantFault::UnknownGrant)); // iws-ipp verify the successful root grant is reclaimed automatically 2026-12-02-15-41
    } // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27

    #[tokio::test] // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
    async fn scoped_policy_denial_is_audited_before_dispatch() { // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let audit = Arc::new(TestAudit::default()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let dispatcher = Arc::new(TestDispatcher::default()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let policy = grant_policy(ResourcePath::new(["channel", "node", "other"]).unwrap()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let executor = executor_with_policy( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            audit.clone(), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            dispatcher.clone(), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            policy.clone(), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            Duration::from_secs(1), // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        ); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let (result, snapshot) = executor.execute_traced(invocation()).await; // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert!(matches!( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            result, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            Err(ExecuteFault::Policy(PolicyFault::GrantDenied(evidence))) // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                if evidence.decision == GrantDecision::Denied // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
                    && evidence.reason_code.as_deref() == Some("insufficient_authority") // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        )); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let incidence = snapshot.unwrap().id; // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert!(dispatcher.calls.lock().unwrap().is_empty()); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        let events = audit.events.lock().unwrap(); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!(events[0].stage, AuditStage::PolicyDenied); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!( // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            events[0].policy_evidence.as_ref().unwrap().decision, // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
            GrantDecision::Denied // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        ); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        drop(events); // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27
        assert_eq!(policy.root_handle(incidence).err(), Some(crate::authorization::GrantFault::UnknownGrant)); // iws-ipp verify denied root grants are reclaimed automatically 2026-12-02-15-41
    } // iws-ipp bind and audit scoped grant decisions 2026-12-02-12-27

    #[tokio::test]
    async fn internal_origin_requires_a_runtime_bound_incidence() {
        let audit = Arc::new(TestAudit::default());
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor(
            audit.clone(),
            dispatcher.clone(),
            json!({"type": "object"}),
            json!({"type": "object"}),
        );
        let mut input = invocation();
        input.context.source = InputOrigin::Internal;
        input.context.source_node_id = Some("node".to_owned());
        input.context.source_channel_id = Some("source".to_owned());
        input.context.edge_id = Some("route".to_owned());
        let result = executor.execute(input).await;
        assert!(matches!(result, Err(ExecuteFault::InvalidContext(code)) if code == "incidence_mismatch"));
        assert!(dispatcher.calls.lock().unwrap().is_empty());
        assert_eq!(audit.events.lock().unwrap()[0].detail_code.as_deref(), Some("IPP_INCIDENCE_MISMATCH"));
    }

    #[test] // iws-ipp validate the runtime incidence wire integer contract 2026-12-02-05-01
    fn incidence_wire_metadata_accepts_only_positive_safe_json_integers() { // iws-ipp reject invalid routing identifiers before continuation 2026-12-02-05-01
        let first = serde_json::from_str::<IncidenceRoutingMetadata>(r#"{"IPP_incidence":1}"#).unwrap(); // iws-ipp accept the minimum valid wire number 2026-12-02-05-01
        assert_eq!(first.number(), 1); // iws-ipp preserve the minimum valid number 2026-12-02-05-01
        assert_eq!(serde_json::to_value(first).unwrap(), json!({"IPP_incidence": 1})); // iws-ipp serialize the reserved field as a JSON integer 2026-12-02-05-01
        let maximum = serde_json::from_str::<IncidenceRoutingMetadata>(r#"{"IPP_incidence":9007199254740991}"#).unwrap(); // iws-ipp accept the maximum exact JSON integer 2026-12-02-05-01
        assert_eq!(maximum.number(), 9_007_199_254_740_991); // iws-ipp preserve the maximum valid number 2026-12-02-05-01
        for wire in [r#"{}"#, r#"{"IPP_incidence":0}"#, r#"{"IPP_incidence":9007199254740992}"#, r#"{"IPP_incidence":18446744073709551616}"#, r#"{"IPP_incidence":-1}"#, r#"{"IPP_incidence":1.0}"#, r#"{"IPP_incidence":1.5}"#, r#"{"IPP_incidence":"1"}"#] { // iws-ipp cover missing, zero, overflow, negative, fractional, and string wire claims 2026-12-02-05-01
            assert!(serde_json::from_str::<IncidenceRoutingMetadata>(wire).is_err(), "{wire}"); // iws-ipp reject any non-positive-safe-integer metadata 2026-12-02-05-01
        } // iws-ipp finish invalid wire incidence cases 2026-12-02-05-01
    } // iws-ipp finish safe wire integer regression 2026-12-02-05-01

    #[tokio::test] // iws-ipp verify outgoing incidence is the saved admitted identity 2026-12-02-05-01
    async fn dispatched_incidence_header_matches_saved_admission_and_stays_out_of_object_input() { // iws-ipp protect the Object boundary while binding outflows 2026-12-02-05-01
        let audit = Arc::new(TestAudit::default()); // iws-ipp capture root audit incidence identity 2026-12-02-05-01
        let dispatcher = Arc::new(TestDispatcher::default()); // iws-ipp capture the exact typed dispatch message 2026-12-02-05-01
        let executor = executor(audit.clone(), dispatcher.clone(), json!({"type": "object"}), json!({"type": "object"})); // iws-ipp build a deterministic offline root Executor 2026-12-02-05-01
        let (execution, snapshot) = executor.execute_traced(invocation()).await; // iws-ipp run the root through normal admission 2026-12-02-05-01
        let execution = execution.expect("the local root completes"); // iws-ipp require the ordinary output to remain successful 2026-12-02-05-01
        let incidence = snapshot.expect("the root admission is traced").id; // iws-ipp retain the Executor-assigned identity 2026-12-02-05-01
        let messages = dispatcher.calls.lock().unwrap(); // iws-ipp inspect the produced outflow 2026-12-02-05-01
        assert_eq!(messages.len(), 1); // iws-ipp require exactly one captured outflow 2026-12-02-05-01
        let message = &messages[0]; // iws-ipp inspect the outgoing routing and business data separately 2026-12-02-05-01
        assert_eq!(message.routing.number(), incidence.number()); // iws-ipp bind the wire claim to the saved admission 2026-12-02-05-01
        assert_eq!(serde_json::to_value(&message.routing).unwrap(), json!({"IPP_incidence": incidence.number()})); // iws-ipp retain the protocol field outside the payload 2026-12-02-05-01
        assert_eq!(message.payload, execution.output); // iws-ipp preserve ordinary business output 2026-12-02-05-01
        assert!(serde_json::to_value(&message.context).unwrap().get("IPP_incidence").is_none()); // iws-ipp keep flow identity out of shared invocation context 2026-12-02-05-01
        assert!(message.payload.get("IPP_incidence").is_none()); // iws-ipp keep flow identity out of Object business data 2026-12-02-05-01
        assert!(audit.events.lock().unwrap().iter().all(|event| event.incidence_number == Some(incidence.number()))); // iws-ipp bind root audit evidence to the same admitted identity 2026-12-02-05-01
    } // iws-ipp finish outgoing incidence and Object-boundary regression 2026-12-02-05-01

    #[tokio::test]
    async fn successful_path_persists_pre_dispatch_audit_and_fresh_output_digest() {
        let audit = Arc::new(TestAudit::default());
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor(
            audit.clone(),
            dispatcher.clone(),
            json!({"type": "object"}),
            json!({"type": "object"}),
        );
        let result = executor
            .execute(InvocationInput {
                context: context(),
                payload: json!({"value": "accepted"}),
                expected_digest: None,
            })
            .await
            .expect("invocation succeeds");

        let events = audit.events.lock().expect("audit mutex is not poisoned");
        assert_eq!(events[0].stage, AuditStage::PreparedForDispatch);
        assert_eq!(events[1].stage, AuditStage::DispatchCompleted);
        assert_eq!(
            events[0].output_digest.as_deref(),
            Some(result.output_digest.as_str())
        );
        let messages = dispatcher
            .calls
            .lock()
            .expect("dispatch mutex is not poisoned");
        assert_eq!(messages[0].output_digest, result.output_digest);
        assert_eq!(messages[0].encoded_payload, br#"{"value":"accepted"}"#);
    }

    #[tokio::test]
    async fn audit_failure_before_dispatch_withholds_output() {
        let audit = Arc::new(TestAudit::default());
        audit.fail_pre_dispatch.store(true, Ordering::SeqCst);
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor(
            audit,
            Arc::clone(&dispatcher),
            json!({"type": "object"}),
            json!({"type": "object"}),
        );
        let result = executor
            .execute(InvocationInput {
                context: context(),
                payload: json!({"value": "must-not-escape"}),
                expected_digest: None,
            })
            .await;

        assert!(matches!(
            result,
            Err(ExecuteFault::Audit(AuditFault::Unavailable))
        ));
        assert!(
            dispatcher
                .calls
                .lock()
                .expect("dispatch mutex is not poisoned")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn policy_denial_is_audited_and_never_dispatched() {
        let audit = Arc::new(TestAudit::default());
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor_with_policy(
            Arc::clone(&audit),
            Arc::clone(&dispatcher),
            Arc::new(DenyPolicy),
            Duration::from_secs(1),
        );

        assert!(matches!(
            executor.execute(invocation()).await,
            Err(ExecuteFault::Policy(PolicyFault::Denied))
        ));
        assert_eq!(
            audit.events.lock().unwrap()[0].stage,
            AuditStage::PolicyDenied
        );
        assert!(dispatcher.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn stalled_policy_expires_the_invocation_deadline_without_dispatch() {
        let audit = Arc::new(TestAudit::default());
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor_with_policy(
            Arc::clone(&audit),
            Arc::clone(&dispatcher),
            Arc::new(StallingPolicy),
            Duration::from_millis(50),
        );

        let result =
            tokio::time::timeout(Duration::from_millis(500), executor.execute(invocation()))
                .await
                .expect("stalled policy is bounded");
        assert!(matches!(result, Err(ExecuteFault::Timeout)));
        assert_eq!(
            audit.events.lock().unwrap()[0].detail_code.as_deref(),
            Some("IPP_POLICY_TIMEOUT")
        );
        assert!(dispatcher.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn policy_and_object_share_one_invocation_deadline() {
        let audit = Arc::new(TestAudit::default());
        let dispatcher = Arc::new(TestDispatcher::default());
        let policy_started = Arc::new(tokio::sync::Notify::new());
        let policy_release = Arc::new(tokio::sync::Notify::new());
        let object_started = Arc::new(tokio::sync::Notify::new());
        let object_release = Arc::new(tokio::sync::Notify::new());
        let executor = Executor::new(
            ExecutorConfig {
                node_id: "node".to_owned(),
                channel_id: "echo".to_owned(),
                input_schema: json!({"type": "object"}),
                output_schema: json!({"type": "object"}),
                checksum_algorithm: ChecksumAlgorithm::Sha256,
                max_latency: Duration::from_millis(170),
            },
            Arc::new(PausedObject {
                started: Arc::clone(&object_started),
                release: Arc::clone(&object_release),
            }),
            Arc::new(PausedPolicy {
                started: Arc::clone(&policy_started),
                release: Arc::clone(&policy_release),
            }),
            audit.clone(),
            dispatcher.clone(),
        )
        .expect("executor configuration is valid");
        let release_policy = Arc::clone(&policy_release);
        let wait_for_policy = Arc::clone(&policy_started);
        let wait_for_object = Arc::clone(&object_started);
        let release_object = Arc::clone(&object_release);
        let releases = tokio::spawn(async move {
            wait_for_policy.notified().await;
            tokio::time::sleep(Duration::from_millis(70)).await;
            release_policy.notify_one();
            wait_for_object.notified().await;
            tokio::time::sleep(Duration::from_millis(120)).await;
            release_object.notify_one();
        });

        let result =
            tokio::time::timeout(Duration::from_millis(600), executor.execute(invocation()))
                .await
                .expect("shared invocation deadline is bounded");
        assert!(matches!(result, Err(ExecuteFault::Timeout)));
        let events = audit.events.lock().unwrap();
        assert_eq!(events[0].stage, AuditStage::ObjectFailed);
        assert_eq!(
            events[0].detail_code.as_deref(),
            Some("IPP_EXECUTION_TIMEOUT")
        );
        assert!(dispatcher.calls.lock().unwrap().is_empty());
        drop(events);
        releases.await.expect("controlled stages are released");
    }

    #[tokio::test]
    async fn stalled_pre_dispatch_audit_is_bounded_and_withholds_output() {
        let audit = Arc::new(TestAudit::default());
        *audit.stalled_stage.lock().unwrap() = Some(AuditStage::PreparedForDispatch);
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor_with_policy(
            Arc::clone(&audit),
            Arc::clone(&dispatcher),
            Arc::new(TestPolicy),
            Duration::from_millis(50),
        );

        let result =
            tokio::time::timeout(Duration::from_millis(500), executor.execute(invocation()))
                .await
                .expect("stalled pre-dispatch audit is bounded");
        assert!(matches!(result, Err(ExecuteFault::Timeout)));
        let events = audit.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].stage, AuditStage::Rejected);
        assert_eq!(
            events[0].detail_code.as_deref(),
            Some("IPP_PRE_DISPATCH_AUDIT_TIMEOUT")
        );
        assert!(dispatcher.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn stalled_completion_audit_is_bounded_after_dispatch() {
        let audit = Arc::new(TestAudit::default());
        *audit.stalled_stage.lock().unwrap() = Some(AuditStage::DispatchCompleted);
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor_with_policy(
            Arc::clone(&audit),
            Arc::clone(&dispatcher),
            Arc::new(TestPolicy),
            Duration::from_millis(50),
        );

        let result =
            tokio::time::timeout(Duration::from_millis(500), executor.execute(invocation()))
                .await
                .expect("stalled completion audit is bounded");
        assert!(matches!(result, Err(ExecuteFault::Timeout)));
        assert_eq!(dispatcher.calls.lock().unwrap().len(), 1);
        let events = audit.events.lock().unwrap();
        assert_eq!(events[0].stage, AuditStage::PreparedForDispatch);
        assert_eq!(events[1].stage, AuditStage::DispatchFailed);
        assert_eq!(
            events[1].detail_code.as_deref(),
            Some("IPP_DISPATCH_COMPLETION_AUDIT_TIMEOUT")
        );
    }

    #[tokio::test]
    async fn stalled_dispatch_is_bounded_and_finalized_as_failed() {
        let audit = Arc::new(TestAudit::default());
        let dispatcher = Arc::new(TestDispatcher {
            stall: true,
            ..TestDispatcher::default()
        });
        let executor = executor_with_policy(
            Arc::clone(&audit),
            Arc::clone(&dispatcher),
            Arc::new(TestPolicy),
            Duration::from_millis(50),
        );

        let result =
            tokio::time::timeout(Duration::from_millis(500), executor.execute(invocation()))
                .await
                .expect("stalled dispatch is bounded");
        assert!(matches!(result, Err(ExecuteFault::Timeout)));
        assert_eq!(dispatcher.calls.lock().unwrap().len(), 1);
        let events = audit.events.lock().unwrap();
        assert_eq!(events[0].stage, AuditStage::PreparedForDispatch);
        assert_eq!(events[1].stage, AuditStage::DispatchFailed);
        assert_eq!(
            events[1].detail_code.as_deref(),
            Some("IPP_DISPATCH_TIMEOUT")
        );
    }

    #[tokio::test]
    async fn failure_finalization_has_its_own_bounded_deadline() {
        let audit = Arc::new(TestAudit::default());
        *audit.stalled_stage.lock().unwrap() = Some(AuditStage::PolicyDenied);
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor_with_policy(
            Arc::clone(&audit),
            Arc::clone(&dispatcher),
            Arc::new(DenyPolicy),
            Duration::from_millis(50),
        );

        let result = tokio::time::timeout(Duration::from_secs(2), executor.execute(invocation()))
            .await
            .expect("failure finalization has a separate bound");
        assert!(matches!(
            result,
            Err(ExecuteFault::FailureFinalizationTimeout)
        ));
        assert!(dispatcher.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn input_schema_rejection_is_audited_without_calling_the_object() {
        let audit = Arc::new(TestAudit::default());
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor(
            Arc::clone(&audit),
            Arc::clone(&dispatcher),
            json!({"type": "string"}),
            json!({"type": "string"}),
        );
        let result = executor
            .execute(InvocationInput {
                context: context(),
                payload: json!("valid schema check cannot reach handler?"),
                expected_digest: None,
            })
            .await;
        assert!(result.is_ok());

        let another = executor
            .execute(InvocationInput {
                context: InvocationContext {
                    invocation_id: "invocation-2".to_owned(),
                    ..context()
                },
                payload: json!({"wrong": "shape"}),
                expected_digest: None,
            })
            .await;
        assert!(matches!(another, Err(ExecuteFault::InputSchema(_))));
        assert_eq!(
            audit.events.lock().expect("audit mutex is not poisoned")[2].stage,
            AuditStage::Rejected
        );
        assert_eq!(
            dispatcher
                .calls
                .lock()
                .expect("dispatch mutex is not poisoned")
                .len(),
            1
        );
    }
}
