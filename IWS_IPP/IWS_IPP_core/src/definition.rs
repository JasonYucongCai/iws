use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::flow::RoutingMode;
use crate::port::Port;
use crate::topology::InternalEdge;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NodeDefinition {
    #[serde(rename = "$schema")]
    pub schema_uri: String,
    pub ipp_version: String,
    pub node_id: String,
    pub channels: Vec<ChannelDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal_topology: Option<InternalTopology>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_engineering: Option<SystemEngineering>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelDefinition {
    pub channel_id: String,
    pub ipp_object: ObjectDefinition,
    pub ipp_executor: ExecutorDefinition,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectDefinition {
    pub input: Port,
    pub process: ProcessSpecification,
    pub output: Port,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activation: Option<Activation>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessSpecification {
    pub description: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivationMode {
    Input,
    Manual,
    Scheduled,
    LocalEvent,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Activation {
    pub mode: ActivationMode,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutorDefinition {
    pub integrity: IntegritySpecification,
    pub policy: PolicySpecification,
    pub provenance: ProvenanceSpecification,
    pub error_handling: ErrorHandlingSpecification,
    pub edge_capabilities: EdgeCapabilities,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IntegritySpecification {
    pub checksum_algorithm: ChecksumAlgorithm,
    pub signature_required: bool,
    pub verification_endpoint: Option<String>,
    pub payload_validation_schema: Option<Value>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChecksumAlgorithm {
    Sha256,
    Sha512,
    Blake3,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PolicySpecification {
    pub max_cost_per_call_usd: f64,
    pub max_latency_ms: u64,
    pub rate_limit_rps: u64,
    pub security_clearance: String,
    pub retry_policy: RetryPolicy,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackoffStrategy {
    Constant,
    Exponential,
    Jitter,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RetryPolicy {
    pub max_retries: u64,
    pub backoff_strategy: BackoffStrategy,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProvenanceSpecification {
    pub audit_level: AuditLevel,
    pub log_endpoint: String,
    pub chain_of_custody: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditLevel {
    None,
    Summary,
    Full,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorHandlingSpecification {
    pub fallback_nodes: Vec<String>,
    pub circuit_breaker: CircuitBreaker,
    pub escalation_policy: EscalationPolicy,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CircuitBreaker {
    pub failure_threshold: u64,
    pub recovery_timeout_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EscalationPolicy {
    pub max_escalation_depth: u64,
    pub escalation_delay_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeCapabilities {
    pub upstream_compatible: Vec<UpstreamCapability>,
    pub downstream_compatible: Vec<DownstreamCapability>,
    pub routing_modes: Vec<RoutingMode>,
    pub constraint_envelope: ConstraintEnvelope,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UpstreamCapability {
    pub node_class: String,
    pub output_logical_type: String,
    pub compatibility: Compatibility,
    pub edge_count_range: EdgeCountRange,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DownstreamCapability {
    pub node_class: String,
    pub input_logical_type: String,
    pub compatibility: Compatibility,
    pub edge_count_range: EdgeCountRange,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Compatibility {
    Exact,
    Convertible,
    Any,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeCountRange {
    pub min: u64,
    pub max: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConstraintEnvelope {
    pub max_parallel_edges: u64,
    pub acknowledgment: Acknowledgment,
    pub backpressure_modes: Vec<BackpressureMode>,
    pub resolution_policy: ResolutionPolicy,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Acknowledgment {
    Optional,
    Required,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BackpressureMode {
    Drop,
    Buffer,
    Block,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionPolicy {
    ConstructorResolved,
    SupervisorGuided,
    Open,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InternalTopology {
    pub edges: Vec<InternalEdge>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SystemEngineering {
    pub supplements: Vec<SupplementReference>,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum SupplementId {
    #[serde(rename = "ipp.supplement.llm")]
    Llm,
    #[serde(rename = "ipp.supplement.agentic")]
    Agentic,
    #[serde(rename = "ipp.supplement.flow_control")]
    FlowControl,
}

impl SupplementId {
    pub fn as_protocol_name(&self) -> &'static str {
        match self {
            Self::Llm => "ipp.supplement.llm",
            Self::Agentic => "ipp.supplement.agentic",
            Self::FlowControl => "ipp.supplement.flow_control",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SupplementReference {
    pub supplement_id: SupplementId,
    pub version: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub channel_ids: Vec<String>,
}
