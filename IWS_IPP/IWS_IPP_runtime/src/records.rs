use std::num::NonZeroU64; // iws-ipp validate nonzero runtime attempt identities 2026-12-02-17-41

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256}; // iws-ipp fingerprint exact installed edge bindings 2026-12-02-17-41

use crate::authorization::BranchPath; // iws-ipp retain trusted branch scope outside Object input 2026-12-02-17-41
use iws_ipp::definition::ChecksumAlgorithm;
use iws_ipp::topology::InternalEdge; // iws-ipp derive binding versions from installed edge contracts 2026-12-02-17-41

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

#[derive(Clone, Debug, Eq, Hash, PartialEq)] // iws-ipp keep the exact Section 5.8 key in trusted runtime state 2026-12-02-17-41
pub(crate) struct RequestKey { // iws-ipp model the request tuple independently of delimiter encoding 2026-12-02-17-41
    pub(crate) node_id: String, // iws-ipp retain the router-owned request node 2026-12-02-17-41
    pub(crate) channel_id: String, // iws-ipp retain the originating request channel 2026-12-02-17-41
    pub(crate) invocation_id: String, // iws-ipp retain the originating invocation string exactly 2026-12-02-17-41
    pub(crate) edge_id: String, // iws-ipp retain the selected internal edge exactly 2026-12-02-17-41
    pub(crate) correlation_id: Option<String>, // iws-ipp preserve the optional correlation without aliasing 2026-12-02-17-41
} // iws-ipp finish exact request-key representation 2026-12-02-17-41

#[derive(Clone, Debug, Eq, Hash, PartialEq)] // iws-ipp identify one logical operation across its attempts 2026-12-02-17-41
pub(crate) struct OperationIdentity { // iws-ipp scope operation identity to incidence, branch, and request 2026-12-02-17-41
    pub(crate) incidence: IncidenceId, // iws-ipp keep independent roots distinct 2026-12-02-17-41
    pub(crate) branch: BranchPath, // iws-ipp keep delegated work distinct within an incidence 2026-12-02-17-41
    pub(crate) request_key: RequestKey, // iws-ipp preserve the exact Section 5.8 request tuple 2026-12-02-17-41
} // iws-ipp finish stable operation identity 2026-12-02-17-41

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)] // iws-ipp retain attempt identity as a typed nonzero number 2026-12-02-17-41
pub(crate) struct AttemptIdentity(NonZeroU64); // iws-ipp prevent zero from representing a routed attempt 2026-12-02-17-41

impl AttemptIdentity { // iws-ipp construct only allocated nonzero attempt values 2026-12-02-17-41
    pub(crate) fn new(value: u64) -> Option<Self> { NonZeroU64::new(value).map(Self) } // iws-ipp reject invalid zero attempts 2026-12-02-17-41
} // iws-ipp finish attempt identity validation 2026-12-02-17-41

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)] // iws-ipp include installed edge revisions in return identity 2026-12-02-17-41
pub(crate) struct BindingVersion([u8; 32]); // iws-ipp represent a canonical SHA-256 edge-binding fingerprint 2026-12-02-17-41

impl BindingVersion { // iws-ipp fingerprint the applicable immutable internal binding 2026-12-02-17-41
    pub(crate) fn for_edge(edge: &InternalEdge) -> Result<Self, serde_json::Error> { // iws-ipp include every declared edge binding field 2026-12-02-17-41
        let encoded = iws_ipp::canonical::canonical_json(edge)?; // iws-ipp canonicalize the exact installed edge contract 2026-12-02-17-41
        Ok(Self(Sha256::digest(encoded).into())) // iws-ipp distinguish revisions without changing static IPP data 2026-12-02-17-41
    } // iws-ipp finish canonical binding-version derivation 2026-12-02-17-41
} // iws-ipp finish binding-version representation 2026-12-02-17-41

#[derive(Clone, Debug, Eq, Hash, PartialEq)] // iws-ipp retain the complete executor-owned return contract 2026-12-02-17-41
pub(crate) struct RouteReturnIdentity { // iws-ipp bind request settlement to exact flow and binding identity 2026-12-02-17-41
    pub(crate) incidence: IncidenceId, // iws-ipp retain the admitted flow identity 2026-12-02-17-41
    pub(crate) source_branch: BranchPath, // iws-ipp retain the branch that owns the request 2026-12-02-17-41
    pub(crate) target_branch: BranchPath, // iws-ipp retain the child branch addressed by the route 2026-12-02-17-41
    pub(crate) request_key: RequestKey, // iws-ipp retain the exact Section 5.8 request key 2026-12-02-17-41
    pub(crate) operation_id: OperationIdentity, // iws-ipp keep logical operation identity stable across retries 2026-12-02-17-41
    pub(crate) attempt_id: AttemptIdentity, // iws-ipp distinguish each dispatched attempt 2026-12-02-17-41
    pub(crate) binding_version: BindingVersion, // iws-ipp reject returns tied to a different edge revision 2026-12-02-17-41
} // iws-ipp finish trusted route return identity 2026-12-02-17-41

impl RouteReturnIdentity { // iws-ipp build validated branch and operation identity from saved route state 2026-12-02-17-41
    pub(crate) fn new( // iws-ipp create one typed return contract before route publication 2026-12-02-17-44
        incidence: IncidenceId, // iws-ipp require the Executor-admitted incidence 2026-12-02-17-44
        source_branch: BranchPath, // iws-ipp require the trusted request-owning branch 2026-12-02-17-44
        target_branch: BranchPath, // iws-ipp accept the branch selected by trusted fan-out routing 2026-12-02-17-44
        request_key: RequestKey, // iws-ipp require the exact validated request tuple 2026-12-02-17-44
        attempt_id: AttemptIdentity, // iws-ipp require one allocated attempt identifier 2026-12-02-17-44
        binding_version: BindingVersion, // iws-ipp require the version of the selected binding 2026-12-02-17-44
    ) -> Self { // iws-ipp retain valid source and target branch state 2026-12-02-17-44
        let operation_id = OperationIdentity { incidence, branch: target_branch.clone(), request_key: request_key.clone() }; // iws-ipp keep operation identity independent of attempt and binding 2026-12-02-17-41
        Self { incidence, source_branch, target_branch, request_key, operation_id, attempt_id, binding_version } // iws-ipp retain every exact return-binding field 2026-12-02-17-44
    } // iws-ipp finish route return identity construction 2026-12-02-17-41
} // iws-ipp finish trusted route return contract 2026-12-02-17-41

#[derive(Clone, Debug)] // iws-ipp carry branch and parent return metadata only in trusted runtime state 2026-12-02-17-41
pub(crate) struct FlowIdentity { // iws-ipp keep flow identity outside Object business data 2026-12-02-17-41
    pub(crate) branch: BranchPath, // iws-ipp bind policy and descendants to the current branch 2026-12-02-17-41
    pub(crate) parent_return: Option<RouteReturnIdentity>, // iws-ipp retain the guarded parent request for returns 2026-12-02-17-41
} // iws-ipp finish trusted execution flow identity 2026-12-02-17-41

impl FlowIdentity { // iws-ipp initialize independently admitted roots without caller-selected branches 2026-12-02-17-41
    pub(crate) fn root() -> Self { Self { branch: BranchPath::root(), parent_return: None } } // iws-ipp assign every new root to its own root branch 2026-12-02-17-41
} // iws-ipp finish root flow identity construction 2026-12-02-17-41

#[derive(Clone, Debug)]
pub struct DispatchMessage {
    pub(crate) incidence: Incidence,
    pub routing: IncidenceRoutingMetadata, // iws-ipp carry the separate IPP routing header to dispatchers 2026-12-02-04-57
    pub(crate) flow: FlowIdentity, // iws-ipp keep branch and return identity outside the Object payload 2026-12-02-17-41
    pub context: InvocationContext,
    pub payload: Value,
    pub encoded_payload: Vec<u8>,
    pub digest_algorithm: ChecksumAlgorithm,
    pub output_digest: String,
    pub(crate) deadline: tokio::time::Instant, // iws-ipp preserve the source invocation deadline for routed settlement 2026-12-02-18-53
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
