use serde::{Deserialize, Serialize};
use serde_json::Value;

use iws_ipp::definition::ChecksumAlgorithm;

pub(crate) use iws_ipp_incidence::{Incidence, IncidenceId};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputOrigin {
    External,
    Internal,
    Local,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InvocationContext {
    pub node_id: String,
    pub channel_id: String,
    pub invocation_id: String,
    pub correlation_id: Option<String>,
    pub source: InputOrigin,
    pub source_node_id: Option<String>,
    pub source_channel_id: Option<String>,
    pub edge_id: Option<String>,
}

impl InvocationContext {
    pub fn validate(&self) -> Result<(), ContextError> {
        if self.node_id.trim().is_empty()
            || self.channel_id.trim().is_empty()
            || self.invocation_id.trim().is_empty()
        {
            return Err(ContextError::MissingIdentity);
        }

        match self.source {
            InputOrigin::External => {
                if self.source_node_id.as_deref().is_none_or(str::is_empty)
                    || self.source_channel_id.as_deref().is_none_or(str::is_empty)
                    || self.edge_id.is_some()
                {
                    return Err(ContextError::InvalidExternalOrigin);
                }
            }
            InputOrigin::Internal => {
                if self.source_node_id.as_deref().is_none_or(str::is_empty)
                    || self.source_channel_id.as_deref().is_none_or(str::is_empty)
                    || self.edge_id.as_deref().is_none_or(str::is_empty)
                {
                    return Err(ContextError::InvalidInternalOrigin);
                }
            }
            InputOrigin::Local => {
                if self.source_node_id.is_some()
                    || self.source_channel_id.is_some()
                    || self.edge_id.is_some()
                {
                    return Err(ContextError::InvalidLocalOrigin);
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, thiserror::Error, Eq, PartialEq)]
pub enum ContextError {
    #[error("invocation identity is incomplete")]
    MissingIdentity,
    #[error("external origin requires source node and channel and forbids an internal edge")]
    InvalidExternalOrigin,
    #[error("internal origin requires source node, channel, and edge identities")]
    InvalidInternalOrigin,
    #[error("local origin must not claim a remote source or edge")]
    InvalidLocalOrigin,
}

#[derive(Clone, Debug)]
pub struct InvocationInput {
    pub context: InvocationContext,
    pub payload: Value,
    pub expected_digest: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ObjectRequest {
    pub context: InvocationContext,
    pub payload: Value,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)] // iws-ipp keep the wire incidence outside Object input 2026-12-02-04-57
pub struct IncidenceRoutingMetadata { // iws-ipp model the separate runtime routing header 2026-12-02-04-57
    #[serde(rename = "IPP_incidence")] // iws-ipp preserve the reserved wire field name 2026-12-02-04-57
    pub(crate) incidence_id: iws_ipp_incidence::IncidenceId, // iws-ipp retain a validated typed flow identifier 2026-12-02-04-57
} // iws-ipp finish the separate runtime routing metadata type 2026-12-02-04-57

impl IncidenceRoutingMetadata { // iws-ipp expose the outbound JSON-safe identifier to transports 2026-12-02-04-57
    pub fn number(&self) -> u64 { self.incidence_id.number() } // iws-ipp provide the validated wire integer 2026-12-02-04-57
} // iws-ipp finish the routing metadata accessor 2026-12-02-04-57

#[derive(Clone, Debug)]
pub struct DispatchMessage {
    pub(crate) incidence: Incidence,
    pub routing: IncidenceRoutingMetadata, // iws-ipp carry the separate IPP routing header to dispatchers 2026-12-02-04-57
    pub context: InvocationContext,
    pub payload: Value,
    pub encoded_payload: Vec<u8>,
    pub digest_algorithm: ChecksumAlgorithm,
    pub output_digest: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchReceipt {
    pub target_node_id: String,
    pub target_channel_id: String,
    pub edge_id: Option<String>,
    pub accepted: bool,
}

#[derive(Clone, Debug)]
pub struct ExecutionResult {
    pub invocation_id: String,
    pub output: Value,
    pub output_digest: String,
    pub dispatch_receipts: Vec<DispatchReceipt>,
}
