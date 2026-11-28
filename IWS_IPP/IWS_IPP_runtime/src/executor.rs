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
    DispatchMessage, ExecutionResult, InvocationContext, InvocationInput, ObjectRequest,
};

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
        })
    }

    pub async fn execute(&self, input: InvocationInput) -> Result<ExecutionResult, ExecuteFault> {
        if input.context.node_id != self.config.node_id
            || input.context.channel_id != self.config.channel_id
        {
            return Err(ExecuteFault::ForeignChannel);
        }
        if let Err(error) = input.context.validate() {
            self.record_failure(
                &input.context,
                AuditStage::Rejected,
                "IPP_CONTROL_INVALID_ORIGIN",
                None,
                None,
            )
            .await?;
            return Err(ExecuteFault::InvalidContext(error.to_string()));
        }

        let input_bytes =
            canonical_json(&input.payload).map_err(|_| ExecuteFault::IntegrityEncoding)?;
        let input_digest = digest(self.config.checksum_algorithm, &input_bytes);
        if input
            .expected_digest
            .as_ref()
            .is_some_and(|expected| !expected.eq_ignore_ascii_case(&input_digest))
        {
            self.record_failure(
                &input.context,
                AuditStage::Rejected,
                "IPP_INTEGRITY_DIGEST_MISMATCH",
                Some(input_digest),
                None,
            )
            .await?;
            return Err(ExecuteFault::InputDigestMismatch);
        }
        if let Err(issue) = validate_payload(&self.config.input_schema, &input.payload) {
            self.record_failure(
                &input.context,
                AuditStage::Rejected,
                "IPP_INTEGRITY_INPUT_SCHEMA",
                Some(input_digest),
                None,
            )
            .await?;
            return Err(ExecuteFault::InputSchema(issue.message));
        }

        if let Err(fault) = self.policy.authorize(&input.context).await {
            let code = match fault {
                PolicyFault::Denied => "IPP_POLICY_DENIED",
                PolicyFault::Unavailable => "IPP_POLICY_UNAVAILABLE",
            };
            self.record_failure(
                &input.context,
                AuditStage::PolicyDenied,
                code,
                Some(input_digest),
                None,
            )
            .await?;
            return Err(ExecuteFault::Policy(fault));
        }

        let object_request = ObjectRequest {
            context: input.context.clone(),
            payload: input.payload,
        };
        let output = match tokio::time::timeout(
            self.config.max_latency,
            self.object.process(object_request),
        )
        .await
        {
            Ok(Ok(output)) => output,
            Ok(Err(fault)) => {
                self.record_failure(
                    &input.context,
                    AuditStage::ObjectFailed,
                    &fault.code,
                    Some(input_digest),
                    None,
                )
                .await?;
                return Err(ExecuteFault::Object(fault));
            }
            Err(_) => {
                self.record_failure(
                    &input.context,
                    AuditStage::ObjectFailed,
                    "IPP_EXECUTION_TIMEOUT",
                    Some(input_digest),
                    None,
                )
                .await?;
                return Err(ExecuteFault::Timeout);
            }
        };

        if let Err(issue) = validate_payload(&self.config.output_schema, &output) {
            self.record_failure(
                &input.context,
                AuditStage::OutputRejected,
                "IPP_INTEGRITY_OUTPUT_SCHEMA",
                Some(input_digest),
                None,
            )
            .await?;
            return Err(ExecuteFault::OutputSchema(issue.message));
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
        self.audit
            .append(prepared_event)
            .await
            .map_err(ExecuteFault::Audit)?;

        let dispatch = self
            .dispatcher
            .dispatch(DispatchMessage {
                context: input.context.clone(),
                payload: output.clone(),
                encoded_payload: encoded_output,
                digest_algorithm: self.config.checksum_algorithm,
                output_digest: output_digest.clone(),
            })
            .await;

        match dispatch {
            Ok(receipts) => {
                self.record_event(
                    &input.context,
                    AuditStage::DispatchCompleted,
                    Some(input_digest),
                    Some(output_digest.clone()),
                    if receipts.is_empty() {
                        Some("IPP_ROUTING_NO_DESTINATION".to_owned())
                    } else {
                        None
                    },
                )
                .await?;
                Ok(ExecutionResult {
                    invocation_id: input.context.invocation_id,
                    output,
                    output_digest,
                    dispatch_receipts: receipts,
                })
            }
            Err(fault) => {
                self.record_event(
                    &input.context,
                    AuditStage::DispatchFailed,
                    Some(input_digest),
                    Some(output_digest),
                    Some(match fault {
                        DispatchFault::Rejected => "IPP_DISPATCH_REJECTED".to_owned(),
                        DispatchFault::Unavailable => "IPP_DISPATCH_UNAVAILABLE".to_owned(),
                    }),
                )
                .await?;
                Err(ExecuteFault::Dispatch(fault))
            }
        }
    }

    async fn record_failure(
        &self,
        context: &InvocationContext,
        stage: AuditStage,
        detail_code: &str,
        input_digest: Option<String>,
        output_digest: Option<String>,
    ) -> Result<(), ExecuteFault> {
        self.record_event(
            context,
            stage,
            input_digest,
            output_digest,
            Some(detail_code.to_owned()),
        )
        .await
    }

    async fn record_event(
        &self,
        context: &InvocationContext,
        stage: AuditStage,
        input_digest: Option<String>,
        output_digest: Option<String>,
        detail_code: Option<String>,
    ) -> Result<(), ExecuteFault> {
        let event = self.event(context, stage, input_digest, output_digest, detail_code)?;
        self.audit
            .append(event)
            .await
            .map(|_| ())
            .map_err(ExecuteFault::Audit)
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
    #[error("execution exceeded its invocation deadline")]
    Timeout,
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
        ObjectRequest,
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

    #[derive(Default)]
    struct TestAudit {
        events: Mutex<Vec<AuditEvent>>,
        fail_pre_dispatch: AtomicBool,
    }

    #[async_trait]
    impl AuditStore for TestAudit {
        async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> {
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

    #[tokio::test]
    async fn successful_path_persists_pre_dispatch_audit_and_fresh_output_digest() {
        let audit = Arc::new(TestAudit::default());
        let dispatcher = Arc::new(TestDispatcher::default());
        let executor = executor(
            Arc::clone(&audit),
            Arc::clone(&dispatcher),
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
