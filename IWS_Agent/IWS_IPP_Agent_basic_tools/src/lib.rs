#![forbid(unsafe_code)]

pub mod claude;
pub mod codex;
pub mod copilot;
pub mod grok;
pub mod workspace;

use std::io::{self, Write};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub const MAX_TOOL_DESCRIPTOR_COUNT: usize = 256; // iws-agent share the Agent descriptor bound with providers 2026-12-04-04-59
pub const MAX_TOOL_RESOURCE_SEGMENT_BYTES: usize = 256; // iws-agent match the IPP grant resource-segment bound 2026-12-04-19-18
pub const MAX_TOOL_ID_BYTES: usize = MAX_TOOL_RESOURCE_SEGMENT_BYTES; // iws-agent keep tool IDs representable in grant resource paths 2026-12-04-19-18
pub const MAX_TOOL_RESULT_BYTES: usize = 65_536; // iws-agent share the serialized tool-result ceiling with providers 2026-12-04-12-07
pub const MAX_TOOL_SCHEMA_BYTES: usize = 2 * 1024 * 1024; // iws-agent share the per-schema byte bound with providers 2026-12-04-04-59
pub const MAX_TOOL_SCHEMA_CATALOG_BYTES: usize = 8 * 1024 * 1024; // iws-agent share the aggregate schema bound with providers 2026-12-04-04-59
pub const MAX_TOOL_SCHEMA_DEPTH: usize = 128; // iws-agent share the JSON nesting bound with providers 2026-12-04-04-59
pub const MAX_MODEL_TOOL_DEFINITION_BYTES: usize = 2 * 1024 * 1024; // iws-agent share the model-facing tool definition limit across providers 2026-12-04-10-55
pub const MAX_MODEL_TOOL_CATALOG_BYTES: usize = 8 * 1024 * 1024; // iws-agent bound configured model-facing catalogs before provider startup 2026-12-04-18-20

pub fn is_valid_tool_resource_segment(value: &str) -> bool { // iws-agent validate Agent grant path components before execution 2026-12-04-19-18
    !value.trim().is_empty() // iws-agent require a meaningful resource identity or scope 2026-12-04-19-18
        && value.len() <= MAX_TOOL_RESOURCE_SEGMENT_BYTES // iws-agent count UTF-8 bytes against the Executor segment bound 2026-12-04-19-18
        && !value.chars().any(char::is_control) // iws-agent reject control characters forbidden by IPP scope paths 2026-12-04-19-18
} // iws-agent finish shared grant-resource segment validation 2026-12-04-19-18

struct CappedJsonSizeWriter {
    bytes_written: usize,
    max_bytes: usize,
    exceeded: bool,
}

impl CappedJsonSizeWriter {
    fn new(max_bytes: usize) -> Self {
        Self {
            bytes_written: 0,
            max_bytes,
            exceeded: false,
        }
    }
}

impl Write for CappedJsonSizeWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let Some(next_size) = self.bytes_written.checked_add(buffer.len()) else {
            self.exceeded = true;
            return Err(io::Error::other("JSON result exceeds its byte limit"));
        };
        if next_size > self.max_bytes {
            self.exceeded = true;
            return Err(io::Error::other("JSON result exceeds its byte limit"));
        }
        self.bytes_written = next_size;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn serialized_json_size(
    value: &(impl Serialize + ?Sized),
    max_bytes: usize,
) -> Result<usize, ToolFault> {
    let mut writer = CappedJsonSizeWriter::new(max_bytes);
    if serde_json::to_writer(&mut writer, value).is_err() {
        return Err(if writer.exceeded {
            ToolFault::LimitExceeded
        } else {
            ToolFault::InvalidResult
        });
    }
    Ok(writer.bytes_written)
}

#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)] // iws-agent type shared schema-bound failures 2026-12-04-04-59
pub enum ToolSchemaBoundError { // iws-agent expose bounded schema validation to Agent providers 2026-12-04-04-59
    #[error("tool schema exceeds the configured byte limit")] // iws-agent classify oversized schema values 2026-12-04-04-59
    ByteLimit, // iws-agent report schema byte-bound failure 2026-12-04-04-59
    #[error("tool schema exceeds the configured nesting limit")] // iws-agent classify deeply nested schema values 2026-12-04-04-59
    DepthLimit, // iws-agent report schema nesting failure 2026-12-04-04-59
    #[error("tool schema could not be encoded as JSON")] // iws-agent classify schema serialization failure 2026-12-04-04-59
    Encoding, // iws-agent report schema encoding failure 2026-12-04-04-59
} // iws-agent finish shared schema-bound error type 2026-12-04-04-59

pub fn bounded_tool_schema_size( // iws-agent bound schema traversal and serialization before compilation 2026-12-04-04-59
    schema: &Value, // iws-agent inspect the schema without taking ownership 2026-12-04-04-59
    max_bytes: usize, // iws-agent apply both per-schema and remaining-catalog byte limits 2026-12-04-04-59
) -> Result<usize, ToolSchemaBoundError> { // iws-agent return the exact bounded serialized size 2026-12-04-04-59
    fn visit( // iws-agent cap structural preflight work before serialization 2026-12-04-04-59
        value: &Value, // iws-agent inspect one JSON value node 2026-12-04-04-59
        container_depth: usize, // iws-agent track nested arrays and objects 2026-12-04-04-59
        visited: &mut usize, // iws-agent bound recursive node visits 2026-12-04-04-59
        max_nodes: usize, // iws-agent use the byte ceiling as a safe preflight work ceiling 2026-12-04-04-59
    ) -> Result<(), ToolSchemaBoundError> { // iws-agent reject excessive structure before recursion 2026-12-04-04-59
        *visited = visited // iws-agent safely increment the structural visit count 2026-12-04-04-59
            .checked_add(1) // iws-agent detect visit-count overflow 2026-12-04-04-59
            .ok_or(ToolSchemaBoundError::ByteLimit)?; // iws-agent fail closed on overflow 2026-12-04-04-59
        if *visited > max_nodes { // iws-agent stop work when the node ceiling is exceeded 2026-12-04-04-59
            return Err(ToolSchemaBoundError::ByteLimit); // iws-agent report the bounded preflight limit 2026-12-04-04-59
        } // iws-agent finish the node-count guard 2026-12-04-04-59
        match value { // iws-agent inspect only the JSON structure needed for safe recursion 2026-12-04-04-59
            Value::Array(items) => { // iws-agent count array containers toward nesting depth 2026-12-04-04-59
                let depth = container_depth + 1; // iws-agent derive the nested array depth 2026-12-04-04-59
                if depth > MAX_TOOL_SCHEMA_DEPTH { // iws-agent enforce the shared Agent nesting limit 2026-12-04-04-59
                    return Err(ToolSchemaBoundError::DepthLimit); // iws-agent reject excessive array nesting 2026-12-04-04-59
                } // iws-agent finish the array-depth guard 2026-12-04-04-59
                for item in items { // iws-agent visit each bounded array child 2026-12-04-04-59
                    visit(item, depth, visited, max_nodes)?; // iws-agent stop on the first invalid subtree 2026-12-04-04-59
                } // iws-agent finish array child validation 2026-12-04-04-59
            } // iws-agent finish array structure validation 2026-12-04-04-59
            Value::Object(fields) => { // iws-agent count object containers toward nesting depth 2026-12-04-04-59
                let depth = container_depth + 1; // iws-agent derive the nested object depth 2026-12-04-04-59
                if depth > MAX_TOOL_SCHEMA_DEPTH { // iws-agent enforce the shared Agent nesting limit 2026-12-04-04-59
                    return Err(ToolSchemaBoundError::DepthLimit); // iws-agent reject excessive object nesting 2026-12-04-04-59
                } // iws-agent finish the object-depth guard 2026-12-04-04-59
                for item in fields.values() { // iws-agent visit each bounded object value 2026-12-04-04-59
                    visit(item, depth, visited, max_nodes)?; // iws-agent stop on the first invalid subtree 2026-12-04-04-59
                } // iws-agent finish object child validation 2026-12-04-04-59
            } // iws-agent finish object structure validation 2026-12-04-04-59
            _ => {} // iws-agent treat scalar JSON values as one structural node 2026-12-04-04-59
        } // iws-agent finish bounded schema structure traversal 2026-12-04-04-59
        Ok(()) // iws-agent accept the visited schema subtree 2026-12-04-04-59
    } // iws-agent finish bounded recursive visitor 2026-12-04-04-59

    let mut visited = 0; // iws-agent initialize the bounded schema node counter 2026-12-04-04-59
    visit(schema, 0, &mut visited, max_bytes)?; // iws-agent reject excessive depth or preflight work 2026-12-04-04-59
    let mut writer = CappedJsonSizeWriter::new(max_bytes); // iws-agent cap encoded output without allocating a schema copy 2026-12-04-04-59
    if serde_json::to_writer(&mut writer, schema).is_err() { // iws-agent serialize only within the configured byte budget 2026-12-04-04-59
        return Err(if writer.exceeded { // iws-agent distinguish size rejection from serializer failure 2026-12-04-04-59
            ToolSchemaBoundError::ByteLimit // iws-agent classify an over-limit encoded schema 2026-12-04-04-59
        } else { // iws-agent handle non-size serialization failures separately 2026-12-04-04-59
            ToolSchemaBoundError::Encoding // iws-agent classify an unexpected schema encoding failure 2026-12-04-04-59
        }); // iws-agent finish schema serialization error mapping 2026-12-04-04-59
    } // iws-agent finish bounded serialization 2026-12-04-04-59
    Ok(writer.bytes_written) // iws-agent return exact size for aggregate accounting 2026-12-04-04-59
} // iws-agent finish shared schema-size validation 2026-12-04-04-59

#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)] // iws-agent type model tool-definition bound failures 2026-12-04-10-55
pub enum ToolDefinitionBoundError { // iws-agent report bounded model-facing definition errors 2026-12-04-10-55
    #[error("model tool definition exceeds the configured byte limit")] // iws-agent classify oversized model tool definitions 2026-12-04-10-55
    ByteLimit, // iws-agent report the model definition byte ceiling 2026-12-04-10-55
    #[error("model tool definition could not be encoded as JSON")] // iws-agent classify unexpected model definition encoding failures 2026-12-04-10-55
    Encoding, // iws-agent report invalid model definition serialization 2026-12-04-10-55
} // iws-agent finish typed model definition bound error 2026-12-04-10-55

#[derive(Serialize)] // iws-agent match the Agent's serialized model tool shape 2026-12-04-10-55
pub struct ModelToolDefinitionRef<'a> { // iws-agent share the model-facing tool shape with Agent runtime 2026-12-04-10-55
    pub name: &'a str, // iws-agent expose the Agent-visible tool name for shared serialization 2026-12-04-10-55
    pub description: &'a str, // iws-agent expose model-visible description for shared serialization 2026-12-04-10-55
    pub parameters: &'a Value, // iws-agent expose request schema without cloning it 2026-12-04-10-55
} // iws-agent finish borrowed model tool definition shape 2026-12-04-10-55

pub fn bounded_model_tool_list_size( // iws-agent cap the exact serialized aggregate model-tool list 2026-12-04-18-20
    definitions: &[ModelToolDefinitionRef<'_>], // iws-agent measure all borrowed model-facing tool definitions 2026-12-04-18-20
    max_bytes: usize, // iws-agent enforce the configured aggregate catalog ceiling 2026-12-04-18-20
) -> Result<usize, ToolDefinitionBoundError> { // iws-agent return exact bounded list size or a typed failure 2026-12-04-18-20
    let mut writer = CappedJsonSizeWriter::new(max_bytes); // iws-agent count the full JSON array without retaining encoded data 2026-12-04-18-20
    if serde_json::to_writer(&mut writer, definitions).is_err() { // iws-agent stop serialization immediately after the byte ceiling 2026-12-04-18-20
        return Err(if writer.exceeded { // iws-agent distinguish aggregate overflow from encoding failure 2026-12-04-18-20
            ToolDefinitionBoundError::ByteLimit // iws-agent classify an over-limit model-tool catalog 2026-12-04-18-20
        } else { // iws-agent preserve explicit serialization failure classification 2026-12-04-18-20
            ToolDefinitionBoundError::Encoding // iws-agent report unexpected model-tool JSON encoding failure 2026-12-04-18-20
        }); // iws-agent finish typed aggregate serialization error mapping 2026-12-04-18-20
    } // iws-agent finish bounded aggregate model-tool list serialization 2026-12-04-18-20
    Ok(writer.bytes_written) // iws-agent return the exact JSON array byte count 2026-12-04-18-20
} // iws-agent finish aggregate model-tool catalog sizing 2026-12-04-18-20

pub fn bounded_single_model_tool_list_size( // iws-agent preflight one model definition with its JSON list envelope 2026-12-04-10-55
    name: &str, // iws-agent measure the model-facing tool ID 2026-12-04-10-55
    description: &str, // iws-agent measure the model-facing tool description 2026-12-04-10-55
    parameters: &Value, // iws-agent measure the model-facing request schema 2026-12-04-10-55
    max_bytes: usize, // iws-agent enforce the Agent's serialized definition ceiling 2026-12-04-10-55
) -> Result<usize, ToolDefinitionBoundError> { // iws-agent return bounded exact JSON size or a typed failure 2026-12-04-10-55
    let definition = ModelToolDefinitionRef { name, description, parameters }; // iws-agent borrow fields in the same shape used by Agent requests 2026-12-04-10-55
    bounded_model_tool_list_size(std::slice::from_ref(&definition), max_bytes) // iws-agent reuse exact aggregate serialization for one model definition 2026-12-04-18-20
} // iws-agent finish bounded model tool list sizing 2026-12-04-10-55

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ToolDescriptor {
    pub tool_id: String,
    pub version: String,
    pub description: String,
    pub request_schema: Value,
    pub result_schema: Value,
    pub authority_scope: String,
    pub replay_policy: ReplayPolicy,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayPolicy {
    Idempotent,
    NonIdempotent,
    Unknown,
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ToolFault {
    #[error("tool action requires deployment permission or human approval")]
    PermissionDenied,
    #[error("tool could not write the approved workspace")]
    WriteFailed,
    #[error("tool process failed or exceeded its time budget")]
    ExecutionFailed,
    #[error("tool is not registered")]
    NotFound,
    #[error("tool request violates its schema")]
    InvalidRequest,
    #[error("tool request exceeded its configured bound")]
    LimitExceeded,
    #[error("tool could not read the approved corpus")]
    ReadFailed,
    #[error("tool result violated its declared schema")]
    InvalidResult,
}

#[async_trait]
pub trait ToolProvider: Send + Sync {
    fn descriptors(&self) -> &[ToolDescriptor];

    fn begin_turn(&self, _session: &str) -> Result<Option<ToolTurn>, ToolFault> {
        Ok(None)
    }

    fn is_enabled(&self, _tool_id: &str) -> bool {
        true
    }

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault>;

    async fn invoke_in(
        &self,
        _scope: &str,
        tool_id: &str,
        request: Value,
    ) -> Result<Value, ToolFault> {
        self.invoke(tool_id, request).await
    }

    async fn completion_ready(&self, _scope: &str) -> bool {
        true
    }
}

pub mod ipp_node;

pub struct ToolTurn {
    scope: String,
    _lease: Box<dyn Send + Sync>,
}

impl ToolTurn {
    pub fn new(scope: String, lease: impl Send + Sync + 'static) -> Self {
        Self { scope, _lease: Box::new(lease) }
    }

    pub fn scope(&self) -> &str {
        &self.scope
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ToolConfigurationError {
    #[error("tool root is invalid or unavailable")]
    InvalidRoot,
    #[error("tool bounds must be positive")]
    ZeroLimit,
    #[error("tool contract is invalid: {0}")]
    InvalidContract(String),
}

#[cfg(test)]
mod tests {
    use super::ToolFault;

    #[test]
    fn bounded_result_size_check_stops_serializing_after_the_limit() {
        use serde::ser::SerializeStruct;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct TrackedResult {
            content: String,
            later_field_serializations: AtomicUsize,
        }

        impl serde::Serialize for TrackedResult {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: serde::Serializer,
            {
                let mut state = serializer.serialize_struct("TrackedResult", 2)?;
                state.serialize_field("content", &self.content)?;
                self.later_field_serializations
                    .fetch_add(1, Ordering::Relaxed);
                state.serialize_field("later", &true)?;
                state.end()
            }
        }

        let result = TrackedResult {
            content: "x".repeat(4096),
            later_field_serializations: AtomicUsize::new(0),
        };
        assert_eq!(
            super::serialized_json_size(&result, 32),
            Err(ToolFault::LimitExceeded)
        );
        assert_eq!(result.later_field_serializations.load(Ordering::Relaxed), 0);
    }
}
