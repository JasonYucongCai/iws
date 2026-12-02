use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use iws_ipp_runtime::executor::ExecuteFault;
use iws_ipp_runtime::ports::{AuditStore, ObjectFault, PolicyFault, PolicyGuard, ProcessingObject};
use iws_ipp_runtime::records::{InputOrigin, InvocationContext, ObjectRequest};
use iws_ipp_runtime::routing::{ChannelBinding, ConstructionError, RuntimeNode};
use serde_json::Value;

use crate::{Automation, AutomationStore};

pub const DECLARATION: &str = include_str!("../ipp.node.json");

struct CatalogObject(Arc<AutomationStore>);
struct LocalCatalogPolicy;

#[async_trait]
impl PolicyGuard for LocalCatalogPolicy {
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> {
        if context.source == InputOrigin::Local {
            Ok(())
        } else {
            Err(PolicyFault::Denied)
        }
    }
}

#[async_trait]
impl ProcessingObject for CatalogObject {
    async fn process(&self, _: ObjectRequest) -> Result<Value, ObjectFault> {
        let records = self.0.list().await.map_err(|_| ObjectFault {
            code: "AUTOMATION_CATALOG_UNAVAILABLE".into(),
        })?;
        serde_json::to_value(records).map_err(|_| ObjectFault {
            code: "AUTOMATION_CATALOG_INVALID".into(),
        })
    }
}

pub struct AutomationCatalogNode(RuntimeNode);

impl AutomationCatalogNode {
    pub fn bind(
        store: Arc<AutomationStore>,
        audit: Arc<dyn AuditStore>,
    ) -> Result<Self, ConstructionError> {
        Ok(Self(RuntimeNode::bind_local(
            DECLARATION,
            "iws-agent-automations",
            "catalog",
            ChannelBinding {
                object: Arc::new(CatalogObject(store)),
                policy: Arc::new(LocalCatalogPolicy),
            },
            audit,
            Duration::from_secs(10),
        )?))
    }

    pub async fn list(&self) -> Result<Vec<Automation>, ExecuteFault> {
        let result = self
            .0
            .invoke(
                "catalog",
                uuid::Uuid::new_v4().to_string(),
                None,
                Value::Null,
            )
            .await?;
        serde_json::from_value(result.output)
            .map_err(|error| ExecuteFault::OutputSchema(error.to_string()))
    }
}
