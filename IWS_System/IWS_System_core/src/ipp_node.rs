use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use iws_ipp_runtime::ports::{AuditStore, ObjectFault, PolicyFault, PolicyGuard, ProcessingObject};
use iws_ipp_runtime::records::{InputOrigin, InvocationContext, ObjectRequest};
use iws_ipp_runtime::routing::{ChannelBinding, ConstructionError, RuntimeNode};
use serde_json::{Value, json};

use crate::capabilities::Capabilities;

struct SystemStatus(Option<Arc<Capabilities>>);
struct LocalStatusPolicy;

#[async_trait]
impl PolicyGuard for LocalStatusPolicy {
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> {
        if context.source == InputOrigin::Local {
            Ok(())
        } else {
            Err(PolicyFault::Denied)
        }
    }
}

#[async_trait]
impl ProcessingObject for SystemStatus {
    async fn process(&self, _: ObjectRequest) -> Result<Value, ObjectFault> {
        Ok(self
            .0
            .as_ref()
            .map_or_else(|| json!([]), |state| state.status()))
    }
}

pub(crate) fn bind(
    capabilities: Option<Arc<Capabilities>>,
    audit: Arc<dyn AuditStore>,
) -> Result<RuntimeNode, ConstructionError> {
    RuntimeNode::bind_local(
        include_str!("../../ipp.node.json"),
        "iws-system",
        "status",
        ChannelBinding {
            object: Arc::new(SystemStatus(capabilities)),
            policy: Arc::new(LocalStatusPolicy),
        },
        audit,
        Duration::from_secs(1),
    )
}
