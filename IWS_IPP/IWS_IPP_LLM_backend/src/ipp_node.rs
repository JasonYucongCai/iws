use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use iws_ipp_runtime::ports::{AuditStore, ObjectFault, PolicyGuard, ProcessingObject};
use iws_ipp_runtime::records::ObjectRequest;
use iws_ipp_runtime::routing::{ChannelBinding, ConstructionError, RuntimeNode};
use serde_json::Value;

use crate::{ModelBackend, ModelRequest};

pub const DECLARATION: &str = include_str!("../ipp.node.json");

struct ModelObject {
    backend: Arc<dyn ModelBackend>,
    model_id: String,
}

fn fault(code: &str) -> ObjectFault {
    ObjectFault {
        code: code.to_owned(),
    }
}

#[async_trait]
impl ProcessingObject for ModelObject {
    async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
        let input: ModelRequest = serde_json::from_value(request.payload)
            .map_err(|_| fault("LLM_IPP_INVALID_REQUEST"))?;
        if input.model_id != self.model_id || !self.backend.capabilities().buffered_output {
            return Err(fault("LLM_IPP_MODEL_NOT_BOUND"));
        }
        if input.response_schema.is_some() && !self.backend.capabilities().structured_output {
            return Err(fault("LLM_IPP_OUTPUT_SCHEMA_UNSUPPORTED"));
        }
        if self
            .backend
            .max_output_tokens()
            .is_some_and(|max| input.max_output_tokens > max)
        {
            return Err(fault("LLM_IPP_OUTPUT_BUDGET"));
        }
        let request_id = input.request_id.clone();
        let result = self
            .backend
            .complete(input)
            .await
            .map_err(|_| fault("LLM_IPP_BACKEND_FAILED"))?;
        if result.request_id != request_id {
            return Err(fault("LLM_IPP_RESPONSE_MISMATCH"));
        }
        serde_json::to_value(result).map_err(|_| fault("LLM_IPP_INVALID_RESPONSE"))
    }
}

pub fn bind_buffered(
    backend: Arc<dyn ModelBackend>,
    model_id: String,
    policy: Arc<dyn PolicyGuard>,
    audit: Arc<dyn AuditStore>,
    timeout: Duration,
) -> Result<RuntimeNode, ConstructionError> {
    if model_id.trim().is_empty() {
        return Err(ConstructionError::MissingBinding);
    }
    RuntimeNode::bind_local(
        DECLARATION,
        "iws-llm-backend",
        "complete",
        ChannelBinding {
            object: Arc::new(ModelObject { backend, model_id }),
            policy,
        },
        audit,
        timeout,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use iws_ipp_runtime::executor::ExecuteFault;
    use iws_ipp_runtime::ports::{AuditEvent, AuditFault, AuditReceipt, PolicyFault};
    use iws_ipp_runtime::records::InvocationContext;
    use serde_json::json;

    struct Local;

    #[async_trait]
    impl PolicyGuard for Local {
        async fn authorize(&self, _: &InvocationContext) -> Result<(), PolicyFault> {
            Ok(())
        }
    }

    #[async_trait]
    impl AuditStore for Local {
        async fn append(&self, _: AuditEvent) -> Result<AuditReceipt, AuditFault> {
            Ok(AuditReceipt {
                sequence: 0,
                event_digest: "fixture".into(),
                previous_digest: None,
            })
        }
    }

    #[tokio::test]
    async fn buffered_node_checks_bound_model_and_returns_typed_output() {
        let node = bind_buffered(
            Arc::new(crate::DeterministicBackend::new("answer")),
            "offline".into(),
            Arc::new(Local),
            Arc::new(Local),
            Duration::from_secs(2),
        )
        .unwrap();
        let mut payload = serde_json::to_value(ModelRequest {
            request_id: "model-request".into(),
            model_id: "offline".into(),
            messages: vec![iws_agentic::prompt::PromptSegment::untrusted_user("hello")],
            max_output_tokens: 32,
            reasoning_effort: None,
            response_schema: None,
        })
        .unwrap();
        let output = node
            .invoke("complete", "invocation".into(), None, payload.clone())
            .await
            .unwrap()
            .output;
        assert_eq!(output["request_id"], "model-request");
        assert_eq!(output["content"], "answer");
        payload["model_id"] = json!("foreign");
        assert!(
            matches!(node.invoke("complete", "foreign".into(), None, payload).await,
            Err(ExecuteFault::Object(fault)) if fault.code == "LLM_IPP_MODEL_NOT_BOUND")
        );
    }
}
