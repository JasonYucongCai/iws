#![forbid(unsafe_code)]

pub mod claude;
pub mod codex;
pub mod copilot;
pub mod grok;
pub mod workspace;

use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use jsonschema::Validator;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use si_local_map::{Corpus, FileListing, parse_markdown};
use thiserror::Error;

const MARKDOWN_DOCUMENT_LIMIT_BYTES: u64 = 1024 * 1024;
const MARKDOWN_SEARCH_TRAVERSAL_ENTRY_LIMIT: usize = 16_384;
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

#[derive(Serialize)]
struct SearchMatch {
    path: String,
    title: String,
}

#[derive(Serialize)]
struct SearchMatchRef<'a> {
    path: &'a str,
    title: &'a str,
}

#[derive(Serialize)]
struct ReadDocumentResultRef<'a> {
    path: &'a str,
    title: &'a str,
    content: &'a str,
    maps: &'a [si_local_map::MapEntry],
}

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

#[derive(Clone)]
pub struct ReadOnlySiTools {
    corpus: Arc<Corpus>,
    descriptors: Vec<ToolDescriptor>,
    request_validators: Arc<Vec<Validator>>,
    result_validators: Arc<Vec<Validator>>,
    max_documents: usize,
    max_traversal_entries: usize,
    max_result_bytes: usize,
}

impl ReadOnlySiTools {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, ToolConfigurationError> {
        Self::open_with_limits(root, 256, 512 * 1024)
    }

    pub fn open_with_limits(
        root: impl AsRef<Path>,
        max_documents: usize,
        max_result_bytes: usize,
    ) -> Result<Self, ToolConfigurationError> {
        Self::open_with_traversal_limit(
            root,
            max_documents,
            MARKDOWN_SEARCH_TRAVERSAL_ENTRY_LIMIT,
            max_result_bytes,
        )
    }

    fn open_with_traversal_limit(
        root: impl AsRef<Path>,
        max_documents: usize,
        max_traversal_entries: usize,
        max_result_bytes: usize,
    ) -> Result<Self, ToolConfigurationError> {
        if max_documents == 0 || max_traversal_entries == 0 || max_result_bytes == 0 {
            return Err(ToolConfigurationError::ZeroLimit);
        }
        let corpus = Arc::new(Corpus::new(root).map_err(|_| ToolConfigurationError::InvalidRoot)?);
        let descriptors = vec![search_descriptor(), read_descriptor()];
        let request_validators = descriptors
            .iter()
            .map(|descriptor| {
                jsonschema::validator_for(&descriptor.request_schema)
                    .map_err(|error| ToolConfigurationError::InvalidContract(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let result_validators = descriptors
            .iter()
            .map(|descriptor| {
                jsonschema::validator_for(&descriptor.result_schema)
                    .map_err(|error| ToolConfigurationError::InvalidContract(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            corpus,
            descriptors,
            request_validators: Arc::new(request_validators),
            result_validators: Arc::new(result_validators),
            max_documents,
            max_traversal_entries,
            max_result_bytes,
        })
    }

    fn index_for(&self, tool_id: &str) -> Result<usize, ToolFault> {
        self.descriptors
            .iter()
            .position(|descriptor| descriptor.tool_id == tool_id)
            .ok_or(ToolFault::NotFound)
    }

    async fn search(&self, request: Value) -> Result<Value, ToolFault> {
        let query = request
            .get("query")
            .and_then(Value::as_str)
            .ok_or(ToolFault::InvalidRequest)?;
        if query.trim().is_empty() {
            return Err(ToolFault::InvalidRequest);
        }
        let corpus = Arc::clone(&self.corpus);
        let query = query.to_lowercase();
        let max_documents = self.max_documents;
        let max_traversal_entries = self.max_traversal_entries;
        let max_result_bytes = self.max_result_bytes;
        let matches = tokio::task::spawn_blocking(move || {
            let files = match corpus
                .files_limited(max_documents, max_traversal_entries)
                .map_err(|_| ToolFault::ReadFailed)?
            {
                FileListing::Complete(files) => files,
                FileListing::DocumentLimitExceeded | FileListing::TraversalLimitExceeded => {
                    return Err(ToolFault::LimitExceeded);
                }
            };
            let mut matches = Vec::<SearchMatch>::new();
            let mut result_bytes = serialized_json_size(&json!({"matches": []}), max_result_bytes)?;
            for path in files {
                let text = read_markdown(&path, MARKDOWN_DOCUMENT_LIMIT_BYTES)?;
                if !text.to_lowercase().contains(&query) {
                    continue;
                }
                let document = parse_markdown(corpus.relative(&path), &text);
                let matched = SearchMatchRef {
                    path: &document.path,
                    title: &document.title,
                };
                let matched_bytes = serialized_json_size(&matched, max_result_bytes)?;
                result_bytes = result_bytes
                    .checked_add(matched_bytes)
                    .and_then(|size| size.checked_add(if matches.is_empty() { 0 } else { 1 }))
                    .filter(|size| *size <= max_result_bytes)
                    .ok_or(ToolFault::LimitExceeded)?;
                matches.push(SearchMatch {
                    path: document.path,
                    title: document.title,
                });
            }
            Ok::<_, ToolFault>(matches)
        })
        .await
        .map_err(|_| ToolFault::ReadFailed)??;
        Ok(json!({"matches": matches}))
    }

    async fn read_document(&self, request: Value) -> Result<Value, ToolFault> {
        let selector = request
            .get("selector")
            .and_then(Value::as_str)
            .ok_or(ToolFault::InvalidRequest)?;
        let corpus = Arc::clone(&self.corpus);
        let selector = selector.to_owned();
        let max_document_bytes = u64::try_from(self.max_result_bytes)
            .unwrap_or(u64::MAX)
            .min(MARKDOWN_DOCUMENT_LIMIT_BYTES);
        let max_result_bytes = self.max_result_bytes;
        let result = tokio::task::spawn_blocking(move || {
            let path = corpus.find(&selector).map_err(|_| ToolFault::ReadFailed)?;
            let content = read_markdown(&path, max_document_bytes)?;
            let document = parse_markdown(corpus.relative(&path), &content);
            let result = ReadDocumentResultRef {
                path: &document.path,
                title: &document.title,
                content: &content,
                maps: &document.maps,
            };
            serialized_json_size(&result, max_result_bytes)?;
            Ok::<_, ToolFault>(json!({
                "path": document.path,
                "title": document.title,
                "content": content,
                "maps": document.maps
            }))
        })
        .await
        .map_err(|_| ToolFault::ReadFailed)??;
        Ok(result)
    }
}

fn read_markdown(path: &Path, max_bytes: u64) -> Result<String, ToolFault> {
    let file = std::fs::File::open(path).map_err(|_| ToolFault::ReadFailed)?;
    let metadata = file.metadata().map_err(|_| ToolFault::ReadFailed)?;
    if !metadata.is_file() || metadata.len() > max_bytes {
        return Err(ToolFault::LimitExceeded);
    }
    read_limited_utf8(file, max_bytes)
}

fn read_limited_utf8(reader: impl Read, max_bytes: u64) -> Result<String, ToolFault> {
    let mut bytes = Vec::new();
    reader
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| ToolFault::ReadFailed)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max_bytes {
        return Err(ToolFault::LimitExceeded);
    }
    String::from_utf8(bytes).map_err(|_| ToolFault::ReadFailed)
}

#[async_trait]
impl ToolProvider for ReadOnlySiTools {
    fn descriptors(&self) -> &[ToolDescriptor] {
        &self.descriptors
    }

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        let index = self.index_for(tool_id)?;
        if !self.request_validators[index].is_valid(&request) {
            return Err(ToolFault::InvalidRequest);
        }
        let result = match tool_id {
            "si.search" => self.search(request).await?,
            "si.read_document" => self.read_document(request).await?,
            _ => return Err(ToolFault::NotFound),
        };
        serialized_json_size(&result, self.max_result_bytes)?;
        if !self.result_validators[index].is_valid(&result) {
            return Err(ToolFault::InvalidResult);
        }
        Ok(result)
    }
}

fn search_descriptor() -> ToolDescriptor {
    ToolDescriptor {
        tool_id: "si.search".to_owned(),
        version: "1".to_owned(),
        description: "Search the configured SI corpus without returning partial results; exceeding the Markdown-document budget, filesystem-traversal entry budget, or configured serialized-result byte limit returns a limit error. The traversal budget counts visited entries, including directories. Each Markdown document is limited to 1 MiB.".to_owned(),
        request_schema: json!({
            "type": "object",
            "required": ["query"],
            "properties": {"query": {"type": "string", "minLength": 1, "maxLength": 256}},
            "additionalProperties": false
        }),
        result_schema: json!({
            "type": "object",
            "required": ["matches"],
            "properties": {"matches": {"type": "array", "items": {
                "type": "object",
                "required": ["path", "title"],
                "properties": {"path": {"type": "string"}, "title": {"type": "string"}},
                "additionalProperties": false
            }}},
            "additionalProperties": false
        }),
        authority_scope: "read-only:configured-si-corpus".to_owned(),
        replay_policy: ReplayPolicy::Idempotent,
    }
}

fn read_descriptor() -> ToolDescriptor {
    ToolDescriptor {
        tool_id: "si.read_document".to_owned(),
        version: "1".to_owned(),
        description: "Read one SI Markdown document from the configured corpus; documents are limited to 1 MiB and the configured serialized-result byte limit. Oversized results return a limit error.".to_owned(),
        request_schema: json!({
            "type": "object",
            "required": ["selector"],
            "properties": {"selector": {"type": "string", "minLength": 1, "maxLength": 512}},
            "additionalProperties": false
        }),
        result_schema: json!({
            "type": "object",
            "required": ["path", "title", "content", "maps"],
            "properties": {
                "path": {"type": "string"},
                "title": {"type": "string"},
                "content": {"type": "string"},
                "maps": {"type": "array"}
            },
            "additionalProperties": false
        }),
        authority_scope: "read-only:configured-si-corpus".to_owned(),
        replay_policy: ReplayPolicy::Idempotent,
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ToolConfigurationError {
    #[error("SI corpus root is invalid or unavailable")]
    InvalidRoot,
    #[error("tool bounds must be positive")]
    ZeroLimit,
    #[error("tool contract is invalid: {0}")]
    InvalidContract(String),
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use std::fs;
    use std::io::Cursor;

    use super::{
        MARKDOWN_DOCUMENT_LIMIT_BYTES, ReadOnlySiTools, ToolFault, ToolProvider, read_limited_utf8,
    };

    #[tokio::test]
    async fn read_tools_are_confined_to_the_selected_si_corpus() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        fs::write(
            directory.path().join("notes.md"),
            "# 1.1 Title\n\nLocal notes\n\n# 1.2 Keywords\n\nSI retrieval fixture.\n",
        )
        .expect("fixture is written");
        let tools = ReadOnlySiTools::open(directory.path()).expect("corpus opens");
        assert_eq!(tools.descriptors().len(), 2);

        let search = tools
            .invoke("si.search", json!({"query": "retrieval fixture"}))
            .await
            .expect("search returns matches");
        assert_eq!(search["matches"][0]["path"], "notes.md");
        let document = tools
            .invoke("si.read_document", json!({"selector": "notes.md"}))
            .await
            .expect("document is read");
        assert_eq!(document["title"], "Local notes");
        assert!(
            document["content"]
                .as_str()
                .unwrap()
                .contains("retrieval fixture")
        );

        assert!(matches!(
            tools
                .invoke("si.read_document", json!({"selector": "../outside.md"}))
                .await,
            Err(ToolFault::ReadFailed)
        ));
        assert!(matches!(
            tools.invoke("unknown", json!({})).await,
            Err(ToolFault::NotFound)
        ));
    }

    #[tokio::test]
    async fn search_reports_limit_for_no_matches_beyond_document_budget() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        for index in 0..4 {
            fs::write(
                directory.path().join(format!("{index:02}.md")),
                format!("# 1.1 Title\n\nDocument {index}\n"),
            )
            .expect("fixture is written");
        }
        let tools = ReadOnlySiTools::open_with_limits(directory.path(), 2, 1024 * 1024)
            .expect("corpus opens");

        assert_eq!(
            tools.invoke("si.search", json!({"query": "absent"})).await,
            Err(ToolFault::LimitExceeded)
        );
    }

    #[tokio::test]
    async fn search_reports_limit_instead_of_returning_partial_matches() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        fs::write(directory.path().join("00.md"), "# 1.1 Title\n\nNo match\n")
            .expect("fixture is written");
        for index in 1..4 {
            fs::write(
                directory.path().join(format!("{index:02}.md")),
                format!("# 1.1 Title\n\nSearch needle {index}\n"),
            )
            .expect("fixture is written");
        }
        let tools = ReadOnlySiTools::open_with_limits(directory.path(), 2, 1024 * 1024)
            .expect("corpus opens");

        assert_eq!(
            tools.invoke("si.search", json!({"query": "needle"})).await,
            Err(ToolFault::LimitExceeded)
        );
    }

    #[tokio::test]
    async fn search_returns_complete_matches_when_corpus_fits_document_budget() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        for index in 0..2 {
            fs::write(
                directory.path().join(format!("{index:02}.md")),
                format!("# 1.1 Title\n\nSearch needle {index}\n"),
            )
            .expect("fixture is written");
        }
        let tools = ReadOnlySiTools::open_with_limits(directory.path(), 2, 1024 * 1024)
            .expect("corpus opens");

        let result = tools
            .invoke("si.search", json!({"query": "needle"}))
            .await
            .expect("complete search succeeds");
        assert_eq!(result["matches"].as_array().unwrap().len(), 2);
        assert_eq!(result["matches"][0]["path"], "00.md");
        assert_eq!(result["matches"][1]["path"], "01.md");
    }

    #[tokio::test]
    async fn search_result_limit_counts_serialized_json_bytes() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        fs::write(
            directory.path().join("00.md"),
            "# 1.1 Title\n\nCafé\n\nSearch needle\n",
        )
        .expect("first fixture is written");
        fs::write(
            directory.path().join("01.md"),
            "# 1.1 Title\n\nAnother title\n\nSearch needle\n",
        )
        .expect("second fixture is written");
        let request = json!({"query": "needle"});
        let generous = ReadOnlySiTools::open_with_limits(directory.path(), 2, 1024 * 1024)
            .expect("corpus opens");
        let expected = generous
            .invoke("si.search", request.clone())
            .await
            .expect("search fits the generous result limit");
        assert_eq!(expected["matches"].as_array().unwrap().len(), 2);
        let encoded_size = serde_json::to_vec(&expected)
            .expect("result serializes")
            .len();

        let exact_limit = ReadOnlySiTools::open_with_limits(directory.path(), 2, encoded_size)
            .expect("corpus opens");
        assert_eq!(
            exact_limit
                .invoke("si.search", request.clone())
                .await
                .expect("serialized result fits exactly"),
            expected
        );

        let one_byte_short =
            ReadOnlySiTools::open_with_limits(directory.path(), 2, encoded_size - 1)
                .expect("corpus opens");
        assert_eq!(
            one_byte_short.invoke("si.search", request).await,
            Err(ToolFault::LimitExceeded)
        );
    }

    #[tokio::test]
    async fn search_stops_after_result_limit_before_reading_later_documents() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        fs::write(
            directory.path().join("00-match.md"),
            format!("# 1.1 Title\n\n{}\n\nneedle\n", "t".repeat(512)),
        )
        .expect("matching fixture is written");
        fs::write(directory.path().join("01-invalid.md"), [0xff])
            .expect("invalid UTF-8 fixture is written");
        let tools =
            ReadOnlySiTools::open_with_limits(directory.path(), 2, 64).expect("corpus opens");

        assert_eq!(
            tools.invoke("si.search", json!({"query": "needle"})).await,
            Err(ToolFault::LimitExceeded)
        );
    }

    #[tokio::test]
    async fn search_reports_limit_for_non_markdown_traversal_budget() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        fs::write(
            directory.path().join("match.md"),
            "# 1.1 Title\n\nSearch needle\n",
        )
        .expect("Markdown fixture is written");
        for index in 0..4 {
            let folder = directory.path().join(format!("folder-{index}"));
            fs::create_dir(&folder).expect("fixture directory is created");
            fs::write(folder.join("notes.txt"), "not Markdown").expect("fixture is written");
        }
        let tools =
            ReadOnlySiTools::open_with_traversal_limit(directory.path(), 256, 4, 1024 * 1024)
                .expect("corpus opens");

        assert_eq!(
            tools.invoke("si.search", json!({"query": "needle"})).await,
            Err(ToolFault::LimitExceeded)
        );
    }

    #[tokio::test]
    async fn si_search_and_read_reject_oversized_documents() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        let oversized_len =
            usize::try_from(MARKDOWN_DOCUMENT_LIMIT_BYTES + 1).expect("limit fits in memory");
        fs::write(directory.path().join("large.md"), vec![b'x'; oversized_len])
            .expect("oversized fixture is written");
        let tools = ReadOnlySiTools::open_with_limits(
            directory.path(),
            256,
            usize::try_from(MARKDOWN_DOCUMENT_LIMIT_BYTES * 4).expect("limit fits in memory"),
        )
        .expect("corpus opens");

        assert_eq!(
            tools
                .invoke("si.read_document", json!({"selector": "large.md"}))
                .await,
            Err(ToolFault::LimitExceeded)
        );
        assert_eq!(
            tools
                .invoke("si.search", json!({"query": "not found"}))
                .await,
            Err(ToolFault::LimitExceeded)
        );
    }

    #[test]
    fn bounded_reader_counts_utf8_bytes_and_stops_on_growth() {
        assert_eq!(
            read_limited_utf8(Cursor::new("éé".as_bytes().to_vec()), 4),
            Ok("éé".to_owned())
        );
        assert_eq!(
            read_limited_utf8(Cursor::new("éé".as_bytes().to_vec()), 3),
            Err(ToolFault::LimitExceeded)
        );

        let mut reader = GrowingReader::default();
        assert_eq!(
            read_limited_utf8(&mut reader, 3),
            Err(ToolFault::LimitExceeded)
        );
        assert_eq!(reader.bytes_read, 4);
    }

    #[tokio::test]
    async fn read_result_limit_counts_serialized_utf8_bytes() {
        let directory = tempfile::tempdir().expect("temporary corpus is available");
        let content = format!("# 1.1 Title\n\n{}\n", "é".repeat(32));
        fs::write(directory.path().join("unicode.md"), &content).expect("fixture is written");
        let selector = json!({"selector": "unicode.md"});
        let unbounded = ReadOnlySiTools::open_with_limits(directory.path(), 256, 1024 * 1024)
            .expect("corpus opens");
        let expected = unbounded
            .invoke("si.read_document", selector.clone())
            .await
            .expect("document fits the generous result limit");
        let encoded_size = serde_json::to_vec(&expected)
            .expect("result serializes")
            .len();

        let exact_limit = ReadOnlySiTools::open_with_limits(directory.path(), 256, encoded_size)
            .expect("corpus opens");
        assert_eq!(
            exact_limit
                .invoke("si.read_document", selector.clone())
                .await
                .expect("serialized result fits exactly"),
            expected
        );

        let one_byte_short =
            ReadOnlySiTools::open_with_limits(directory.path(), 256, encoded_size - 1)
                .expect("corpus opens");
        assert_eq!(
            one_byte_short.invoke("si.read_document", selector).await,
            Err(ToolFault::LimitExceeded)
        );
    }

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

    #[derive(Default)]
    struct GrowingReader {
        bytes_read: usize,
    }

    impl std::io::Read for GrowingReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            buffer.fill(b'x');
            self.bytes_read += buffer.len();
            Ok(buffer.len())
        }
    }
}
