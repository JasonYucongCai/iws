use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use iws_ipp::definition::ChecksumAlgorithm;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct IncidenceId(NonZeroU64);

impl IncidenceId {
    pub(crate) fn allocate() -> Option<Self> {
        const MAX_JSON_INTEGER: u64 = 9_007_199_254_740_991;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let value = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                (next <= MAX_JSON_INTEGER).then_some(next + 1)
            })
            .ok()?;
        NonZeroU64::new(value).map(Self)
    }
}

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

#[derive(Clone, Debug)]
pub struct DispatchMessage {
    pub(crate) incidence: IncidenceId,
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
