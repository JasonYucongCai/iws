use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iws_ipp::canonical::canonical_json;
use iws_ipp::definition::ChecksumAlgorithm;
use iws_ipp::validation::validate_payload;
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};
use thiserror::Error;

use crate::ports::{
    AuditEvent, AuditFault, AuditStage, AuditStore, DispatchFault, ObjectFault, OutputDispatcher,
    PolicyFault, PolicyGuard, ProcessingObject,
};
use crate::records::{
    DispatchMessage, ExecutionResult, Incidence, InputOrigin, InvocationContext, InvocationInput,
    ObjectRequest, IncidenceRoutingMetadata, // iws-ipp attach validated wire metadata to outflows 2026-12-02-05-01
};

const FAILURE_FINALIZATION_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub(crate) struct ActiveObjectCall {
    pub(crate) node: String,
    pub(crate) channel: String,
    pub(crate) incidence: Incidence,
    pub(crate) deadline: tokio::time::Instant,
}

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
        let result = self.execute_with_incidence(input, None, None, &mut trace).await;
        (result, trace.map(|trace| {
            let mut snapshot = trace.snapshot();
            snapshot.graph = self.installed_graph.clone();
            snapshot
        }))
    }

    pub(crate) async fn execute_continuation(
        &self,
        input: InvocationInput,
        incidence: Incidence,
    ) -> Result<ExecutionResult, ExecuteFault> {
        self.execute_with_incidence(input, Some(incidence), None, &mut None).await
    }

    pub(crate) async fn execute_bound_service(&self, input: InvocationInput, caller: ActiveObjectCall) -> Result<ExecutionResult, ExecuteFault> {
        self.execute_with_incidence(input, Some(caller.incidence), Some(caller.deadline), &mut None).await
    }

    async fn execute_with_incidence(
        &self,
        input: InvocationInput,
        incidence: Option<Incidence>,
        parent_deadline: Option<tokio::time::Instant>,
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
        if expects_continuation != incidence.is_some() {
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
        let incidence = match incidence { // iws-incidence durable allocation 2026-12-01-22-14
            Some(admitted) => admitted, // iws-incidence durable allocation 2026-12-01-22-14
            None => tokio::time::timeout_at(deadline, self.audit.reserve_incidence()).await // iws-incidence durable allocation 2026-12-01-22-14
                .map_err(|_| ExecuteFault::Timeout)?.map_err(ExecuteFault::Audit)?, // iws-incidence durable allocation 2026-12-01-22-14
        }; // iws-incidence durable allocation 2026-12-01-22-14
        *observed = Some(incidence.clone());
        let context = input.context.clone();
        let record = |stage| incidence.record(&context.node_id, &context.channel_id, stage,
            context.source_channel_id.as_deref(), context.edge_id.as_deref());
        use iws_ipp_incidence::Stage;
        record(Stage::Received);
        let result = AUDIT_INCIDENCE.scope(Some(incidence.id().number()), self.run_guarded(input, incidence.clone(), deadline, &record)).await; // iws-incidence audit identity 2026-12-01-22-16
        record(if result.is_ok() { Stage::Completed } else { Stage::Failed });
        result
    }

    async fn run_guarded(
        &self,
        input: InvocationInput,
        incidence: Incidence,
        deadline: tokio::time::Instant,
        record: &(impl Fn(iws_ipp_incidence::Stage) + Sync),
    ) -> Result<ExecutionResult, ExecuteFault> {
        use iws_ipp_incidence::Stage;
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

        match tokio::time::timeout_at(deadline, self.policy.authorize(&input.context)).await {
            Ok(Ok(())) => record(Stage::Authorized),
            Ok(Err(fault)) => {
                record(Stage::PolicyDenied);
                let code = match &fault {
                    PolicyFault::Denied => "IPP_POLICY_DENIED",
                    PolicyFault::Unavailable => "IPP_POLICY_UNAVAILABLE",
                };
                return self
                    .finalize_failure(
                        &input.context,
                        AuditStage::PolicyDenied,
                        code,
                        Some(input_digest),
                        None,
                        ExecuteFault::Policy(fault),
                    )
                    .await;
            }
            Err(_) => {
                return self
                    .finalize_failure(
                        &input.context,
                        AuditStage::PolicyDenied,
                        "IPP_POLICY_TIMEOUT",
                        Some(input_digest),
                        None,
                        ExecuteFault::Timeout,
                    )
                    .await;
            }
        }

        let object_request = ObjectRequest {
            context: input.context.clone(),
            payload: input.payload,
        };
        let caller = ActiveObjectCall { node: input.context.node_id.clone(), channel: input.context.channel_id.clone(), incidence: incidence.clone(), deadline };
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
                context: input.context.clone(),
                payload: output.clone(),
                encoded_payload: encoded_output,
                digest_algorithm: self.config.checksum_algorithm,
                output_digest: output_digest.clone(),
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
        let event = self.event(
            context,
            stage,
            input_digest,
            output_digest,
            Some(detail_code.to_owned()),
        )?;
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
