#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use iws_agent_tools::{ // iws-agent reuse shared Agent catalog and schema bounds 2026-12-04-04-59
    bounded_model_tool_list_size, // iws-agent measure the exact configured MCP definition catalog 2026-12-04-18-20
    bounded_single_model_tool_list_size, // iws-agent preflight model-facing definitions before MCP startup 2026-12-04-10-55
    bounded_tool_schema_size, // iws-agent validate provider schemas before compiling them 2026-12-04-04-59
    is_valid_tool_resource_segment, // iws-agent match MCP binding metadata to IPP grant path rules 2026-12-04-19-18
    ModelToolDefinitionRef, // iws-agent serialize MCP model-facing definitions with the Agent's shared shape 2026-12-04-18-20
    ReplayPolicy, // iws-agent preserve the configured replay policy contract 2026-12-04-04-59
    ToolDefinitionBoundError, // iws-agent preserve byte-limit and encoding failure distinctions 2026-12-04-18-20
    ToolDescriptor, // iws-agent preserve the Agent descriptor contract 2026-12-04-04-59
    MAX_MODEL_TOOL_DEFINITION_BYTES, // iws-agent use the Agent request's shared tool-definition ceiling 2026-12-04-10-55
    MAX_MODEL_TOOL_CATALOG_BYTES, // iws-agent bound all configured model-facing definitions before startup 2026-12-04-18-20
    MAX_TOOL_RESULT_BYTES, // iws-agent share the Agent's serialized tool-result ceiling 2026-12-04-12-07
    ToolFault, // iws-agent preserve typed MCP invocation faults 2026-12-04-04-59
    ToolProvider, // iws-agent preserve the Agent tool-provider contract 2026-12-04-04-59
    MAX_TOOL_DESCRIPTOR_COUNT, // iws-agent use the same catalog limit as Agent runtime 2026-12-04-04-59
    MAX_TOOL_ID_BYTES, // iws-agent preflight Agent tool identifiers before MCP startup 2026-12-04-13-08
    MAX_TOOL_SCHEMA_BYTES, // iws-agent use the Agent per-schema byte limit 2026-12-04-04-59
    MAX_TOOL_SCHEMA_CATALOG_BYTES, // iws-agent use the Agent aggregate schema limit 2026-12-04-04-59
}; // iws-agent finish shared MCP validation imports 2026-12-04-04-59
use iws_ipp::validation::parse_json_strict;
use jsonschema::Validator;
use rmcp::model::{CallToolRequestParams, PaginatedRequestParams, Tool}; // iws-agent page MCP discovery through bounded tool-list responses 2026-12-04-06-55
use rmcp::service::{ClientCacheConfig, RoleClient, RunningService, ServiceExt}; // iws-agent disable RMCP page caching during bounded discovery 2026-12-04-06-55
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
const MAX_TOOL_DISCOVERY_PAGES: usize = MAX_TOOL_DESCRIPTOR_COUNT; // iws-agent bound empty-page MCP pagination 2026-12-04-06-55
const MAX_TOOL_DISCOVERY_BYTES: usize = MAX_TOOL_SCHEMA_CATALOG_BYTES; // iws-agent cap the complete discovered tool catalog 2026-12-04-06-55
const MAX_ENVIRONMENT_VARIABLE_COUNT: usize = 256; // iws-agent cap MCP child environment entries before launch 2026-12-04-10-15
const MAX_ENVIRONMENT_UTF8_BYTES: usize = 16 * 1024; // iws-agent bound UTF-8 child environment bytes before launch 2026-12-04-10-23
const MAX_ARGUMENT_UTF8_BYTES: usize = 16 * 1024; // iws-agent bound aggregate MCP child argument bytes before launch 2026-12-04-14-09
const MAX_SERVER_ID_BYTES: usize = 1_024; // iws-agent bound MCP server identity metadata before startup 2026-12-05-17-41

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
        if self.server_id.len() > MAX_SERVER_ID_BYTES // iws-agent cap MCP server identity bytes 2026-12-05-17-41
            || self.server_id.chars().any(char::is_control) // iws-agent reject ambiguous control-bearing server labels 2026-12-05-17-41
        { // iws-agent reject malformed MCP server IDs before external checks 2026-12-05-17-41
            return Err(McpConfigurationError::ServerIdLimit); // iws-agent report a typed MCP identity preflight failure 2026-12-05-17-41
        } // iws-agent finish MCP server-ID validation 2026-12-05-17-41
        if self.max_result_bytes > MAX_TOOL_RESULT_BYTES { // iws-agent reject result limits the Agent cannot admit before startup 2026-12-04-12-07
            return Err(McpConfigurationError::ToolResultLimit); // iws-agent report an incompatible MCP result ceiling 2026-12-04-12-07
        } // iws-agent finish MCP and Agent result-limit preflight 2026-12-04-12-07
        if self.allowed_tools.len() > MAX_TOOL_DESCRIPTOR_COUNT { // iws-agent reject unsupported MCP catalogs before process launch 2026-12-04-04-59
            return Err(McpConfigurationError::ToolBindingLimit); // iws-agent report the bounded catalog rejection explicitly 2026-12-04-04-12
        } // iws-agent finish MCP allowlist limit validation 2026-12-04-04-59
        if self // iws-agent validate IDs before path resolution 2026-12-04-13-08
            .allowed_tools // iws-agent inspect configured bindings 2026-12-04-13-08
            .iter() // iws-agent scan the bounded allowlist 2026-12-04-13-08
            .any(|tool| tool.public_tool_id.len() > MAX_TOOL_ID_BYTES) // iws-agent compare UTF-8 byte lengths with the core limit 2026-12-04-13-08
        { // iws-agent reject overlong public IDs before executable lookup 2026-12-04-13-08
            return Err(McpConfigurationError::ToolIdLimit); // iws-agent reject a binding the Agent cannot admit before child launch 2026-12-04-13-08
        } // iws-agent finish shared MCP tool-ID preflight 2026-12-04-13-08
        if self.arguments.len() > 64
            || self
                .arguments
                .iter()
                .any(|argument| argument.len() > 4096 || argument.contains('\0'))
        {
            return Err(McpConfigurationError::InvalidSettings);
        }
        let argument_bytes = self.arguments.iter().try_fold( // iws-agent count the full argument vector without allocating 2026-12-04-14-09
            0usize, // iws-agent start checked byte accounting at zero 2026-12-04-14-09
            |total, argument| total.checked_add(argument.len()), // iws-agent sum UTF-8 argument contents without OS-specific quoting assumptions 2026-12-04-14-09
        ); // iws-agent finish checked argument-vector byte accounting 2026-12-04-14-09
        if !matches!(argument_bytes, Some(bytes) if bytes <= MAX_ARGUMENT_UTF8_BYTES) { // iws-agent reject aggregate overflow or values above the shared local cap 2026-12-04-14-09
            return Err(McpConfigurationError::ArgumentLimit); // iws-agent report an explicit bounded-argument configuration failure 2026-12-04-14-09
        } // iws-agent finish MCP argument byte preflight 2026-12-04-14-09
        if self.environment.len() > MAX_ENVIRONMENT_VARIABLE_COUNT { // iws-agent reject excessive child environment entries before path resolution 2026-12-04-10-15
            return Err(McpConfigurationError::EnvironmentLimit); // iws-agent report the typed MCP environment bound 2026-12-04-10-15
        } // iws-agent finish MCP environment entry-count validation 2026-12-04-10-15
        let environment_bytes = self.environment.iter().try_fold( // iws-agent count the encoded environment without allocating 2026-12-04-10-15
            1usize, // iws-agent include the final environment block terminator 2026-12-04-10-15
            |total, (key, value)| { // iws-agent account for each encoded environment entry 2026-12-04-10-15
                total // iws-agent accumulate checked UTF-8 byte lengths 2026-12-04-10-15
                    .checked_add(key.len())? // iws-agent count the environment variable name 2026-12-04-10-15
                    .checked_add(value.len())? // iws-agent count the environment variable value 2026-12-04-10-15
                    .checked_add(2) // iws-agent count '=' and the entry terminator 2026-12-04-10-15
            }, // iws-agent finish checked environment size accumulation 2026-12-04-10-15
        ); // iws-agent finish encoded environment byte accounting 2026-12-04-10-15
        if !matches!(environment_bytes, Some(bytes) if bytes <= MAX_ENVIRONMENT_UTF8_BYTES) { // iws-agent reject oversized or overflowing environment values 2026-12-04-10-23
            return Err(McpConfigurationError::EnvironmentLimit); // iws-agent report the typed MCP environment bound 2026-12-04-10-15
        } // iws-agent finish MCP environment size validation 2026-12-04-10-15
        if self.environment.iter().any(|(key, value)| { // iws-agent reject invalid child environment before filesystem lookup 2026-12-04-15-11
            key.trim().is_empty() // iws-agent reject empty environment names before path resolution 2026-12-04-15-11
                || key.contains('=') // iws-agent reject names the child process cannot represent 2026-12-04-15-11
                || key.contains('\0') // iws-agent reject NUL in child environment names 2026-12-04-15-11
                || value.contains('\0') // iws-agent reject NUL in child environment values 2026-12-04-15-11
                || key.to_ascii_uppercase().starts_with("IWS_SECRET_") // iws-agent keep reserved secret variables out of child configuration 2026-12-04-15-11
        }) { // iws-agent finish pre-filesystem environment validation 2026-12-04-15-11
            return Err(McpConfigurationError::InvalidEnvironment); // iws-agent return the typed config fault before path lookup 2026-12-04-15-11
        } // iws-agent finish invalid child environment rejection 2026-12-04-15-11
        #[cfg(windows)] // iws-agent apply Windows case-insensitive environment-name semantics 2026-12-05-18-44
        if self.environment.keys().map(|name| name.to_lowercase()).collect::<HashSet<_>>().len() // iws-agent normalize bounded names to detect case-only duplicates 2026-12-05-18-44
            != self.environment.len() // iws-agent compare normalized and configured entry counts 2026-12-05-18-44
        { // iws-agent reject ambiguous Windows child environments before path lookup 2026-12-05-18-44
            return Err(McpConfigurationError::InvalidEnvironment); // iws-agent reuse the typed invalid-environment outcome 2026-12-05-18-44
        } // iws-agent finish Windows environment-name validation 2026-12-05-18-44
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
            if tool.server_tool_name.len() > MAX_TOOL_ID_BYTES // iws-agent bound the configured remote tool identifier before retention 2026-12-04-19-18
                || tool.server_tool_name.chars().any(char::is_control) // iws-agent reject control characters in remote names 2026-12-04-19-18
                || !is_valid_tool_resource_segment(&tool.public_tool_id) // iws-agent reject public IDs not representable in grant paths 2026-12-04-19-18
            { // iws-agent reject invalid tool identifiers before child startup 2026-12-04-19-18
                return Err(McpConfigurationError::ToolIdLimit); // iws-agent report an unsupported configured or public tool ID 2026-12-04-19-18
            } // iws-agent finish MCP tool identifier validation 2026-12-04-19-18
            if !is_valid_tool_resource_segment(&tool.version) // iws-agent bound descriptor versions used in grant paths 2026-12-04-19-18
                || !is_valid_tool_resource_segment(&tool.authority_scope) // iws-agent bound authority scopes used in grant paths 2026-12-04-19-18
            { // iws-agent reject grant metadata the Executor cannot represent 2026-12-04-19-18
                return Err(McpConfigurationError::ToolResourceSegmentLimit); // iws-agent fail before schema compilation or child startup 2026-12-04-19-18
            } // iws-agent finish MCP grant-resource metadata validation 2026-12-04-19-18
            if !names.insert(tool.server_tool_name.as_str())
                || !ids.insert(tool.public_tool_id.as_str())
            {
                return Err(McpConfigurationError::DuplicateToolBinding);
            }
            validate_tool_schema_bounds(&tool.request_schema, &mut remaining_schema_bytes)?; // iws-agent bound request schemas before compilation 2026-12-04-04-59
            validate_tool_schema_bounds(&tool.result_schema, &mut remaining_schema_bytes)?; // iws-agent bound result schemas before compilation 2026-12-04-04-59
        } // iws-agent finish all schema preflight checks before compilation 2026-12-04-04-59
        for tool in &self.allowed_tools { // iws-agent check model-facing descriptor size only after schema catalog bounds 2026-12-04-10-55
            bounded_single_model_tool_list_size( // iws-agent reject individually oversized model definitions before child startup 2026-12-04-10-55
                &tool.public_tool_id, // iws-agent use the exact name sent to the model 2026-12-04-10-55
                &tool.description, // iws-agent include model-visible description bytes 2026-12-04-10-55
                &tool.request_schema, // iws-agent include the request schema sent as parameters 2026-12-04-10-55
                MAX_MODEL_TOOL_DEFINITION_BYTES, // iws-agent include the JSON list envelope in the shared limit 2026-12-04-10-55
            ) // iws-agent finish the bounded per-tool model definition check 2026-12-04-10-55
            .map_err(|_| McpConfigurationError::ToolDefinitionLimit)?; // iws-agent return a typed preflight failure before MCP process launch 2026-12-04-10-55
        } // iws-agent finish model definition preflight before schema compilation 2026-12-04-10-55
        let model_tool_definitions = self // iws-agent construct borrowed model definitions without cloning configured data 2026-12-04-18-20
            .allowed_tools // iws-agent inspect the already count-bounded MCP allowlist 2026-12-04-18-20
            .iter() // iws-agent enumerate the finite configured catalog 2026-12-04-18-20
            .map(|tool| ModelToolDefinitionRef { // iws-agent reuse the exact Agent model-facing definition shape 2026-12-04-18-20
                name: &tool.public_tool_id, // iws-agent include the model-visible tool name 2026-12-04-18-20
                description: &tool.description, // iws-agent include model-visible description bytes in the aggregate 2026-12-04-18-20
                parameters: &tool.request_schema, // iws-agent include the model-visible request schema 2026-12-04-18-20
            }) // iws-agent finish borrowed definition construction 2026-12-04-18-20
            .collect::<Vec<_>>(); // iws-agent allocate only bounded references for at most 256 descriptors 2026-12-04-18-20
        bounded_model_tool_list_size( // iws-agent reject catalogs too large to retain before schema compilation or child startup 2026-12-04-18-20
            &model_tool_definitions, // iws-agent serialize the complete configured model-facing list 2026-12-04-18-20
            MAX_MODEL_TOOL_CATALOG_BYTES, // iws-agent apply the shared 8 MiB aggregate catalog ceiling 2026-12-04-18-20
        ) // iws-agent finish aggregate definition preflight 2026-12-04-18-20
        .map_err(|error| match error { // iws-agent preserve distinct aggregate-size and encoding failures 2026-12-04-18-20
            ToolDefinitionBoundError::ByteLimit => McpConfigurationError::ToolDefinitionCatalogLimit, // iws-agent report aggregate model-definition overflow 2026-12-04-18-20
            ToolDefinitionBoundError::Encoding => McpConfigurationError::InvalidSettings, // iws-agent reject unexpected definition encoding failures explicitly 2026-12-04-18-20
        })?; // iws-agent finish fail-closed MCP model catalog validation 2026-12-04-18-20
        for tool in &self.allowed_tools { // iws-agent compile validators only after every schema passes preflight 2026-12-04-04-59
            jsonschema::validator_for(&tool.request_schema)
                .map_err(|error| McpConfigurationError::InvalidSchema(error.to_string()))?;
            jsonschema::validator_for(&tool.result_schema)
                .map_err(|error| McpConfigurationError::InvalidSchema(error.to_string()))?;
        }
        let executable = self // iws-agent defer filesystem checks until all configured bindings validate 2026-12-04-16-13
            .executable_path // iws-agent resolve the configured executable after pure preflight 2026-12-04-16-13
            .canonicalize() // iws-agent preserve canonical executable-path validation 2026-12-04-16-13
            .map_err(|_| McpConfigurationError::ExecutableUnavailable)?; // iws-agent preserve typed unavailable-path failures 2026-12-04-16-13
        if !executable.is_file() || !self.working_directory.is_dir() { // iws-agent check executable and working directory last 2026-12-04-16-13
            return Err(McpConfigurationError::ExecutableUnavailable); // iws-agent preserve the existing path-validation result 2026-12-04-16-13
        } // iws-agent finish filesystem checks after MCP configuration validation 2026-12-04-16-13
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

        connect_before_deadline(deadline, service.set_response_cache_config(ClientCacheConfig::disabled())).await?; // iws-agent prevent RMCP from retaining full pages before local bounds 2026-12-04-06-55
        let remote_tools = connect_before_deadline( // iws-agent bound MCP discovery within the shared connect deadline 2026-12-04-06-55
            deadline, // iws-agent retain one deadline across all discovery pages 2026-12-04-06-55
            list_bounded_tools(&service, &config.allowed_tools), // iws-agent avoid RMCP's unbounded list_all_tools accumulator 2026-12-04-06-55
        ) // iws-agent finish the bounded discovery future 2026-12-04-06-55
        .await??; // iws-agent propagate timeout and typed catalog-bound failures 2026-12-04-06-55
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
            max_result_bytes: config.max_result_bytes, // iws-agent retain the validated result ceiling without a conflicting provider cap 2026-12-04-12-07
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

struct BoundedToolCatalog { // iws-agent retain only bounded MCP discovery state 2026-12-04-06-55
    allowed_names: HashSet<String>, // iws-agent identify the remote tools configured for binding 2026-12-04-06-55
    remote_names: HashSet<String>, // iws-agent detect duplicate names across all remote pages 2026-12-04-06-55
    seen_cursors: HashSet<String>, // iws-agent reject pagination cycles without unbounded cursor history 2026-12-04-06-55
    allowed_tools: Vec<Tool>, // iws-agent retain only tools selected by the local allowlist 2026-12-04-06-55
    page_count: usize, // iws-agent cap empty-page and total pagination work 2026-12-04-06-55
    remaining_bytes: usize, // iws-agent track serialized tool and cursor bytes before accumulation 2026-12-04-06-55
} // iws-agent finish bounded MCP catalog state 2026-12-04-06-55

impl BoundedToolCatalog { // iws-agent validate every RMCP tools/list page before retaining catalog data 2026-12-04-06-55
    fn new(allowed: &[AllowedMcpTool]) -> Self { // iws-agent initialize discovery state from the trusted allowlist 2026-12-04-06-55
        Self { // iws-agent create a fresh bounded catalog 2026-12-04-06-55
            allowed_names: allowed.iter().map(|tool| tool.server_tool_name.clone()).collect(), // iws-agent limit retained Tool values to configured names 2026-12-04-06-55
            remote_names: HashSet::new(), // iws-agent start duplicate detection for remote names 2026-12-04-06-55
            seen_cursors: HashSet::new(), // iws-agent start bounded pagination-cycle detection 2026-12-04-06-55
            allowed_tools: Vec::with_capacity(allowed.len()), // iws-agent reserve only the locally bounded descriptor count 2026-12-04-06-55
            page_count: 0, // iws-agent count pages before requesting the next response 2026-12-04-06-55
            remaining_bytes: MAX_TOOL_DISCOVERY_BYTES, // iws-agent reuse the shared aggregate catalog-byte ceiling 2026-12-04-06-55
        } // iws-agent finish bounded catalog initialization 2026-12-04-06-55
    } // iws-agent finish bounded catalog constructor 2026-12-04-06-55

    fn add_page( // iws-agent enforce page, tool-count, cursor, and byte bounds before retaining a page 2026-12-04-06-55
        &mut self, // iws-agent update only validated discovery state 2026-12-04-06-55
        tools: Vec<Tool>, // iws-agent inspect the RMCP-decoded page under its separate frame limit 2026-12-04-06-55
        next_cursor: Option<String>, // iws-agent retain only the next bounded pagination token 2026-12-04-06-55
    ) -> Result<Option<String>, McpConnectError> { // iws-agent return explicit bounded-discovery outcomes 2026-12-04-06-55
        let next_page_count = self.page_count.checked_add(1).ok_or(McpConnectError::ToolCatalogLimit)?; // iws-agent reject pagination-count overflow 2026-12-04-06-55
        if next_page_count > MAX_TOOL_DISCOVERY_PAGES { // iws-agent stop empty-page chains at the shared finite ceiling 2026-12-04-06-55
            return Err(McpConnectError::ToolCatalogLimit); // iws-agent fail closed before retaining an over-limit page 2026-12-04-06-55
        } // iws-agent finish the page-count guard 2026-12-04-06-55
        let next_tool_count = self.remote_names.len().checked_add(tools.len()).ok_or(McpConnectError::ToolCatalogLimit)?; // iws-agent bound total discovered tools before allocating page indexes 2026-12-04-06-55
        if next_tool_count > MAX_TOOL_DESCRIPTOR_COUNT { // iws-agent align remote discovery with the Agent descriptor ceiling 2026-12-04-06-55
            return Err(McpConnectError::ToolCatalogLimit); // iws-agent reject over-limit server catalogs before accumulation 2026-12-04-06-55
        } // iws-agent finish the discovered-tool count guard 2026-12-04-06-55

        let mut page_names = HashSet::with_capacity(tools.len()); // iws-agent stage duplicate checks without mutating retained state 2026-12-04-06-55
        let mut allowed_on_page = Vec::with_capacity(tools.len()); // iws-agent stage allowlist decisions before moving page values 2026-12-04-06-55
        let mut page_bytes = 0usize; // iws-agent count complete Tool definitions without encoded buffers 2026-12-04-06-55
        for tool in &tools { // iws-agent preflight all items before storing any item from this page 2026-12-04-06-55
            let remaining_bytes = self.remaining_bytes.checked_sub(page_bytes).ok_or(McpConnectError::ToolCatalogLimit)?; // iws-agent bound each serialization by the unconsumed aggregate allowance 2026-12-04-06-55
            let tool_bytes = bounded_remote_value_size(tool, remaining_bytes)?; // iws-agent count JSON metadata and schemas through a capped writer 2026-12-04-06-55
            page_bytes = page_bytes.checked_add(tool_bytes).ok_or(McpConnectError::ToolCatalogLimit)?; // iws-agent reject aggregate-size arithmetic overflow 2026-12-04-06-55
            let name = tool.name.to_string(); // iws-agent materialize a name only after the serialized item fits the catalog cap 2026-12-04-06-55
            if self.remote_names.contains(&name) || !page_names.insert(name.clone()) { // iws-agent reject duplicate names both within and across pages 2026-12-04-06-55
                return Err(McpConnectError::DuplicateRemoteToolName); // iws-agent preserve fail-closed remote-name binding 2026-12-04-06-55
            } // iws-agent finish duplicate-name validation 2026-12-04-06-55
            allowed_on_page.push(self.allowed_names.contains(&name)); // iws-agent record whether this Tool may be retained 2026-12-04-06-55
        } // iws-agent finish page item preflight 2026-12-04-06-55

        let bytes_after_tools = self.remaining_bytes.checked_sub(page_bytes).ok_or(McpConnectError::ToolCatalogLimit)?; // iws-agent reserve remaining bytes for the serialized cursor 2026-12-04-06-55
        let cursor_bytes = match next_cursor.as_ref() { // iws-agent count the exact JSON cursor encoding, including escaped characters 2026-12-04-06-55
            Some(cursor) => bounded_remote_value_size(cursor, bytes_after_tools)?, // iws-agent bound cursor serialization before retaining it 2026-12-04-06-55
            None => 0, // iws-agent charge no cursor bytes on the final page 2026-12-04-06-55
        }; // iws-agent finish exact cursor-size preflight 2026-12-04-06-55
        let page_and_cursor_bytes = page_bytes.checked_add(cursor_bytes).ok_or(McpConnectError::ToolCatalogLimit)?; // iws-agent reject aggregate size overflow 2026-12-04-06-55
        let remaining_bytes = self.remaining_bytes.checked_sub(page_and_cursor_bytes).ok_or(McpConnectError::ToolCatalogLimit)?; // iws-agent fail before storing an over-budget page or cursor 2026-12-04-06-55
        if next_cursor.as_ref().is_some_and(|cursor| self.seen_cursors.contains(cursor)) { // iws-agent reject repeated cursors before another request can loop 2026-12-04-06-55
            return Err(McpConnectError::PaginationCycle); // iws-agent report malformed pagination explicitly 2026-12-04-06-55
        } // iws-agent finish cursor-cycle validation 2026-12-04-06-55

        self.page_count = next_page_count; // iws-agent commit the validated page count 2026-12-04-06-55
        self.remaining_bytes = remaining_bytes; // iws-agent commit the validated serialized byte reservation 2026-12-04-06-55
        self.remote_names.extend(page_names); // iws-agent retain bounded names for duplicate detection across pages 2026-12-04-06-55
        if let Some(cursor) = &next_cursor { // iws-agent retain only validated pagination cursors 2026-12-04-06-55
            self.seen_cursors.insert(cursor.clone()); // iws-agent remember this bounded cursor to detect cycles 2026-12-04-06-55
        } // iws-agent finish cursor retention 2026-12-04-06-55
        for (tool, allowed) in tools.into_iter().zip(allowed_on_page) { // iws-agent discard remote Tools outside the approved allowlist 2026-12-04-06-55
            if allowed { // iws-agent retain only a configured server tool 2026-12-04-06-55
                self.allowed_tools.push(tool); // iws-agent keep the validated allowlisted Tool for schema binding 2026-12-04-06-55
            } // iws-agent finish allowlist selection 2026-12-04-06-55
        } // iws-agent finish bounded page accumulation 2026-12-04-06-55
        Ok(next_cursor) // iws-agent request only the next validated cursor 2026-12-04-06-55
    } // iws-agent finish bounded page validation 2026-12-04-06-55
} // iws-agent finish bounded remote Tool catalog 2026-12-04-06-55

fn bounded_remote_value_size( // iws-agent count serialized discovery values without allocating encoded buffers 2026-12-04-06-55
    value: &(impl Serialize + ?Sized), // iws-agent inspect one decoded Tool or pagination cursor by reference 2026-12-04-06-55
    max_bytes: usize, // iws-agent restrict serialization to the remaining catalog budget 2026-12-04-06-55
) -> Result<usize, McpConnectError> { // iws-agent return bounded serialized size or typed rejection 2026-12-04-06-55
    let mut writer = BoundedSizeWriter::new(max_bytes); // iws-agent stream JSON size accounting into a non-buffering writer 2026-12-04-06-55
    match serde_json::to_writer(&mut writer, value) { // iws-agent stop serialization immediately after the byte ceiling 2026-12-04-06-55
        Ok(()) => Ok(writer.written_bytes), // iws-agent return the exact encoded size for catalog accounting 2026-12-04-06-55
        Err(_) if writer.exceeded => Err(McpConnectError::ToolCatalogLimit), // iws-agent distinguish catalog overflow from encoding faults 2026-12-04-06-55
        Err(_) => Err(McpConnectError::ToolDiscovery), // iws-agent report unexpected Tool serialization failure explicitly 2026-12-04-06-55
    } // iws-agent finish bounded discovery-value encoding 2026-12-04-06-55
} // iws-agent finish bounded discovery value sizing 2026-12-04-06-55

async fn list_bounded_tools( // iws-agent replace unbounded RMCP page accumulation with explicit limits 2026-12-04-06-55
    service: &RunningService<RoleClient, ()>, // iws-agent use the already-connected local MCP service 2026-12-04-06-55
    allowed: &[AllowedMcpTool], // iws-agent retain only the prevalidated configured allowlist 2026-12-04-06-55
) -> Result<Vec<Tool>, McpConnectError> { // iws-agent return only bounded allowlisted remote Tools 2026-12-04-06-55
    let mut catalog = BoundedToolCatalog::new(allowed); // iws-agent initialize count, page, cursor, and byte bounds 2026-12-04-06-55
    let mut cursor = None; // iws-agent begin tools/list at the first page 2026-12-04-06-55
    loop { // iws-agent paginate under one caller-owned connect deadline 2026-12-04-06-55
        if catalog.page_count >= MAX_TOOL_DISCOVERY_PAGES { // iws-agent stop before issuing a request beyond the page ceiling 2026-12-04-06-55
            return Err(McpConnectError::ToolCatalogLimit); // iws-agent fail closed on an overlong empty-page chain 2026-12-04-06-55
        } // iws-agent finish pre-request page bound 2026-12-04-06-55
        let params = PaginatedRequestParams::default().with_cursor(cursor); // iws-agent request exactly the next page without RMCP list_all_tools 2026-12-04-06-55
        let page = service.list_tools(Some(params)).await.map_err(|_| McpConnectError::ToolDiscovery)?; // iws-agent fetch one decoded page within the shared deadline 2026-12-04-06-55
        cursor = catalog.add_page(page.tools, page.next_cursor)?; // iws-agent validate the whole page before retaining bounded state 2026-12-04-06-55
        if cursor.is_none() { // iws-agent stop only after the server marks the catalog complete 2026-12-04-06-55
            return Ok(catalog.allowed_tools); // iws-agent expose only validated allowlisted Tools to binding 2026-12-04-06-55
        } // iws-agent finish pagination completion check 2026-12-04-06-55
    } // iws-agent finish bounded tools/list loop 2026-12-04-06-55
} // iws-agent finish bounded remote discovery 2026-12-04-06-55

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
        if binding.request_schema.as_object() != Some(remote_tool.input_schema.as_ref()) { // iws-agent compare the discovered schema by reference without cloning it 2026-12-04-06-55
            return Err(McpConnectError::SchemaChanged(
                binding.server_tool_name.clone(),
            ));
        }
        if let Some(remote_output_schema) = &remote_tool.output_schema
            && binding.result_schema.as_object() != Some(remote_output_schema.as_ref()) // iws-agent compare optional output schema without a full clone 2026-12-04-06-55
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
    #[error("MCP server identity exceeds its UTF-8 byte limit or contains control characters")] // iws-agent distinguish malformed server labels from other settings 2026-12-05-17-41
    ServerIdLimit, // iws-agent expose bounded server identity validation as a typed config fault 2026-12-05-17-41
    #[error("MCP executable or working directory is unavailable")]
    ExecutableUnavailable,
    #[error("MCP process environment contains an invalid or prohibited name or value")] // iws-agent include invalid environment values in the typed configuration error 2026-12-04-13-52
    InvalidEnvironment,
    #[error("MCP process environment exceeds the Agent entry-count or size limit")] // iws-agent distinguish bounded-environment failures from invalid names 2026-12-04-10-15
    EnvironmentLimit, // iws-agent return an explicit typed child-environment limit fault 2026-12-04-10-15
    #[error("MCP process arguments exceed the Agent UTF-8 byte limit")] // iws-agent distinguish aggregate argument overflow from malformed settings 2026-12-04-14-09
    ArgumentLimit, // iws-agent expose bounded child argument validation as a typed error 2026-12-04-14-09
    #[error("MCP tool result limit exceeds the Agent runtime's serialized tool-result limit")] // iws-agent distinguish incompatible MCP result sizing from other settings 2026-12-04-12-07
    ToolResultLimit, // iws-agent reject results the Agent cannot safely admit 2026-12-04-12-07
    #[error("MCP tool bindings contain duplicate public IDs or remote names")]
    DuplicateToolBinding,
    #[error("MCP allowlist exceeds the Agent runtime's descriptor limit")] // iws-agent report the shared catalog limit without duplicating its value 2026-12-04-04-59
    ToolBindingLimit, // iws-agent expose the shared MCP descriptor bound as a typed configuration fault 2026-12-04-04-59
    #[error("MCP tool identifier exceeds the shared Agent byte limit or contains control characters")] // iws-agent report invalid public or remote tool names before process startup 2026-12-04-19-18
    ToolIdLimit, // iws-agent expose the shared public or remote tool-ID rejection 2026-12-04-19-18
    #[error("MCP tool version or authority scope cannot be represented in an IPP grant resource segment")] // iws-agent explain the shared resource-path validation boundary 2026-12-04-19-18
    ToolResourceSegmentLimit, // iws-agent reject invalid binding metadata before child startup 2026-12-04-19-18
    #[error("MCP tool schemas exceed the Agent runtime's size, catalog, or nesting limits")] // iws-agent report bounded-schema configuration failures 2026-12-04-04-59
    ToolSchemaLimit, // iws-agent expose schema preflight rejection as a typed fault 2026-12-04-04-59
    #[error("MCP model-facing tool definition exceeds the Agent request limit")] // iws-agent identify a per-tool model definition preflight failure 2026-12-04-10-55
    ToolDefinitionLimit, // iws-agent reject descriptors the Agent cannot include in one request 2026-12-04-10-55
    #[error("MCP model-facing tool catalog exceeds its aggregate byte limit")] // iws-agent distinguish catalog overflow from one oversized definition 2026-12-04-18-20
    ToolDefinitionCatalogLimit, // iws-agent reject excessive configured definition catalogs before startup 2026-12-04-18-20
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
    #[error("MCP server tool catalog exceeds bounded discovery limits")] // iws-agent report remote tool count, page, or byte overflow 2026-12-04-06-55
    ToolCatalogLimit, // iws-agent expose bounded remote catalog rejection 2026-12-04-06-55
    #[error("MCP server repeated a tools/list pagination cursor")] // iws-agent distinguish pagination cycles from transport errors 2026-12-04-06-55
    PaginationCycle, // iws-agent fail explicitly on repeated page cursors 2026-12-04-06-55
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
    use rmcp::RoleClient; // iws-agent exercise the same role as the stdio MCP child transport 2026-12-04-06-55
    use rmcp::transport::Transport; // iws-agent call the local RMCP transport receive path 2026-12-04-06-55
    use rmcp::transport::async_rw::{AsyncRwTransport, DEFAULT_MAX_LINE_LENGTH}; // iws-agent verify RMCP's pinned per-line frame bound 2026-12-04-06-55
    use serde_json::{Map, Value, json};
    use tokio::io::{AsyncWriteExt, duplex}; // iws-agent feed local frames without starting an MCP child 2026-12-04-06-55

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

    #[test] // iws-agent bound MCP server identity metadata before child startup 2026-12-05-17-41
    fn mcp_server_id_is_bounded_and_control_free_before_path_resolution() { // iws-agent cover the inclusive UTF-8 boundary and malformed labels 2026-12-05-17-41
        let mut config = server_config(vec![binding()]); // iws-agent start with a valid local MCP configuration 2026-12-05-17-41
        config.server_id = "é".repeat(super::MAX_SERVER_ID_BYTES / 2); // iws-agent reach the exact 1,024-byte identity limit 2026-12-05-17-41
        assert_eq!(config.validate(), Ok(())); // iws-agent preserve the exact inclusive identity bound 2026-12-05-17-41

        config.server_id.push('x'); // iws-agent exceed the identity byte limit by one 2026-12-05-17-41
        config.executable_path = std::path::PathBuf::new(); // iws-agent prove the identity check precedes filesystem lookup 2026-12-05-17-41
        assert_eq!(config.validate(), Err(super::McpConfigurationError::ServerIdLimit)); // iws-agent return the typed bound before executable resolution 2026-12-05-17-41

        config.server_id = "mcp\nserver".to_owned(); // iws-agent exercise a control-bearing label with a missing executable 2026-12-05-17-41
        assert_eq!(config.validate(), Err(super::McpConfigurationError::ServerIdLimit)); // iws-agent reject malformed identity before filesystem lookup 2026-12-05-17-41
    } // iws-agent finish MCP server identity validation regression 2026-12-05-17-41

    #[test] // iws-agent reject MCP result ceilings unsupported by the Agent before startup 2026-12-04-12-07
    fn mcp_result_limit_matches_the_agent_runtime_ceiling() { // iws-agent cover the inclusive result limit and the first rejected byte 2026-12-04-12-07
        let mut config = server_config(vec![binding()]); // iws-agent use a valid local fixture without a live MCP server 2026-12-04-12-07
        config.max_result_bytes = super::MAX_TOOL_RESULT_BYTES + 1; // iws-agent request the first byte the Agent cannot accept 2026-12-04-12-07
        assert_eq!(config.validate(), Err(super::McpConfigurationError::ToolResultLimit)); // iws-agent reject unsupported bounds during configuration preflight 2026-12-04-12-07
        config.max_result_bytes = super::MAX_TOOL_RESULT_BYTES; // iws-agent set the largest supported inclusive result limit 2026-12-04-12-07
        assert_eq!(config.validate(), Ok(())); // iws-agent preserve the exact Agent result boundary 2026-12-04-12-07
    } // iws-agent finish MCP result-limit compatibility regression 2026-12-04-12-07

    #[test] // iws-agent align MCP public IDs with the Agent runtime's tool-ID bound 2026-12-04-13-08
    fn mcp_public_tool_id_limit_is_preflighted() { // iws-agent cover UTF-8 byte acceptance and early one-byte-over rejection 2026-12-04-13-08
        let mut config = server_config(vec![binding()]); // iws-agent start with a valid local MCP binding 2026-12-04-13-08
        config.allowed_tools[0].public_tool_id = "é".repeat(super::MAX_TOOL_ID_BYTES / 2); // iws-agent reach the exact shared byte limit with multibyte text 2026-12-04-13-08
        assert_eq!(config.validate(), Ok(())); // iws-agent accept an ID the core accepts at its inclusive boundary 2026-12-04-13-08
        config.allowed_tools[0].public_tool_id.push('x'); // iws-agent exceed the shared tool-ID byte limit by one 2026-12-04-13-08
        config.executable_path = std::path::PathBuf::new(); // iws-agent prove the identifier check precedes filesystem access 2026-12-04-13-08
        assert_eq!( // iws-agent require a typed early validation failure 2026-12-04-13-08
            config.validate(), // iws-agent use the MCP startup preflight 2026-12-04-13-08
            Err(super::McpConfigurationError::ToolIdLimit) // iws-agent reject unsupported bindings before child startup 2026-12-04-13-08
        ); // iws-agent finish tool-ID rejection assertion 2026-12-04-13-08
    } // iws-agent finish MCP public tool-ID boundary regression 2026-12-04-13-08

    #[test] // iws-agent keep configured MCP resource metadata within Executor grant bounds 2026-12-04-19-18
    fn mcp_tool_grant_segments_are_preflighted_before_path_resolution() { // iws-agent accept exact resource components and reject one-byte overflow 2026-12-04-19-18
        let exact = "x".repeat(iws_agent_tools::MAX_TOOL_RESOURCE_SEGMENT_BYTES); // iws-agent construct the largest valid UTF-8 resource segment 2026-12-04-19-18
        let mut config = server_config(vec![binding()]); // iws-agent start with a valid local MCP binding 2026-12-04-19-18
        config.allowed_tools[0].server_tool_name = exact.clone(); // iws-agent test the remote name component 2026-12-04-19-18
        config.allowed_tools[0].version = exact.clone(); // iws-agent test the descriptor-version component 2026-12-04-19-18
        config.allowed_tools[0].authority_scope = exact.clone(); // iws-agent test the declared authority component 2026-12-04-19-18
        assert_eq!(config.validate(), Ok(())); // iws-agent accept metadata that exactly fits the grant segment bound 2026-12-04-19-18

        let mut overlong_name = config.clone(); // iws-agent isolate a remote-name overflow case 2026-12-04-19-18
        overlong_name.allowed_tools[0].server_tool_name.push('x'); // iws-agent exceed the remote-name segment by one byte 2026-12-04-19-18
        overlong_name.executable_path = std::path::PathBuf::new(); // iws-agent prove metadata preflight precedes filesystem lookup 2026-12-04-19-18
        assert_eq!(overlong_name.validate(), Err(super::McpConfigurationError::ToolIdLimit)); // iws-agent return the typed identifier bound before executable resolution 2026-12-04-19-18

        let mut overlong_version = config.clone(); // iws-agent isolate a version overflow case 2026-12-04-19-18
        overlong_version.allowed_tools[0].version.push('x'); // iws-agent exceed the version segment by one byte 2026-12-04-19-18
        overlong_version.executable_path = std::path::PathBuf::new(); // iws-agent prove version validation precedes filesystem lookup 2026-12-04-19-18
        assert_eq!(overlong_version.validate(), Err(super::McpConfigurationError::ToolResourceSegmentLimit)); // iws-agent return the typed bound before executable resolution 2026-12-04-19-18

        let mut overlong_scope = config.clone(); // iws-agent isolate an authority-scope overflow case 2026-12-04-19-18
        overlong_scope.allowed_tools[0].authority_scope.push('x'); // iws-agent exceed the authority segment by one byte 2026-12-04-19-18
        overlong_scope.executable_path = std::path::PathBuf::new(); // iws-agent prove scope validation precedes filesystem lookup 2026-12-04-19-18
        assert_eq!(overlong_scope.validate(), Err(super::McpConfigurationError::ToolResourceSegmentLimit)); // iws-agent return the typed bound before executable resolution 2026-12-04-19-18
    } // iws-agent finish MCP grant-resource metadata regression 2026-12-04-19-18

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

    #[test] // iws-agent reject NUL in MCP environment values during config validation 2026-12-04-13-52
    fn mcp_config_rejects_environment_values_with_nul() { // iws-agent keep invalid child values out of process startup 2026-12-04-13-52
        let mut config = server_config(vec![binding()]); // iws-agent start from a valid local MCP configuration 2026-12-04-13-52
        config.environment.insert("IWS_TEST".to_owned(), "first\0second".to_owned()); // iws-agent exercise an environment value that child processes cannot represent 2026-12-04-13-52
        config.executable_path = std::path::PathBuf::new(); // iws-agent prove invalid environment preflight precedes executable lookup 2026-12-04-15-11
        assert_eq!( // iws-agent require a typed validation error instead of a later spawn fault 2026-12-04-13-52
            config.validate(), // iws-agent run the same preflight used by MCP startup 2026-12-04-13-52
            Err(super::McpConfigurationError::InvalidEnvironment) // iws-agent classify NUL values as invalid environment configuration 2026-12-04-13-52
        ); // iws-agent finish invalid-environment assertion 2026-12-04-13-52
    } // iws-agent finish MCP environment-value regression 2026-12-04-13-52

    #[cfg(windows)] // iws-agent test Windows environment-name case folding before MCP startup 2026-12-05-18-44
    #[test] // iws-agent reject ambiguous case-insensitive child environment keys 2026-12-05-18-44
    fn mcp_config_rejects_case_insensitive_duplicate_environment_names_before_path_resolution() { // iws-agent cover Windows-only environment-name ambiguity 2026-12-05-18-44
        let mut config = server_config(vec![binding()]); // iws-agent start with a valid local MCP configuration 2026-12-05-18-44
        config.environment.insert("Path".to_owned(), "first".to_owned()); // iws-agent add one Windows environment name 2026-12-05-18-44
        config.environment.insert("PATH".to_owned(), "second".to_owned()); // iws-agent add a distinct BTreeMap key with the same Windows identity 2026-12-05-18-44
        config.executable_path = std::path::PathBuf::new(); // iws-agent prove duplicate-name validation precedes filesystem lookup 2026-12-05-18-44
        assert_eq!(config.validate(), Err(super::McpConfigurationError::InvalidEnvironment)); // iws-agent reject the ambiguous launch environment as invalid 2026-12-05-18-44
    } // iws-agent finish Windows duplicate environment regression 2026-12-05-18-44

    #[test] // iws-agent bound configured MCP child environment entries 2026-12-04-10-15
    fn mcp_config_enforces_environment_entry_limit_before_path_resolution() { // iws-agent verify the inclusive entry cap and early rejection 2026-12-04-10-15
        let mut config = server_config(vec![binding()]); // iws-agent start with a valid local MCP configuration 2026-12-04-10-15
        for index in 0..super::MAX_ENVIRONMENT_VARIABLE_COUNT { // iws-agent exercise the supported entry-count boundary 2026-12-04-10-15
            config.environment.insert(format!("MCP_TEST_{index}"), String::new()); // iws-agent add one unique empty environment entry 2026-12-04-10-15
        } // iws-agent finish the exact-limit environment fixture 2026-12-04-10-15
        assert_eq!(config.validate(), Ok(())); // iws-agent accept exactly the configured number of entries 2026-12-04-10-15
        config.environment.insert( // iws-agent exceed the environment entry cap by one 2026-12-04-10-15
            format!("MCP_TEST_{}", super::MAX_ENVIRONMENT_VARIABLE_COUNT), // iws-agent add a unique overflow key 2026-12-04-10-15
            String::new(), // iws-agent keep the over-limit entry otherwise valid 2026-12-04-10-15
        ); // iws-agent finish the over-limit environment fixture 2026-12-04-10-15
        config.executable_path = std::path::PathBuf::new(); // iws-agent prove the limit is checked before executable resolution 2026-12-04-10-15
        assert_eq!(config.validate(), Err(super::McpConfigurationError::EnvironmentLimit)); // iws-agent reject over-limit entries before filesystem access 2026-12-04-10-15
    } // iws-agent finish MCP environment entry-limit regression 2026-12-04-10-15

    #[test] // iws-agent bound encoded MCP child environment bytes 2026-12-04-10-15
    fn mcp_config_enforces_environment_byte_limit_before_path_resolution() { // iws-agent verify UTF-8 byte acceptance and one-byte-over rejection 2026-12-04-10-30
        let key = "MCP_TEST"; // iws-agent use a valid stable test environment name 2026-12-04-10-15
        let value_bytes = super::MAX_ENVIRONMENT_UTF8_BYTES - key.len() - 3; // iws-agent account for UTF-8 entry and block terminators 2026-12-04-10-23
        let mut config = server_config(vec![binding()]); // iws-agent start with a valid local MCP configuration 2026-12-04-10-15
        let exact_value = format!("{}\u{e9}", "x".repeat(value_bytes - 2)); // iws-agent reach the exact byte cap with a multibyte character 2026-12-04-10-30
        config.environment.insert(key.to_owned(), exact_value); // iws-agent set the UTF-8 block to its inclusive byte limit 2026-12-04-10-30
        assert_eq!(config.validate(), Ok(())); // iws-agent accept exactly the configured environment byte budget 2026-12-04-10-15
        let oversized_value = format!("{}\u{e9}", "x".repeat(value_bytes - 1)); // iws-agent exceed the byte cap while staying within character count 2026-12-04-10-30
        config.environment.insert(key.to_owned(), oversized_value); // iws-agent set the UTF-8 block one byte above its limit 2026-12-04-10-30
        config.executable_path = std::path::PathBuf::new(); // iws-agent prove the limit is checked before executable resolution 2026-12-04-10-15
        assert_eq!(config.validate(), Err(super::McpConfigurationError::EnvironmentLimit)); // iws-agent reject oversized entries before filesystem access 2026-12-04-10-15
    } // iws-agent finish MCP environment byte-limit regression 2026-12-04-10-15

    #[test] // iws-agent bound the complete MCP child argument vector before startup 2026-12-04-14-09
    fn mcp_config_enforces_argument_byte_limit_before_path_resolution() { // iws-agent verify the inclusive UTF-8 byte boundary 2026-12-04-14-09
        let mut config = server_config(vec![binding()]); // iws-agent start with valid local MCP settings 2026-12-04-14-09
        let per_argument_bytes = super::MAX_ARGUMENT_UTF8_BYTES / 4; // iws-agent divide the aggregate budget across four argument strings 2026-12-04-14-09
        config.arguments = vec!["x".repeat(per_argument_bytes); 4]; // iws-agent reach the exact aggregate content-byte limit 2026-12-04-14-09
        assert_eq!(config.validate(), Ok(())); // iws-agent accept exactly the configured argument-byte ceiling 2026-12-04-14-09
        config.arguments.push("x".to_owned()); // iws-agent exceed the aggregate byte limit by one 2026-12-04-14-09
        config.executable_path = std::path::PathBuf::new(); // iws-agent prove argument preflight precedes executable resolution 2026-12-04-14-09
        assert_eq!(config.validate(), Err(super::McpConfigurationError::ArgumentLimit)); // iws-agent return a typed overflow before filesystem access 2026-12-04-14-09
    } // iws-agent finish aggregate MCP argument boundary regression 2026-12-04-14-09

    #[test] // iws-agent bound each model-facing MCP definition before child startup 2026-12-04-10-55
    fn mcp_config_enforces_model_tool_definition_limit() { // iws-agent cover the exact request boundary and one-byte overflow 2026-12-04-10-55
        let mut tool = binding(); // iws-agent start with a valid local tool definition 2026-12-04-10-55
        let base_size = super::bounded_single_model_tool_list_size( // iws-agent measure the array envelope and fixed definition fields 2026-12-04-10-55
            &tool.public_tool_id, // iws-agent use the model-visible identifier 2026-12-04-10-55
            "", // iws-agent leave description empty while deriving its fixed encoding overhead 2026-12-04-10-55
            &tool.request_schema, // iws-agent include the exact request schema used by the model 2026-12-04-10-55
            super::MAX_MODEL_TOOL_DEFINITION_BYTES, // iws-agent cap sizing at the shared Agent request bound 2026-12-04-10-55
        ) // iws-agent finish fixed model definition size measurement 2026-12-04-10-55
        .expect("the empty-description definition fits"); // iws-agent verify the local fixture starts below the limit 2026-12-04-10-55
        tool.description = "x".repeat( // iws-agent reach the exact serialized request-size boundary 2026-12-04-10-55
            super::MAX_MODEL_TOOL_DEFINITION_BYTES - base_size, // iws-agent account for every added UTF-8 description byte 2026-12-04-10-55
        ); // iws-agent finish exact-size model description 2026-12-04-10-55
        let mut config = server_config(vec![tool]); // iws-agent validate the exact-boundary configuration without starting a child 2026-12-04-10-55
        assert_eq!(config.validate(), Ok(())); // iws-agent accept one serialized model tool list at its inclusive ceiling 2026-12-04-10-55
        config.allowed_tools[0].description.push('x'); // iws-agent exceed the request bound by one encoded byte 2026-12-04-10-55
        assert_eq!( // iws-agent require a typed configuration rejection 2026-12-04-10-55
            config.validate(), // iws-agent run the same preflight used before MCP child startup 2026-12-04-10-55
            Err(super::McpConfigurationError::ToolDefinitionLimit) // iws-agent reject the oversized model-facing descriptor 2026-12-04-10-55
        ); // iws-agent finish model tool definition boundary assertion 2026-12-04-10-55
    } // iws-agent finish MCP model definition limit regression 2026-12-04-10-55

    #[test] // iws-agent bound the complete configured MCP model-definition catalog 2026-12-04-18-20
    fn mcp_config_enforces_aggregate_model_tool_definition_limit() { // iws-agent accept exactly 8 MiB and reject one byte more before path lookup 2026-12-04-18-20
        let mut tools = (0..5) // iws-agent distribute the catalog across individually valid definitions 2026-12-04-18-20
            .map(|index| { // iws-agent make all configured binding identities unique 2026-12-04-18-20
                let mut tool = binding(); // iws-agent start each entry with valid local schemas 2026-12-04-18-20
                tool.server_tool_name = format!("read_document_{index}"); // iws-agent avoid duplicate MCP server names 2026-12-04-18-20
                tool.public_tool_id = format!("mcp.documents.read.{index}"); // iws-agent avoid duplicate Agent-facing identifiers 2026-12-04-18-20
                tool.description.clear(); // iws-agent derive the exact aggregate description budget from an empty baseline 2026-12-04-18-20
                tool // iws-agent retain the configured test binding 2026-12-04-18-20
            }) // iws-agent finish unique aggregate catalog setup 2026-12-04-18-20
            .collect::<Vec<_>>(); // iws-agent retain only five bounded test bindings 2026-12-04-18-20
        let serialized_size = |tools: &[AllowedMcpTool]| { // iws-agent independently measure the serialized JSON array for boundary setup 2026-12-04-18-20
            let definitions = tools // iws-agent borrow model-facing fields without cloning descriptions or schemas 2026-12-04-18-20
                .iter() // iws-agent enumerate the finite configured tool catalog 2026-12-04-18-20
                .map(|tool| super::ModelToolDefinitionRef { // iws-agent mirror the Agent model tool wire shape 2026-12-04-18-20
                    name: &tool.public_tool_id, // iws-agent include the model-visible tool name 2026-12-04-18-20
                    description: &tool.description, // iws-agent include the full model-visible description 2026-12-04-18-20
                    parameters: &tool.request_schema, // iws-agent include the model-visible request schema 2026-12-04-18-20
                }) // iws-agent finish borrowed definition construction 2026-12-04-18-20
                .collect::<Vec<_>>(); // iws-agent keep only a bounded vector of definition references 2026-12-04-18-20
            serde_json::to_vec(&definitions) // iws-agent calculate an independent exact serialized-size oracle 2026-12-04-18-20
                .expect("model tool definitions serialize") // iws-agent require the known serde model shape to encode 2026-12-04-18-20
                .len() // iws-agent return the exact JSON array byte count 2026-12-04-18-20
        }; // iws-agent finish independent serialized-size fixture 2026-12-04-18-20
        let baseline_bytes = serialized_size(&tools); // iws-agent measure fixed names, schemas, and array framing 2026-12-04-18-20
        let remaining_bytes = super::MAX_MODEL_TOOL_CATALOG_BYTES // iws-agent use the shared aggregate definition ceiling 2026-12-04-18-20
            .checked_sub(baseline_bytes) // iws-agent reserve description bytes without underflow 2026-12-04-18-20
            .expect("baseline model catalog fits"); // iws-agent verify the fixed test descriptors fit the catalog 2026-12-04-18-20
        let per_description_bytes = remaining_bytes / tools.len(); // iws-agent evenly distribute the remaining catalog budget 2026-12-04-18-20
        let extra_description_bytes = remaining_bytes % tools.len(); // iws-agent account for the division remainder exactly 2026-12-04-18-20
        for (index, tool) in tools.iter_mut().enumerate() { // iws-agent set each definition within its individual ceiling 2026-12-04-18-20
            let description_bytes = per_description_bytes + if index < extra_description_bytes { 1 } else { 0 }; // iws-agent distribute every remaining byte without padding the aggregate 2026-12-04-18-20
            tool.description = "x".repeat(description_bytes); // iws-agent reach the exact shared catalog boundary with unescaped UTF-8 bytes 2026-12-04-18-20
        } // iws-agent finish exact aggregate description sizing 2026-12-04-18-20
        assert_eq!(serialized_size(&tools), super::MAX_MODEL_TOOL_CATALOG_BYTES); // iws-agent verify the test's exact 8 MiB wire-size boundary 2026-12-04-18-20
        let mut config = server_config(tools); // iws-agent validate the aggregate catalog without starting a child 2026-12-04-18-20
        assert_eq!(config.validate(), Ok(())); // iws-agent accept the exact aggregate catalog limit 2026-12-04-18-20
        config.allowed_tools[0].description.push('x'); // iws-agent exceed the aggregate catalog by exactly one byte 2026-12-04-18-20
        config.executable_path = std::path::PathBuf::new(); // iws-agent verify aggregate rejection precedes executable lookup 2026-12-04-18-20
        config.working_directory = std::path::PathBuf::new(); // iws-agent verify aggregate rejection precedes directory lookup 2026-12-04-18-20
        assert_eq!(config.validate(), Err(super::McpConfigurationError::ToolDefinitionCatalogLimit)); // iws-agent reject aggregate overflow before schema compilation or filesystem access 2026-12-04-18-20
    } // iws-agent finish aggregate MCP model-definition boundary regression 2026-12-04-18-20

    #[test] // iws-agent prove schema-size preflight precedes path lookup and compilation 2026-12-04-16-13
    fn mcp_config_rejects_oversized_schema_before_filesystem_resolution() { // iws-agent guard configuration-first validation order 2026-12-04-16-13
        let mut tool = binding(); // iws-agent create one otherwise valid MCP binding 2026-12-04-04-59
        tool.request_schema = json!({"type": "x".repeat(super::MAX_TOOL_SCHEMA_BYTES)}); // iws-agent combine an over-limit payload with invalid schema syntax 2026-12-04-04-59
        let mut config = server_config(vec![tool]); // iws-agent validate the config without starting an MCP child 2026-12-04-16-13
        config.executable_path = std::path::PathBuf::new(); // iws-agent make path lookup fail if it runs before schema preflight 2026-12-04-16-13
        config.working_directory = std::path::PathBuf::new(); // iws-agent make directory validation fail if it runs too early 2026-12-04-16-13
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

    fn remote_tool_named(name: &str, schema: Value) -> Tool { // iws-agent build a remote Tool page fixture with a unique name 2026-12-04-06-55
        let input_schema: Map<String, Value> = schema.as_object().unwrap().clone(); // iws-agent construct the RMCP input schema without external data 2026-12-04-06-55
        Tool::new(name.to_owned(), "Remote tool", Arc::new(input_schema)) // iws-agent give RMCP's tool name owned test data 2026-12-04-06-55
    } // iws-agent finish remote Tool page fixture 2026-12-04-06-55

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

    #[test] // iws-agent prove pagination count and allowlist retention are bounded 2026-12-04-06-55
    fn bounded_discovery_caps_tool_count_across_pages_before_accumulation() { // iws-agent protect the remote catalog count boundary 2026-12-04-06-55
        let allowed = vec![binding()]; // iws-agent retain one explicitly configured tool 2026-12-04-06-55
        let mut catalog = super::BoundedToolCatalog::new(&allowed); // iws-agent exercise the production page accumulator 2026-12-04-06-55
        let mut first_page = Vec::with_capacity(super::MAX_TOOL_DESCRIPTOR_COUNT - 1); // iws-agent fill all but one catalog slot on page one 2026-12-04-06-55
        first_page.push(remote_tool(allowed[0].request_schema.clone())); // iws-agent include the single allowlisted discovery result 2026-12-04-06-55
        for index in 1..super::MAX_TOOL_DESCRIPTOR_COUNT - 1 { // iws-agent add distinct unallowlisted entries up to the supported total 2026-12-04-06-55
            first_page.push(remote_tool_named(&format!("remote-{index}"), json!({"type": "object"}))); // iws-agent provide bounded unique page fixtures 2026-12-04-06-55
        } // iws-agent finish the first-page fixture 2026-12-04-06-55
        let next_cursor = "page-2".to_owned(); // iws-agent request a second page at the exact count boundary 2026-12-04-06-55
        assert_eq!(catalog.add_page(first_page, Some(next_cursor.clone())), Ok(Some(next_cursor))); // iws-agent accept 255 discovered tools and a bounded cursor 2026-12-04-06-55
        assert_eq!(catalog.add_page(vec![remote_tool_named("remote-last", json!({"type": "object"}))], None), Ok(None)); // iws-agent accept the exact 256-tool boundary across pages 2026-12-04-06-55
        assert_eq!(catalog.remote_names.len(), super::MAX_TOOL_DESCRIPTOR_COUNT); // iws-agent verify the complete remote-name set is capped 2026-12-04-06-55
        assert_eq!(catalog.allowed_tools.len(), 1); // iws-agent retain only the configured tool, not unbound remote descriptors 2026-12-04-06-55
        assert_eq!(catalog.add_page(vec![remote_tool_named("remote-overflow", json!({"type": "object"}))], None), Err(McpConnectError::ToolCatalogLimit)); // iws-agent reject one over without growing retained state 2026-12-04-06-55
        assert_eq!(catalog.remote_names.len(), super::MAX_TOOL_DESCRIPTOR_COUNT); // iws-agent prove overflow leaves prior catalog state unchanged 2026-12-04-06-55
    } // iws-agent finish bounded discovered-tool count regression 2026-12-04-06-55

    #[test] // iws-agent preserve duplicate remote-name rejection across page boundaries 2026-12-04-06-55
    fn bounded_discovery_rejects_duplicate_names_across_pages() { // iws-agent ensure a repeated allowlisted name cannot replace an earlier page entry 2026-12-04-06-55
        let allowed = vec![binding()]; // iws-agent retain one configured remote tool 2026-12-04-06-55
        let mut catalog = super::BoundedToolCatalog::new(&allowed); // iws-agent exercise the production page accumulator 2026-12-04-06-55
        let cursor = "next-page".to_owned(); // iws-agent continue discovery to a second page 2026-12-04-06-55
        assert_eq!(catalog.add_page(vec![remote_tool(allowed[0].request_schema.clone())], Some(cursor.clone())), Ok(Some(cursor))); // iws-agent accept the first unique allowlisted Tool 2026-12-04-06-55
        assert_eq!(catalog.add_page(vec![remote_tool(allowed[0].request_schema.clone())], None), Err(McpConnectError::DuplicateRemoteToolName)); // iws-agent reject the repeated name before committing page two 2026-12-04-06-55
        assert_eq!(catalog.remote_names.len(), 1); // iws-agent verify the duplicate page leaves name state unchanged 2026-12-04-06-55
        assert_eq!(catalog.allowed_tools.len(), 1); // iws-agent verify the original binding remains the only retained Tool 2026-12-04-06-55
        assert_eq!(catalog.page_count, 1); // iws-agent verify rejected duplicate pages do not advance pagination 2026-12-04-06-55
    } // iws-agent finish cross-page duplicate rejection regression 2026-12-04-06-55

    #[test] // iws-agent reject an oversized serialized Tool catalog before retention 2026-12-04-06-55
    fn bounded_discovery_rejects_catalog_byte_overflow_without_retaining_page() { // iws-agent cover the aggregate remote definition byte limit 2026-12-04-06-55
        let allowed = vec![binding()]; // iws-agent use the existing bounded local allowlist fixture 2026-12-04-06-55
        let mut catalog = super::BoundedToolCatalog::new(&allowed); // iws-agent exercise the production catalog validator 2026-12-04-06-55
        let description = "x".repeat(super::MAX_TOOL_DISCOVERY_BYTES); // iws-agent exceed the full Tool catalog budget using description bytes 2026-12-04-06-55
        let schema: Map<String, Value> = json!({"type": "object"}).as_object().unwrap().clone(); // iws-agent keep the schema valid and small 2026-12-04-06-55
        let oversized = Tool::new("large-description", description, Arc::new(schema)); // iws-agent provide a local oversized metadata fixture 2026-12-04-06-55
        let allowed_tool = remote_tool(allowed[0].request_schema.clone()); // iws-agent stage a valid item before a later page item fails 2026-12-04-06-55
        assert_eq!(catalog.add_page(vec![allowed_tool, oversized], None), Err(McpConnectError::ToolCatalogLimit)); // iws-agent reject the complete page before committing earlier entries 2026-12-04-06-55
        assert!(catalog.remote_names.is_empty()); // iws-agent verify rejected page names were not retained 2026-12-04-06-55
        assert!(catalog.allowed_tools.is_empty()); // iws-agent verify no rejected Tool reaches binding 2026-12-04-06-55
        assert_eq!(catalog.page_count, 0); // iws-agent verify page state is unchanged after preflight failure 2026-12-04-06-55
    } // iws-agent finish bounded catalog-byte regression 2026-12-04-06-55

    #[test] // iws-agent count cursor JSON escaping inside the aggregate byte budget 2026-12-04-06-55
    fn bounded_discovery_counts_serialized_cursor_bytes_and_rejects_cycles() { // iws-agent cover cursor overflow and repeated-page termination 2026-12-04-06-55
        let allowed = vec![binding()]; // iws-agent initialize a valid allowlist for discovery 2026-12-04-06-55
        let mut oversized_catalog = super::BoundedToolCatalog::new(&allowed); // iws-agent test cursor accounting independently from Tool data 2026-12-04-06-55
        let oversized_cursor = "x".repeat(super::MAX_TOOL_DISCOVERY_BYTES); // iws-agent use a cursor whose JSON quotes exceed the raw byte length 2026-12-04-06-55
        assert_eq!(oversized_catalog.add_page(Vec::new(), Some(oversized_cursor)), Err(McpConnectError::ToolCatalogLimit)); // iws-agent reject escaped cursor size before retaining a page 2026-12-04-06-55
        assert_eq!(oversized_catalog.page_count, 0); // iws-agent preserve state when cursor preflight fails 2026-12-04-06-55
        let mut cyclic_catalog = super::BoundedToolCatalog::new(&allowed); // iws-agent create a separate empty pagination sequence 2026-12-04-06-55
        let cursor = "repeat".to_owned(); // iws-agent provide one opaque deterministic cursor 2026-12-04-06-55
        assert_eq!(cyclic_catalog.add_page(Vec::new(), Some(cursor.clone())), Ok(Some(cursor.clone()))); // iws-agent accept a first empty page with a cursor 2026-12-04-06-55
        assert_eq!(cyclic_catalog.add_page(Vec::new(), Some(cursor)), Err(McpConnectError::PaginationCycle)); // iws-agent stop a repeated cursor before another loop iteration 2026-12-04-06-55
        assert_eq!(cyclic_catalog.page_count, 1); // iws-agent verify the rejected cycle does not commit another page 2026-12-04-06-55
    } // iws-agent finish cursor-bound and cycle regression 2026-12-04-06-55

    #[test] // iws-agent bound empty-page pagination independently of the tool count 2026-12-04-06-55
    fn bounded_discovery_caps_empty_page_chains() { // iws-agent prevent unbounded cursor-only discovery 2026-12-04-06-55
        let allowed = vec![binding()]; // iws-agent initialize a valid local allowlist 2026-12-04-06-55
        let mut catalog = super::BoundedToolCatalog::new(&allowed); // iws-agent exercise page accounting without a server 2026-12-04-06-55
        for index in 0..super::MAX_TOOL_DISCOVERY_PAGES { // iws-agent accept no more than the declared finite page bound 2026-12-04-06-55
            let cursor = format!("page-{index}"); // iws-agent use unique cursors so only the page limit applies 2026-12-04-06-55
            assert_eq!(catalog.add_page(Vec::new(), Some(cursor.clone())), Ok(Some(cursor))); // iws-agent accept each bounded empty page 2026-12-04-06-55
        } // iws-agent finish exactly the supported page count 2026-12-04-06-55
        assert_eq!(catalog.add_page(Vec::new(), None), Err(McpConnectError::ToolCatalogLimit)); // iws-agent reject the first page beyond the configured bound 2026-12-04-06-55
        assert_eq!(catalog.page_count, super::MAX_TOOL_DISCOVERY_PAGES); // iws-agent prove the rejected page did not advance state 2026-12-04-06-55
    } // iws-agent finish empty-page chain bound regression 2026-12-04-06-55

    #[tokio::test] // iws-agent verify RMCP drops oversized stdio frames and resumes at the next line 2026-12-04-06-55
    async fn rmcp_default_stdio_frame_bound_discards_oversized_lines() { // iws-agent pin the dependency frame bound used by TokioChildProcess 2026-12-04-06-55
        let (mut peer, ours) = duplex(64 * 1024); // iws-agent create a bounded in-memory stdio pair 2026-12-04-06-55
        let mut transport = AsyncRwTransport::<RoleClient, _, _>::new(ours, tokio::io::sink()); // iws-agent use the RMCP default line limit 2026-12-04-06-55
        let padding = "x".repeat(DEFAULT_MAX_LINE_LENGTH); // iws-agent construct one valid notification larger than the default frame ceiling 2026-12-04-06-55
        let oversized = format!(r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":1,"reason":"{padding}"}}}}"#); // iws-agent keep the over-limit frame valid JSON-RPC 2026-12-04-06-55
        let valid = br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2,"reason":"ok"}}"#; // iws-agent queue a small valid frame after the oversized one 2026-12-04-06-55
        let writer = tokio::spawn(async move { // iws-agent stream frames through the local bounded transport 2026-12-04-06-55
            peer.write_all(oversized.as_bytes()).await.expect("oversized frame writes"); // iws-agent exercise incremental bounded reading 2026-12-04-06-55
            peer.write_all(b"\n").await.expect("oversized frame delimiter writes"); // iws-agent terminate the rejected frame 2026-12-04-06-55
            peer.write_all(valid).await.expect("valid frame writes"); // iws-agent prove the connection can continue after rejection 2026-12-04-06-55
            peer.write_all(b"\n").await.expect("valid frame delimiter writes"); // iws-agent terminate the accepted frame 2026-12-04-06-55
        }); // iws-agent finish local frame producer 2026-12-04-06-55
        let message = transport.receive().await.expect("valid frame after overflow is received"); // iws-agent ignore the oversized line and decode the following message 2026-12-04-06-55
        writer.await.expect("local frame producer completes"); // iws-agent ensure all test bytes were consumed 2026-12-04-06-55
        let value = serde_json::to_value(message).expect("decoded RMCP message serializes"); // iws-agent inspect the received notification identity 2026-12-04-06-55
        assert_eq!(DEFAULT_MAX_LINE_LENGTH, 16 * 1024 * 1024); // iws-agent assert the pinned RMCP 3.6.0 default is 16 MiB 2026-12-04-06-55
        assert_eq!(value["params"]["requestId"], 2); // iws-agent prove the over-limit request ID 1 was discarded 2026-12-04-06-55
        assert_eq!(value["params"]["reason"], "ok"); // iws-agent prove the following valid frame was delivered intact 2026-12-04-06-55
    } // iws-agent finish RMCP stdio frame-bound regression 2026-12-04-06-55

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
