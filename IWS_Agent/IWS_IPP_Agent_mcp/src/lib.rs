#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use iws_agent_tools::{ // iws-agent reuse shared Agent catalog and schema bounds 2026-12-04-04-59
    bounded_tool_schema_size, // iws-agent validate provider schemas before compiling them 2026-12-04-04-59
    ReplayPolicy, // iws-agent preserve the configured replay policy contract 2026-12-04-04-59
    ToolDescriptor, // iws-agent preserve the Agent descriptor contract 2026-12-04-04-59
    ToolFault, // iws-agent preserve typed MCP invocation faults 2026-12-04-04-59
    ToolProvider, // iws-agent preserve the Agent tool-provider contract 2026-12-04-04-59
    MAX_TOOL_DESCRIPTOR_COUNT, // iws-agent use the same catalog limit as Agent runtime 2026-12-04-04-59
    MAX_TOOL_SCHEMA_BYTES, // iws-agent use the Agent per-schema byte limit 2026-12-04-04-59
    MAX_TOOL_SCHEMA_CATALOG_BYTES, // iws-agent use the Agent aggregate schema limit 2026-12-04-04-59
}; // iws-agent finish shared MCP validation imports 2026-12-04-04-59
use iws_ipp::validation::parse_json_strict;
use jsonschema::Validator;
use rmcp::model::{CallToolRequestParams, Tool};
use rmcp::service::{RoleClient, RunningService, ServiceExt};
use rmcp::transport::TokioChildProcess;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tokio::process::Command;
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::{Instant, timeout_at};

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_MAX_REQUEST_BYTES: usize = 65_536;
const DEFAULT_MAX_RESULT_BYTES: usize = 512 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct McpServerConfig {
    pub server_id: String,
    pub executable_path: PathBuf,
    pub arguments: Vec<String>,
    pub working_directory: PathBuf,
    pub environment: BTreeMap<String, String>,
    pub allowed_tools: Vec<AllowedMcpTool>,
    pub connect_timeout_ms: u64,
    pub call_timeout_ms: u64,
    pub max_result_bytes: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AllowedMcpTool {
    pub server_tool_name: String,
    pub public_tool_id: String,
    pub version: String,
    pub description: String,
    pub request_schema: Value,
    pub result_schema: Value,
    pub authority_scope: String,
    pub replay_policy: ReplayPolicy,
}

impl McpServerConfig {
    pub fn validate(&self) -> Result<(), McpConfigurationError> {
        if self.server_id.trim().is_empty()
            || self.allowed_tools.is_empty()
            || self.connect_timeout_ms == 0
            || self.call_timeout_ms == 0
            || self.max_result_bytes == 0
        {
            return Err(McpConfigurationError::InvalidSettings);
        }
        if self.allowed_tools.len() > MAX_TOOL_DESCRIPTOR_COUNT { // iws-agent reject unsupported MCP catalogs before process launch 2026-12-04-04-59
            return Err(McpConfigurationError::ToolBindingLimit); // iws-agent report the bounded catalog rejection explicitly 2026-12-04-04-12
        } // iws-agent finish MCP allowlist limit validation 2026-12-04-04-59
        if self.arguments.len() > 64
            || self
                .arguments
                .iter()
                .any(|argument| argument.len() > 4096 || argument.contains('\0'))
        {
            return Err(McpConfigurationError::InvalidSettings);
        }
        let executable = self
            .executable_path
            .canonicalize()
            .map_err(|_| McpConfigurationError::ExecutableUnavailable)?;
        if !executable.is_file() || !self.working_directory.is_dir() {
            return Err(McpConfigurationError::ExecutableUnavailable);
        }
        if self.environment.keys().any(|key| {
            key.trim().is_empty()
                || key.contains('=')
                || key.contains('\0')
                || key.to_ascii_uppercase().starts_with("IWS_SECRET_")
        }) {
            return Err(McpConfigurationError::InvalidEnvironment);
        }

        let mut names = HashSet::new();
        let mut ids = HashSet::new();
        let mut remaining_schema_bytes = MAX_TOOL_SCHEMA_CATALOG_BYTES; // iws-agent bound the complete MCP schema catalog 2026-12-04-04-59
        for tool in &self.allowed_tools {
            if tool.server_tool_name.trim().is_empty()
                || tool.public_tool_id.trim().is_empty()
                || tool.version.trim().is_empty()
                || tool.description.trim().is_empty()
                || tool.authority_scope.trim().is_empty()
            {
                return Err(McpConfigurationError::InvalidSettings);
            }
            if !names.insert(tool.server_tool_name.as_str())
                || !ids.insert(tool.public_tool_id.as_str())
            {
                return Err(McpConfigurationError::DuplicateToolBinding);
            }
            validate_tool_schema_bounds(&tool.request_schema, &mut remaining_schema_bytes)?; // iws-agent bound request schemas before compilation 2026-12-04-04-59
            validate_tool_schema_bounds(&tool.result_schema, &mut remaining_schema_bytes)?; // iws-agent bound result schemas before compilation 2026-12-04-04-59
        } // iws-agent finish all schema preflight checks before compilation 2026-12-04-04-59
        for tool in &self.allowed_tools { // iws-agent compile validators only after every schema passes preflight 2026-12-04-04-59
            jsonschema::validator_for(&tool.request_schema)
                .map_err(|error| McpConfigurationError::InvalidSchema(error.to_string()))?;
            jsonschema::validator_for(&tool.result_schema)
                .map_err(|error| McpConfigurationError::InvalidSchema(error.to_string()))?;
        }
        Ok(())
    }

    fn executable(&self) -> Result<PathBuf, McpConfigurationError> {
        self.executable_path
            .canonicalize()
            .map_err(|_| McpConfigurationError::ExecutableUnavailable)
    }
}

fn validate_tool_schema_bounds( // iws-agent share Agent schema limits with MCP configuration 2026-12-04-04-59
    schema: &Value, // iws-agent validate one configured request or result schema 2026-12-04-04-59
    remaining_catalog_bytes: &mut usize, // iws-agent account for the entire allowlisted catalog 2026-12-04-04-59
) -> Result<(), McpConfigurationError> { // iws-agent fail before JSON Schema compilation when unbounded 2026-12-04-04-59
    let max_bytes = MAX_TOOL_SCHEMA_BYTES.min(*remaining_catalog_bytes); // iws-agent enforce both individual and aggregate byte ceilings 2026-12-04-04-59
    let schema_bytes = bounded_tool_schema_size(schema, max_bytes) // iws-agent bound depth, preflight nodes, and encoded bytes 2026-12-04-04-59
        .map_err(|_| McpConfigurationError::ToolSchemaLimit)?; // iws-agent return a typed configuration failure 2026-12-04-04-59
    *remaining_catalog_bytes = (*remaining_catalog_bytes) // iws-agent safely reduce the aggregate schema budget 2026-12-04-04-59
        .checked_sub(schema_bytes) // iws-agent reject accounting underflow 2026-12-04-04-59
        .ok_or(McpConfigurationError::ToolSchemaLimit)?; // iws-agent fail closed if aggregate accounting is inconsistent 2026-12-04-04-59
    Ok(()) // iws-agent accept only schemas within all shared bounds 2026-12-04-04-59
} // iws-agent finish bounded MCP schema preflight 2026-12-04-04-59

pub struct McpToolProvider {
    server_id: String,
    service: Mutex<RunningService<RoleClient, ()>>,
    descriptors: Vec<ToolDescriptor>,
    bindings: HashMap<String, usize>,
    server_names: Vec<String>,
    request_validators: Vec<Validator>,
    result_validators: Vec<Validator>,
    call_timeout: Duration,
    close_timeout: Duration,
    max_result_bytes: usize,
}

impl McpToolProvider {
    pub async fn connect(config: McpServerConfig) -> Result<Self, McpConnectError> {
        config.validate()?;
        let executable = config.executable()?;
        let connect_timeout =
            Duration::from_millis(config.connect_timeout_ms).min(DEFAULT_CONNECT_TIMEOUT);
        let deadline = Instant::now() + connect_timeout;
        let mut command = Command::new(executable);
        command
            .args(&config.arguments)
            .env_clear()
            .envs(&config.environment)
            .current_dir(&config.working_directory)
            .kill_on_drop(true);
        let transport = TokioChildProcess::new(command)
            .map_err(|error| McpConnectError::Transport(error.to_string()))?;
        let service = connect_before_deadline(deadline, ().serve(transport))
            .await?
            .map_err(|_| McpConnectError::Handshake)?;

        let remote_tools = connect_before_deadline(deadline, service.list_all_tools())
            .await?
            .map_err(|_| McpConnectError::ToolDiscovery)?;
        let bound = bind_allowed_tools(&config.allowed_tools, remote_tools)?;

        Ok(Self {
            server_id: config.server_id,
            service: Mutex::new(service),
            descriptors: bound.descriptors,
            bindings: bound.bindings,
            server_names: bound.server_names,
            request_validators: bound.request_validators,
            result_validators: bound.result_validators,
            close_timeout: connect_timeout,
            call_timeout: Duration::from_millis(config.call_timeout_ms).min(DEFAULT_CALL_TIMEOUT),
            max_result_bytes: config.max_result_bytes.min(DEFAULT_MAX_RESULT_BYTES),
        })
    }

    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    pub async fn close(&self) -> Result<(), McpFault> {
        let deadline = Instant::now() + self.close_timeout;
        let mut service = close_before_deadline(deadline, self.service.lock()).await?;
        close_before_deadline(deadline, service.close())
            .await?
            .map(|_| ())
            .map_err(|_| McpFault::Disconnected)
    }
}

async fn connect_before_deadline<T>(
    deadline: Instant,
    future: impl Future<Output = T>,
) -> Result<T, McpConnectError> {
    timeout_at(deadline, future)
        .await
        .map_err(|_| McpConnectError::Timeout)
}

async fn close_before_deadline<T>(
    deadline: Instant,
    future: impl Future<Output = T>,
) -> Result<T, McpFault> {
    timeout_at(deadline, future)
        .await
        .map_err(|_| McpFault::CloseTimeout)
}

struct BoundTools {
    descriptors: Vec<ToolDescriptor>,
    bindings: HashMap<String, usize>,
    server_names: Vec<String>,
    request_validators: Vec<Validator>,
    result_validators: Vec<Validator>,
}

fn bind_allowed_tools(
    allowed: &[AllowedMcpTool],
    remote: Vec<Tool>,
) -> Result<BoundTools, McpConnectError> {
    let mut remote_by_name = HashMap::with_capacity(remote.len());
    for tool in remote {
        let name = tool.name.to_string();
        if remote_by_name.insert(name, tool).is_some() {
            return Err(McpConnectError::DuplicateRemoteToolName);
        }
    }
    let mut descriptors = Vec::with_capacity(allowed.len());
    let mut bindings = HashMap::with_capacity(allowed.len());
    let mut server_names = Vec::with_capacity(allowed.len());
    let mut request_validators = Vec::with_capacity(allowed.len());
    let mut result_validators = Vec::with_capacity(allowed.len());

    for binding in allowed {
        let remote_tool = remote_by_name
            .get(&binding.server_tool_name)
            .ok_or_else(|| McpConnectError::AllowedToolMissing(binding.server_tool_name.clone()))?;
        let discovered_schema = Value::Object((*remote_tool.input_schema).clone());
        if discovered_schema != binding.request_schema {
            return Err(McpConnectError::SchemaChanged(
                binding.server_tool_name.clone(),
            ));
        }
        if let Some(remote_output_schema) = &remote_tool.output_schema
            && Value::Object((**remote_output_schema).clone()) != binding.result_schema
        {
            return Err(McpConnectError::SchemaChanged(
                binding.server_tool_name.clone(),
            ));
        }
        let index = descriptors.len();
        descriptors.push(ToolDescriptor {
            tool_id: binding.public_tool_id.clone(),
            version: binding.version.clone(),
            description: binding.description.clone(),
            request_schema: binding.request_schema.clone(),
            result_schema: binding.result_schema.clone(),
            authority_scope: binding.authority_scope.clone(),
            replay_policy: binding.replay_policy,
        });
        bindings.insert(binding.public_tool_id.clone(), index);
        server_names.push(binding.server_tool_name.clone());
        request_validators.push(
            jsonschema::validator_for(&binding.request_schema)
                .map_err(|error| McpConnectError::SchemaInvalid(error.to_string()))?,
        );
        result_validators.push(
            jsonschema::validator_for(&binding.result_schema)
                .map_err(|error| McpConnectError::SchemaInvalid(error.to_string()))?,
        );
    }
    Ok(BoundTools {
        descriptors,
        bindings,
        server_names,
        request_validators,
        result_validators,
    })
}

async fn lock_before_deadline<'a, T>(
    service: &'a Mutex<T>,
    deadline: Instant,
) -> Result<MutexGuard<'a, T>, ToolFault> {
    timeout_at(deadline, service.lock())
        .await
        .map_err(|_| ToolFault::LimitExceeded)
}

fn parse_bounded_result_text(text: &str, max_bytes: usize) -> Result<Value, ToolFault> {
    if text.len() > max_bytes {
        return Err(ToolFault::LimitExceeded);
    }
    parse_json_strict(text.as_bytes()).map_err(|_| ToolFault::InvalidResult)
}

fn parse_text_result_content(
    content: &[rmcp::model::ContentBlock],
    max_bytes: usize,
) -> Result<Value, ToolFault> {
    let mut blocks = content.iter();
    let Some(rmcp::model::ContentBlock::Text(text)) = blocks.next() else {
        return Err(ToolFault::InvalidResult);
    };
    if blocks.next().is_some() {
        return Err(ToolFault::InvalidResult);
    }
    parse_bounded_result_text(&text.text, max_bytes)
}

struct BoundedSizeWriter {
    max_bytes: usize,
    written_bytes: usize,
    exceeded: bool,
}

impl BoundedSizeWriter {
    fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            written_bytes: 0,
            exceeded: false,
        }
    }
}

impl Write for BoundedSizeWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if buffer.len() > self.max_bytes.saturating_sub(self.written_bytes) {
            self.exceeded = true;
            return Err(io::Error::other("MCP JSON value exceeds its byte limit"));
        }
        self.written_bytes += buffer.len();
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn validate_serialized_size(
    value: &Value,
    max_bytes: usize,
    invalid_value_fault: ToolFault,
) -> Result<(), ToolFault> {
    let mut writer = BoundedSizeWriter::new(max_bytes);
    match serde_json::to_writer(&mut writer, value) {
        Ok(()) => Ok(()),
        Err(_) if writer.exceeded => Err(ToolFault::LimitExceeded),
        Err(_) => Err(invalid_value_fault),
    }
}

fn validate_request_size(value: &Value) -> Result<(), ToolFault> {
    validate_serialized_size(value, DEFAULT_MAX_REQUEST_BYTES, ToolFault::InvalidRequest)
}

fn validate_request_arguments(
    request: &Value,
    validator: &Validator,
) -> Result<serde_json::Map<String, Value>, ToolFault> {
    validate_request_size(request)?;
    if !validator.is_valid(request) {
        return Err(ToolFault::InvalidRequest);
    }
    request
        .as_object()
        .cloned()
        .ok_or(ToolFault::InvalidRequest)
}

fn validate_result_size(value: &Value, max_bytes: usize) -> Result<(), ToolFault> {
    validate_serialized_size(value, max_bytes, ToolFault::InvalidResult)
}

#[async_trait]
impl ToolProvider for McpToolProvider {
    fn descriptors(&self) -> &[ToolDescriptor] {
        &self.descriptors
    }

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        let index = self
            .bindings
            .get(tool_id)
            .copied()
            .ok_or(ToolFault::NotFound)?;
        let arguments = validate_request_arguments(&request, &self.request_validators[index])?;
        let params =
            CallToolRequestParams::new(self.server_names[index].clone()).with_arguments(arguments);
        let deadline = Instant::now() + self.call_timeout;
        let service = lock_before_deadline(&self.service, deadline).await?;
        let result = timeout_at(deadline, service.call_tool_once(params))
            .await
            .map_err(|_| ToolFault::LimitExceeded)?
            .map_err(|_| ToolFault::ReadFailed)?;
        let result = match result {
            rmcp::model::CallToolResponse::Complete(result) => result,
            rmcp::model::CallToolResponse::Task(_) => return Err(ToolFault::ReadFailed),
            _ => return Err(ToolFault::ReadFailed),
        };
        if result.is_error == Some(true) {
            return Err(ToolFault::ReadFailed);
        }
        let value = if let Some(structured) = result.structured_content {
            structured
        } else {
            parse_text_result_content(&result.content, self.max_result_bytes)?
        };
        validate_result_size(&value, self.max_result_bytes)?;
        if !self.result_validators[index].is_valid(&value) {
            return Err(ToolFault::InvalidResult);
        }
        Ok(value)
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum McpConfigurationError {
    #[error("MCP settings or tool bindings are invalid")]
    InvalidSettings,
    #[error("MCP executable or working directory is unavailable")]
    ExecutableUnavailable,
    #[error("MCP process environment contains an invalid or prohibited key")]
    InvalidEnvironment,
    #[error("MCP tool bindings contain duplicate public IDs or remote names")]
    DuplicateToolBinding,
    #[error("MCP allowlist exceeds the Agent runtime's descriptor limit")] // iws-agent report the shared catalog limit without duplicating its value 2026-12-04-04-59
    ToolBindingLimit, // iws-agent expose the shared MCP descriptor bound as a typed configuration fault 2026-12-04-04-59
    #[error("MCP tool schemas exceed the Agent runtime's size, catalog, or nesting limits")] // iws-agent report bounded-schema configuration failures 2026-12-04-04-59
    ToolSchemaLimit, // iws-agent expose schema preflight rejection as a typed fault 2026-12-04-04-59
    #[error("MCP tool schema is invalid: {0}")]
    InvalidSchema(String),
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum McpConnectError {
    #[error(transparent)]
    Configuration(#[from] McpConfigurationError),
    #[error("MCP child transport could not be started")]
    Transport(String),
    #[error("MCP child did not complete its handshake")]
    Handshake,
    #[error("MCP child did not respond before its connection deadline")]
    Timeout,
    #[error("MCP server tool discovery failed")]
    ToolDiscovery,
    #[error("MCP server advertised duplicate tool names")]
    DuplicateRemoteToolName,
    #[error("allowlisted MCP tool {0:?} was not advertised by the server")]
    AllowedToolMissing(String),
    #[error("MCP tool {0:?} advertised a schema different from the approved binding")]
    SchemaChanged(String),
    #[error("MCP schema could not be compiled: {0}")]
    SchemaInvalid(String),
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum McpFault {
    #[error("MCP child process is disconnected")]
    Disconnected,
    #[error("MCP close did not complete before its deadline")]
    CloseTimeout,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use iws_agent_tools::MAX_TOOL_SCHEMA_DEPTH; // iws-agent test the shared schema nesting boundary 2026-12-04-04-59
    use rmcp::model::{ContentBlock, Tool};
    use serde_json::{Map, Value, json};

    use super::{
        AllowedMcpTool, McpConnectError, McpFault, ReplayPolicy, ToolFault, bind_allowed_tools,
        close_before_deadline, connect_before_deadline, lock_before_deadline,
        parse_bounded_result_text, parse_text_result_content, validate_request_arguments,
        validate_result_size,
    };

    fn binding() -> AllowedMcpTool {
        AllowedMcpTool {
            server_tool_name: "read_document".to_owned(),
            public_tool_id: "mcp.documents.read".to_owned(),
            version: "1".to_owned(),
            description: "Read an approved document.".to_owned(),
            request_schema: json!({
                "type": "object",
                "required": ["path"],
                "properties": {"path": {"type": "string"}},
                "additionalProperties": false
            }),
            result_schema: json!({"type": "object", "required": ["content"]}),
            authority_scope: "read-only:approved-root".to_owned(),
            replay_policy: ReplayPolicy::Idempotent,
        }
    }

    fn server_config(allowed_tools: Vec<AllowedMcpTool>) -> super::McpServerConfig { // iws-agent build a local config for schema preflight tests 2026-12-04-04-59
        super::McpServerConfig { // iws-agent exercise validation without starting an MCP child 2026-12-04-04-59
            server_id: "agent".to_owned(), // iws-agent provide a nonblank test server identity 2026-12-04-04-59
            executable_path: std::env::current_exe().expect("test executable exists"), // iws-agent use a local executable path 2026-12-04-04-59
            arguments: Vec::new(), // iws-agent keep the test process arguments empty 2026-12-04-04-59
            working_directory: std::env::current_dir().expect("test working directory exists"), // iws-agent use a local working directory 2026-12-04-04-59
            environment: std::collections::BTreeMap::new(), // iws-agent isolate test configuration from inherited environment 2026-12-04-04-59
            allowed_tools, // iws-agent pass only the schema bindings under test 2026-12-04-04-59
            connect_timeout_ms: 1, // iws-agent satisfy the positive timeout validation 2026-12-04-04-59
            call_timeout_ms: 1, // iws-agent satisfy the positive call-timeout validation 2026-12-04-04-59
            max_result_bytes: 1, // iws-agent satisfy the positive result-bound validation 2026-12-04-04-59
        } // iws-agent finish local MCP configuration fixture 2026-12-04-04-59
    } // iws-agent finish MCP validation fixture helper 2026-12-04-04-59

    #[test] // iws-agent verify the MCP allowlist boundary before spawning a server 2026-12-04-04-12
    fn mcp_allowlist_matches_the_agent_runtime_limit() { // iws-agent cover over-limit rejection and the inclusive boundary 2026-12-04-04-12
        let mut config = super::McpServerConfig { // iws-agent build a local config without a live MCP process 2026-12-04-04-12
            server_id: "agent".to_owned(), // iws-agent provide a valid nonblank server identity 2026-12-04-04-12
            executable_path: std::path::PathBuf::new(), // iws-agent ensure over-limit rejection precedes path resolution 2026-12-04-04-12
            arguments: Vec::new(), // iws-agent keep the local validation fixture bounded 2026-12-04-04-12
            working_directory: std::path::PathBuf::new(), // iws-agent avoid external working-directory dependencies 2026-12-04-04-12
            environment: std::collections::BTreeMap::new(), // iws-agent use an empty test process environment 2026-12-04-04-12
            allowed_tools: vec![binding(); super::MAX_TOOL_DESCRIPTOR_COUNT + 1], // iws-agent exercise one entry above the Agent descriptor cap 2026-12-04-04-59
            connect_timeout_ms: 1, // iws-agent set the required positive connection timeout 2026-12-04-04-12
            call_timeout_ms: 1, // iws-agent set the required positive call timeout 2026-12-04-04-12
            max_result_bytes: 1, // iws-agent set the required positive result bound 2026-12-04-04-12
        }; // iws-agent finish local MCP configuration fixture 2026-12-04-04-12
        assert_eq!(config.validate(), Err(super::McpConfigurationError::ToolBindingLimit)); // iws-agent reject excess descriptors before path access 2026-12-04-04-12
        config.allowed_tools.pop(); // iws-agent reduce the fixture to the supported inclusive limit 2026-12-04-04-12
        config.executable_path = std::env::current_exe().expect("test executable exists"); // iws-agent proceed past the limit using a local executable 2026-12-04-04-12
        config.working_directory = std::env::current_dir().expect("test working directory exists"); // iws-agent provide a local directory for remaining checks 2026-12-04-04-12
        assert_eq!(config.validate(), Err(super::McpConfigurationError::DuplicateToolBinding)); // iws-agent confirm exactly 256 reaches existing binding validation 2026-12-04-04-12
    } // iws-agent finish MCP allowlist boundary regression 2026-12-04-04-12

    #[test] // iws-agent reject oversized configured schemas before JSON Schema compilation 2026-12-04-04-59
    fn mcp_config_rejects_oversized_schema_before_compilation() { // iws-agent guard the individual schema byte boundary 2026-12-04-04-59
        let mut tool = binding(); // iws-agent create one otherwise valid MCP binding 2026-12-04-04-59
        tool.request_schema = json!({"type": "x".repeat(super::MAX_TOOL_SCHEMA_BYTES)}); // iws-agent combine an over-limit payload with invalid schema syntax 2026-12-04-04-59
        let config = server_config(vec![tool]); // iws-agent validate the config without starting its executable 2026-12-04-04-59
        assert_eq!( // iws-agent require the byte limit to precede schema compilation 2026-12-04-04-59
            config.validate(), // iws-agent run the same preflight used by MCP startup 2026-12-04-04-59
            Err(super::McpConfigurationError::ToolSchemaLimit) // iws-agent require a typed size-bound rejection 2026-12-04-04-59
        ); // iws-agent finish oversized-schema assertion 2026-12-04-04-59
    } // iws-agent finish MCP schema byte-limit regression 2026-12-04-04-59

    #[test] // iws-agent enforce the shared aggregate MCP schema budget 2026-12-04-04-59
    fn mcp_config_rejects_aggregate_schema_limit_before_compilation() { // iws-agent cover total catalog accounting across tools 2026-12-04-04-59
        let schema_count = // iws-agent derive enough individually bounded schemas to exceed the catalog 2026-12-04-04-59
            super::MAX_TOOL_SCHEMA_CATALOG_BYTES / super::MAX_TOOL_SCHEMA_BYTES + 1; // iws-agent exceed aggregate bytes without exceeding the tool count 2026-12-04-04-59
        let schema = json!({"title": "x".repeat(super::MAX_TOOL_SCHEMA_BYTES - 64)}); // iws-agent keep each valid schema below its individual bound 2026-12-04-04-59
        let tools = (0..schema_count) // iws-agent create a bounded number of distinct tool bindings 2026-12-04-04-59
            .map(|index| { // iws-agent build unique remote and public tool identifiers 2026-12-04-04-59
                let mut tool = binding(); // iws-agent reuse the valid small test binding 2026-12-04-04-59
                tool.server_tool_name = format!("read_document_{index}"); // iws-agent avoid duplicate server tool names 2026-12-04-04-59
                tool.public_tool_id = format!("mcp.documents.read.{index}"); // iws-agent avoid duplicate public tool IDs 2026-12-04-04-59
                tool.request_schema = schema.clone(); // iws-agent add one large but individually bounded schema 2026-12-04-04-59
                tool // iws-agent return the prepared MCP binding 2026-12-04-04-59
            }) // iws-agent finish distinct binding generation 2026-12-04-04-59
            .collect(); // iws-agent collect schemas for whole-catalog validation 2026-12-04-04-59
        let config = server_config(tools); // iws-agent validate without launching any server 2026-12-04-04-59
        assert_eq!( // iws-agent require aggregate limits before any schema compiler runs 2026-12-04-04-59
            config.validate(), // iws-agent run the MCP configuration preflight 2026-12-04-04-59
            Err(super::McpConfigurationError::ToolSchemaLimit) // iws-agent require a typed aggregate-bound rejection 2026-12-04-04-59
        ); // iws-agent finish aggregate-limit assertion 2026-12-04-04-59
    } // iws-agent finish MCP aggregate-schema regression 2026-12-04-04-59

    fn nested_schema(container_depth: usize) -> Value { // iws-agent construct a schema with a known container depth 2026-12-04-04-59
        (1..container_depth).fold(json!({"type": "null"}), |schema, _| json!({"not": schema})) // iws-agent add one nested object per step 2026-12-04-04-59
    } // iws-agent finish nested schema fixture 2026-12-04-04-59

    #[test] // iws-agent reject deeply nested MCP schemas before JSON Schema compilation 2026-12-04-04-59
    fn mcp_config_rejects_schema_exceeding_shared_depth_limit() { // iws-agent cover the Agent schema nesting ceiling 2026-12-04-04-59
        let mut tool = binding(); // iws-agent create one otherwise valid MCP binding 2026-12-04-04-59
        tool.request_schema = nested_schema(MAX_TOOL_SCHEMA_DEPTH + 1); // iws-agent exceed the shared maximum container depth 2026-12-04-04-59
        let config = server_config(vec![tool]); // iws-agent validate the config without starting its executable 2026-12-04-04-59
        assert_eq!( // iws-agent require depth rejection before JSON Schema compilation 2026-12-04-04-59
            config.validate(), // iws-agent run the same preflight used by MCP startup 2026-12-04-04-59
            Err(super::McpConfigurationError::ToolSchemaLimit) // iws-agent require a typed nesting-bound rejection 2026-12-04-04-59
        ); // iws-agent finish schema-depth assertion 2026-12-04-04-59
    } // iws-agent finish MCP schema-depth regression 2026-12-04-04-59

    fn remote_tool(schema: Value) -> Tool {
        let input_schema: Map<String, Value> = schema.as_object().unwrap().clone();
        Tool::new("read_document", "Read a document", Arc::new(input_schema))
    }

    #[test]
    fn oversized_text_result_is_rejected_before_json_parsing() {
        let error = parse_bounded_result_text("not JSON", 7)
            .expect_err("oversized MCP text must be rejected before parsing");

        assert_eq!(error, ToolFault::LimitExceeded);
    }

    fn text_content(text: &str) -> ContentBlock {
        serde_json::from_value(json!({"type": "text", "text": text}))
            .expect("test content is a valid MCP text block")
    }

    fn image_content() -> ContentBlock {
        serde_json::from_value(json!({
            "type": "image",
            "data": "YQ==",
            "mimeType": "image/png"
        }))
        .expect("test content is a valid MCP image block")
    }

    #[test]
    fn accepts_one_json_text_result_block() {
        let content = [text_content(r#"{"content":"complete"}"#)];

        assert_eq!(
            parse_text_result_content(&content, 128),
            Ok(json!({"content": "complete"}))
        );
    }

    #[test]
    fn rejects_empty_or_ambiguous_result_content() {
        let valid_json = r#"{"content":"first"}"#;
        let ambiguous_content = [
            vec![],
            vec![
                text_content(valid_json),
                text_content(r#"{"content":"second"}"#),
            ],
            vec![text_content(valid_json), image_content()],
            vec![image_content(), text_content(valid_json)],
        ];

        for content in ambiguous_content {
            assert_eq!(
                parse_text_result_content(&content, 128),
                Err(ToolFault::InvalidResult)
            );
        }
    }

    #[test]
    fn structured_result_size_accepts_exact_limit_and_rejects_one_byte_over() {
        let value = json!({"content": "bounded"});
        let serialized = serde_json::to_vec(&value).expect("fixture serializes");
        let exact_limit = serialized.len();

        assert_eq!(validate_result_size(&value, exact_limit), Ok(()));
        assert_eq!(
            validate_result_size(&value, exact_limit - 1),
            Err(ToolFault::LimitExceeded)
        );
    }

    #[test]
    fn request_size_is_bounded_before_schema_validation() {
        let accepts_object =
            jsonschema::validator_for(&json!({"type": "object"})).expect("test schema compiles");
        let exact_limit = json!({"path": "x".repeat(super::DEFAULT_MAX_REQUEST_BYTES - 11)});
        assert_eq!(
            serde_json::to_vec(&exact_limit)
                .expect("fixture serializes")
                .len(),
            super::DEFAULT_MAX_REQUEST_BYTES
        );
        assert!(validate_request_arguments(&exact_limit, &accepts_object).is_ok());

        let rejects_object = jsonschema::validator_for(&json!({"not": {"type": "object"}}))
            .expect("test schema compiles");
        let over_limit = json!({"path": "x".repeat(super::DEFAULT_MAX_REQUEST_BYTES - 10)});
        assert_eq!(
            serde_json::to_vec(&over_limit)
                .expect("fixture serializes")
                .len(),
            super::DEFAULT_MAX_REQUEST_BYTES + 1
        );
        assert_eq!(
            validate_request_arguments(&over_limit, &rejects_object),
            Err(ToolFault::LimitExceeded)
        );
    }

    #[test]
    fn exposes_only_manifest_allowlisted_tool_with_matching_input_schema() {
        let binding = binding();
        let remote = remote_tool(binding.request_schema.clone());
        let bound = bind_allowed_tools(&[binding], vec![remote]).expect("matching schema binds");
        assert_eq!(bound.descriptors[0].tool_id, "mcp.documents.read");
        assert!(bound.bindings.contains_key("mcp.documents.read"));
        assert!(!bound.bindings.contains_key("unlisted.server.tool"));
    }

    #[test]
    fn rejects_server_schema_drift_before_exposing_tools() {
        let binding = binding();
        let remote = remote_tool(json!({"type": "object"}));
        assert!(matches!(
            bind_allowed_tools(&[binding], vec![remote]),
            Err(McpConnectError::SchemaChanged(name)) if name == "read_document"
        ));
    }

    #[test]
    fn rejects_duplicate_server_tool_names_before_exposing_tools() {
        let binding = binding();
        let mismatched = remote_tool(json!({"type": "object"}));
        let matching = remote_tool(binding.request_schema.clone());

        assert!(matches!(
            bind_allowed_tools(&[binding], vec![mismatched, matching]),
            Err(McpConnectError::DuplicateRemoteToolName)
        ));
    }

    #[tokio::test]
    async fn waiting_for_the_server_lock_obeys_the_call_deadline() {
        let service = tokio::sync::Mutex::new(());
        let guard = service.lock().await;

        assert!(matches!(
            lock_before_deadline(&service, super::Instant::now()).await,
            Err(ToolFault::LimitExceeded)
        ));

        drop(guard);
    }

    #[tokio::test]
    async fn handshake_and_discovery_share_one_connect_deadline() {
        let deadline = super::Instant::now() + Duration::from_millis(400);
        connect_before_deadline(deadline, tokio::time::sleep(Duration::from_millis(250)))
            .await
            .expect("handshake finishes within the shared deadline");

        assert!(matches!(
            connect_before_deadline(deadline, tokio::time::sleep(Duration::from_millis(250))).await,
            Err(McpConnectError::Timeout)
        ));
    }

    #[tokio::test]
    async fn close_lock_wait_obeys_the_close_deadline() {
        let service = tokio::sync::Mutex::new(());
        let guard = service.lock().await;

        assert!(matches!(
            close_before_deadline(super::Instant::now(), service.lock()).await,
            Err(McpFault::CloseTimeout)
        ));

        drop(guard);
    }

    #[tokio::test]
    async fn close_lock_and_shutdown_share_one_deadline() {
        let deadline = super::Instant::now() + Duration::from_millis(400);
        close_before_deadline(deadline, tokio::time::sleep(Duration::from_millis(250)))
            .await
            .expect("lock acquisition finishes within the shared deadline");

        assert!(matches!(
            close_before_deadline(deadline, tokio::time::sleep(Duration::from_millis(250))).await,
            Err(McpFault::CloseTimeout)
        ));
    }
}
