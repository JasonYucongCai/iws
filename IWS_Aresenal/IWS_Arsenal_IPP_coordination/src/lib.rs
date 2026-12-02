use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use async_trait::async_trait;
use iws_ipp_runtime::executor::ExecuteFault;
use iws_ipp_runtime::ports::{AuditStore, PolicyFault, PolicyGuard, ProcessingObject};
use iws_ipp_runtime::records::{InputOrigin, InvocationContext};
use iws_ipp_runtime::routing::{ChannelBinding, ConstructionError, RuntimeNode, ServiceCaller};
use serde_json::Value;

pub const DECLARATION: &str = include_str!("../ipp.node.json");

pub fn discover(root: &Path) -> std::io::Result<Value> {
    let ready: Value = serde_json::from_str(include_str!("../ready.json"))
        .map_err(std::io::Error::other)?;
    let mut folders = BTreeMap::new();
    for (count, entry) in std::fs::read_dir(root)?.enumerate() {
        if count == 256 {
            return Err(std::io::Error::other("Arsenal directory limit exceeded"));
        }
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(['.', '_']) || name == "IWS_Arsenal_IPP_coordination" || name.eq_ignore_ascii_case("SI_construct") {
            continue;
        }
        let capability = ready.get(&name).and_then(Value::as_str);
        let declares_node = entry.path().join("_shared_system_and_IPP/ipp.node.json").is_file();
        folders.insert(name.clone(), serde_json::json!({"folder": name, "capability": capability, "declares_node": declares_node}));
    }
    Ok(Value::Array(folders.into_values().collect()))
}

#[derive(Clone, Default)]
pub struct Exposure(Arc<AtomicBool>);

impl Exposure {
    pub fn new(enabled: bool) -> Self {
        Self(Arc::new(AtomicBool::new(enabled)))
    }

    pub fn enabled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn set(&self, enabled: bool) {
        self.0.store(enabled, Ordering::Release);
    }
}

struct ExposureGuard(Exposure);

#[async_trait]
impl PolicyGuard for ExposureGuard {
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> {
        if matches!(context.source, InputOrigin::Local | InputOrigin::External) && self.0.enabled() {
            Ok(())
        } else {
            Err(PolicyFault::Denied)
        }
    }
}

pub struct CapabilityNode(RuntimeNode);

#[derive(Default)]
pub struct Registry(BTreeMap<&'static str, Option<(Exposure, CapabilityNode)>>);

impl Registry {
    pub fn register(
        &mut self,
        id: &'static str,
        declaration: &str,
        object: Option<Arc<dyn ProcessingObject>>,
        audit: Arc<dyn AuditStore>,
        enabled: bool,
    ) -> Result<(), BindingError> {
        if self.0.contains_key(id) {
            return Err(BindingError::Duplicate);
        }
        let binding = if let Some(object) = object {
            let exposure = Exposure::new(enabled);
            let node = CapabilityNode::bind(declaration, id, object, audit, exposure.clone())?;
            Some((exposure, node))
        } else {
            None
        };
        self.0.insert(id, binding);
        Ok(())
    }

    pub fn available(&self, id: &str) -> Option<bool> {
        self.0.get(id).map(Option::is_some)
    }

    pub fn enabled(&self, id: &str) -> bool {
        self.0
            .get(id)
            .and_then(Option::as_ref)
            .is_some_and(|(exposure, _)| exposure.enabled())
    }

    pub fn set_exposure(&self, id: &str, enabled: bool) {
        if let Some(Some((exposure, _))) = self.0.get(id) {
            exposure.set(enabled);
        }
    }

    pub async fn invoke(
        &self,
        id: &str,
        scope: Option<&str>,
        payload: Value,
    ) -> Option<Result<Value, ExecuteFault>> {
        let (_, node) = self.0.get(id)?.as_ref()?;
        Some(node.invoke(scope, payload).await)
    }

    pub async fn invoke_bound(&self, id: &str, caller: &ServiceCaller, scope: &str, payload: Value) -> Option<Result<Value, ExecuteFault>> {
        let (_, node) = self.0.get(id)?.as_ref()?;
        Some(caller.invoke(&node.0, "invoke", uuid::Uuid::new_v4().to_string(), Some(scope.to_owned()), payload)
            .await.map(|result| result.output))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BindingError {
    #[error("duplicate capability registration")]
    Duplicate,
    #[error(transparent)]
    Runtime(#[from] ConstructionError),
}

impl CapabilityNode {
    pub fn bind(
        declaration: &str,
        expected_node_id: &str,
        object: Arc<dyn ProcessingObject>,
        audit: Arc<dyn AuditStore>,
        exposure: Exposure,
    ) -> Result<Self, BindingError> {
        Ok(Self(RuntimeNode::bind_local(
            declaration,
            expected_node_id,
            "invoke",
            ChannelBinding {
                object,
                policy: Arc::new(ExposureGuard(exposure)),
            },
            audit,
            Duration::from_secs(120),
        )?))
    }

    pub async fn invoke(&self, scope: Option<&str>, payload: Value) -> Result<Value, ExecuteFault> {
        self.0
            .invoke(
                "invoke",
                uuid::Uuid::new_v4().to_string(),
                scope.map(str::to_owned),
                payload,
            )
            .await
            .map(|result| result.output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iws_ipp_runtime::ports::{AuditEvent, AuditFault, AuditReceipt, AuditStage, ObjectFault};
    use iws_ipp_runtime::records::ObjectRequest;
    use serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct Audit(Mutex<Vec<AuditStage>>);

    #[async_trait]
    impl AuditStore for Audit {
        async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> {
            let mut events = self.0.lock().unwrap();
            events.push(event.stage);
            Ok(AuditReceipt {
                sequence: events.len() as u64,
                event_digest: "fixture".into(),
                previous_digest: None,
            })
        }
    }

    #[derive(Default)]
    struct Object(AtomicUsize);

    #[async_trait]
    impl ProcessingObject for Object {
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(json!({"result": request.payload["arguments"]}))
        }
    }

    #[tokio::test]
    async fn exposure_is_enforced_by_executor_before_object() {
        let audit = Arc::new(Audit::default());
        let object = Arc::new(Object::default());
        let exposure = Exposure::default();
        let node = CapabilityNode::bind(
            DECLARATION,
            "iws-arsenal-coordination",
            object.clone(),
            audit.clone(),
            exposure.clone(),
        )
        .unwrap();
        let request = json!({"tool_id":"preview","arguments":{}});
        assert!(matches!(
            node.invoke(None, request.clone()).await,
            Err(ExecuteFault::Policy(PolicyFault::Denied))
        ));
        assert_eq!(object.0.load(Ordering::Relaxed), 0);
        exposure.set(true);
        assert!(matches!(
            node.invoke(None, json!({"tool_id":"preview"})).await,
            Err(ExecuteFault::InputSchema(_))
        ));
        assert_eq!(
            node.invoke(None, request.clone()).await.unwrap(),
            json!({"result": {}})
        );
        exposure.set(false);
        assert!(node.invoke(None, request).await.is_err());
        assert_eq!(object.0.load(Ordering::Relaxed), 1);
        assert_eq!(audit.0.lock().unwrap()[0], AuditStage::PolicyDenied);
    }
}
