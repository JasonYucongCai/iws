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
}
