use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::records::{DispatchMessage, DispatchReceipt, InvocationContext, ObjectRequest};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditStage {
    Rejected,
    PolicyDenied,
    PolicyAllowed, // iws-ipp audit successful scoped authorization 2026-12-02-12-27
    ObjectFailed,
    OutputRejected,
    PreparedForDispatch,
    DispatchCompleted,
    DispatchFailed,
    RouteAccepted,
    RouteCompleted,
    RouteFailed,
    RouteTimedOut,
    RouteCancelled, // iws-ipp audit locally cancelled route attempts 2026-12-02-18-53
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AuditEvent {
    pub event_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "IPP_incidence")] // iws-incidence audit identity 2026-12-01-22-16
    pub incidence_number: Option<u64>, // iws-incidence audit identity 2026-12-01-22-16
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
    #[serde(default, skip_serializing_if = "Option::is_none")] // iws-ipp keep policy evidence optional for legacy audit events 2026-12-02-12-27
    pub policy_evidence: Option<crate::authorization::GrantDecisionEvidence>, // iws-ipp persist bounded policy decision evidence 2026-12-02-12-27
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

pub const MAX_AGENT_MODEL_ROUND_AUDIT_EVENT_BYTES: usize = 16 * 1024;
const MAX_AGENT_MODEL_ROUND_AUDIT_IDENTIFIER_BYTES: usize = 1_024;
const MAX_AGENT_MODEL_ROUND_AUDIT_DETAIL_CODE_BYTES: usize = 64;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentModelUsageProvenance {
    ProviderReported,
    ConservativeFallback,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentModelRoundOutcome {
    ResponseReceived,
    ProviderFailed,
    BudgetRejected,
    ResponseRejected,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentModelTokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Bounded model-round evidence; prompts, outputs, continuations, and credentials are excluded.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentModelRoundAuditEvent {
    pub event_id: String,
    pub node_id: String,
    pub channel_id: String,
    pub invocation_id: String,
    pub session_id: Option<String>,
    pub model_request_id: String,
    pub model_round: u32,
    pub backend_id: String,
    pub provider_id: Option<String>,
    pub model_id: String,
    pub model_revision: Option<String>,
    pub api_contract_id: Option<String>,
    pub api_version: Option<String>,
    pub usage_provenance: AgentModelUsageProvenance,
    pub reported_usage: Option<AgentModelTokenUsage>,
    pub charged_usage: Option<AgentModelTokenUsage>,
    pub cumulative_usage: Option<AgentModelTokenUsage>,
    pub outcome: AgentModelRoundOutcome,
    pub detail_code: Option<String>,
    pub timestamp_unix_ms: u64,
}

impl AgentModelRoundAuditEvent {
    pub fn validate(&self) -> Result<(), AuditFault> {
        let valid_identifier = |value: &str| {
            !value.trim().is_empty() && value.len() <= MAX_AGENT_MODEL_ROUND_AUDIT_IDENTIFIER_BYTES
        };
        let valid_optional_identifier = |value: Option<&str>| value.is_none_or(valid_identifier);
        let usage_is_consistent = match self.usage_provenance {
            AgentModelUsageProvenance::ProviderReported => {
                self.reported_usage.is_some() && self.reported_usage == self.charged_usage
            }
            AgentModelUsageProvenance::ConservativeFallback => {
                self.reported_usage.is_none() && self.charged_usage.is_some()
            }
            AgentModelUsageProvenance::Unavailable => {
                self.reported_usage.is_none() && self.charged_usage.is_none()
            }
        };
        if !valid_identifier(&self.event_id)
            || !valid_identifier(&self.node_id)
            || !valid_identifier(&self.channel_id)
            || !valid_identifier(&self.invocation_id)
            || !valid_optional_identifier(self.session_id.as_deref())
            || !valid_identifier(&self.model_request_id)
            || self.model_round == 0
            || !valid_identifier(&self.backend_id)
            || !valid_optional_identifier(self.provider_id.as_deref())
            || !valid_identifier(&self.model_id)
            || !valid_optional_identifier(self.model_revision.as_deref())
            || !valid_optional_identifier(self.api_contract_id.as_deref())
            || !valid_optional_identifier(self.api_version.as_deref())
            || !usage_is_consistent
            || self.detail_code.as_deref().is_some_and(|code| {
                code.is_empty()
                    || code.len() > MAX_AGENT_MODEL_ROUND_AUDIT_DETAIL_CODE_BYTES
                    || !code.bytes().all(|byte| {
                        byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'
                    })
            })
            || (self.outcome == AgentModelRoundOutcome::ResponseReceived
                && self.detail_code.is_some())
            || (self.outcome != AgentModelRoundOutcome::ResponseReceived
                && self.detail_code.is_none())
        {
            return Err(AuditFault::Rejected);
        }
        let encoded_size = serde_json::to_vec(self)
            .map_err(|_| AuditFault::Rejected)?
            .len();
        if encoded_size > MAX_AGENT_MODEL_ROUND_AUDIT_EVENT_BYTES {
            return Err(AuditFault::Rejected);
        }
        Ok(())
    }
}

#[async_trait]
pub trait AuditStore: Send + Sync {
    async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault>;

    async fn reserve_incidence(&self) -> Result<iws_ipp_incidence::Incidence, AuditFault> { // iws-incidence durable allocation 2026-12-01-22-14
        iws_ipp_incidence::Incidence::allocate().ok_or(AuditFault::Unavailable) // iws-incidence durable allocation 2026-12-01-22-14
    } // iws-incidence durable allocation 2026-12-01-22-14

    /// Stores Agent tool events in the same integrity chain. Unsupported stores fail closed.
    async fn append_agent_tool_event(
        &self,
        _event: AgentToolAuditEvent,
    ) -> Result<AuditReceipt, AuditFault> {
        Err(AuditFault::Unavailable)
    }

    /// Stores bounded Agent model-round evidence in the same integrity chain.
    async fn append_agent_model_round_event(
        &self,
        _event: AgentModelRoundAuditEvent,
    ) -> Result<AuditReceipt, AuditFault> {
        Err(AuditFault::Unavailable)
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum PolicyFault {
    #[error("invocation was denied by policy")]
    Denied,
    #[error("invocation was denied by grant policy")] // iws-ipp keep scoped denial errors bounded 2026-12-02-12-27
    GrantDenied(crate::authorization::GrantDecisionEvidence), // iws-ipp retain scoped denial reason for audit 2026-12-02-12-27
    #[error("policy service is unavailable")]
    Unavailable,
}

#[async_trait]
pub trait PolicyGuard: Send + Sync {
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault>;

    async fn admit_root( // iws-ipp provide a compatible root-grant admission hook 2026-12-02-12-27
        &self, // iws-ipp retain the policy guard receiver 2026-12-02-12-27
        _incidence: iws_ipp_incidence::IncidenceId, // iws-ipp keep the Executor-assigned incidence private 2026-12-02-12-27
        _context: &InvocationContext, // iws-ipp preserve the validated invocation context 2026-12-02-12-27
    ) -> Result<(), PolicyFault> { // iws-ipp default root binding for legacy guards 2026-12-02-12-27
        Ok(()) // iws-ipp preserve existing policy behavior 2026-12-02-12-27
    } // iws-ipp finish the default root-grant hook 2026-12-02-12-27

    fn pin_incidence( // iws-ipp retain root authority for an admitted detached route 2026-12-02-15-41
        &self, // iws-ipp retain the policy guard receiver 2026-12-02-15-41
        _incidence: iws_ipp_incidence::IncidenceId, // iws-ipp use only Executor-assigned flow identity 2026-12-02-15-41
    ) -> Result<Option<crate::authorization::IncidencePin>, PolicyFault> { // iws-ipp keep route pins optional for legacy guards 2026-12-02-15-41
        Ok(None) // iws-ipp preserve legacy policy behavior without synthetic pins 2026-12-02-15-41
    } // iws-ipp finish the compatible route-pin hook 2026-12-02-15-41

    fn finish_incidence(&self, _incidence: iws_ipp_incidence::IncidenceId) {} // iws-ipp close grants when a root Executor finishes 2026-12-02-15-41

    async fn authorize_request( // iws-ipp add scoped authorization while retaining the legacy adapter 2026-12-02-12-27
        &self, // iws-ipp retain the policy guard receiver 2026-12-02-12-27
        invocation: &crate::authorization::PolicyInvocation<'_>, // iws-ipp pass trusted Executor context to grant policy 2026-12-02-12-27
    ) -> Result<Option<crate::authorization::GrantDecisionEvidence>, PolicyFault> { // iws-ipp return optional bounded audit evidence 2026-12-02-12-27
        self.authorize(invocation.context).await.map(|_| None) // iws-ipp keep existing PolicyGuard implementations compatible 2026-12-02-12-27
    } // iws-ipp finish the scoped authorization adapter 2026-12-02-12-27

    fn reserve_agent_tool_effect( // iws-ipp bind Agent tool effects to Executor-owned grants 2026-12-02-15-02
        &self, // iws-ipp retain the trusted Executor policy guard 2026-12-02-15-02
        _incidence: iws_ipp_incidence::IncidenceId, // iws-ipp keep flow identity out of Agent input 2026-12-02-15-02
        _request: crate::authorization::AuthorizationRequest, // iws-ipp scope the proposed effect to trusted metadata 2026-12-02-15-02
        _cost: u64, // iws-ipp reserve bounded effect units 2026-12-02-15-02
    ) -> Result<Option<crate::authorization::EffectReservation>, PolicyFault> { // iws-ipp retain compatibility for legacy guards 2026-12-02-15-02
        Ok(None) // iws-ipp leave legacy tool policy unchanged without fabricating a grant 2026-12-02-15-02
    } // iws-ipp finish the optional Executor tool-effect adapter 2026-12-02-15-02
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
pub trait OutputDispatcher: Send + Sync { // iws-ipp preserve the separate routing header at the dispatch port 2026-12-02-04-57
    async fn dispatch(
        &self,
        message: DispatchMessage,
    ) -> Result<Vec<DispatchReceipt>, DispatchFault>;
}
