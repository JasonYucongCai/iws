use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use iws_agent_advanced_tools::AgentAdvancedTools;
use iws_agent_core::instruction_pointer::AgentKind;
use iws_agent_tools::ToolProvider;
use iws_agent_tools::workspace::{ToolPermissions, WorkspaceTools};
use iws_ipp::definition::NodeDefinition;
use iws_settings::DeploymentSettings;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::composition::{SupplementEvidence, SystemError, resolve_path};

pub(crate) struct RuntimeArtifactContext<'a> {
    pub(crate) workspace: &'a Path,
    pub(crate) config_path: &'a Path,
    pub(crate) config_directory: &'a Path,
    pub(crate) settings: &'a DeploymentSettings,
    pub(crate) definition: &'a NodeDefinition,
    pub(crate) supplement_evidence: &'a [SupplementEvidence],
    pub(crate) ipp_bytes: &'a [u8],
    pub(crate) channels: &'a [String],
    pub(crate) entry_channel: &'a str,
    pub(crate) provider: &'a str,
    pub(crate) model: &'a str,
    pub(crate) model_profiles: &'a [Value],
    pub(crate) authority: &'a str,
    pub(crate) browser_origin: &'a str,
    pub(crate) allowed_origins: &'a [String],
}

pub(crate) fn write(context: RuntimeArtifactContext<'_>) -> Result<(), SystemError> {
    let generated_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(SystemError::RuntimeSnapshotClock)?
        .as_millis()
        .try_into()
        .map_err(|_| SystemError::RuntimeSnapshotClockRange)?;
    let agents = agent_records(&context)?;
    let (basic_catalogs, advanced_catalogs) = tool_catalogs(&context)?;
    let digest = Sha256::digest(context.ipp_bytes);
    let definition_sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    let loop_profiles = AgentKind::ALL
        .into_iter()
        .map(|kind| {
            json!({
                "family": kind.id(),
                "repetition_limit": kind.repetition_limit(),
                "requires_task_complete_after_tool_use": kind == AgentKind::Grok,
                "max_stop_blocks": 2
            })
        })
        .collect::<Vec<_>>();

    write_snapshot(
        &context,
        "IWS_Agent/runtime/active_agents.json",
        "iws-agent",
        json!({"entry_channel": context.entry_channel, "agents": agents}),
        generated_at_unix_ms,
    )?;
    write_snapshot(
        &context,
        "IWS_Agent/IWS_IPP_Agent_core/runtime/control_loop_profiles.json",
        "iws-agent-core",
        json!({"families": loop_profiles, "active_agents": agents}),
        generated_at_unix_ms,
    )?;
    write_snapshot(
        &context,
        "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json",
        "iws-agent-basic-tools",
        json!({"catalogs": basic_catalogs}),
        generated_at_unix_ms,
    )?;
    write_snapshot(
        &context,
        "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime/tool_catalogs.json",
        "iws-agent-advanced-tools",
        json!({"catalogs": advanced_catalogs}),
        generated_at_unix_ms,
    )?;
    write_snapshot(
        &context,
        "IWS_IPP/runtime/active_node.json",
        "iws-ipp-runtime",
        json!({
            "node_id": context.definition.node_id,
            "entry_channel": context.entry_channel,
            "channels": context.channels,
            "internal_edge_count": context.definition.internal_topology.as_ref().map_or(0, |topology| topology.edges.len()),
            "definition_sha256": definition_sha256,
            "construction_evidence": {
                "supplements": context.supplement_evidence
            }
        }),
        generated_at_unix_ms,
    )?;
    write_snapshot(
        &context,
        "IWS_System/runtime/active_profile.json",
        "iws-system",
        json!({
            "config_file": context.config_path.file_name().and_then(|name| name.to_str()),
            "provider": context.provider,
            "model": context.model,
            "server": {"authority": context.authority},
            "data_directory": context.settings.data_directory,
            "available_model_profiles": context.model_profiles
        }),
        generated_at_unix_ms,
    )?;
    let mut allowed_origins = context.allowed_origins.to_vec();
    allowed_origins.sort();
    write_snapshot(
        &context,
        "IWS_UI/runtime/connection.json",
        "iws-ui",
        json!({
            "api_authority": context.authority,
            "api_prefix": "/api/v1",
            "browser_origin": context.browser_origin,
            "allowed_origins": allowed_origins
        }),
        generated_at_unix_ms,
    )
}

fn agent_records(context: &RuntimeArtifactContext<'_>) -> Result<Vec<Value>, SystemError> {
    if context.settings.agents.is_empty() {
        let manifest_path = resolve_path(
            context.config_directory,
            &context.settings.agent_manifest_path,
        );
        let manifest = crate::facilitation::read_manifest(&manifest_path)?;
        return Ok(vec![json!({
            "family": null,
            "mode": "manifest",
            "agent_id": manifest.agent_id,
            "channel_id": manifest.owner_channel_id,
            "workflow_id": manifest.workflow_id,
            "tool_ids": manifest.tool_contracts.iter().map(|tool| tool.tool_id.clone()).collect::<Vec<_>>(),
            "allow_write": false,
            "allow_shell": false
        })]);
    }

    context
        .settings
        .agents
        .iter()
        .map(|binding| {
            let manifest = crate::facilitation::read_manifest(&resolve_path(
                context.config_directory,
                &binding.manifest_path,
            ))?;
            Ok(json!({
                "family": binding.kind,
                "mode": binding.mode,
                "agent_id": manifest.agent_id,
                "channel_id": manifest.owner_channel_id,
                "workflow_id": manifest.workflow_id,
                "tool_ids": manifest.tool_contracts.iter().map(|tool| tool.tool_id.clone()).collect::<Vec<_>>(),
                "allow_write": binding.allow_write,
                "allow_shell": binding.allow_shell
            }))
        })
        .collect()
}

fn tool_catalogs(
    context: &RuntimeArtifactContext<'_>,
) -> Result<(Vec<Value>, Vec<Value>), SystemError> {
    let mut basic_catalogs = Vec::new();
    let mut advanced_catalogs = Vec::new();
    if context.settings.agents.is_empty() {
        for kind in AgentKind::ALL {
            push_catalogs(
                context,
                kind,
                kind.id(),
                context.workspace.to_path_buf(),
                ToolPermissions::default(),
                false,
                &mut basic_catalogs,
                &mut advanced_catalogs,
            )?;
        }
    } else {
        for binding in &context.settings.agents {
            let kind: AgentKind = serde_json::from_value(json!(binding.kind))
                .map_err(|_| SystemError::AgentBinding("unknown agent family".to_owned()))?;
            let manifest = crate::facilitation::read_manifest(&resolve_path(
                context.config_directory,
                &binding.manifest_path,
            ))?;
            push_catalogs(
                context,
                kind,
                &manifest.owner_channel_id,
                resolve_path(context.config_directory, &binding.workspace_root),
                ToolPermissions {
                    allow_write: binding.allow_write,
                    allow_shell: binding.allow_shell,
                },
                true,
                &mut basic_catalogs,
                &mut advanced_catalogs,
            )?;
        }
    }
    Ok((basic_catalogs, advanced_catalogs))
}

#[allow(clippy::too_many_arguments)]
fn push_catalogs(
    context: &RuntimeArtifactContext<'_>,
    kind: AgentKind,
    channel_id: &str,
    workspace: PathBuf,
    permissions: ToolPermissions,
    active: bool,
    basic_catalogs: &mut Vec<Value>,
    advanced_catalogs: &mut Vec<Value>,
) -> Result<(), SystemError> {
    let tool_set = crate::facilitation::tool_set(kind);
    let basic = WorkspaceTools::open(tool_set, &workspace, permissions)
        .map_err(|error| SystemError::AgentBinding(error.to_string()))?;
    let advanced = AgentAdvancedTools::open(tool_set, permissions);
    let common = json!({
        "family": kind.id(),
        "channel_id": channel_id,
        "active": active,
        "permissions": {
            "allow_write": permissions.allow_write,
            "allow_shell": permissions.allow_shell
        }
    });
    let mut basic_entry = common.clone();
    basic_entry["tools"] = json!(basic.descriptors());
    basic_catalogs.push(basic_entry);
    let mut advanced_entry = common;
    advanced_entry["tools"] = json!(advanced.descriptors());
    advanced_catalogs.push(advanced_entry);
    let _ = context;
    Ok(())
}

fn write_snapshot(
    context: &RuntimeArtifactContext<'_>,
    relative_path: &str,
    module: &str,
    payload: Value,
    generated_at_unix_ms: u64,
) -> Result<(), SystemError> {
    let path = context.workspace.join(relative_path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(SystemError::RuntimeDirectory)?;
    }
    let bytes = serde_json::to_vec_pretty(&json!({
        "runtime_version": 1,
        "module": module,
        "profile_id": context.settings.profile_id,
        "generated_at_unix_ms": generated_at_unix_ms,
        "payload": payload
    }))
    .map_err(SystemError::RuntimeSnapshotEncoding)?;
    std::fs::write(&path, bytes)
        .map_err(|source| SystemError::RuntimeSnapshotWrite { path, source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iws_settings::DeploymentSettings;

    #[test]
    fn writes_populated_snapshots_to_each_module_runtime() {
        let workspace = tempfile::tempdir().unwrap();
        let project = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let config_directory = project.join("examples");
        let config_path = config_directory.join("deployment.offline.toml");
        let settings =
            DeploymentSettings::parse_toml(&std::fs::read_to_string(&config_path).unwrap())
                .unwrap();
        let ipp_bytes = std::fs::read(config_directory.join("ipp.offline.json")).unwrap();
        let definition = iws_ipp::validation::validate_json(&ipp_bytes)
            .unwrap()
            .definition;
        let supplement_evidence = [SupplementEvidence {
            supplement_id: "ipp.supplement.agentic".to_owned(),
            version: "0.01".to_owned(),
            path: "../../../IWS_Kernel/IPP_specification/Agentic_System_Supplement_v0.01.md"
                .to_owned(),
            actual_sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
                .to_owned(),
        }];
        let context = RuntimeArtifactContext {
            workspace: workspace.path(),
            config_path: &config_path,
            config_directory: &config_directory,
            settings: &settings,
            definition: &definition,
            supplement_evidence: &supplement_evidence,
            ipp_bytes: &ipp_bytes,
            channels: &["assistant".to_owned()],
            entry_channel: "assistant",
            provider: "deterministic",
            model: "offline",
            model_profiles: &[
                json!({"id": "local-offline", "provider": "deterministic", "model": "offline"}),
            ],
            authority: "127.0.0.1:8787",
            browser_origin: "http://127.0.0.1:5173",
            allowed_origins: &["http://127.0.0.1:5173".to_owned()],
        };

        write(context).unwrap();

        for relative_path in [
            "IWS_Agent/runtime/active_agents.json",
            "IWS_Agent/IWS_IPP_Agent_core/runtime/control_loop_profiles.json",
            "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json",
            "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime/tool_catalogs.json",
            "IWS_IPP/runtime/active_node.json",
            "IWS_System/runtime/active_profile.json",
            "IWS_UI/runtime/connection.json",
        ] {
            let bytes = std::fs::read(workspace.path().join(relative_path)).unwrap();
            let snapshot: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(snapshot["runtime_version"], 1, "{relative_path}");
            assert!(snapshot["payload"].is_object(), "{relative_path}");
        }
        let active_node: Value = serde_json::from_slice(
            &std::fs::read(workspace.path().join("IWS_IPP/runtime/active_node.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            active_node["payload"]["construction_evidence"]["supplements"][0]["supplement_id"],
            "ipp.supplement.agentic"
        );
        assert_eq!(
            active_node["payload"]["construction_evidence"]["supplements"][0]["version"],
            "0.01"
        );
        assert_eq!(
            active_node["payload"]["construction_evidence"]["supplements"][0]["path"],
            "../../../IWS_Kernel/IPP_specification/Agentic_System_Supplement_v0.01.md"
        );
        assert_eq!(
            active_node["payload"]["construction_evidence"]["supplements"][0]["actual_sha256"],
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let catalogs: Value = serde_json::from_slice(
            &std::fs::read(
                workspace
                    .path()
                    .join("IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(catalogs["payload"]["catalogs"].as_array().unwrap().len(), 4);
    }
}
