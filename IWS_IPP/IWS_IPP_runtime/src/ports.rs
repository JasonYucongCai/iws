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

pub const MAX_AGENT_TOOL_AUDIT_EVENT_BYTES: usize = 16 * 1024;
const MAX_AGENT_TOOL_AUDIT_IDENTIFIER_BYTES: usize = 1_024;
const MAX_AGENT_TOOL_AUDIT_DETAIL_CODE_BYTES: usize = 64;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentToolAuditStatus {
    AuthorizationAllowed,
    AuthorizationDenied,
    Rejected,
    /// If no terminal event follows, the execution outcome remains unknown.
    Started,
    OutcomeKnown,
    OutcomeUnknown,
}

impl AgentToolAuditStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AuthorizationAllowed => "authorization_allowed",
            Self::AuthorizationDenied => "authorization_denied",
            Self::Rejected => "rejected",
            Self::Started => "started",
            Self::OutcomeKnown => "outcome_known",
            Self::OutcomeUnknown => "outcome_unknown",
        }
    }
}

/// Bounded decision metadata only; prompts, tool arguments, and tool results are excluded.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentToolAuditEvent {
    pub event_id: String,
    pub node_id: String,
    pub channel_id: String,
    pub invocation_id: String,
    pub session_id: Option<String>,
    pub tool_call_id: String,
    pub tool_id: String,
    pub status: AgentToolAuditStatus,
    pub detail_code: Option<String>,
    pub timestamp_unix_ms: u64,
}

impl AgentToolAuditEvent {
    pub fn validate(&self) -> Result<(), AuditFault> {
        let valid_identifier = |value: &str| {
            !value.trim().is_empty() && value.len() <= MAX_AGENT_TOOL_AUDIT_IDENTIFIER_BYTES
        };
        if !valid_identifier(&self.event_id)
            || !valid_identifier(&self.node_id)
            || !valid_identifier(&self.channel_id)
            || !valid_identifier(&self.invocation_id)
            || !valid_identifier(&self.tool_call_id)
            || !valid_identifier(&self.tool_id)
            || self
                .session_id
                .as_deref()
                .is_some_and(|id| !valid_identifier(id))
            || self.detail_code.as_deref().is_some_and(|code| {
                code.is_empty()
                    || code.len() > MAX_AGENT_TOOL_AUDIT_DETAIL_CODE_BYTES
                    || !code.bytes().all(|byte| {
                        byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'
                    })
            })
        {
            return Err(AuditFault::Rejected);
        }
        let encoded_size = serde_json::to_vec(self)
            .map_err(|_| AuditFault::Rejected)?
            .len();
        if encoded_size > MAX_AGENT_TOOL_AUDIT_EVENT_BYTES {
            return Err(AuditFault::Rejected);
        }
        Ok(())
    }
}

#[async_trait]
pub trait AuditStore: Send + Sync {
    async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault>;

    /// Stores Agent tool events in the same integrity chain. Unsupported stores fail closed.
    async fn append_agent_tool_event(
        &self,
        _event: AgentToolAuditEvent,
    ) -> Result<AuditReceipt, AuditFault> {
        Err(AuditFault::Unavailable)
    }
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
