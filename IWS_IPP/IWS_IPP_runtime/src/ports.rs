use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::records::{DispatchMessage, DispatchReceipt, InvocationContext, ObjectRequest};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditStage {
    Rejected,
    PolicyDenied,
    ObjectFailed,
    OutputRejected,
    PreparedForDispatch,
    DispatchCompleted,
    DispatchFailed,
    RouteAccepted,
    RouteCompleted,
    RouteFailed,
    RouteTimedOut,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AuditEvent {
    pub event_id: String,
    pub node_id: String,
    pub channel_id: String,
    pub invocation_id: String,
    pub correlation_id: Option<String>,
    pub origin: String,
    pub source_node_id: Option<String>,
    pub source_channel_id: Option<String>,
    pub edge_id: Option<String>,
    pub stage: AuditStage,
    pub input_digest: Option<String>,
    pub output_digest: Option<String>,
    pub detail_code: Option<String>,
    pub timestamp_unix_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AuditReceipt {
    pub sequence: u64,
    pub event_digest: String,
    pub previous_digest: Option<String>,
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum AuditFault {
    #[error("audit storage is unavailable")]
    Unavailable,
    #[error("audit event was rejected")]
    Rejected,
}

#[async_trait]
pub trait AuditStore: Send + Sync {
    async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault>;
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum PolicyFault {
    #[error("invocation was denied by policy")]
    Denied,
    #[error("policy service is unavailable")]
    Unavailable,
}

#[async_trait]
pub trait PolicyGuard: Send + Sync {
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault>;
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
#[error("Object processing failed with typed fault {code}")]
pub struct ObjectFault {
    pub code: String,
}

#[async_trait]
pub trait ProcessingObject: Send + Sync {
    async fn process(&self, request: ObjectRequest) -> Result<serde_json::Value, ObjectFault>;
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum DispatchFault {
    #[error("dispatch target rejected the message")]
    Rejected,
    #[error("dispatch transport is unavailable")]
    Unavailable,
}

#[async_trait]
pub trait OutputDispatcher: Send + Sync {
    async fn dispatch(
        &self,
        message: DispatchMessage,
    ) -> Result<Vec<DispatchReceipt>, DispatchFault>;
}
