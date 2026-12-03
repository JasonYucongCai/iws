use std::collections::{BTreeMap, BTreeSet}; // iws-system retain exact Agent effect scopes during policy binding 2026-12-02-16-34
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iws_agent_advanced_tools::{AgentAdvancedTools, CompositeToolProvider};
use iws_agent_core::{
    AgentObject,
    control_loop::{AgentMode, AgentRuntime},
    instruction_pointer::AgentKind,
};
use iws_agent_tools::{
    ToolProvider,
    workspace::{ToolPermissions, ToolSet, WorkspaceTools},
};
use iws_agentic::manifest::AgentManifest;
use iws_ipp::definition::NodeDefinition;
use iws_ipp_runtime::authorization::{ // iws-system bind node-scoped Agent grants to trusted tool contracts 2026-12-02-16-34
    AuthorizationRequest, BranchPath, EffectReservation, GrantDecisionEvidence, // iws-system retain typed grant requests and evidence 2026-12-02-16-34
    GrantLevel, GrantOperation, GrantPolicyGuard, GrantSpec, IncidenceId, PolicyInvocation, ResourcePath, // iws-system build shared run-private grant state 2026-12-02-16-34
}; // iws-system finish scoped Agent grant imports 2026-12-02-16-34
use iws_ipp_runtime::ports::{AuditStore, PolicyFault, PolicyGuard};
use iws_ipp_runtime::records::InvocationContext;
use iws_ipp_runtime::routing::{ChannelBinding, RoutingLimits, RuntimeNode};
use iws_llm::{
    ModelBackend, OpenAiCompatibleBackend, OpenAiCompatibleConfig, providers::ProviderBackend,
};
use iws_settings::{DeploymentSettings, ModelBindingSettings};
use iws_system_utility::secrets::BackendEnvironment;
use iws_utility::secret::{SecretReference, SecretResolver};

use crate::composition::SystemError;

pub fn read_manifest(path: &Path) -> Result<AgentManifest, SystemError> {
    let source = std::fs::read(path).map_err(SystemError::ManifestRead)?;
    let value =
        iws_ipp::validation::parse_json_strict(&source).map_err(SystemError::ManifestDecode)?;
    let manifest: AgentManifest =
        serde_json::from_value(value).map_err(SystemError::ManifestDecode)?;
    manifest
        .validate()
        .map_err(|error| SystemError::InvalidManifest(error.to_string()))?;
    Ok(manifest)
}

const MAX_PROMPT_TEMPLATE_BYTES: u64 = 64 * 1024;
const MAX_COMPLETION_SCHEMA_BYTES: u64 = 1024 * 1024;
const MAX_EVALUATION_POLICY_BYTES: u64 = 64 * 1024;
const JSON_SCHEMA_DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

struct ResolvedAgentManifest {
    manifest: AgentManifest,
    completion_schema: serde_json::Value,
}

#[derive(Clone, Copy)]
enum AgentResourceKind {
    PromptTemplate,
    CompletionSchema,
    EvaluationPolicy,
}

impl AgentResourceKind {
    fn reference_prefix(self) -> &'static str {
        match self {
            Self::PromptTemplate => "deployment://prompts/",
            Self::CompletionSchema => "deployment://schemas/",
            Self::EvaluationPolicy => "deployment://evaluation/",
        }
    }

    fn directory(self) -> &'static str {
        match self {
            Self::PromptTemplate => "prompts",
            Self::CompletionSchema => "schemas",
            Self::EvaluationPolicy => "evaluation",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::PromptTemplate | Self::EvaluationPolicy => "md",
            Self::CompletionSchema => "json",
        }
    }

    fn max_bytes(self) -> u64 {
        match self {
            Self::PromptTemplate => MAX_PROMPT_TEMPLATE_BYTES,
            Self::CompletionSchema => MAX_COMPLETION_SCHEMA_BYTES,
            Self::EvaluationPolicy => MAX_EVALUATION_POLICY_BYTES,
        }
    }
}

pub(crate) fn validate_agent_manifest_resources(
    settings: &DeploymentSettings,
    directory: &Path,
) -> Result<(), SystemError> {
    let paths = if settings.agents.is_empty() {
        vec![resolve(directory, &settings.agent_manifest_path)]
    } else {
        settings
            .agents
            .iter()
            .map(|binding| resolve(directory, &binding.manifest_path))
            .collect()
    };
    for path in paths {
        read_deployment_manifest(&path)?;
    }
    Ok(())
}

fn read_deployment_manifest(path: &Path) -> Result<ResolvedAgentManifest, SystemError> {
    let manifest = read_manifest(path)?;
    let directory = path.parent().ok_or(SystemError::InvalidConfigPath)?;
    let completion_schema = validate_manifest_resources(&manifest, directory)?;
    Ok(ResolvedAgentManifest {
        manifest,
        completion_schema,
    })
}

fn read_bound_agent_manifest(
    path: &Path,
    definition: &NodeDefinition,
) -> Result<AgentManifest, SystemError> {
    let deployment = read_deployment_manifest(path)?;
    let channel_id = deployment.manifest.owner_channel_id.clone();
    let channel = definition
        .channels
        .iter()
        .find(|channel| channel.channel_id == channel_id)
        .ok_or_else(|| SystemError::AgentChannelMissing(channel_id.clone()))?;
    if !completion_schema_assertions_match(
        &deployment.completion_schema,
        &channel.ipp_object.output.template.schema,
    ) {
        return Err(SystemError::AgentCompletionSchemaMismatch {
            channel_id,
            schema_reference: deployment
                .manifest
                .completion_contract
                .result_schema_ref
                .clone(),
        });
    }
    Ok(deployment.manifest)
}

fn validate_manifest_resources(
    manifest: &AgentManifest,
    manifest_directory: &Path,
) -> Result<serde_json::Value, SystemError> {
    let prompt_reference = &manifest.prompt_contract.template_ref;
    let prompt = load_deployment_resource(
        prompt_reference,
        AgentResourceKind::PromptTemplate,
        manifest_directory,
    )?;
    require_nonempty_text_resource(&prompt, prompt_reference)?;

    let schema_reference = &manifest.completion_contract.result_schema_ref;
    let schema_bytes = load_deployment_resource(
        schema_reference,
        AgentResourceKind::CompletionSchema,
        manifest_directory,
    )?;
    let schema = iws_ipp::validation::parse_json_strict(&schema_bytes).map_err(|error| {
        invalid_agent_resource(schema_reference, format!("invalid JSON: {error}"))
    })?;
    reject_external_schema_references(&schema, schema_reference)?;
    jsonschema::validator_for(&schema).map_err(|error| {
        invalid_agent_resource(schema_reference, format!("invalid JSON Schema: {error}"))
    })?;

    let evaluation_reference = &manifest.evaluation_policy.policy_ref;
    let evaluation = load_deployment_resource(
        evaluation_reference,
        AgentResourceKind::EvaluationPolicy,
        manifest_directory,
    )?;
    require_nonempty_text_resource(&evaluation, evaluation_reference)?;
    if manifest.evaluation_policy.non_regression_gate {
        return Err(SystemError::UnsupportedAgentEvaluationGate);
    }
    Ok(schema)
}

fn completion_schema_assertions_match(
    completion_schema: &serde_json::Value,
    ipp_output_schema: &serde_json::Value,
) -> bool {
    let Some(schema) = completion_schema.as_object() else {
        return completion_schema == ipp_output_schema;
    };
    if schema
        .get("$schema")
        .is_some_and(|dialect| dialect.as_str() != Some(JSON_SCHEMA_DRAFT_2020_12))
    {
        return false;
    }

    let mut assertions = completion_schema.clone();
    let Some(schema) = assertions.as_object_mut() else {
        return false;
    };
    schema.remove("$schema");
    schema.remove("title");
    assertions == *ipp_output_schema
}

fn load_deployment_resource(
    reference: &str,
    kind: AgentResourceKind,
    manifest_directory: &Path,
) -> Result<Vec<u8>, SystemError> {
    let identifier = reference
        .strip_prefix(kind.reference_prefix())
        .filter(|identifier| valid_resource_identifier(identifier))
        .ok_or_else(|| SystemError::UnsupportedAgentResourceReference(reference.to_owned()))?;
    let resource_root = manifest_directory.join("resources");
    let canonical_root =
        resource_root
            .canonicalize()
            .map_err(|source| SystemError::AgentResourceRead {
                reference: reference.to_owned(),
                source,
            })?;
    let path = canonical_root
        .join(kind.directory())
        .join(format!("{identifier}.{}", kind.extension()));
    let canonical_path = path
        .canonicalize()
        .map_err(|source| SystemError::AgentResourceRead {
            reference: reference.to_owned(),
            source,
        })?;
    if !canonical_path.starts_with(&canonical_root) {
        return Err(invalid_agent_resource(
            reference,
            "resource path escapes the deployment resource directory",
        ));
    }
    let metadata =
        std::fs::metadata(&canonical_path).map_err(|source| SystemError::AgentResourceRead {
            reference: reference.to_owned(),
            source,
        })?;
    if !metadata.is_file() {
        return Err(invalid_agent_resource(
            reference,
            "resource is not a regular file",
        ));
    }
    let limit = kind.max_bytes();
    if metadata.len() > limit {
        return Err(SystemError::AgentResourceTooLarge {
            reference: reference.to_owned(),
            limit,
        });
    }
    let mut reader = std::fs::File::open(&canonical_path)
        .map_err(|source| SystemError::AgentResourceRead {
            reference: reference.to_owned(),
            source,
        })?
        .take(limit.saturating_add(1));
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|source| SystemError::AgentResourceRead {
            reference: reference.to_owned(),
            source,
        })?;
    if bytes.len() as u64 > limit {
        return Err(SystemError::AgentResourceTooLarge {
            reference: reference.to_owned(),
            limit,
        });
    }
    Ok(bytes)
}

fn valid_resource_identifier(identifier: &str) -> bool {
    !identifier.is_empty()
        && identifier != "."
        && identifier != ".."
        && identifier.bytes().all(|byte| {
            matches!(
                byte,
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.'
            )
        })
}

fn require_nonempty_text_resource(bytes: &[u8], reference: &str) -> Result<(), SystemError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| invalid_agent_resource(reference, format!("invalid UTF-8: {error}")))?;
    if text.trim().is_empty() {
        return Err(invalid_agent_resource(
            reference,
            "resource must not be empty",
        ));
    }
    Ok(())
}

fn reject_external_schema_references(
    schema: &serde_json::Value,
    reference: &str,
) -> Result<(), SystemError> {
    fn visit(value: &serde_json::Value, reference: &str) -> Result<(), SystemError> {
        match value {
            serde_json::Value::Object(properties) => {
                for (key, child) in properties {
                    if matches!(key.as_str(), "$ref" | "$dynamicRef" | "$recursiveRef")
                        && !child.as_str().is_some_and(|target| target.starts_with('#'))
                    {
                        return Err(invalid_agent_resource(
                            reference,
                            "only local JSON Schema references are supported",
                        ));
                    }
                    visit(child, reference)?;
                }
            }
            serde_json::Value::Array(items) => {
                for child in items {
                    visit(child, reference)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    visit(schema, reference)
}

fn invalid_agent_resource(reference: &str, reason: impl Into<String>) -> SystemError {
    SystemError::InvalidAgentResource {
        reference: reference.to_owned(),
        reason: reason.into(),
    }
}

pub async fn construct(
    settings: &DeploymentSettings,
    directory: &Path,
    definition: &NodeDefinition,
    audit: Arc<dyn AuditStore>,
) -> Result<(RuntimeNode, String), SystemError> {
    construct_with_capabilities(settings, directory, definition, audit, None).await
}

pub(crate) async fn construct_with_capabilities(
    settings: &DeploymentSettings,
    directory: &Path,
    definition: &NodeDefinition,
    audit: Arc<dyn AuditStore>,
    capabilities: Option<Arc<crate::capabilities::Capabilities>>,
) -> Result<(RuntimeNode, String), SystemError> {
    construct_node(settings, directory, definition, audit, capabilities, None).await
}

pub(crate) async fn construct_node(
    settings: &DeploymentSettings,
    directory: &Path,
    definition: &NodeDefinition,
    audit: Arc<dyn AuditStore>,
    capabilities: Option<Arc<crate::capabilities::Capabilities>>,
    managed_secrets: Option<Arc<dyn SecretResolver>>,
) -> Result<(RuntimeNode, String), SystemError> {
    let manifests: Vec<_> = if settings.agents.is_empty() {
        vec![(
            read_bound_agent_manifest(
                &resolve(directory, &settings.agent_manifest_path),
                definition,
            )?,
            None,
        )]
    } else {
        settings
            .agents
            .iter()
            .map(|binding| {
                Ok((
                    read_bound_agent_manifest(
                        &resolve(directory, &binding.manifest_path),
                        definition,
                    )?,
                    Some(binding),
                ))
            })
            .collect::<Result<_, SystemError>>()?
    };
    let env_path = settings
        .env_file
        .as_ref()
        .map(|path| resolve(directory, path));
    let environment = Arc::new(BackendEnvironment::load(env_path.as_deref())?);
    let node_scope = ResourcePath::new(["channel", definition.node_id.as_str()]) // iws-system scope run grants to the bound Agent node 2026-12-02-16-34
        .map_err(|error| SystemError::AgentBinding(error.to_string()))?; // iws-system fail construction on invalid grant scope 2026-12-02-16-34
    let grant_spec = GrantSpec::new( // iws-system allow only the existing invocation operation 2026-12-02-16-34
        GrantLevel::Execute, // iws-system require execute-level authority for Agent work 2026-12-02-16-34
        [GrantOperation::Invoke], // iws-system do not grant delegation, graph changes, or recall 2026-12-02-16-34
        [node_scope], // iws-system leave per-channel and tool scope to receiver-local checks 2026-12-02-16-34
        BranchPath::root(), // iws-system bind standard Agent effects to the admitted root branch 2026-12-02-16-34
        None, // iws-system preserve the deployment's existing expiry policy 2026-12-02-16-34
        None, // iws-system retain existing Agent turn/action budgets as the effect bound 2026-12-02-16-34
    ) // iws-system finish standard Agent grant declaration 2026-12-02-16-34
    .map_err(|error| SystemError::AgentBinding(error.to_string()))?; // iws-system surface invalid grant configuration 2026-12-02-16-34
    let grant_policy = Arc::new( // iws-system share per-incidence grant state across Agent channels 2026-12-02-16-34
        GrantPolicyGuard::new(grant_spec.clone(), grant_spec) // iws-system use the node scope as both root and local ceiling 2026-12-02-16-34
            .map_err(|error| SystemError::AgentBinding(error.to_string()))?, // iws-system fail closed if grant ceilings conflict 2026-12-02-16-34
    ); // iws-system finish shared Agent grant manager 2026-12-02-16-34
    let mut bindings = BTreeMap::new();
    let entry = settings
        .entry_channel
        .clone()
        .unwrap_or_else(|| manifests[0].0.owner_channel_id.clone());
    for (mut manifest, binding) in manifests {
        let channel_id = manifest.owner_channel_id.clone();
        let channel = definition
            .channels
            .iter()
            .find(|channel| channel.channel_id == channel_id)
            .ok_or_else(|| SystemError::AgentChannelMissing(channel_id.clone()))?;
        let max_cost = manifest
            .execution_budget
            .max_cost_per_call_usd
            .unwrap_or(channel.ipp_executor.policy.max_cost_per_call_usd)
            .min(channel.ipp_executor.policy.max_cost_per_call_usd);
        let (model, backend) = bind_model(
            &settings.model,
            environment.clone(),
            max_cost,
            settings.limits.max_request_bytes,
            managed_secrets.clone(),
        )
        .await?;
        let backend = if matches!(&settings.model, ModelBindingSettings::Deterministic) { // iws-system route the offline Agent model through the buffered LLM Object 2026-12-03-08-50
            iws_llm::ipp_node::bind_buffered_agent_backend( // iws-system construct a trusted LLM service continuation for this Agent channel 2026-12-03-08-50
                backend, // iws-system retain the existing deterministic backend binding 2026-12-03-08-50
                model.clone(), // iws-system pin the same model identity at both boundaries 2026-12-03-08-50
                definition.node_id.clone(), // iws-system bind ServiceCaller to the admitted Agent node 2026-12-03-08-50
                channel_id.clone(), // iws-system bind ServiceCaller to the admitted Agent channel 2026-12-03-08-50
                audit.clone(), // iws-system append LLM service events to the existing audit store 2026-12-03-08-50
                Duration::from_millis(settings.limits.default_timeout_ms), // iws-system bound the nested LLM Executor wait 2026-12-03-08-50
            ) // iws-system finish the buffered IPP model binding 2026-12-03-08-50
            .map_err(|error| SystemError::AgentBinding(error.to_string()))? // iws-system report unsupported or invalid LLM binding explicitly 2026-12-03-08-50
        } else { // iws-system preserve established provider bindings until native continuation is versioned 2026-12-03-08-50
            backend // iws-system leave provider-backed Agent paths unchanged 2026-12-03-08-50
        }; // iws-system finish deterministic-profile routing selection 2026-12-03-08-50
        let mut tool_effect_resources = BTreeSet::new(); // iws-system bind only this channel's advertised tool scopes 2026-12-02-16-34
        let runtime = if let Some(binding) = binding {
            let kind: AgentKind = serde_json::from_value(serde_json::json!(binding.kind))
                .map_err(|_| SystemError::AgentBinding("unknown agent family".to_owned()))?;
            let mode: AgentMode = serde_json::from_value(serde_json::json!(binding.mode))
                .map_err(|_| SystemError::AgentBinding("unknown agent mode".to_owned()))?;
            let tool_workspace = resolve(directory, &binding.workspace_root);
            let instruction_workspace = crate::composition::find_workspace_root(directory)
                .or_else(|| {
                    tool_workspace
                        .canonicalize()
                        .ok()
                        .and_then(|path| crate::composition::find_workspace_root(&path))
                })
                .unwrap_or_else(|| tool_workspace.clone());
            let instructions = kind
                .load_instructions(&instruction_workspace)
                .map_err(|error| {
                    SystemError::AgentBinding(format!(
                        "could not load {}: {error}",
                        kind.instruction_path(&instruction_workspace).display()
                    ))
                })?;
            let permissions = ToolPermissions {
                allow_write: binding.allow_write,
                allow_shell: binding.allow_shell,
            };
            let basic_tools = Arc::new(
                WorkspaceTools::open(tool_set(kind), tool_workspace, permissions)
                    .map_err(|error| SystemError::AgentBinding(error.to_string()))?,
            );
            let basic_tools = Arc::new(iws_agent_tools::ipp_node::BasicToolNode::bind_for(
                basic_tools, audit.clone(), Some(iws_ipp_runtime::routing::ServiceCaller::new(
                    definition.node_id.clone(), channel_id.clone(),
                )),
            )?);
            let advanced_tools = Arc::new(AgentAdvancedTools::open(tool_set(kind), permissions));
            let tools = CompositeToolProvider::new(basic_tools, advanced_tools)
                .map_err(|error| SystemError::AgentBinding(error.to_string()))?;
            let tools: Arc<dyn ToolProvider> = Arc::new(tools);
            let tools = match &capabilities {
                Some(state) => Arc::new(crate::capabilities::CapabilityTools::attach(
                    tools,
                    state.clone(),
                    &mut manifest,
                ).with_caller(iws_ipp_runtime::routing::ServiceCaller::new(definition.node_id.clone(), channel_id.clone()))),
                None => tools,
            };
            for descriptor in tools.descriptors().iter() { // iws-system derive effect scopes from the bound provider catalog 2026-12-02-16-34
                tool_effect_resources.insert(agent_tool_effect_resource( // iws-system pin the exact Agent tool contract before dispatch 2026-12-02-16-34
                    &definition.node_id, // iws-system use the validated node binding 2026-12-02-16-34
                    &channel_id, // iws-system isolate tool effects to their Agent channel 2026-12-02-16-34
                    &descriptor.tool_id, // iws-system use the selected provider tool identity 2026-12-02-16-34
                    &descriptor.version, // iws-system pin the selected descriptor version 2026-12-02-16-34
                    mode.as_str(), // iws-system match Agent's canonical trusted mode label 2026-12-02-16-34
                    &descriptor.authority_scope, // iws-system retain the descriptor's declared data/effect scope 2026-12-02-16-34
                )?); // iws-system reject scopes the grant model cannot represent 2026-12-02-16-34
            } // iws-system finish binding this channel's tool effect set 2026-12-02-16-34
            Some(
                AgentRuntime::new(kind, mode, tools)
                    .with_audit_store(audit.clone())
                    .with_instructions(instructions),
            )
        } else {
            None
        };
        let mut agent = AgentObject::new(manifest, model, backend)
            .map_err(|error| SystemError::AgentBinding(error.to_string()))?;
        if let Some(runtime) = runtime {
            agent = agent
                .with_runtime(runtime)
                .map_err(|error| SystemError::AgentBinding(error.to_string()))?;
        }
        if bindings
            .insert(
                channel_id.clone(),
                ChannelBinding {
                    object: Arc::new(agent),
                    policy: Arc::new(LocalPolicy { // iws-system compose legacy channel authorization with scoped grants 2026-12-02-16-34
                        channel_grant: iws_settings::authority_management::Grant::channel( // iws-system preserve the existing invocation permission 2026-12-02-16-34
                            definition.node_id.clone(), // iws-system bind authorization to this node 2026-12-02-16-34
                            channel_id.clone(), // iws-system bind authorization to this channel 2026-12-02-16-34
                        ), // iws-system finish channel grant binding 2026-12-02-16-34
                        grant_policy: Arc::clone(&grant_policy), // iws-system reuse run-private grants across channel continuations 2026-12-02-16-34
                        tool_effect_resources, // iws-system constrain effects to exact descriptors for this channel 2026-12-02-16-34
                    }), // iws-system finish Agent policy adapter binding 2026-12-02-16-34
                },
            )
            .is_some()
        {
            return Err(SystemError::AgentBinding(
                "duplicate channel binding".to_owned(),
            ));
        }
    }
    let node = RuntimeNode::build(
        definition,
        bindings,
        audit,
        RoutingLimits {
            max_pending: settings.limits.max_pending_requests,
            timeout: Duration::from_millis(settings.limits.default_timeout_ms),
        },
    )?;
    if node.executor(&entry).is_none() {
        return Err(SystemError::AgentChannelMissing(entry));
    }
    Ok((node, entry))
}

fn agent_tool_effect_resource( // iws-system align standard grants with the Agent effect request shape 2026-12-02-16-34
    node_id: &str, // iws-system bind the node from trusted System construction 2026-12-02-16-34
    channel_id: &str, // iws-system bind the selected Agent channel 2026-12-02-16-34
    tool_id: &str, // iws-system bind the provider's manifested tool ID 2026-12-02-16-34
    descriptor_version: &str, // iws-system bind the provider contract version 2026-12-02-16-34
    mode: &str, // iws-system bind the canonical Agent execution mode 2026-12-02-16-34
    authority_scope: &str, // iws-system bind the declared resource scope 2026-12-02-16-34
) -> Result<ResourcePath, SystemError> { // iws-system reject malformed grant resource construction 2026-12-02-16-34
    ResourcePath::new([ // iws-system preserve the Executor's structured effect path 2026-12-02-16-34
        "channel", // iws-system identify the Agent channel resource root 2026-12-02-16-34
        node_id, // iws-system bind the current node identity 2026-12-02-16-34
        channel_id, // iws-system bind the current channel identity 2026-12-02-16-34
        "tool", // iws-system separate tool effects from Object invocation 2026-12-02-16-34
        tool_id, // iws-system bind one exact provider tool 2026-12-02-16-34
        "descriptor", // iws-system identify the tool contract dimension 2026-12-02-16-34
        descriptor_version, // iws-system pin the descriptor version 2026-12-02-16-34
        "mode", // iws-system identify the trusted Agent mode dimension 2026-12-02-16-34
        mode, // iws-system preserve the canonical mode value 2026-12-02-16-34
        "scope", // iws-system identify the declared authority dimension 2026-12-02-16-34
        authority_scope, // iws-system preserve the descriptor's exact authority scope 2026-12-02-16-34
    ]) // iws-system finish the structured effect resource 2026-12-02-16-34
    .map_err(|error| SystemError::AgentBinding(error.to_string())) // iws-system expose malformed profile scope as a binding error 2026-12-02-16-34
} // iws-system finish Agent tool scope construction 2026-12-02-16-34

async fn bind_model(
    settings: &ModelBindingSettings,
    environment: Arc<BackendEnvironment>,
    max_cost: f64,
    max_request_bytes: usize,
    managed_secrets: Option<Arc<dyn SecretResolver>>,
) -> Result<(String, Arc<dyn ModelBackend>), SystemError> {
    let managed = managed_secrets.is_some();
    let secrets = managed_secrets.unwrap_or_else(|| environment.clone());
    match settings {
        ModelBindingSettings::Deterministic => Ok((
            "offline".to_owned(),
            Arc::new(iws_llm::DeterministicBackend::echo_user(
                "Offline response: ",
            )),
        )),
        ModelBindingSettings::Provider(binding) => {
            let configuration = |key| (!managed).then(|| environment.configuration(key)).flatten();
            let provider = match configuration("IWS_LLM_PROVIDER") {
                Some(provider) => serde_json::from_value(serde_json::json!(provider))
                    .map_err(|_| SystemError::AgentBinding("unknown model provider".to_owned()))?,
                None => binding.provider,
            };
            let model = configuration("IWS_LLM_MODEL").unwrap_or_else(|| binding.model_id.clone());
            let endpoint = configuration("IWS_LLM_ENDPOINT")
                .or_else(|| binding.endpoint.clone())
                .or_else(|| provider.default_endpoint().map(str::to_owned))
                .ok_or_else(|| {
                    SystemError::AgentBinding("custom provider requires an endpoint".to_owned())
                })?;
            let reference = binding.credential_ref.clone().unwrap_or(
                SecretReference::parse(format!("secret://env/{}", provider.credential_variable()))
                    .map_err(SystemError::InvalidSecretReference)?,
            );
            if !managed {
                secrets
                    .resolve(&reference)
                    .await
                    .map_err(|_| SystemError::ProviderSecretUnavailable)?;
            }
            let max_input_bytes = binding.max_input_bytes.min(max_request_bytes);
            let (max_input_bytes, max_output_tokens) = if managed {
                if binding.pricing_known {
                    iws_llm::providers::budgeted_local_limits(
                        max_input_bytes,
                        binding.max_output_tokens,
                        binding.input_cost_per_1k_tokens_usd,
                        binding.output_cost_per_1k_tokens_usd,
                        max_cost,
                    )
                    .map_err(SystemError::ProviderBinding)?
                } else {
                    (max_input_bytes, binding.max_output_tokens)
                }
            } else {
                (max_input_bytes, binding.max_output_tokens)
            };
            let backend = ProviderBackend::new(
                provider,
                OpenAiCompatibleConfig {
                    backend_id: format!("{provider:?}"),
                    endpoint,
                    api_type: binding.api_type,
                    model_id: model.clone(),
                    credential_ref: reference,
                    timeout_ms: binding.timeout_ms,
                    max_request_bytes: max_input_bytes,
                    max_response_bytes: binding.max_response_bytes,
                    max_output_tokens,
                    tool_calling: binding.tool_calling,
                    max_cost_per_call_usd: max_cost,
                    input_cost_per_1k_tokens_usd: binding.input_cost_per_1k_tokens_usd,
                    output_cost_per_1k_tokens_usd: binding.output_cost_per_1k_tokens_usd,
                    pricing_known: binding.pricing_known,
                    pricing_ref: binding.pricing_ref.clone(),
                    reasoning_effort_format: binding.reasoning_effort_format,
                    supported_reasoning_effort: binding.supports_reasoning_effort.clone(),
                    structured_output: binding.structured_output,
                },
                secrets,
            )
            .map_err(SystemError::ProviderBinding)?;
            Ok((model, Arc::new(backend)))
        }
        ModelBindingSettings::OpenAiCompatible {
            endpoint,
            model_id,
            credential_ref,
            timeout_ms,
            max_response_bytes,
            max_input_bytes,
            max_output_tokens,
            input_cost_per_1k_tokens_usd,
            output_cost_per_1k_tokens_usd,
            pricing_ref,
            structured_output,
        } => {
            secrets
                .resolve(credential_ref)
                .await
                .map_err(|_| SystemError::ProviderSecretUnavailable)?;
            let backend = OpenAiCompatibleBackend::new(
                OpenAiCompatibleConfig {
                    backend_id: format!("openai-compatible:{model_id}"),
                    endpoint: endpoint.clone(),
                    api_type: iws_llm::providers::ApiType::ChatCompletions,
                    model_id: model_id.clone(),
                    credential_ref: credential_ref.clone(),
                    timeout_ms: *timeout_ms,
                    max_request_bytes: (*max_input_bytes).min(max_request_bytes),
                    max_response_bytes: *max_response_bytes,
                    max_output_tokens: *max_output_tokens,
                    tool_calling: true,
                    max_cost_per_call_usd: max_cost,
                    input_cost_per_1k_tokens_usd: *input_cost_per_1k_tokens_usd,
                    output_cost_per_1k_tokens_usd: *output_cost_per_1k_tokens_usd,
                    pricing_known: true,
                    pricing_ref: pricing_ref.clone(),
                    reasoning_effort_format: None,
                    supported_reasoning_effort: Vec::new(),
                    structured_output: *structured_output,
                },
                secrets,
            )
            .map_err(SystemError::ProviderBinding)?;
            Ok((model_id.clone(), Arc::new(backend)))
        }
    }
}

struct LocalPolicy { // iws-system adapt existing channel grants to run-scoped Agent effects 2026-12-02-16-34
    channel_grant: iws_settings::authority_management::Grant, // iws-system preserve existing per-channel invocation authority 2026-12-02-16-34
    grant_policy: Arc<GrantPolicyGuard>, // iws-system hold the shared run-private grant manager 2026-12-02-16-34
    tool_effect_resources: BTreeSet<ResourcePath>, // iws-system enforce exact channel tool descriptor scopes 2026-12-02-16-34
} // iws-system finish standard Agent policy adapter fields 2026-12-02-16-34
#[async_trait::async_trait]
impl PolicyGuard for LocalPolicy {
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> {
        if self.channel_grant.allows( // iws-system retain the existing invocation authorization check 2026-12-02-16-34
            iws_settings::authority_management::Operation::Invoke, // iws-system require explicit channel invocation authority 2026-12-02-16-34
            &context.node_id, // iws-system check the Executor-bound node identity 2026-12-02-16-34
            &context.channel_id, // iws-system check the Executor-bound channel identity 2026-12-02-16-34
            &[], // iws-system keep the existing root branch scope 2026-12-02-16-34
            std::time::Instant::now(), // iws-system evaluate grant expiry at use 2026-12-02-16-34
        ) { // iws-system complete local channel authorization 2026-12-02-16-34
            Ok(())
        } else {
            Err(PolicyFault::Denied)
        }
    }

    async fn admit_root( // iws-system admit a grant only after the current channel is allowed 2026-12-02-16-34
        &self, // iws-system retain the policy adapter 2026-12-02-16-34
        incidence: IncidenceId, // iws-system use only the Executor-assigned flow identity 2026-12-02-16-34
        context: &InvocationContext, // iws-system validate the admitted channel before root binding 2026-12-02-16-34
    ) -> Result<(), PolicyFault> { // iws-system preserve typed root-admission failures 2026-12-02-16-34
        self.authorize(context).await?; // iws-system preserve existing channel permission semantics 2026-12-02-16-34
        self.grant_policy.admit_root(incidence, context).await // iws-system bind the trusted root to the shared grant manager 2026-12-02-16-34
    } // iws-system finish Agent root grant admission 2026-12-02-16-34

    fn pin_incidence( // iws-system retain grant state while a detached route is active 2026-12-02-16-34
        &self, // iws-system retain the policy adapter 2026-12-02-16-34
        incidence: IncidenceId, // iws-system use the trusted incidence number 2026-12-02-16-34
    ) -> Result<Option<iws_ipp_runtime::authorization::IncidencePin>, PolicyFault> { // iws-system preserve optional route pins for compatible policies 2026-12-02-16-34
        self.grant_policy.pin_incidence(incidence) // iws-system delegate route lifetime to the grant manager 2026-12-02-16-34
    } // iws-system finish Agent grant route pinning 2026-12-02-16-34

    fn finish_incidence(&self, incidence: IncidenceId) { // iws-system release the run grant after root settlement 2026-12-02-16-34
        self.grant_policy.finish_incidence(incidence); // iws-system keep cleanup in the existing grant manager 2026-12-02-16-34
    } // iws-system finish Agent root grant cleanup 2026-12-02-16-34

    async fn authorize_request( // iws-system compose channel checks with scoped grant evidence 2026-12-02-16-34
        &self, // iws-system retain the policy adapter 2026-12-02-16-34
        invocation: &PolicyInvocation<'_>, // iws-system accept only trusted Executor invocation metadata 2026-12-02-16-34
    ) -> Result<Option<GrantDecisionEvidence>, PolicyFault> { // iws-system preserve optional policy evidence 2026-12-02-16-34
        self.authorize(invocation.context).await?; // iws-system retain legacy channel authorization first 2026-12-02-16-34
        self.grant_policy.authorize_request(invocation).await // iws-system authorize the request against the admitted run grant 2026-12-02-16-34
    } // iws-system finish Agent scoped invocation authorization 2026-12-02-16-34

    fn reserve_agent_tool_effect( // iws-system reserve effects only for this channel's exact contracts 2026-12-02-16-34
        &self, // iws-system retain the policy adapter 2026-12-02-16-34
        incidence: IncidenceId, // iws-system use the trusted Executor incidence 2026-12-02-16-34
        request: AuthorizationRequest, // iws-system check the Agent's exact structured request 2026-12-02-16-34
        cost: u64, // iws-system preserve the runtime's effect-unit accounting 2026-12-02-16-34
    ) -> Result<Option<EffectReservation>, PolicyFault> { // iws-system return only a valid scoped reservation 2026-12-02-16-34
        if !self.tool_effect_resources.contains(&request.resource) { // iws-system reject descriptor, mode, or scope drift before reservation 2026-12-02-16-34
            return Err(PolicyFault::Denied); // iws-system fail closed without consuming grant state 2026-12-02-16-34
        } // iws-system finish exact tool-scope validation 2026-12-02-16-34
        self.grant_policy // iws-system preserve root grant checks and active-effect leases 2026-12-02-16-34
            .reserve_agent_tool_effect(incidence, request, cost) // iws-system reserve against the admitted incidence 2026-12-02-16-34
    } // iws-system finish scoped Agent tool-effect reservation 2026-12-02-16-34
}

pub fn model_labels(
    settings: &DeploymentSettings,
    directory: &Path,
) -> Result<(String, String), SystemError> {
    match &settings.model {
        ModelBindingSettings::Deterministic => {
            Ok(("deterministic".to_owned(), "offline".to_owned()))
        }
        ModelBindingSettings::OpenAiCompatible { model_id, .. } => {
            Ok(("openai-compatible".to_owned(), model_id.clone()))
        }
        ModelBindingSettings::Provider(binding) => {
            let path = settings
                .env_file
                .as_ref()
                .map(|path| resolve(directory, path));
            let environment = BackendEnvironment::load(path.as_deref())?;
            Ok((
                environment
                    .configuration("IWS_LLM_PROVIDER")
                    .unwrap_or_else(|| format!("{:?}", binding.provider).to_lowercase()),
                environment
                    .configuration("IWS_LLM_MODEL")
                    .unwrap_or_else(|| binding.model_id.clone()),
            ))
        }
    }
}

pub(crate) fn tool_set(kind: AgentKind) -> ToolSet {
    match kind {
        AgentKind::Claude => ToolSet::Claude,
        AgentKind::Codex => ToolSet::Codex,
        AgentKind::Copilot => ToolSet::Copilot,
        AgentKind::Grok => ToolSet::Grok,
    }
}
fn resolve(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_owned()
    } else {
        base.join(path)
    }
}

fn relative_path(from: &Path, to: &Path) -> Option<PathBuf> {
    let from_components = from.components().collect::<Vec<_>>();
    let to_components = to.components().collect::<Vec<_>>();
    let common = from_components
        .iter()
        .zip(&to_components)
        .take_while(|(from, to)| from == to)
        .count();
    if common == 0 {
        return None;
    }
    let mut relative = PathBuf::new();
    for _ in common..from_components.len() {
        relative.push("..");
    }
    for component in &to_components[common..] {
        match component {
            std::path::Component::Normal(part) => relative.push(part),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    Some(relative)
}

/// Generated turns must be able to spend the operator-facing tool-call budget //DeepSeek-V4-flash
/// (`guardrails.max_tool_calls`, default 50, maximum 128) without a smaller //DeepSeek-V4-flash
/// manifest or routing ceiling cutting the turn short first. Previously a //DeepSeek-V4-flash
/// 16-round / 131,072-token manifest stopped long turns with `AGENT_TOKEN_BUDGET` //DeepSeek-V4-flash
/// around fifteen tool calls even though the guardrail allowed fifty. //DeepSeek-V4-flash
/// //DeepSeek-V4-flash
/// The control loop charges every round's reported input usage, and each round //DeepSeek-V4-flash
/// re-sends the whole conversation, so a long turn legitimately spends far more //DeepSeek-V4-flash
/// than one prompt. The pre-flight check also counts UTF-8 bytes as an upper //DeepSeek-V4-flash
/// bound on tokens, which is conservative. One round per permitted tool call //DeepSeek-V4-flash
/// plus a final round covers the guardrail maximum; the cumulative token budget //DeepSeek-V4-flash
/// still remains a finite bound that can stop a turn with very large results. //DeepSeek-V4-flash
const GENERATED_AGENT_MAX_STEPS: u32 = 129; //DeepSeek-V4-flash
const GENERATED_AGENT_MAX_TOKENS: u64 = 8_000_000; //DeepSeek-V4-flash
const GENERATED_TURN_TIMEOUT_MS: u64 = 1_800_000; //DeepSeek-V4-flash

pub fn initialize_profiles(directory: &Path, workspace: &Path) -> Result<(), SystemError> {
    use iws_agentic::manifest::{ReplayPolicy, ToolContract};
    let workspace = workspace.canonicalize().map_err(SystemError::ConfigPath)?;
    crate::composition::ensure_module_runtime_directories(&workspace)?;
    std::fs::create_dir_all(directory).map_err(SystemError::ConfigRead)?;
    let directory = directory.canonicalize().map_err(SystemError::ConfigPath)?;
    ensure_default_agent_resources(&directory)?;
    let workspace_relative =
        relative_path(&directory, &workspace).unwrap_or_else(|| workspace.clone());
    let system_data = workspace.join("IWS_System/runtime/data");
    let system_data_relative =
        relative_path(&directory, &system_data).unwrap_or_else(|| system_data.clone());
    let mut definition: NodeDefinition =
        serde_json::from_str(iws_agent_core::instruction_pointer::IPP_NODE_DECLARATION)
            .map_err(SystemError::ManifestDecode)?;
    definition.node_id = "iws-agents".to_owned();
    let template_channel = definition.channels[0].clone();
    definition.channels.clear();
    definition.internal_topology = None;
    for kind in AgentKind::ALL {
        let mut manifest: AgentManifest =
            serde_json::from_str(include_str!("../../../examples/agent.offline.json"))
                .map_err(SystemError::ManifestDecode)?;
        manifest.agent_id = format!("iws-{}", kind.id());
        manifest.owner_channel_id = kind.id().to_owned();
        manifest.role = format!("Act as the {} agent.", kind.id());
        manifest.workflow_id = format!("{}-guarded-tool-loop", kind.id());
        manifest
            .prompt_contract
            .untrusted_inputs
            .push(iws_agentic::manifest::UntrustedInputKind::ToolResults);
        manifest.execution_budget.max_steps = GENERATED_AGENT_MAX_STEPS; //DeepSeek-V4-flash
        manifest.execution_budget.max_tokens = Some(GENERATED_AGENT_MAX_TOKENS); //DeepSeek-V4-flash
        manifest.execution_budget.timeout_ms = GENERATED_TURN_TIMEOUT_MS; //DeepSeek-V4-flash
        manifest.execution_budget.max_cost_per_call_usd = Some(0.10);
        let permissions = ToolPermissions::default();
        let basic_tools = Arc::new(
            WorkspaceTools::open(tool_set(kind), &workspace, permissions)
                .map_err(|error| SystemError::AgentBinding(error.to_string()))?,
        );
        let advanced_tools = Arc::new(AgentAdvancedTools::open(tool_set(kind), permissions));
        let tools = CompositeToolProvider::new(basic_tools, advanced_tools)
            .map_err(|error| SystemError::AgentBinding(error.to_string()))?;
        manifest.tool_contracts = tools
            .descriptors()
            .iter()
            .map(|descriptor| ToolContract {
                tool_id: descriptor.tool_id.clone(),
                version: descriptor.version.clone(),
                request_schema_ref: format!("rust-tool://{}/input", descriptor.tool_id),
                result_schema_ref: format!("rust-tool://{}/output", descriptor.tool_id),
                authority_scope: descriptor.authority_scope.clone(),
                replay_policy: match descriptor.replay_policy {
                    iws_agent_tools::ReplayPolicy::Idempotent => ReplayPolicy::Idempotent,
                    iws_agent_tools::ReplayPolicy::NonIdempotent => ReplayPolicy::NonIdempotent,
                    iws_agent_tools::ReplayPolicy::Unknown => ReplayPolicy::Unknown,
                },
            })
            .collect();
        let mut channel = template_channel.clone();
        channel.channel_id = kind.id().to_owned();
        channel.ipp_executor.policy.max_latency_ms = GENERATED_TURN_TIMEOUT_MS; //DeepSeek-V4-flash
        channel.ipp_executor.policy.max_cost_per_call_usd = 0.10;
        definition.channels.push(channel);
        write_new(
            &directory.join(format!("agent.{}.json", kind.id())),
            &serde_json::to_vec_pretty(&manifest)
                .map_err(|_| SystemError::AgentBinding("cannot encode manifest".to_owned()))?,
        )?;
    }
    if let Some(engineering) = &mut definition.system_engineering {
        for selection in &mut engineering.supplements {
            selection.channel_ids = AgentKind::ALL
                .into_iter()
                .map(|kind| kind.id().to_owned())
                .collect();
            selection.path = workspace_relative
                .join("IWS_Kernel/IPP_specification/IPP_specification_history/Agentic_System_Supplement_v0.01.md")
                .to_string_lossy()
                .replace('\\', "/");
        }
    }
    iws_ipp::validation::validate_json(&serde_json::to_vec(&definition).unwrap())
        .map_err(SystemError::InvalidIpp)?;
    write_new(
        &directory.join("ipp.agents.json"),
        &serde_json::to_vec_pretty(&definition).unwrap(),
    )?;
    let agents: Vec<_> = AgentKind::ALL
        .into_iter()
        .map(|kind| iws_settings::AgentBindingSettings {
            kind: kind.id().to_owned(),
            mode: "agent".to_owned(),
            manifest_path: PathBuf::from(format!("agent.{}.json", kind.id())),
            workspace_root: workspace_relative.clone(),
            allow_write: false,
            allow_shell: false,
        })
        .collect();
    let base: DeploymentSettings =
        toml::from_str(include_str!("../../../examples/deployment.offline.toml"))
            .map_err(|_| SystemError::AgentBinding("profile template is invalid".to_owned()))?;
    let mut settings = base;
    settings.profile_id = "local-offline".to_owned();
    settings.ipp_definition_path = PathBuf::from("ipp.agents.json");
    settings.agent_manifest_path = PathBuf::from("agent.copilot.json");
    settings.entry_channel = Some("copilot".to_owned());
    settings.env_file = None;
    settings.data_directory = system_data_relative;
    settings.limits.default_timeout_ms = GENERATED_TURN_TIMEOUT_MS; //DeepSeek-V4-flash
    settings.agents = agents;
    settings.model = ModelBindingSettings::Deterministic;
    settings
        .validate()
        .map_err(|error| SystemError::AgentBinding(error.to_string()))?;
    write_new(
        &directory.join("deployment.offline.toml"),
        toml::to_string_pretty(&settings)
            .map_err(|_| SystemError::AgentBinding("cannot encode profile".to_owned()))?
            .as_bytes(),
    )?;
    Ok(())
}

fn ensure_default_agent_resources(directory: &Path) -> Result<(), SystemError> {
    const DEFAULT_RESOURCES: [(&str, &[u8]); 4] = [
        (
            "resources/prompts/offline-assistant.md",
            include_bytes!("../../runtime/profiles/resources/prompts/offline-assistant.md"),
        ),
        (
            "resources/schemas/chat-response-v1.json",
            include_bytes!("../../runtime/profiles/resources/schemas/chat-response-v1.json"),
        ),
        (
            "resources/schemas/chat-response-v2.json",
            include_bytes!("../../runtime/profiles/resources/schemas/chat-response-v2.json"),
        ),
        (
            "resources/evaluation/offline-fixture.md",
            include_bytes!("../../runtime/profiles/resources/evaluation/offline-fixture.md"),
        ),
    ];
    for (relative, bytes) in DEFAULT_RESOURCES {
        let path = directory.join(relative);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(SystemError::ConfigRead)?;
        }
        write_new(&path, bytes)?;
    }
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), SystemError> {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(SystemError::ConfigRead)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_fixture_with_tool() -> String {
        include_str!("../../../examples/agent.offline.json").replacen(
            "\"tool_contracts\": [],",
            r#""tool_contracts": [{
                "tool_id": "read",
                "version": "1",
                "request_schema_ref": "tool://read/input",
                "result_schema_ref": "tool://read/output",
                "authority_scope": "read-only",
                "replay_policy": "idempotent"
            }],"#,
            1,
        )
    }

    #[tokio::test] // iws-system verify standard composition's Agent effect boundary 2026-12-02-16-34
    async fn standard_agent_policy_requires_the_exact_bound_tool_scope() { // iws-system reject descriptor drift before grant reservation 2026-12-02-16-34
        let node_id = "iws-agents"; // iws-system bind a deterministic test node 2026-12-02-16-34
        let channel_id = "copilot"; // iws-system bind one Agent channel 2026-12-02-16-34
        let node_scope = ResourcePath::new(["channel", node_id]).unwrap(); // iws-system scope the shared grant to this node 2026-12-02-16-34
        let spec = GrantSpec::new( // iws-system build the same trusted ceiling used by standard composition 2026-12-02-16-34
            GrantLevel::Execute, // iws-system require execute-level authority 2026-12-02-16-34
            [GrantOperation::Invoke], // iws-system grant no management or delegation operation 2026-12-02-16-34
            [node_scope], // iws-system scope requests beneath this Agent node 2026-12-02-16-34
            BranchPath::root(), // iws-system constrain the test to the admitted root branch 2026-12-02-16-34
            None, // iws-system use the standard unexpired deployment grant 2026-12-02-16-34
            None, // iws-system leave call limits to the existing Agent turn controls 2026-12-02-16-34
        ) // iws-system finish test grant declaration 2026-12-02-16-34
        .unwrap(); // iws-system require a valid test grant 2026-12-02-16-34
        let grant_policy = Arc::new(GrantPolicyGuard::new(spec.clone(), spec).unwrap()); // iws-system create the production grant manager 2026-12-02-16-34
        let allowed_resource = agent_tool_effect_resource( // iws-system construct one exact tool contract scope 2026-12-02-16-34
            node_id, // iws-system bind the trusted node identity 2026-12-02-16-34
            channel_id, // iws-system bind the trusted channel identity 2026-12-02-16-34
            "read", // iws-system bind the declared tool ID 2026-12-02-16-34
            "1", // iws-system bind the declared descriptor version 2026-12-02-16-34
            "agent", // iws-system bind the trusted Agent mode 2026-12-02-16-34
            "read-only", // iws-system bind the declared authority scope 2026-12-02-16-34
        ) // iws-system finish exact tool scope construction 2026-12-02-16-34
        .unwrap(); // iws-system require a valid descriptor scope 2026-12-02-16-34
        let policy = LocalPolicy { // iws-system exercise the standard System policy adapter 2026-12-02-16-34
            channel_grant: iws_settings::authority_management::Grant::channel( // iws-system retain existing channel-level permission 2026-12-02-16-34
                node_id.to_owned(), // iws-system bind the configured node 2026-12-02-16-34
                channel_id.to_owned(), // iws-system bind the configured channel 2026-12-02-16-34
            ), // iws-system finish local channel grant 2026-12-02-16-34
            grant_policy: Arc::clone(&grant_policy), // iws-system share the run-scoped grant manager 2026-12-02-16-34
            tool_effect_resources: BTreeSet::from([allowed_resource.clone()]), // iws-system expose only the bound descriptor scope 2026-12-02-16-34
        }; // iws-system finish standard policy fixture 2026-12-02-16-34
        let context = InvocationContext { // iws-system construct trusted local invocation context 2026-12-02-16-34
            node_id: node_id.to_owned(), // iws-system bind the configured node identity 2026-12-02-16-34
            channel_id: channel_id.to_owned(), // iws-system bind the configured channel identity 2026-12-02-16-34
            invocation_id: "root-call".to_owned(), // iws-system identify the current invocation 2026-12-02-16-34
            correlation_id: None, // iws-system omit unrelated request correlation 2026-12-02-16-34
            source: iws_ipp_runtime::records::InputOrigin::Local, // iws-system identify the root as local activation 2026-12-02-16-34
            source_node_id: None, // iws-system keep remote source identity absent 2026-12-02-16-34
            source_channel_id: None, // iws-system keep remote source identity absent 2026-12-02-16-34
            edge_id: None, // iws-system keep internal edge identity absent 2026-12-02-16-34
        }; // iws-system finish local invocation context 2026-12-02-16-34
        let incidence: IncidenceId = serde_json::from_value(serde_json::json!(1)).unwrap(); // iws-system use a validated Executor-format incidence 2026-12-02-16-34
        policy.admit_root(incidence, &context).await.unwrap(); // iws-system bind the run-private root before authorization 2026-12-02-16-34
        let invocation = PolicyInvocation { // iws-system build trusted channel invocation authorization 2026-12-02-16-34
            context: &context, // iws-system retain the validated invocation context 2026-12-02-16-34
            incidence, // iws-system use the Executor-assigned flow identity 2026-12-02-16-34
            authorization: AuthorizationRequest::new( // iws-system request only an explicit channel invocation 2026-12-02-16-34
                BranchPath::root(), // iws-system authorize the root branch 2026-12-02-16-34
                GrantOperation::Invoke, // iws-system use the granted operation 2026-12-02-16-34
                ResourcePath::new(["channel", node_id, channel_id]).unwrap(), // iws-system scope to this Agent channel 2026-12-02-16-34
            ), // iws-system finish channel authorization request 2026-12-02-16-34
        }; // iws-system finish test invocation 2026-12-02-16-34
        let evidence = policy.authorize_request(&invocation).await.unwrap().unwrap(); // iws-system require audited scoped grant evidence 2026-12-02-16-34
        assert_eq!(evidence.decision, iws_ipp_runtime::authorization::GrantDecision::Allowed); // iws-system confirm the standard channel invocation is permitted 2026-12-02-16-34
        let reservation = policy // iws-system request the one bound tool effect 2026-12-02-16-34
            .reserve_agent_tool_effect( // iws-system use the same policy hook as Agent dispatch 2026-12-02-16-34
                incidence, // iws-system keep the root grant private to this flow 2026-12-02-16-34
                AuthorizationRequest::new(BranchPath::root(), GrantOperation::Invoke, allowed_resource), // iws-system reserve the exact descriptor resource 2026-12-02-16-34
                1, // iws-system reserve one bounded effect unit 2026-12-02-16-34
            ) // iws-system finish allowed effect request 2026-12-02-16-34
            .unwrap() // iws-system require grant authorization success 2026-12-02-16-34
            .unwrap(); // iws-system require the configured guard to return a lease 2026-12-02-16-34
        drop(reservation); // iws-system release the unused test reservation 2026-12-02-16-34
        for (version, mode, scope) in [ // iws-system test descriptor, mode, and resource drift 2026-12-02-16-34
            ("2", "agent", "read-only"), // iws-system reject a changed descriptor version 2026-12-02-16-34
            ("1", "plan", "read-only"), // iws-system reject a changed execution mode 2026-12-02-16-34
            ("1", "agent", "workspace-write"), // iws-system reject a changed declared scope 2026-12-02-16-34
        ] { // iws-system begin invalid effect cases 2026-12-02-16-34
            let resource = agent_tool_effect_resource(node_id, channel_id, "read", version, mode, scope).unwrap(); // iws-system construct a valid but unbound effect request 2026-12-02-16-34
            assert!(matches!( // iws-system require the local adapter to reject before reservation 2026-12-02-16-34
                policy.reserve_agent_tool_effect( // iws-system exercise the actual System grant hook 2026-12-02-16-34
                    incidence, // iws-system retain the same root identity 2026-12-02-16-34
                    AuthorizationRequest::new(BranchPath::root(), GrantOperation::Invoke, resource), // iws-system present only the mismatched tool scope 2026-12-02-16-34
                    1, // iws-system request one effect unit 2026-12-02-16-34
                ), // iws-system finish mismatched effect request 2026-12-02-16-34
                Err(PolicyFault::Denied), // iws-system confirm denial occurs before grant reservation 2026-12-02-16-34
            )); // iws-system finish rejected scope assertion 2026-12-02-16-34
        } // iws-system finish descriptor drift cases 2026-12-02-16-34
        let root = grant_policy.root_handle(incidence).unwrap(); // iws-system inspect the still-live root grant 2026-12-02-16-34
        assert_eq!(grant_policy.budget_snapshot(&root).unwrap().reserved_effects, 0); // iws-system prove mismatches leave no held effects 2026-12-02-16-34
        policy.finish_incidence(incidence); // iws-system release the test root grant 2026-12-02-16-34
    } // iws-system finish standard Agent effect scope regression 2026-12-02-16-34

    #[test]
    fn manifest_reader_accepts_valid_nested_agent_contracts() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("agent.json");
        std::fs::write(&path, manifest_fixture_with_tool()).unwrap();

        let manifest = read_manifest(&path).unwrap();

        assert_eq!(manifest.execution_budget.max_steps, 1);
        assert_eq!(manifest.tool_contracts.len(), 1);
        assert_eq!(manifest.tool_contracts[0].tool_id, "read");
    }

    #[test]
    fn manifest_reader_rejects_duplicate_nested_agent_keys() {
        let valid = manifest_fixture_with_tool();
        let duplicate_budget = valid.replacen(
            "\"max_steps\": 1,",
            "\"max_steps\": 1, \"max_steps\": 2,",
            1,
        );
        let duplicate_tool = valid.replacen(
            "\"tool_id\": \"read\",",
            "\"tool_id\": \"read\", \"tool_id\": \"write\",",
            1,
        );
        let root = tempfile::tempdir().unwrap();

        for (name, source) in [
            ("duplicate-budget.json", duplicate_budget),
            ("duplicate-tool.json", duplicate_tool),
        ] {
            let path = root.path().join(name);
            std::fs::write(&path, source).unwrap();
            let error = match read_manifest(&path).unwrap_err() {
                SystemError::ManifestDecode(error) => error.to_string(),
                other => panic!("expected manifest decode error, got {other}"),
            };
            assert!(
                error.contains("duplicate JSON object key"),
                "{name} did not report a duplicate object key: {error}"
            );
        }
    }

    fn offline_manifest() -> AgentManifest {
        serde_json::from_str(include_str!("../../../examples/agent.offline.json"))
            .expect("offline Agent manifest is valid")
    }

    #[test]
    fn checked_in_agent_profiles_resolve_their_deployment_resources() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../runtime/profiles")
            .canonicalize()
            .expect("profile directory exists");
        for name in [
            "agent.claude.json",
            "agent.codex.json",
            "agent.copilot.json",
            "agent.grok.json",
        ] {
            read_deployment_manifest(&directory.join(name))
                .unwrap_or_else(|error| panic!("{name} did not resolve: {error}"));
        }
    }

    #[test]
    fn unsupported_and_missing_agent_resources_fail_closed() {
        let root = tempfile::tempdir().unwrap();
        let manifest = offline_manifest();
        let mut invalid = manifest.clone();
        invalid.prompt_contract.template_ref = "https://example.invalid/prompt".to_owned();
        assert!(matches!(
            validate_manifest_resources(&invalid, root.path()),
            Err(SystemError::UnsupportedAgentResourceReference(_))
        ));

        ensure_default_agent_resources(root.path()).unwrap();
        let mut invalid = manifest.clone();
        invalid.completion_contract.result_schema_ref = "https://example.invalid/schema".to_owned();
        assert!(matches!(
            validate_manifest_resources(&invalid, root.path()),
            Err(SystemError::UnsupportedAgentResourceReference(_))
        ));

        let mut invalid = manifest.clone();
        invalid.evaluation_policy.policy_ref = "file:///evaluation".to_owned();
        assert!(matches!(
            validate_manifest_resources(&invalid, root.path()),
            Err(SystemError::UnsupportedAgentResourceReference(_))
        ));

        let mut missing = manifest.clone();
        missing.prompt_contract.template_ref = "deployment://prompts/missing".to_owned();
        assert!(matches!(
            validate_manifest_resources(&missing, root.path()),
            Err(SystemError::AgentResourceRead { .. })
        ));

        let mut missing = manifest.clone();
        missing.completion_contract.result_schema_ref = "deployment://schemas/missing".to_owned();
        assert!(matches!(
            validate_manifest_resources(&missing, root.path()),
            Err(SystemError::AgentResourceRead { .. })
        ));

        let mut missing = manifest;
        missing.evaluation_policy.policy_ref = "deployment://evaluation/missing".to_owned();
        assert!(matches!(
            validate_manifest_resources(&missing, root.path()),
            Err(SystemError::AgentResourceRead { .. })
        ));

        let mut invalid = offline_manifest();
        invalid.prompt_contract.template_ref = "deployment://prompts/../secrets".to_owned();
        assert!(matches!(
            validate_manifest_resources(&invalid, root.path()),
            Err(SystemError::UnsupportedAgentResourceReference(_))
        ));
    }

    #[test]
    fn completion_schemas_reject_invalid_and_external_references() {
        let root = tempfile::tempdir().unwrap();
        ensure_default_agent_resources(root.path()).unwrap();
        let schema_path = root.path().join("resources/schemas/chat-response-v2.json");
        let manifest = offline_manifest();

        std::fs::write(&schema_path, r#"{"type":"not-a-json-schema-type"}"#).unwrap();
        assert!(matches!(
            validate_manifest_resources(&manifest, root.path()),
            Err(SystemError::InvalidAgentResource { .. })
        ));

        std::fs::write(
            &schema_path,
            r##"{"$ref":"https://example.invalid/schema.json"}"##,
        )
        .unwrap();
        assert!(matches!(
            validate_manifest_resources(&manifest, root.path()),
            Err(SystemError::InvalidAgentResource { .. })
        ));
    }

    #[test]
    fn completion_schema_match_is_conservative_about_dialect_and_boolean_schemas() {
        let output_schema = serde_json::json!({
            "type": "object",
            "properties": {"answer": {"type": "string"}}
        });
        let completion_schema = serde_json::json!({
            "$schema": JSON_SCHEMA_DRAFT_2020_12,
            "title": "Agent answer",
            "type": "object",
            "properties": {"answer": {"type": "string"}}
        });
        assert!(completion_schema_assertions_match(
            &completion_schema,
            &output_schema
        ));

        let other_dialect = serde_json::json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "type": "object",
            "properties": {"answer": {"type": "string"}}
        });
        assert!(!completion_schema_assertions_match(
            &other_dialect,
            &output_schema
        ));
        assert!(completion_schema_assertions_match(
            &serde_json::json!(true),
            &serde_json::json!(true)
        ));
        assert!(!completion_schema_assertions_match(
            &serde_json::json!(true),
            &serde_json::json!(false)
        ));
    }

    #[test]
    fn unsupported_non_regression_gate_fails_before_agent_binding() {
        let root = tempfile::tempdir().unwrap();
        ensure_default_agent_resources(root.path()).unwrap();
        let mut manifest = offline_manifest();
        manifest.evaluation_policy.non_regression_gate = true;

        assert!(matches!(
            validate_manifest_resources(&manifest, root.path()),
            Err(SystemError::UnsupportedAgentEvaluationGate)
        ));
    }

    #[tokio::test]
    async fn generated_four_agent_profile_constructs_and_invokes_each_channel_offline() {
        let root = tempfile::tempdir().unwrap();
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        initialize_profiles(root.path(), &workspace).unwrap();

        // The generated ceilings must never undercut the operator's tool-call //DeepSeek-V4-flash
        // guardrail, which accepts up to 128 calls, or a long turn stops early. //DeepSeek-V4-flash
        let guardrail_max = 128_u32; //DeepSeek-V4-flash
        assert!(
            //DeepSeek-V4-flash
            GENERATED_AGENT_MAX_STEPS > guardrail_max, //DeepSeek-V4-flash
            "max_steps must leave a round per permitted tool call plus a final round" //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
        for kind in AgentKind::ALL {
            //DeepSeek-V4-flash
            let manifest = //DeepSeek-V4-flash
                read_manifest(&root.path().join(format!("agent.{}.json", kind.id()))).unwrap(); //DeepSeek-V4-flash
            assert_eq!(
                //DeepSeek-V4-flash
                manifest.execution_budget.max_steps, //DeepSeek-V4-flash
                GENERATED_AGENT_MAX_STEPS            //DeepSeek-V4-flash
            ); //DeepSeek-V4-flash
            assert_eq!(
                //DeepSeek-V4-flash
                manifest.execution_budget.max_tokens, //DeepSeek-V4-flash
                Some(GENERATED_AGENT_MAX_TOKENS)      //DeepSeek-V4-flash
            ); //DeepSeek-V4-flash
            assert_eq!(
                //DeepSeek-V4-flash
                manifest.execution_budget.timeout_ms, //DeepSeek-V4-flash
                GENERATED_TURN_TIMEOUT_MS             //DeepSeek-V4-flash
            ); //DeepSeek-V4-flash
        } //DeepSeek-V4-flash

        let settings = DeploymentSettings::parse_toml(
            &std::fs::read_to_string(root.path().join("deployment.offline.toml")).unwrap(),
        )
        .unwrap();
        assert_eq!(settings.profile_id, "local-offline");
        assert_eq!(
            //DeepSeek-V4-flash
            settings.limits.default_timeout_ms, //DeepSeek-V4-flash
            GENERATED_TURN_TIMEOUT_MS           //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
        let definition = iws_ipp::validation::validate_json(
            &std::fs::read(root.path().join("ipp.agents.json")).unwrap(),
        )
        .unwrap()
        .definition;
        for channel in &definition.channels {
            assert_eq!(
                //DeepSeek-V4-flash
                channel.ipp_executor.policy.max_latency_ms,
                GENERATED_TURN_TIMEOUT_MS, //DeepSeek-V4-flash
                "the routing deadline must admit a full generated turn"  //DeepSeek-V4-flash
            ); //DeepSeek-V4-flash
            let schema = &channel.ipp_object.input.template.schema;
            for payload in [
                serde_json::json!({"message": "hello", "history": [], "reasoning_effort": "unsupported"}),
                serde_json::json!({"message": "hello", "history": [], "extra": true}),
            ] {
                assert!(iws_ipp::validation::validate_payload(schema, &payload).is_err());
            }
        }
        let store = Arc::new(
            iws_system_utility::audit::SqliteAuditStore::open(root.path().join("test.sqlite3"))
                .await
                .unwrap(),
        );
        let (node, _) = construct(&settings, root.path(), &definition, store.clone())
            .await
            .unwrap();
        for kind in AgentKind::ALL {
            let result = node
                .invoke(
                    kind.id(),
                    format!("turn-{}", kind.id()),
                    Some(format!("session-{}", kind.id())),
                    serde_json::json!({"message": "hello", "history": [], "reasoning_effort": "high"}),
                )
                .await
                .unwrap();
            assert_eq!(result.output["message"], "Offline response: hello");
            assert_eq!(result.output["outcome"]["version"], 1);
            assert_eq!(result.output["outcome"]["status"], "completed");
        }
        assert!(initialize_profiles(root.path(), &workspace).is_err());

        std::fs::write(
            root.path().join("resources/schemas/chat-response-v2.json"),
            r#"{"type":"object","required":["unexpected"]}"#,
        )
        .unwrap();
        let error = match construct(&settings, root.path(), &definition, store).await {
            Err(error) => error,
            Ok(_) => panic!("a valid but mismatched completion schema must fail construction"),
        };
        assert!(matches!(
            error,
            SystemError::AgentCompletionSchemaMismatch { .. }
        ));
    }
}
