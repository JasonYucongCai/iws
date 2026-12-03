use std::{collections::BTreeMap, sync::Arc, time::Duration};

use async_trait::async_trait;
use iws_ipp_runtime::executor::ExecuteFault;
use iws_ipp_runtime::ports::{AuditStore, ObjectFault, PolicyFault, PolicyGuard, ProcessingObject};
use iws_ipp_runtime::records::{InputOrigin, InvocationContext, ObjectRequest};
use iws_ipp_runtime::routing::{ChannelBinding, ConstructionError, RoutingLimits, RuntimeNode, ServiceCaller};
use serde_json::Value;

use crate::{ToolDescriptor, ToolFault, ToolProvider};

pub const DECLARATION: &str = include_str!("../ipp.node.json");

pub struct BasicToolNode {
    node: RuntimeNode,
    provider: Arc<dyn ToolProvider>,
    caller: Option<ServiceCaller>,
}

struct LocalToolPolicy {
    provider: Arc<dyn ToolProvider>,
    tool_id: String,
    origin: InputOrigin,
}

#[async_trait]
impl PolicyGuard for LocalToolPolicy {
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> {
        if context.source == self.origin
            && context.correlation_id.as_ref().is_some_and(|scope| !scope.trim().is_empty() && scope.len() <= 256)
            && context.channel_id == self.tool_id && self.provider.is_enabled(&self.tool_id) {
            Ok(())
        } else {
            Err(PolicyFault::Denied)
        }
    }
}

struct ToolObject {
    provider: Arc<dyn ToolProvider>,
    tool_id: String,
}

fn interoperable_schema(mut schema: Value) -> Value {
    fn bound(value: &mut Value) {
        match value {
            Value::Object(object) => {
                if object.get("maximum").and_then(Value::as_u64) == Some(u64::MAX) {
                    object.insert("maximum".into(), Value::from(9_007_199_254_740_991_u64));
                }
                for child in object.values_mut() { bound(child); }
            }
            Value::Array(values) => values.iter_mut().for_each(bound),
            _ => {}
        }
    }
    bound(&mut schema);
    schema
}

#[async_trait]
impl ProcessingObject for ToolObject {
    async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
        let run = async {
            let scope = request
                .context
                .correlation_id
                .as_deref()
                .ok_or(ToolFault::PermissionDenied)?;
            self.provider.invoke_in(scope, &self.tool_id, request.payload).await
        };
        run.await.map_err(|error| ObjectFault {
            code: error.protocol_code().to_owned(),
        })
    }
}

impl BasicToolNode {
    pub fn bind(
        provider: Arc<dyn ToolProvider>,
        audit: Arc<dyn AuditStore>,
    ) -> Result<Self, ConstructionError> {
        Self::bind_for(provider, audit, None)
    }

    pub fn bind_for(
        provider: Arc<dyn ToolProvider>, audit: Arc<dyn AuditStore>, caller: Option<ServiceCaller>,
    ) -> Result<Self, ConstructionError> {
        let mut definition = iws_ipp::validation::validate_json(DECLARATION.as_bytes())
            .map_err(|_| ConstructionError::InvalidDeclaration)?.definition;
        let template = definition.channels.pop().ok_or(ConstructionError::MissingBinding)?;
        let mut bindings = BTreeMap::new();
        for descriptor in provider.descriptors() {
            let tool_id = descriptor.tool_id.clone();
            let mut channel = template.clone();
            channel.channel_id.clone_from(&tool_id);
            channel.ipp_object.input.template.schema = interoperable_schema(descriptor.request_schema.clone());
            channel.ipp_object.output.template.schema = interoperable_schema(descriptor.result_schema.clone());
            channel.ipp_object.process.description = format!("Execute the bound {tool_id} tool.");
            definition.channels.push(channel);
            if bindings.insert(tool_id.clone(), ChannelBinding {
                object: Arc::new(ToolObject { provider: provider.clone(), tool_id: tool_id.clone() }),
                policy: Arc::new(LocalToolPolicy { provider: provider.clone(), tool_id, origin: if caller.is_some() { InputOrigin::External } else { InputOrigin::Local } }),
            }).is_some() {
                return Err(ConstructionError::MissingBinding);
            }
        }
        let node = RuntimeNode::build(
            &definition, bindings,
            audit,
            RoutingLimits { max_pending: 1, timeout: Duration::from_secs(120) },
        )?;
        Ok(Self { node, provider, caller })
    }
}

#[async_trait]
impl ToolProvider for BasicToolNode {
    fn descriptors(&self) -> &[ToolDescriptor] {
        self.provider.descriptors()
    }

    fn is_enabled(&self, id: &str) -> bool {
        self.provider.is_enabled(id)
    }

    async fn invoke(&self, id: &str, request: Value) -> Result<Value, ToolFault> {
        self.invoke_in("default", id, request).await
    }

    async fn invoke_in(&self, scope: &str, id: &str, request: Value) -> Result<Value, ToolFault> {
        let invocation = uuid::Uuid::new_v4().to_string();
        let scope = Some(scope.to_owned());
        match &self.caller {
            Some(caller) => caller.invoke(&self.node, id, invocation, scope, request).await,
            None => self.node.invoke(id, invocation, scope, request).await,
        }
            .map(|result| result.output)
            .map_err(ToolFault::from_execute_fault)
    }
}

impl ToolFault {
    pub fn protocol_code(&self) -> &'static str {
        match self {
            Self::PermissionDenied => "TOOL_PERMISSION_DENIED",
            Self::NotFound => "TOOL_NOT_FOUND",
            Self::InvalidRequest => "TOOL_INVALID_REQUEST",
            Self::InvalidResult => "TOOL_INVALID_RESULT",
            Self::LimitExceeded => "TOOL_LIMIT_EXCEEDED",
            Self::ReadFailed => "TOOL_READ_FAILED",
            Self::WriteFailed => "TOOL_WRITE_FAILED",
            Self::ExecutionFailed => "TOOL_EXECUTION_FAILED",
        }
    }

    pub fn from_execute_fault(error: ExecuteFault) -> Self {
        match error {
            ExecuteFault::Policy(_) => Self::PermissionDenied,
            ExecuteFault::ForeignChannel => Self::NotFound,
            ExecuteFault::InputSchema(_) => Self::InvalidRequest,
            ExecuteFault::OutputSchema(_) => Self::InvalidResult,
            ExecuteFault::Object(fault) => match fault.code.as_str() {
                "TOOL_PERMISSION_DENIED" => Self::PermissionDenied,
                "TOOL_NOT_FOUND" => Self::NotFound,
                "TOOL_INVALID_REQUEST" => Self::InvalidRequest,
                "TOOL_INVALID_RESULT" => Self::InvalidResult,
                "TOOL_LIMIT_EXCEEDED" => Self::LimitExceeded,
                "TOOL_READ_FAILED" => Self::ReadFailed,
                "TOOL_WRITE_FAILED" => Self::WriteFailed,
                _ => Self::ExecutionFailed,
            },
            _ => Self::ExecutionFailed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ReplayPolicy;
    use iws_ipp_runtime::ports::{AuditEvent, AuditFault, AuditReceipt};
    use serde_json::json;
    use std::sync::Mutex;

    struct Provider {
        descriptors: Vec<ToolDescriptor>,
        observed: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl ToolProvider for Provider {
        fn descriptors(&self) -> &[ToolDescriptor] { &self.descriptors }
        fn is_enabled(&self, id: &str) -> bool { id != "disabled" }
        async fn invoke(&self, id: &str, _: Value) -> Result<Value, ToolFault> {
            self.observed.lock().unwrap().push(id.into());
            Ok(json!({"ok": true}))
        }
    }

    struct Audit;

    #[async_trait]
    impl AuditStore for Audit {
        async fn append(&self, _: AuditEvent) -> Result<AuditReceipt, AuditFault> {
            Ok(AuditReceipt { sequence: 0, event_digest: "fixture".into(), previous_digest: None })
        }
    }

    #[derive(Default)] // iws-agent prove bound tool calls retain the root incidence 2026-12-02-05-05
    struct RecordingAudit(Mutex<Vec<AuditEvent>>); // iws-agent retain exact root and tool audit identities 2026-12-02-05-05

    #[async_trait] // iws-agent observe bound tool execution without external storage 2026-12-02-05-05
    impl AuditStore for RecordingAudit { // iws-agent record the in-process continuation boundary 2026-12-02-05-05
        async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> { // iws-agent capture each guarded audit event 2026-12-02-05-05
            let mut events = self.0.lock().unwrap(); // iws-agent serialize access to deterministic test evidence 2026-12-02-05-05
            events.push(event); // iws-agent retain the event with its assigned incidence 2026-12-02-05-05
            let sequence = events.len() as u64; // iws-agent provide a local append sequence 2026-12-02-05-05
            Ok(AuditReceipt { // iws-agent acknowledge deterministic fixture storage 2026-12-02-05-05
                sequence, // iws-agent return the fixture sequence 2026-12-02-05-05
                event_digest: format!("event-{sequence}"), // iws-agent return a stable fixture digest 2026-12-02-05-05
                previous_digest: sequence.checked_sub(1).map(|previous| format!("event-{previous}")), // iws-agent preserve fixture chain order 2026-12-02-05-05
            }) // iws-agent finish the recording receipt 2026-12-02-05-05
        } // iws-agent finish the recording append operation 2026-12-02-05-05
    } // iws-agent finish the local audit recorder 2026-12-02-05-05

    #[tokio::test]
    async fn exact_tool_channels_apply_guards_before_object() {
        let provider = Arc::new(Provider {
            descriptors: ["lookup", "disabled"].into_iter().map(|name| ToolDescriptor {
                tool_id: name.into(), version: "1".into(), description: name.into(),
                request_schema: json!({"type":"object","required":["query"],"additionalProperties":false,"properties":{"query":{"type":"string"}}}),
                result_schema: json!({"type":"object","required":["ok"]}),
                authority_scope: "fixture".into(), replay_policy: ReplayPolicy::Idempotent,
            }).collect(),
            observed: Mutex::default(),
        });
        let node = BasicToolNode::bind(provider.clone(), Arc::new(Audit)).unwrap();
        assert_eq!(node.invoke("lookup", json!({"tool_id":"disabled","query":"x"})).await, Err(ToolFault::InvalidRequest));
        assert_eq!(node.invoke("disabled", json!({"query":"x"})).await, Err(ToolFault::PermissionDenied));
        assert_eq!(node.invoke("unknown", json!({"query":"x"})).await, Err(ToolFault::NotFound));
        assert!(provider.observed.lock().unwrap().is_empty());
        assert_eq!(node.invoke("lookup", json!({"query":"x"})).await.unwrap(), json!({"ok":true}));
        assert_eq!(*provider.observed.lock().unwrap(), ["lookup"]);
    }

    struct Parent(Arc<BasicToolNode>);

    #[async_trait]
    impl ProcessingObject for Parent {
        async fn process(&self, _: ObjectRequest) -> Result<Value, ObjectFault> {
            self.0.invoke("lookup", json!({})).await.map(|result| json!({"result": result}))
                .map_err(|error| ObjectFault { code: error.protocol_code().into() })
        }
    }

    struct InterleavedProvider { // iws-agent hold one bound service result while another root completes 2026-12-02-19-52
        descriptors: Vec<ToolDescriptor>, // iws-agent expose the same tool contract to both roots 2026-12-02-19-52
        entered: tokio::sync::mpsc::UnboundedSender<String>, // iws-agent report deterministic provider admission 2026-12-02-19-52
        release_first: Arc<tokio::sync::Notify>, // iws-agent control only root A's local service result 2026-12-02-19-52
    } // iws-agent finish interleaved service fixture 2026-12-02-19-52

    #[async_trait] // iws-agent run a deterministic service provider without network access 2026-12-02-19-52
    impl ToolProvider for InterleavedProvider { // iws-agent isolate tool results by each admitted request 2026-12-02-19-52
        fn descriptors(&self) -> &[ToolDescriptor] { &self.descriptors } // iws-agent return the fixed test contract 2026-12-02-19-52
        fn is_enabled(&self, id: &str) -> bool { id != "disabled" } // iws-agent permit the parent and lookup channels 2026-12-02-19-52
        async fn invoke(&self, id: &str, request: Value) -> Result<Value, ToolFault> { // iws-agent expose independently released service work 2026-12-02-19-52
            if id != "lookup" { return Err(ToolFault::NotFound); } // iws-agent reject any unbound provider identity 2026-12-02-19-52
            let run = request["run"].as_str().ok_or(ToolFault::InvalidRequest)?.to_owned(); // iws-agent retain only the test's business result key 2026-12-02-19-52
            self.entered.send(run.clone()).map_err(|_| ToolFault::ExecutionFailed)?; // iws-agent let the test observe each service admission 2026-12-02-19-52
            if run == "A" { self.release_first.notified().await; } // iws-agent hold A until B has settled 2026-12-02-19-52
            Ok(json!({"run": run})) // iws-agent return the result belonging to this service request 2026-12-02-19-52
        } // iws-agent finish deterministic provider invocation 2026-12-02-19-52
    } // iws-agent finish interleaved provider implementation 2026-12-02-19-52

    struct ConcurrentParent(Arc<BasicToolNode>); // iws-agent forward each root's own request into the bound tool 2026-12-02-19-52

    #[async_trait] // iws-agent route two independently admitted roots through one Agent tool node 2026-12-02-19-52
    impl ProcessingObject for ConcurrentParent { // iws-agent retain the original Object boundary 2026-12-02-19-52
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> { // iws-agent pass only declared business input to the tool 2026-12-02-19-52
            let run = request.payload["arguments"]["run"] // iws-agent use the unique fixture label only for audit correlation 2026-12-02-20-08
                .as_str() // iws-agent require a valid test label 2026-12-02-20-08
                .ok_or_else(|| ObjectFault { // iws-agent reject malformed fixture input explicitly 2026-12-02-20-08
                    code: ToolFault::InvalidRequest.protocol_code().into(), // iws-agent preserve the existing bounded request fault 2026-12-02-20-08
                })?; // iws-agent stop before any service call on invalid input 2026-12-02-20-08
            let result = self.0.invoke_in( // iws-agent set only the test service correlation marker 2026-12-02-20-08
                run, // iws-agent distinguish service audit rows without using it as identity 2026-12-02-20-08
                "lookup", // iws-agent invoke the bound service tool 2026-12-02-20-08
                request.payload["arguments"].clone(), // iws-agent pass only declared tool arguments 2026-12-02-20-08
            ).await; // iws-agent await the trusted continuation result 2026-12-02-20-08
            result.map(|result| json!({"result": result})) // iws-agent preserve the matching service result 2026-12-02-20-08
                .map_err(|error| ObjectFault { code: error.protocol_code().into() }) // iws-agent keep tool faults typed at the Object boundary 2026-12-02-20-08
        } // iws-agent finish concurrent parent processing 2026-12-02-19-52
    } // iws-agent finish concurrent parent Object 2026-12-02-19-52

    #[tokio::test]
    async fn bound_tool_cannot_start_a_root_and_shares_parent_trace() {
        let provider = Arc::new(Provider { descriptors: vec![ToolDescriptor {
            tool_id: "lookup".into(), version: "1".into(), description: "Fixture".into(),
            request_schema: json!({"type":"object"}), result_schema: json!({"type":"object"}),
            authority_scope: "fixture".into(), replay_policy: ReplayPolicy::Idempotent,
        }], observed: Mutex::default() });
        let audit = Arc::new(RecordingAudit::default()); // iws-agent observe parent and tool admission in one local audit 2026-12-02-05-05
        let tool = Arc::new(BasicToolNode::bind_for(provider.clone(), audit.clone(), Some(ServiceCaller::new( // iws-agent route tool calls through the current bound Object 2026-12-02-05-05
            "iws-agent-basic-tools".into(), "invoke".into(),
        ))).unwrap());
        assert_eq!(tool.invoke("lookup", json!({})).await, Err(ToolFault::PermissionDenied));
        assert!(provider.observed.lock().unwrap().is_empty());
        let parent = RuntimeNode::bind_local(DECLARATION, "iws-agent-basic-tools", "invoke", ChannelBinding {
            object: Arc::new(Parent(tool)), policy: Arc::new(LocalToolPolicy { provider: provider.clone(), tool_id: "invoke".into(), origin: InputOrigin::Local }),
        }, audit.clone(), Duration::from_secs(2)).unwrap(); // iws-agent share the recording store with the admitted root 2026-12-02-05-05
        let (result, trace) = parent.executor("invoke").unwrap().execute_traced(iws_ipp_runtime::records::InvocationInput {
            context: InvocationContext { node_id: "iws-agent-basic-tools".into(), channel_id: "invoke".into(), invocation_id: "parent".into(),
                correlation_id: Some("fixture".into()), source: InputOrigin::Local, source_node_id: None, source_channel_id: None, edge_id: None },
            payload: json!({"tool_id":"lookup","arguments":{}}), expected_digest: None,
        }).await;
        assert_eq!(result.unwrap().output, json!({"result":{"ok":true}}));
        assert_eq!(*provider.observed.lock().unwrap(), ["lookup"]);
        let trace = trace.unwrap(); // iws-agent inspect the saved parent admission identity 2026-12-02-05-05
        let incidence = trace.id.number(); // iws-agent retain the Executor-assigned root number 2026-12-02-05-05
        assert!(trace.events.iter().any(|event| event.channel == "lookup" && event.from_channel.as_deref() == Some("invoke"))); // iws-agent preserve the bound tool continuation in the parent trace 2026-12-02-05-05
        let events = audit.0.lock().unwrap(); // iws-agent inspect parent and tool audit identities 2026-12-02-05-05
        assert!(events.iter().any(|event| event.channel_id == "invoke" && event.incidence_number == Some(incidence))); // iws-agent bind root events to the saved admission 2026-12-02-05-05
        assert!(events.iter().any(|event| event.channel_id == "lookup" && event.incidence_number == Some(incidence))); // iws-agent bind ServiceCaller continuation to the parent run 2026-12-02-05-05
        assert!(events.iter().all(|event| event.incidence_number == Some(incidence))); // iws-agent reject accidental root reallocation within one bound call 2026-12-02-05-05
    }

    #[tokio::test] // iws-agent verify two bound service continuations remain run-isolated 2026-12-02-19-52
    async fn bound_service_roots_with_identical_local_ids_complete_independently() { // iws-agent exercise out-of-order results with reused request IDs 2026-12-02-19-52
        let (entered, mut admissions) = tokio::sync::mpsc::unbounded_channel(); // iws-agent observe which service call entered first 2026-12-02-19-52
        let release_first = Arc::new(tokio::sync::Notify::new()); // iws-agent leave root A pending until root B completes 2026-12-02-19-52
        let provider = Arc::new(InterleavedProvider { // iws-agent share one service instance across admitted roots 2026-12-02-19-52
            descriptors: vec![ToolDescriptor { // iws-agent bind one exact deterministic tool 2026-12-02-19-52
                tool_id: "lookup".into(), // iws-agent use the declared service tool identity 2026-12-02-19-52
                version: "1".into(), // iws-agent bind the test descriptor version 2026-12-02-19-52
                description: "Fixture".into(), // iws-agent keep the test descriptor local 2026-12-02-19-52
                request_schema: json!({"type":"object"}), // iws-agent accept only structured test input 2026-12-02-19-52
                result_schema: json!({"type":"object"}), // iws-agent return structured test results 2026-12-02-19-52
                authority_scope: "fixture".into(), // iws-agent bind the declared local test scope 2026-12-02-19-52
                replay_policy: ReplayPolicy::Idempotent, // iws-agent avoid implying non-idempotent test effects 2026-12-02-19-52
            }], // iws-agent finish the single-tool provider catalog 2026-12-02-19-52
            entered, // iws-agent install the deterministic admission signal 2026-12-02-19-52
            release_first: release_first.clone(), // iws-agent share the first result gate with the fixture 2026-12-02-19-52
        }); // iws-agent finish interleaved provider construction 2026-12-02-19-52
        let audit = Arc::new(RecordingAudit::default()); // iws-agent observe root and target audit identities 2026-12-02-19-52
        let tool = Arc::new(BasicToolNode::bind_for( // iws-agent build the existing trusted ServiceCaller path 2026-12-02-19-52
            provider.clone(), // iws-agent use the shared deterministic service provider 2026-12-02-19-52
            audit.clone(), // iws-agent retain one audit chain across both executors 2026-12-02-19-52
            Some(ServiceCaller::new("iws-agent-basic-tools".into(), "invoke".into())), // iws-agent bind continuation to the parent channel 2026-12-02-19-52
        ).unwrap()); // iws-agent require the bound tool node to construct 2026-12-02-19-52
        let parent = RuntimeNode::bind_local( // iws-agent admit both roots through the same parent Executor 2026-12-02-19-52
            DECLARATION, // iws-agent use the existing single-channel Agent declaration 2026-12-02-19-52
            "iws-agent-basic-tools", // iws-agent bind the trusted caller node ID 2026-12-02-19-52
            "invoke", // iws-agent bind the trusted caller channel ID 2026-12-02-19-52
            ChannelBinding { // iws-agent install the forwarding Object and ordinary local policy 2026-12-02-19-52
                object: Arc::new(ConcurrentParent(tool)), // iws-agent forward each invocation's business payload 2026-12-02-19-52
                policy: Arc::new(LocalToolPolicy { // iws-agent keep parent root admission explicitly guarded 2026-12-02-19-52
                    provider: provider.clone(), // iws-agent recheck the same local provider availability 2026-12-02-19-52
                    tool_id: "invoke".into(), // iws-agent bind the parent channel identity 2026-12-02-19-52
                    origin: InputOrigin::Local, // iws-agent admit only local roots in this fixture 2026-12-02-19-52
                }), // iws-agent finish parent policy binding 2026-12-02-19-52
            }, // iws-agent finish parent channel binding 2026-12-02-19-52
            audit.clone(), // iws-agent share append-only local audit evidence 2026-12-02-19-52
            Duration::from_secs(5), // iws-agent keep the parent invocation deadline finite 2026-12-02-19-52
        ).unwrap(); // iws-agent require the deterministic parent Executor 2026-12-02-19-52
        let input = |run: &str| iws_ipp_runtime::records::InvocationInput { // iws-agent create root requests with deliberately reused local IDs 2026-12-02-19-52
            context: InvocationContext { // iws-agent preserve the common source contract 2026-12-02-19-52
                node_id: "iws-agent-basic-tools".into(), // iws-agent identify the same bound node 2026-12-02-19-52
                channel_id: "invoke".into(), // iws-agent identify the same bound channel 2026-12-02-19-52
                invocation_id: "same-local-id".into(), // iws-agent intentionally reuse an invocation ID across roots 2026-12-02-19-52
                correlation_id: Some("same-correlation".into()), // iws-agent intentionally reuse the correlation ID across roots 2026-12-02-19-52
                source: InputOrigin::Local, // iws-agent identify each independent local root 2026-12-02-19-52
                source_node_id: None, // iws-agent omit untrusted caller-supplied source identity 2026-12-02-19-52
                source_channel_id: None, // iws-agent omit untrusted caller-supplied source channel 2026-12-02-19-52
                edge_id: None, // iws-agent keep this direct root out of internal route settlement 2026-12-02-19-52
            }, // iws-agent finish the deliberately colliding request context 2026-12-02-19-52
            payload: json!({"tool_id":"lookup","arguments":{"run":run}}), // iws-agent satisfy the declared Agent tool request envelope 2026-12-02-19-52
            expected_digest: None, // iws-agent retain the local Executor's normal digest behavior 2026-12-02-19-52
        }; // iws-agent finish deterministic root request construction 2026-12-02-19-52
        let executor_a = parent.executor("invoke").unwrap(); // iws-agent retain root A's bound Executor 2026-12-02-19-52
        let task_a = tokio::spawn(async move { executor_a.execute_traced(input("A")).await }); // iws-agent start A and hold its service response 2026-12-02-19-52
        assert_eq!( // iws-agent require A to reach its service boundary 2026-12-02-19-52
            tokio::time::timeout(Duration::from_secs(2), admissions.recv()).await.unwrap(), // iws-agent bound the deterministic admission wait 2026-12-02-19-52
            Some("A".to_owned()), // iws-agent confirm A owns the first pending result 2026-12-02-19-52
        ); // iws-agent finish A admission assertion 2026-12-02-19-52
        let executor_b = parent.executor("invoke").unwrap(); // iws-agent retain root B's bound Executor 2026-12-02-19-52
        let task_b = tokio::spawn(async move { executor_b.execute_traced(input("B")).await }); // iws-agent start B with the same local request IDs 2026-12-02-19-52
        assert_eq!( // iws-agent require B to reach its service boundary independently 2026-12-02-19-52
            tokio::time::timeout(Duration::from_secs(2), admissions.recv()).await.unwrap(), // iws-agent bound the second admission wait 2026-12-02-19-52
            Some("B".to_owned()), // iws-agent confirm B has a distinct pending service request 2026-12-02-19-52
        ); // iws-agent finish B admission assertion 2026-12-02-19-52
        let (result_b, snapshot_b) = tokio::time::timeout(Duration::from_secs(2), task_b).await.unwrap().unwrap(); // iws-agent settle B before A is released 2026-12-02-19-52
        assert_eq!(result_b.unwrap().output, json!({"result":{"run":"B"}})); // iws-agent prove B receives only B's service result 2026-12-02-19-52
        assert!(!task_a.is_finished()); // iws-agent prove A remains pending after B completes 2026-12-02-19-52
        release_first.notify_one(); // iws-agent release A only after B's settlement 2026-12-02-19-52
        let (result_a, snapshot_a) = tokio::time::timeout(Duration::from_secs(2), task_a).await.unwrap().unwrap(); // iws-agent settle A after its own service result is released 2026-12-02-19-52
        assert_eq!(result_a.unwrap().output, json!({"result":{"run":"A"}})); // iws-agent prove A receives only A's service result 2026-12-02-19-52
        let incidence_a = snapshot_a.unwrap().id.number(); // iws-agent retain A's Executor-assigned root identity 2026-12-02-19-52
        let incidence_b = snapshot_b.unwrap().id.number(); // iws-agent retain B's Executor-assigned root identity 2026-12-02-19-52
        assert_ne!(incidence_a, incidence_b); // iws-agent require fresh incidence allocation despite reused local IDs 2026-12-02-19-52
        let events = audit.0.lock().unwrap(); // iws-agent inspect the shared append-only execution evidence 2026-12-02-19-52
        for channel in ["invoke", "lookup"] { // iws-agent check parent and bound-service audit boundaries 2026-12-02-19-52
            let incidences: Vec<_> = events.iter().filter(|event| event.channel_id == channel).map(|event| event.incidence_number).collect(); // iws-agent collect each boundary's saved incidence 2026-12-02-19-52
            assert!(incidences.contains(&Some(incidence_a))); // iws-agent require A's evidence at both boundaries 2026-12-02-19-52
            assert!(incidences.contains(&Some(incidence_b))); // iws-agent require B's evidence at both boundaries 2026-12-02-19-52
            assert!(incidences.iter().all(|incidence| *incidence == Some(incidence_a) || *incidence == Some(incidence_b))); // iws-agent reject missing or foreign incidence evidence 2026-12-02-19-52
        } // iws-agent finish parent and service audit checks 2026-12-02-19-52
        let service_events: Vec<_> = events.iter().filter(|event| event.channel_id == "lookup").collect(); // iws-agent correlate target audit rows with the controlled result order 2026-12-02-20-08
        assert!(!service_events.is_empty()); // iws-agent require service-side audit evidence 2026-12-02-20-08
        assert!(service_events.iter().all(|event| match event.correlation_id.as_deref() { // iws-agent verify each service event retains its matching root 2026-12-02-20-08
            Some("A") => event.incidence_number == Some(incidence_a), // iws-agent bind A's service records to A's root 2026-12-02-20-08
            Some("B") => event.incidence_number == Some(incidence_b), // iws-agent bind B's service records to B's root 2026-12-02-20-08
            _ => false, // iws-agent reject missing or unrecognized test correlations 2026-12-02-20-08
        })); // iws-agent finish exact service audit ownership assertion 2026-12-02-20-08
    } // iws-agent finish out-of-order bound-service regression 2026-12-02-19-52
}
