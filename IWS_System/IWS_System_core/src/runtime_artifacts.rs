use std::io::Write; // iws-system stage runtime snapshots before publishing activation state 2026-12-03-20-02
use std::path::{Path, PathBuf}; // iws-system retain snapshot paths for activation staging 2026-12-03-20-02
use std::time::{SystemTime, UNIX_EPOCH};

use iws_agent_advanced_tools::AgentAdvancedTools;
use iws_agent_core::instruction_pointer::AgentKind;
use iws_agent_tools::ToolProvider;
use iws_agent_tools::workspace::{ToolPermissions, WorkspaceTools};
use iws_ipp::definition::NodeDefinition;
use iws_settings::DeploymentSettings;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile; // iws-system atomically persist staged snapshots beside their destinations 2026-12-03-20-02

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

    let mut transaction = RuntimeArtifactTransaction::new(context.workspace); // iws-system stage all startup snapshots as one bounded operation 2026-12-03-20-02
    let stage_result: Result<(), SystemError> = (|| { // iws-system defer every snapshot replacement until all files are staged 2026-12-03-20-02
    stage_snapshot(&mut transaction, // iws-system defer replacement of the agent snapshot until commit 2026-12-03-20-02
        &context,
        "IWS_Agent/runtime/active_agents.json",
        "iws-agent",
        json!({"entry_channel": context.entry_channel, "agents": agents}),
        generated_at_unix_ms,
    )?;
    stage_snapshot(&mut transaction, // iws-system stage the Agent control-loop snapshot 2026-12-03-20-02
        &context,
        "IWS_Agent/IWS_IPP_Agent_core/runtime/control_loop_profiles.json",
        "iws-agent-core",
        json!({"families": loop_profiles, "active_agents": agents}),
        generated_at_unix_ms,
    )?;
    stage_snapshot(&mut transaction, // iws-system stage the basic-tool catalog snapshot 2026-12-03-20-02
        &context,
        "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json",
        "iws-agent-basic-tools",
        json!({"catalogs": basic_catalogs}),
        generated_at_unix_ms,
    )?;
    stage_snapshot(&mut transaction, // iws-system stage the advanced-tool catalog snapshot 2026-12-03-20-02
        &context,
        "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime/tool_catalogs.json",
        "iws-agent-advanced-tools",
        json!({"catalogs": advanced_catalogs}),
        generated_at_unix_ms,
    )?;
    stage_snapshot(&mut transaction, // iws-system stage the IPP runtime snapshot 2026-12-03-20-02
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
    stage_snapshot(&mut transaction, // iws-system stage the active-profile snapshot before final publication 2026-12-03-20-02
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
    stage_snapshot(&mut transaction, // iws-system stage the UI connection snapshot before final publication 2026-12-03-20-02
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
    )?; // iws-system include the UI binding before the active-profile commit marker 2026-12-03-20-02
    Ok(()) // iws-system finish staging every runtime snapshot 2026-12-03-20-02
    })(); // iws-system collect stage failures for explicit cleanup 2026-12-03-20-02
    if let Err(error) = stage_result { // iws-system keep prior published snapshots on staging failure 2026-12-03-20-02
        return Err(transaction.abort(error)); // iws-system clean staged files and return activation failure 2026-12-03-20-02
    } // iws-system finish the staging failure boundary 2026-12-03-20-02
    transaction.commit() // iws-system publish module snapshots and the active profile last 2026-12-03-20-02
}

struct StagedSnapshot { // iws-system hold one unpublished runtime snapshot 2026-12-03-20-02
    path: PathBuf, // iws-system retain the destination for bounded commit errors 2026-12-03-20-02
    file: NamedTempFile, // iws-system retain staged bytes beside the destination 2026-12-03-20-02
    is_active_profile: bool, // iws-system make the active-profile record the final commit marker 2026-12-03-20-02
} // iws-system finish the staged snapshot record 2026-12-03-20-02

struct RuntimeArtifactTransaction { // iws-system own staged snapshots and directories until activation commits 2026-12-03-20-02
    workspace: PathBuf, // iws-system anchor runtime artifact destinations 2026-12-03-20-02
    snapshots: Vec<StagedSnapshot>, // iws-system retain unpublished snapshot files 2026-12-03-20-02
    created_directories: Vec<PathBuf>, // iws-system track only runtime directories created by this activation 2026-12-03-20-02
    committed: bool, // iws-system distinguish successful publication from cleanup paths 2026-12-03-20-02
} // iws-system finish the activation artifact boundary 2026-12-03-20-02

impl RuntimeArtifactTransaction { // iws-system stage and publish runtime artifacts as one boundary 2026-12-03-20-02
    fn new(workspace: &Path) -> Self { // iws-system bind artifact staging to one workspace 2026-12-03-20-02
        Self { // iws-system initialize an empty activation transaction 2026-12-03-20-02
            workspace: workspace.to_path_buf(), // iws-system own the workspace path 2026-12-03-20-02
            snapshots: Vec::new(), // iws-system start with no staged snapshots 2026-12-03-20-02
            created_directories: Vec::new(), // iws-system start with no transaction-owned directories 2026-12-03-20-02
            committed: false, // iws-system require successful publication before preserving staged state 2026-12-03-20-02
        } // iws-system finish transaction initialization 2026-12-03-20-02
    } // iws-system finish the transaction constructor 2026-12-03-20-02

    fn stage(&mut self, relative_path: &str, bytes: &[u8]) -> Result<(), SystemError> { // iws-system write snapshot bytes without replacing active artifacts 2026-12-03-20-02
        let path = self.workspace.join(relative_path); // iws-system resolve the generated snapshot destination 2026-12-03-20-02
        let parent = path.parent().ok_or_else(|| SystemError::RuntimeDirectory(std::io::Error::new(std::io::ErrorKind::InvalidInput, "runtime snapshot path has no parent")))?; // iws-system require a parent for same-directory staging 2026-12-03-20-02
        self.ensure_directory(parent)?; // iws-system create and track only required runtime directories 2026-12-03-20-02
        let mut file = NamedTempFile::new_in(parent).map_err(|source| SystemError::RuntimeSnapshotWrite { path: path.clone(), source })?; // iws-system stage in the destination directory for atomic replacement 2026-12-03-20-02
        file.write_all(bytes).map_err(|source| SystemError::RuntimeSnapshotWrite { path: path.clone(), source })?; // iws-system write the complete snapshot before publication 2026-12-03-20-02
        file.as_file().sync_all().map_err(|source| SystemError::RuntimeSnapshotWrite { path: path.clone(), source })?; // iws-system flush staged snapshot bytes before publication 2026-12-03-20-02
        self.snapshots.push(StagedSnapshot { path, file, is_active_profile: relative_path == "IWS_System/runtime/active_profile.json" }); // iws-system record the staged destination and final commit marker 2026-12-03-20-02
        Ok(()) // iws-system finish staging one snapshot 2026-12-03-20-02
    } // iws-system finish snapshot staging 2026-12-03-20-02

    fn ensure_directory(&mut self, directory: &Path) -> Result<(), SystemError> { // iws-system track newly created runtime directories for failed-startup cleanup 2026-12-03-20-02
        let mut missing = Vec::new(); // iws-system collect absent parents before creating any 2026-12-03-20-02
        let mut current = Some(directory); // iws-system inspect the required parent chain 2026-12-03-20-02
        while let Some(path) = current { // iws-system walk toward the existing workspace root 2026-12-03-20-02
            match std::fs::metadata(path) { // iws-system distinguish absent parents from invalid paths 2026-12-03-20-02
                Ok(metadata) if metadata.is_dir() => break, // iws-system stop at the nearest existing directory 2026-12-03-20-02
                Ok(_) => return Err(SystemError::RuntimeDirectory(std::io::Error::new(std::io::ErrorKind::NotADirectory, "runtime snapshot parent is not a directory"))), // iws-system fail explicitly when an artifact parent is a file 2026-12-03-20-02
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => missing.push(path.to_path_buf()), // iws-system record only absent directories 2026-12-03-20-02
                Err(error) => return Err(SystemError::RuntimeDirectory(error)), // iws-system preserve filesystem inspection errors 2026-12-03-20-02
            } // iws-system finish one parent inspection 2026-12-03-20-02
            current = path.parent(); // iws-system continue with the next ancestor 2026-12-03-20-02
        } // iws-system finish parent-chain inspection 2026-12-03-20-02
        for path in missing.into_iter().rev() { // iws-system create parents from the workspace outward 2026-12-03-20-02
            match std::fs::create_dir(&path) { // iws-system create each directory so ownership is exact 2026-12-03-20-02
                Ok(()) => self.created_directories.push(path), // iws-system track directories created by this transaction 2026-12-03-20-02
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => { // iws-system handle a concurrently created parent without claiming it 2026-12-03-20-02
                    let metadata = std::fs::metadata(&path).map_err(SystemError::RuntimeDirectory)?; // iws-system verify the raced path is still usable 2026-12-03-20-02
                    if !metadata.is_dir() { // iws-system reject a raced non-directory parent 2026-12-03-20-02
                        return Err(SystemError::RuntimeDirectory(std::io::Error::new(std::io::ErrorKind::NotADirectory, "runtime snapshot parent is not a directory"))); // iws-system surface the conflicting path 2026-12-03-20-02
                    } // iws-system finish raced-parent validation 2026-12-03-20-02
                } // iws-system finish concurrent parent handling 2026-12-03-20-02
                Err(error) => return Err(SystemError::RuntimeDirectory(error)), // iws-system surface directory creation failures 2026-12-03-20-02
            } // iws-system finish one parent creation 2026-12-03-20-02
        } // iws-system finish required parent creation 2026-12-03-20-02
        Ok(()) // iws-system confirm the destination parent is ready 2026-12-03-20-02
    } // iws-system finish runtime parent preparation 2026-12-03-20-02

    fn commit(mut self) -> Result<(), SystemError> { // iws-system publish complete snapshots with the active profile last 2026-12-03-20-02
        self.snapshots.sort_by_key(|snapshot| snapshot.is_active_profile); // iws-system commit the active profile after all module snapshots 2026-12-03-20-02
        self.snapshots.reverse(); // iws-system pop non-active artifacts before the final active profile 2026-12-03-20-02
        while let Some(snapshot) = self.snapshots.pop() { // iws-system atomically replace each staged artifact 2026-12-03-20-02
            let path = snapshot.path; // iws-system retain the destination for typed failure reporting 2026-12-03-20-02
            match snapshot.file.persist(&path) { // iws-system replace the destination only after all snapshots are staged 2026-12-03-20-02
                Ok(_) => {} // iws-system accept a successfully published module snapshot 2026-12-03-20-02
                Err(error) => { // iws-system preserve the previous active profile if publication fails 2026-12-03-20-02
                    let failure = SystemError::RuntimeSnapshotWrite { path: path.clone(), source: error.error }; // iws-system keep the failed destination and filesystem cause 2026-12-03-20-02
                    self.snapshots.push(StagedSnapshot { path, file: error.file, is_active_profile: snapshot.is_active_profile }); // iws-system include the failed temporary file in cleanup 2026-12-03-20-02
                    return Err(self.abort(failure)); // iws-system clean all remaining staged resources 2026-12-03-20-02
                } // iws-system finish failed snapshot publication 2026-12-03-20-02
            } // iws-system finish one snapshot publication 2026-12-03-20-02
        } // iws-system finish snapshot publication 2026-12-03-20-02
        self.committed = true; // iws-system preserve directories after successful activation publication 2026-12-03-20-02
        self.created_directories.clear(); // iws-system relinquish cleanup ownership after commit 2026-12-03-20-02
        Ok(()) // iws-system report successful artifact publication 2026-12-03-20-02
    } // iws-system finish the activation artifact commit 2026-12-03-20-02

    fn abort(mut self, activation: SystemError) -> SystemError { // iws-system report startup failure and cleanup outcome together 2026-12-03-20-02
        let cleanup = self.cleanup(); // iws-system remove staged files and empty transaction-owned directories 2026-12-03-20-02
        self.committed = true; // iws-system prevent duplicate destructor cleanup after explicit abort 2026-12-03-20-02
        match cleanup { // iws-system preserve cleanup failures alongside the startup cause 2026-12-03-20-02
            Ok(()) => activation, // iws-system return the original activation error after successful cleanup 2026-12-03-20-02
            Err(cleanup) => SystemError::RuntimeActivationCleanup { activation: Box::new(activation), cleanup }, // iws-system expose both activation and cleanup failures 2026-12-03-20-02
        } // iws-system finish activation abort reporting 2026-12-03-20-02
    } // iws-system finish the explicit activation abort 2026-12-03-20-02

    fn cleanup(&mut self) -> Result<(), std::io::Error> { // iws-system clean staged files and owned empty directories 2026-12-03-20-02
        let mut first_error = None; // iws-system retain the first cleanup failure while attempting remaining cleanup 2026-12-03-20-02
        for snapshot in self.snapshots.drain(..) { // iws-system explicitly close each staged temporary file 2026-12-03-20-02
            if let Err(error) = snapshot.file.close() { // iws-system detect failures removing staged files 2026-12-03-20-02
                if first_error.is_none() { // iws-system keep the earliest cleanup fault 2026-12-03-20-02
                    first_error = Some(error); // iws-system retain the staged-file cleanup error 2026-12-03-20-02
                } // iws-system finish first-error selection 2026-12-03-20-02
            } // iws-system finish staged-file cleanup 2026-12-03-20-02
        } // iws-system finish staged-file cleanup pass 2026-12-03-20-02
        for directory in self.created_directories.drain(..).rev() { // iws-system remove only directories created by this transaction 2026-12-03-20-02
            match std::fs::remove_dir(&directory) { // iws-system remove empty staging parents without touching user data 2026-12-03-20-02
                Ok(()) => {} // iws-system accept successful empty-directory cleanup 2026-12-03-20-02
                Err(error) if error.kind() == std::io::ErrorKind::NotFound || error.kind() == std::io::ErrorKind::DirectoryNotEmpty => {} // iws-system retain absent or non-empty directories that are no longer transaction-owned 2026-12-03-20-02
                Err(error) if first_error.is_none() => first_error = Some(error), // iws-system surface the first unexpected directory cleanup failure 2026-12-03-20-02
                Err(_) => {} // iws-system continue cleanup after an earlier reported filesystem error 2026-12-03-20-02
            } // iws-system finish one owned-directory cleanup 2026-12-03-20-02
        } // iws-system finish owned-directory cleanup pass 2026-12-03-20-02
        first_error.map_or(Ok(()), Err) // iws-system return cleanup status without hiding failures 2026-12-03-20-02
    } // iws-system finish explicit snapshot cleanup 2026-12-03-20-02
} // iws-system finish staged runtime artifact lifecycle 2026-12-03-20-02

impl Drop for RuntimeArtifactTransaction { // iws-system guard staged files if activation unwinds unexpectedly 2026-12-03-20-02
    fn drop(&mut self) { // iws-system provide a fallback cleanup path for unwinding 2026-12-03-20-02
        if self.committed { // iws-system preserve successfully published runtime artifacts 2026-12-03-20-02
            return; // iws-system skip cleanup after successful commit 2026-12-03-20-02
        } // iws-system finish commit-state check 2026-12-03-20-02
        self.snapshots.clear(); // iws-system let temporary-file guards remove unpublished files 2026-12-03-20-02
        for directory in self.created_directories.iter().rev() { // iws-system attempt deepest owned-directory cleanup first 2026-12-03-20-02
            let _ = std::fs::remove_dir(directory); // iws-system keep destructor cleanup best-effort while explicit errors use abort 2026-12-03-20-02
        } // iws-system finish destructor directory cleanup 2026-12-03-20-02
    } // iws-system finish fallback cleanup 2026-12-03-20-02
} // iws-system finish the activation transaction destructor 2026-12-03-20-02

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

fn stage_snapshot( // iws-system encode one runtime artifact into the activation transaction 2026-12-03-20-02
    transaction: &mut RuntimeArtifactTransaction, // iws-system retain staged snapshots until startup commits 2026-12-03-20-02
    context: &RuntimeArtifactContext<'_>,
    relative_path: &str,
    module: &str,
    payload: Value,
    generated_at_unix_ms: u64,
) -> Result<(), SystemError> {
    let bytes = serde_json::to_vec_pretty(&json!({
        "runtime_version": 1,
        "module": module,
        "profile_id": context.settings.profile_id,
        "generated_at_unix_ms": generated_at_unix_ms,
        "payload": payload
    }))
    .map_err(SystemError::RuntimeSnapshotEncoding)?;
    transaction.stage(relative_path, &bytes) // iws-system keep output files unpublished until startup is ready 2026-12-03-20-02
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

        let previous_profile_path = workspace.path().join("IWS_System/runtime/active_profile.json"); // iws-system verify successful activation replaces an existing profile snapshot 2026-12-03-20-02
        std::fs::create_dir_all(previous_profile_path.parent().unwrap()).unwrap(); // iws-system prepare the existing active-profile destination 2026-12-03-20-02
        std::fs::write(&previous_profile_path, b"previous profile").unwrap(); // iws-system seed prior activation evidence for replacement coverage 2026-12-03-20-02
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
        let active_profile: Value = serde_json::from_slice(&std::fs::read(previous_profile_path).unwrap()).unwrap(); // iws-system parse the newly published active-profile snapshot 2026-12-03-20-02
        assert_eq!(active_profile["profile_id"], settings.profile_id); // iws-system verify successful publication replaces the prior profile 2026-12-03-20-02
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
