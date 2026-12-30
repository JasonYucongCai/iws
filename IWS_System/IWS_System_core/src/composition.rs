use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iws_ipp::definition::{NodeDefinition, SupplementId}; // iws-system share the validated IPP declaration type with the activation plan 2026-12-03-20-02
use iws_ipp::obligation::{ConstructionDisposition, ConstructionObligation, disposition_for};
use iws_ipp::validation::{ValidationIssue, validate_json};
use iws_ipp_runtime::executor::ExecutorConfigurationError;
use iws_ipp_runtime::routing::RuntimeNode;
use iws_settings::{DeploymentSettings, SettingsParseError};
use iws_system_utility::audit::{AuditStoreError, AuditStoreOpenError, SqliteAuditStore};
use iws_system_utility::secrets::SecretStoreError;
use iws_ui_connection::{UiConnectionConfig, issue_bootstrap_token, router_with_sign_in_token};
use serde::Serialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::net::TcpListener;

use crate::application::{
    ApplicationConfigurationError, MAX_MODEL_PROFILE_DIAGNOSTICS, ModelProfileDiagnostic,
    ModelProfileDiagnosticCode, SystemApplication,
};

const MAX_DISCOVERED_MODEL_PROFILE_FILES: usize = 32;
const MAX_RUNTIME_MODEL_PROFILES: usize = 16;
const MODEL_PROFILE_LABEL_LIMIT: usize = 64;

pub struct RunningSystem {
    pub listener: TcpListener,
    pub router: axum::Router,
    pub launch_url: String,
    pub node: RuntimeNode,
    pub automation_scheduler: Option<tokio::task::JoinHandle<()>>,
}

#[derive(Debug)] // iws-system report static deployment inspection without runtime state 2026-12-03-18-00
pub struct InspectionReport { // iws-system expose only non-secret identity from inspection 2026-12-03-18-00
    pub profile_id: String, // iws-system identify the profile inspected 2026-12-03-18-00
    pub node_id: String, // iws-system identify the validated IPP node 2026-12-03-18-00
    pub channel_ids: Vec<String>, // iws-system report validated channel identities 2026-12-03-18-00
} // iws-system finish the read-only inspection report 2026-12-03-18-00

struct PreparedDeployment { // iws-system separate validated inputs from runtime activation 2026-12-03-20-02
    config_path: PathBuf, // iws-system retain the canonical deployment profile 2026-12-03-20-02
    config_directory: PathBuf, // iws-system retain the profile-relative resource root 2026-12-03-20-02
    workspace_root: Option<PathBuf>, // iws-system retain the discovered workspace without creating it 2026-12-03-20-02
    settings: DeploymentSettings, // iws-system retain merged and validated settings 2026-12-03-20-02
    system_settings_directory: PathBuf, // iws-system retain system settings resolution 2026-12-03-20-02
    system_environment: iws_system_settings::SystemEnvironment, // iws-system defer system environment use until activation 2026-12-03-20-02
    definition: NodeDefinition, // iws-system retain the validated IPP declaration 2026-12-03-20-02
    ipp_bytes: Vec<u8>, // iws-system retain exact declaration bytes for evidence snapshots 2026-12-03-20-02
    supplement_evidence: Vec<SupplementEvidence>, // iws-system retain verified supplement evidence 2026-12-03-20-02
} // iws-system finish the read-only deployment plan 2026-12-03-20-02

pub async fn prepare(config_path: impl AsRef<Path>) -> Result<RunningSystem, SystemError> {
    prepare_with_fallback(config_path.as_ref(), false).await
}

pub async fn prepare_browser(config_path: impl AsRef<Path>) -> Result<RunningSystem, SystemError> {
    prepare_with_fallback(config_path.as_ref(), true).await
}

pub fn inspect(config_path: impl AsRef<Path>) -> Result<InspectionReport, SystemError> { // iws-system report the shared read-only deployment validation 2026-12-03-20-02
    let prepared = load_deployment(config_path)?; // iws-system inspect the validated plan without activating resources 2026-12-03-20-02
    let channel_ids = prepared // iws-system collect validated channel identities 2026-12-03-20-02
        .definition // iws-system read the validated IPP declaration 2026-12-03-20-02
        .channels // iws-system inspect declared channels 2026-12-03-20-02
        .iter() // iws-system borrow channel declarations 2026-12-03-20-02
        .map(|channel| channel.channel_id.clone()) // iws-system retain only public channel identifiers 2026-12-03-20-02
        .collect(); // iws-system finish the channel report 2026-12-03-20-02
    Ok(InspectionReport { // iws-system return static findings without constructing runtime services 2026-12-03-20-02
        profile_id: prepared.settings.profile_id, // iws-system identify the inspected profile 2026-12-03-20-02
        node_id: prepared.definition.node_id, // iws-system identify the validated IPP node 2026-12-03-20-02
        channel_ids, // iws-system return validated channel identifiers 2026-12-03-20-02
    }) // iws-system finish the read-only inspection report 2026-12-03-20-02
} // iws-system keep inspection separate from activation 2026-12-03-20-02

fn load_deployment(config_path: impl AsRef<Path>) -> Result<PreparedDeployment, SystemError> { // iws-system complete mandatory read-only checks before activation 2026-12-03-20-02
    let config_path = config_path // iws-system resolve the selected profile read-only 2026-12-03-18-00
        .as_ref() // iws-system borrow the caller's profile path 2026-12-03-18-00
        .canonicalize() // iws-system require an existing profile file 2026-12-03-18-00
        .map_err(SystemError::ConfigPath)?; // iws-system preserve profile path errors 2026-12-03-18-00
    let config_directory = config_path // iws-system resolve profile-relative declarations 2026-12-03-18-00
        .parent() // iws-system identify the profile directory 2026-12-03-18-00
        .ok_or(SystemError::InvalidConfigPath)?; // iws-system reject paths without a parent 2026-12-03-18-00
    let workspace_root = find_workspace_root(config_directory); // iws-system locate optional workspace settings read-only 2026-12-03-18-00
    let source = std::fs::read_to_string(&config_path).map_err(SystemError::ConfigRead)?; // iws-system read deployment settings without writing 2026-12-03-18-00
    let mut settings = DeploymentSettings::parse_toml(&source)?; // iws-system validate deployment settings 2026-12-03-18-00
    let system_settings_directory = workspace_root // iws-system resolve optional system environment settings 2026-12-03-18-00
        .as_ref() // iws-system borrow the discovered workspace 2026-12-03-18-00
        .map(|workspace| workspace.join("IWS_System/IWS_System_settings")) // iws-system select workspace system settings 2026-12-03-18-00
        .unwrap_or_else(|| config_directory.join("../../IWS_System_settings")); // iws-system preserve standalone profile resolution 2026-12-03-18-00
    let system_environment = iws_system_settings::SystemEnvironment::load( // iws-system read system settings without activation 2026-12-03-18-00
        &system_settings_directory.join("system.env.json"), // iws-system use the established settings path 2026-12-03-18-00
    ) // iws-system finish loading read-only settings 2026-12-03-18-00
    .map_err(SystemError::ConfigRead)?; // iws-system surface invalid settings 2026-12-03-18-00
    system_environment // iws-system apply validated local overrides 2026-12-03-18-00
        .apply(&mut settings) // iws-system validate merged profile settings 2026-12-03-18-00
        .map_err(SettingsParseError::from)?; // iws-system preserve settings validation errors 2026-12-03-18-00
    let ipp_path = resolve_path(config_directory, &settings.ipp_definition_path); // iws-system resolve the static IPP declaration 2026-12-03-18-00
    let ipp_bytes = std::fs::read(&ipp_path).map_err(SystemError::IppRead)?; // iws-system read the declaration without mutation 2026-12-03-18-00
    let validated = validate_json(&ipp_bytes).map_err(SystemError::InvalidIpp)?; // iws-system validate IPP structure and obligations 2026-12-03-18-00
    require_activatable(&validated.obligations)?; // iws-system reject unmet mandatory obligations before activation 2026-12-03-18-00
    let supplement_evidence = verify_supplements(&validated.definition, &ipp_path)?; // iws-system retain selected supplement evidence for activation 2026-12-03-20-02
    crate::facilitation::validate_agent_manifest_resources(&settings, config_directory)?; // iws-system validate Agent manifests and resources read-only 2026-12-03-18-00
    Ok(PreparedDeployment { // iws-system return validated inputs without constructing runtime resources 2026-12-03-20-02
        config_path: config_path.clone(), // iws-system retain the canonical profile path alongside its borrowed directory 2026-12-03-20-02
        config_directory: config_directory.to_path_buf(), // iws-system own the validated resource root 2026-12-03-20-02
        workspace_root, // iws-system retain the optional workspace root 2026-12-03-20-02
        settings, // iws-system retain merged deployment settings 2026-12-03-20-02
        system_settings_directory, // iws-system retain system settings resolution 2026-12-03-20-02
        system_environment, // iws-system retain environment settings for activation 2026-12-03-20-02
        definition: validated.definition, // iws-system retain the validated IPP definition 2026-12-03-20-02
        ipp_bytes, // iws-system retain exact bytes for runtime evidence 2026-12-03-20-02
        supplement_evidence, // iws-system retain verified supplement evidence 2026-12-03-20-02
    }) // iws-system finish the read-only deployment plan 2026-12-03-20-02
} // iws-system complete pre-activation validation 2026-12-03-20-02

async fn prepare_with_fallback(
    config_path: &Path,
    allow_offline: bool,
) -> Result<RunningSystem, SystemError> {
    let PreparedDeployment { // iws-system begin runtime activation only from a fully validated deployment plan 2026-12-03-20-02
        config_path, // iws-system retain the canonical deployment profile 2026-12-03-20-02
        config_directory, // iws-system retain profile-relative resource resolution 2026-12-03-20-02
        workspace_root, // iws-system retain the optional workspace root 2026-12-03-20-02
        settings, // iws-system use merged settings after static validation 2026-12-03-20-02
        system_settings_directory, // iws-system retain resolved system configuration 2026-12-03-20-02
        system_environment, // iws-system retain environment settings for runtime binding 2026-12-03-20-02
        definition, // iws-system retain the validated IPP declaration 2026-12-03-20-02
        ipp_bytes, // iws-system retain exact declaration bytes for runtime evidence 2026-12-03-20-02
        supplement_evidence, // iws-system retain verified supplement identities 2026-12-03-20-02
    } = load_deployment(config_path)?; // iws-system complete all mandatory checks before opening stores 2026-12-03-20-02
    let database_directory = resolve_path(&config_directory, &settings.data_directory); // iws-system resolve runtime storage after preflight 2026-12-03-20-02
    let node_id = definition.node_id.clone(); // iws-system retain the validated runtime node identity 2026-12-03-20-02
    std::fs::create_dir_all(&database_directory).map_err(SystemError::ConfigRead)?;
    let active_data = database_directory.canonicalize().map_err(SystemError::ConfigRead)?;
    let history_root = workspace_root.as_ref().filter(|workspace| {
        workspace.join("IWS_System/runtime/data").canonicalize().is_ok_and(|path| path == active_data)
    }).map(|workspace| workspace.join("IWS_Agent/IWS_IPP_Agent_chat_history"));
    let project_database = history_root.as_ref().map(|root| {
        root.join("projects_and_automations_history/projects_and_automations.db")
    });
    let audit_path = database_directory.join("iws-profile.sqlite3");
    let audit = Arc::new(if let (Some(root), Some(projects)) = (&history_root, &project_database) {
        SqliteAuditStore::open_with_history(
            &audit_path, root.join("sessions_history/sessions.db"), projects.clone(),
        ).await?
    } else {
        SqliteAuditStore::open(&audit_path).await?
    });
    audit
        .verify_chain()
        .await
        .map_err(SystemError::AuditVerify)?;

    let capabilities = Some(Arc::new(
        crate::capabilities::Capabilities::open(audit.clone(), workspace_root.as_deref())
            .await
            .map_err(SystemError::LocalWorkspace)?,
    ));
    let mut startup = settings.clone();
    let result = crate::facilitation::construct_with_capabilities(
        &startup,
        &config_directory, // iws-system construct only after preflight returns a validated plan 2026-12-03-20-02
        &definition, // iws-system bind the validated IPP declaration 2026-12-03-20-02
        audit.clone(),
        capabilities.clone(),
    )
    .await;
    let (node, channel_id) = match result {
        Err(SystemError::ProviderSecretUnavailable | SystemError::Environment(_))
            if allow_offline
                && !matches!(
                    settings.model,
                    iws_settings::ModelBindingSettings::Deterministic
                ) =>
        {
            startup.profile_id = "offline-fallback".to_owned();
            startup.model = iws_settings::ModelBindingSettings::Deterministic;
            startup.env_file = None;
            crate::facilitation::construct_with_capabilities(
                &startup,
                &config_directory, // iws-system construct fallback only after preflight succeeds 2026-12-03-20-02
                &definition, // iws-system retain the validated IPP declaration for fallback 2026-12-03-20-02
                audit.clone(),
                capabilities.clone(),
            )
            .await?
        }
        result => result?,
    };
    let executor = node
        .executor(&channel_id)
        .ok_or_else(|| SystemError::AgentChannelMissing(channel_id.clone()))?;
    let (provider, model) = crate::facilitation::model_labels(&startup, &config_directory)?; // iws-system resolve model labels from the validated profile root 2026-12-03-20-02
    let initial_model_profiles = BTreeMap::from([(
        startup.profile_id.clone(),
        (node.clone(), provider.clone(), model.clone()),
    )]);
    let profile_discovery = discover_model_profiles(&config_directory); // iws-system discover optional profiles only after preflight 2026-12-03-20-02
    let definition_ref = &definition; // iws-system retain a shared validated declaration for optional profile binding 2026-12-03-20-02
    let profile_directory = config_directory.clone(); // iws-system retain the validated profile directory for candidate binding 2026-12-03-20-02
    let profile_audit = audit.clone();
    let profile_capabilities = capabilities.clone();
    let (model_profiles, model_profile_diagnostics) = load_model_profiles(
        profile_discovery,
        &config_path,
        &config_directory, // iws-system load optional profiles under the validated root 2026-12-03-20-02
        &settings,
        &[settings.profile_id.as_str(), startup.profile_id.as_str()],
        &channel_id,
        initial_model_profiles,
        |mut selected_settings| {
            let definition = definition_ref; // iws-system bind optional candidates to the same validated IPP declaration 2026-12-03-20-02
            let profile_directory = profile_directory.clone();
            let profile_audit = profile_audit.clone();
            let profile_capabilities = profile_capabilities.clone();
            let system_environment = &system_environment;
            async move {
                system_environment
                    .apply(&mut selected_settings)
                    .map_err(SettingsParseError::from)?;
                let (profile_node, profile_channel) =
                    crate::facilitation::construct_with_capabilities(
                        &selected_settings,
                        &profile_directory,
                        definition,
                        profile_audit,
                        profile_capabilities,
                    )
                    .await?;
                let (profile_provider, profile_model) =
                    crate::facilitation::model_labels(&selected_settings, &profile_directory)?;
                Ok((
                    profile_node,
                    profile_channel,
                    profile_provider,
                    profile_model,
                ))
            }
        },
    )
    .await;
    let runtime_model_profiles = model_profiles
        .iter()
        .map(|(id, (_, provider, model))| {
            serde_json::json!({"id": id, "provider": provider, "model": model})
        })
        .collect::<Vec<_>>();
    let backend_directory = workspace_root
        .as_ref()
        .map(|workspace| workspace.join("IWS_IPP/IWS_IPP_LLM_backend"))
        .unwrap_or_else(|| config_directory.join("IWS_IPP/IWS_IPP_LLM_backend"));
    let env_json_path = backend_directory.join(".env.json");
    let legacy_catalog = system_settings_directory.join("env.json");
    if !env_json_path.exists() && legacy_catalog.is_file() {
        std::fs::create_dir_all(&backend_directory).map_err(SystemError::ConfigRead)?;
        std::fs::rename(&legacy_catalog, &env_json_path).map_err(SystemError::ConfigRead)?;
    }
    let backend_store = iws_system_settings::BackendSettingsStore::new(env_json_path);
    backend_store
        .initialize_if_missing(&database_directory.join("managed-backends.json"))
        .map_err(SystemError::ConfigRead)?;
    let backend_settings = crate::backend_settings::BackendSettings::open(
        backend_store,
        settings.clone(),
        config_directory.clone(), // iws-system open backend settings against the validated profile root 2026-12-03-20-02
        definition.clone(), // iws-system preserve the validated IPP declaration for backend settings 2026-12-03-20-02
        audit.clone(),
        capabilities.clone(),
    )
    .await
    .map_err(SystemError::LocalWorkspace)?;
    let automation_workspace = settings
        .agents
        .iter()
        .find(|agent| agent.kind == channel_id)
        .map(|agent| resolve_path(&config_directory, &agent.workspace_root)) // iws-system resolve Agent workspaces against the validated root 2026-12-03-20-02
        .or_else(|| workspace_root.clone())
        .unwrap_or_else(|| config_directory.clone()); // iws-system preserve the validated root as the default automation workspace 2026-12-03-20-02
    let legacy_automations = database_directory.join("automations.json");
    let automations = if let Some(projects) = project_database {
        iws_agent_automations::AutomationStore::open_sqlite(projects, legacy_automations)
            .await.map_err(|error| SystemError::LocalWorkspace(error.into()))?
    } else {
        iws_agent_automations::AutomationStore::new(legacy_automations)
    };
    let mut application = SystemApplication::new(audit.clone(), executor, node_id, channel_id.clone())
        .map_err(SystemError::ApplicationConfiguration)?
        .with_max_concurrent_tasks(settings.limits.max_concurrent_tasks)
        .map_err(SystemError::ApplicationConfiguration)?
        .with_runtime_profiles(startup.profile_id.clone(), model_profiles)
        .map_err(SystemError::ApplicationConfiguration)?
        .with_model_profile_diagnostics(model_profile_diagnostics)
        .with_automations(automations.with_workspace_root(automation_workspace))
        .with_backend_settings(backend_settings)
        .with_system_settings(system_settings_directory.join("system.env.json"));
    if let Some(capabilities) = capabilities {
        application = application.with_capabilities(capabilities);
    }
    let application = Arc::new(application.with_service_nodes(audit)?);

    let listener = TcpListener::bind((settings.server.host.as_str(), settings.server.port))
        .await
        .map_err(SystemError::Listener)?;
    let local_address = listener.local_addr().map_err(SystemError::Listener)?;
    if !local_address.ip().is_loopback() {
        return Err(SystemError::NonLoopbackBind);
    }
    let host = if local_address.ip().is_ipv6() {
        format!("[{}]", local_address.ip())
    } else {
        local_address.ip().to_string()
    };
    let authority = format!("{host}:{}", local_address.port());
    let mut ui_config = UiConnectionConfig::loopback(&host, local_address.port());
    ui_config.max_request_bytes = settings.limits.max_request_bytes;
    let browser_origin = std::env::var("IWS_UI_BROWSER_ORIGIN").ok();
    if let Some(origin) = &browser_origin {
        ui_config
            .allow_loopback_origin(origin)
            .map_err(SystemError::UiConfiguration)?;
    }
    if let Ok(origins) = std::env::var("IWS_UI_ALLOWED_ORIGINS") {
        for origin in origins
            .split(',')
            .map(str::trim)
            .filter(|origin| !origin.is_empty())
        {
            ui_config
                .allow_loopback_origin(origin)
                .map_err(SystemError::UiConfiguration)?;
        }
    }
    let mut allowed_origins = ui_config
        .allowed_origins
        .iter()
        .cloned()
        .collect::<Vec<_>>();
    allowed_origins.sort();
    let bootstrap_token = issue_bootstrap_token();
    let api = router_with_sign_in_token(
        application.clone(),
        ui_config,
        &bootstrap_token,
        system_environment.sign_in_token(),
    )
    .map_err(SystemError::UiConfiguration)?;
    let launch_origin = browser_origin.unwrap_or_else(|| format!("http://{authority}"));
    let launch_url = format!("{launch_origin}/#token={bootstrap_token}");
    if let Some(workspace) = workspace_root.as_deref() {
        let channels = node.channel_ids();
        crate::runtime_artifacts::write(crate::runtime_artifacts::RuntimeArtifactContext {
            workspace,
            config_path: &config_path,
            config_directory: &config_directory, // iws-system persist profile-relative runtime artifact paths 2026-12-03-20-02
            settings: &settings,
            definition: &definition, // iws-system record the same validated IPP declaration used for construction 2026-12-03-20-02
            supplement_evidence: &supplement_evidence,
            ipp_bytes: &ipp_bytes,
            channels: &channels,
            entry_channel: &channel_id,
            provider: &provider,
            model: &model,
            model_profiles: &runtime_model_profiles,
            authority: &authority,
            browser_origin: &launch_origin,
            allowed_origins: &allowed_origins,
        })?;
    }
    let automation_scheduler = if allow_offline {
        Some(SystemApplication::start_automation_scheduler(application).await)
    } else {
        None
    };

    Ok(RunningSystem {
        listener,
        router: api,
        launch_url,
        node,
        automation_scheduler,
    })
}

pub(crate) fn resolve_path(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

pub(crate) fn find_workspace_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|ancestor| {
            ancestor.join("Cargo.toml").is_file()
                && ["IWS_Agent", "IWS_IPP", "IWS_System", "IWS_UI"]
                    .iter()
                    .all(|module| ancestor.join(module).is_dir())
        })
        .map(Path::to_path_buf)
}

pub(crate) fn ensure_module_runtime_directories(workspace: &Path) -> Result<(), SystemError> {
    for relative in [
        "IWS_Agent/runtime",
        "IWS_Agent/IWS_IPP_Agent_core/runtime",
        "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime",
        "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime",
        "IWS_IPP/runtime",
        "IWS_System/runtime",
        "IWS_UI/runtime",
    ] {
        std::fs::create_dir_all(workspace.join(relative)).map_err(SystemError::RuntimeDirectory)?;
    }
    Ok(())
}

struct ModelProfileDiscovery {
    paths: Vec<PathBuf>,
    diagnostics: Vec<ModelProfileDiagnostic>,
}

fn discover_model_profiles(config_directory: &Path) -> ModelProfileDiscovery {
    if find_workspace_root(config_directory).is_some() {
        return ModelProfileDiscovery {
            paths: Vec::new(),
            diagnostics: Vec::new(),
        };
    }
    let directory = config_directory
        .ancestors()
        .map(|ancestor| ancestor.join("IWS_System/runtime/profiles"))
        .find(|candidate| candidate.is_dir())
        .unwrap_or_else(|| config_directory.to_path_buf());
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(_) => {
            return ModelProfileDiscovery {
                paths: Vec::new(),
                diagnostics: vec![ModelProfileDiagnostic {
                    profile_file: "profile-directory".to_owned(),
                    reason_code: ModelProfileDiagnosticCode::DirectoryUnavailable,
                }],
            };
        }
    };
    let mut profiles = Vec::new();
    let mut incomplete = false;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                incomplete = true;
                continue;
            }
        };
        let path = entry.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("deployment.") && name.ends_with(".toml"))
        {
            profiles.push(path);
        }
    }
    profiles.sort();
    let discovery_limit_reached = profiles.len() > MAX_DISCOVERED_MODEL_PROFILE_FILES;
    profiles.truncate(MAX_DISCOVERED_MODEL_PROFILE_FILES);
    let mut diagnostics = Vec::new();
    if incomplete {
        push_model_profile_diagnostic(
            &mut diagnostics,
            "profile-directory",
            ModelProfileDiagnosticCode::DirectoryScanIncomplete,
        );
    }
    if discovery_limit_reached {
        push_model_profile_diagnostic(
            &mut diagnostics,
            "additional-profiles",
            ModelProfileDiagnosticCode::DiscoveryLimitReached,
        );
    }
    ModelProfileDiscovery {
        paths: profiles,
        diagnostics,
    }
}

async fn load_model_profiles<T, Build, BuildFuture>(
    discovery: ModelProfileDiscovery,
    config_path: &Path,
    config_directory: &Path,
    settings: &DeploymentSettings,
    reserved_profile_ids: &[&str],
    active_channel_id: &str,
    mut model_profiles: BTreeMap<String, (T, String, String)>,
    mut build: Build,
) -> (
    BTreeMap<String, (T, String, String)>,
    Vec<ModelProfileDiagnostic>,
)
where
    Build: FnMut(DeploymentSettings) -> BuildFuture,
    BuildFuture: Future<Output = Result<(T, String, String, String), SystemError>>,
{
    let mut diagnostics = discovery.diagnostics;
    let mut candidates = Vec::new();
    let mut profile_ids = BTreeMap::<String, usize>::new();
    for profile_path in discovery.paths {
        if profile_path
            .canonicalize()
            .is_ok_and(|candidate| candidate == config_path)
        {
            continue;
        }
        let source = match std::fs::read_to_string(&profile_path) {
            Ok(source) => source,
            Err(_) => {
                push_model_profile_diagnostic_for_path(
                    &mut diagnostics,
                    &profile_path,
                    ModelProfileDiagnosticCode::ReadFailed,
                );
                continue;
            }
        };
        let profile_settings = match DeploymentSettings::parse_toml(&source) {
            Ok(settings) => settings,
            Err(_) => {
                push_model_profile_diagnostic_for_path(
                    &mut diagnostics,
                    &profile_path,
                    ModelProfileDiagnosticCode::InvalidConfiguration,
                );
                continue;
            }
        };
        *profile_ids
            .entry(profile_settings.profile_id.clone())
            .or_default() += 1;
        candidates.push((profile_path, profile_settings));
    }

    for (profile_path, profile_settings) in candidates {
        let profile_id = profile_settings.profile_id;
        let is_duplicate = reserved_profile_ids.contains(&profile_id.as_str())
            || model_profiles.contains_key(&profile_id)
            || profile_ids.get(&profile_id).is_some_and(|count| *count > 1);
        if is_duplicate {
            push_model_profile_diagnostic_for_path(
                &mut diagnostics,
                &profile_path,
                ModelProfileDiagnosticCode::DuplicateProfileId,
            );
            continue;
        }
        if model_profiles.len() >= MAX_RUNTIME_MODEL_PROFILES {
            push_model_profile_diagnostic_for_path(
                &mut diagnostics,
                &profile_path,
                ModelProfileDiagnosticCode::ProfileLimitReached,
            );
            continue;
        }

        let mut selected_settings = settings.clone();
        selected_settings.profile_id = profile_id.clone();
        selected_settings.model = profile_settings.model;
        selected_settings.env_file = profile_settings
            .env_file
            .as_ref()
            .map(|path| resolve_path(profile_path.parent().unwrap_or(config_directory), path));
        let (profile_node, profile_channel, profile_provider, profile_model) =
            match build(selected_settings).await {
                Ok(profile) => profile,
                Err(error) => {
                    push_model_profile_diagnostic_for_path(
                        &mut diagnostics,
                        &profile_path,
                        model_profile_error_code(&error),
                    );
                    continue;
                }
            };
        if profile_channel != active_channel_id {
            push_model_profile_diagnostic_for_path(
                &mut diagnostics,
                &profile_path,
                ModelProfileDiagnosticCode::ChannelMismatch,
            );
            continue;
        }
        model_profiles.insert(profile_id, (profile_node, profile_provider, profile_model));
    }
    (model_profiles, diagnostics)
}

fn model_profile_error_code(error: &SystemError) -> ModelProfileDiagnosticCode {
    match error {
        SystemError::ProviderSecretUnavailable => ModelProfileDiagnosticCode::CredentialUnavailable,
        SystemError::Environment(_)
        | SystemError::Settings(_)
        | SystemError::ProviderBinding(_)
        | SystemError::AgentBinding(_)
        | SystemError::AgentCompletionSchemaMismatch { .. }
        | SystemError::AgentChannelMissing(_)
        | SystemError::InvalidSecretReference(_) => {
            ModelProfileDiagnosticCode::InvalidConfiguration
        }
        _ => ModelProfileDiagnosticCode::ConstructionFailed,
    }
}

fn push_model_profile_diagnostic_for_path(
    diagnostics: &mut Vec<ModelProfileDiagnostic>,
    path: &Path,
    reason_code: ModelProfileDiagnosticCode,
) {
    let profile_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("profile");
    push_model_profile_diagnostic(diagnostics, profile_file, reason_code);
}

fn push_model_profile_diagnostic(
    diagnostics: &mut Vec<ModelProfileDiagnostic>,
    profile_file: &str,
    reason_code: ModelProfileDiagnosticCode,
) {
    if diagnostics.len() >= MAX_MODEL_PROFILE_DIAGNOSTICS {
        return;
    }
    let profile_file = profile_file
        .chars()
        .take(MODEL_PROFILE_LABEL_LIMIT)
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    diagnostics.push(ModelProfileDiagnostic {
        profile_file: if profile_file.is_empty() {
            "profile".to_owned()
        } else {
            profile_file
        },
        reason_code,
    });
}

fn require_activatable(obligations: &[ConstructionObligation]) -> Result<(), SystemError> {
    match disposition_for(obligations) {
        ConstructionDisposition::Constructed => Ok(()),
        ConstructionDisposition::Conditional => Err(SystemError::ConditionalConstruction),
        ConstructionDisposition::Rejected => Err(SystemError::RejectedConstruction),
    }
}

fn verify_supplements(
    definition: &iws_ipp::definition::NodeDefinition,
    ipp_path: &Path,
) -> Result<Vec<SupplementEvidence>, SystemError> {
    let Some(engineering) = &definition.system_engineering else {
        return Ok(Vec::new());
    };
    let mut evidence = Vec::with_capacity(engineering.supplements.len());
    for selection in &engineering.supplements {
        if selection.supplement_id != SupplementId::Agentic {
            return Err(SystemError::UnsupportedSupplement(
                selection.supplement_id.as_protocol_name().to_owned(),
            ));
        }
        if !matches!(selection.version.as_str(), "0.01" | "0.0.3") { // iws-system accept current Agentic 0.0.3 while retaining deployed 0.01 profiles 2026-12-29-19-01
            return Err(SystemError::UnsupportedSupplementVersion(
                selection.supplement_id.as_protocol_name().to_owned(),
                selection.version.clone(),
            ));
        }
        let path = resolve_path(
            ipp_path.parent().ok_or(SystemError::InvalidConfigPath)?,
            Path::new(&selection.path),
        );
        let bytes = std::fs::read(&path).map_err(SystemError::SupplementRead)?;
        let digest = Sha256::digest(bytes);
        let digest_hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        if selection
            .sha256
            .as_ref()
            .is_some_and(|expected| !expected.eq_ignore_ascii_case(&digest_hex))
        {
            return Err(SystemError::SupplementDigestMismatch(path));
        }
        evidence.push(SupplementEvidence {
            supplement_id: selection.supplement_id.as_protocol_name().to_owned(),
            version: selection.version.clone(),
            path: selection.path.clone(),
            actual_sha256: digest_hex,
        });
    }
    Ok(evidence)
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SupplementEvidence {
    pub(crate) supplement_id: String,
    pub(crate) version: String,
    pub(crate) path: String,
    pub(crate) actual_sha256: String,
}

#[derive(Debug, Error)]
pub enum SystemError {
    #[error("local workspace preferences are unavailable")]
    LocalWorkspace(iws_ui_connection::UiApplicationError),
    #[error(transparent)]
    Routing(#[from] iws_ipp_runtime::routing::ConstructionError),
    #[error(transparent)]
    Environment(#[from] iws_system_utility::secrets::EnvironmentError),
    #[error("cannot resolve settings path: {0}")]
    ConfigPath(std::io::Error),
    #[error("settings path must identify a file")]
    InvalidConfigPath,
    #[error("cannot read settings: {0}")]
    ConfigRead(std::io::Error),
    #[error("cannot create a module runtime directory: {0}")]
    RuntimeDirectory(std::io::Error),
    #[error("cannot encode a module runtime snapshot: {0}")]
    RuntimeSnapshotEncoding(serde_json::Error),
    #[error("cannot determine module runtime snapshot time: {0}")]
    RuntimeSnapshotClock(std::time::SystemTimeError),
    #[error("module runtime snapshot timestamp is out of range")]
    RuntimeSnapshotClockRange,
    #[error("cannot write module runtime snapshot {path}: {source}")]
    RuntimeSnapshotWrite {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("activation failed: {activation}; runtime artifact cleanup failed: {cleanup}")] // iws-system surface activation and rollback-cleanup errors together 2026-12-03-20-02
    RuntimeActivationCleanup { activation: Box<SystemError>, cleanup: std::io::Error }, // iws-system report failed startup cleanup without masking the original cause 2026-12-03-20-02
    #[error(transparent)]
    Settings(#[from] SettingsParseError),
    #[error("cannot read IPP definition: {0}")]
    IppRead(std::io::Error),
    #[error("IPP definition is invalid: {0:?}")]
    InvalidIpp(Vec<ValidationIssue>),
    #[error("the configured IPP has mandatory conditional construction obligations")]
    ConditionalConstruction,
    #[error("the configured IPP has mandatory unsupported or conflicting construction obligations")]
    RejectedConstruction,
    #[error("IPP selects unsupported supplement {0}")]
    UnsupportedSupplement(String),
    #[error("unsupported version {1} of supplement {0}")]
    UnsupportedSupplementVersion(String, String),
    #[error("cannot read selected supplement: {0}")]
    SupplementRead(std::io::Error),
    #[error("selected supplement digest does not match: {0}")]
    SupplementDigestMismatch(PathBuf),
    #[error("Agent resource reference {0:?} uses an unsupported scheme, type, or identifier")]
    UnsupportedAgentResourceReference(String),
    #[error("cannot read Agent deployment resource {reference:?}: {source}")]
    AgentResourceRead {
        reference: String,
        source: std::io::Error,
    },
    #[error("Agent deployment resource {reference:?} exceeds the {limit}-byte limit")]
    AgentResourceTooLarge { reference: String, limit: u64 },
    #[error("Agent deployment resource {reference:?} is invalid: {reason}")]
    InvalidAgentResource { reference: String, reason: String },
    #[error(
        "Agent completion schema {schema_reference:?} does not match the IPP output schema for channel {channel_id:?}"
    )]
    AgentCompletionSchemaMismatch {
        channel_id: String,
        schema_reference: String,
    },
    #[error("a non-regression evaluation gate is selected, but no gate is implemented")]
    UnsupportedAgentEvaluationGate,
    #[error("cannot read Agent manifest: {0}")]
    ManifestRead(std::io::Error),
    #[error("Agent manifest is invalid JSON: {0}")]
    ManifestDecode(serde_json::Error),
    #[error("Agent manifest is invalid: {0}")]
    InvalidManifest(String),
    #[error(
        "the configured model credential is unavailable in the backend environment or operating-system store"
    )]
    ProviderSecretUnavailable,
    #[error("cannot bind the configured model backend: {0}")]
    ProviderBinding(iws_llm::ModelBackendConfigurationError),
    #[error("Agent channel {0:?} is absent from the IPP declaration")]
    AgentChannelMissing(String),
    #[error("cannot bind Agent Object: {0}")]
    AgentBinding(String),
    #[error(transparent)]
    AuditOpen(#[from] AuditStoreOpenError),
    #[error("audit chain verification failed: {0}")]
    AuditVerify(#[from] AuditStoreError),
    #[error("cannot configure Executor: {0}")]
    ExecutorConfiguration(ExecutorConfigurationError),
    #[error("cannot configure application: {0}")]
    ApplicationConfiguration(ApplicationConfigurationError),
    #[error("cannot bind local listener: {0}")]
    Listener(std::io::Error),
    #[error("system listener must bind to a loopback address")]
    NonLoopbackBind,
    #[error("UI connection configuration is invalid: {0}")]
    UiConfiguration(iws_ui_connection::UiConfigurationError),
    #[error("secret reference is invalid: {0}")]
    InvalidSecretReference(iws_utility::secret::SecretReferenceError),
    #[error("cannot read secret from terminal")]
    SecretPrompt(std::io::Error),
    #[error("credential value must not be empty")]
    EmptySecret,
    #[error("credential confirmation did not match")]
    SecretMismatch,
    #[error("credential store operation failed: {0}")]
    SecretStore(SecretStoreError),
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use iws_ipp::obligation::{ConstructionObligation, ObligationStatus};

    fn obligation(status: ObligationStatus, mandatory: bool) -> ConstructionObligation {
        ConstructionObligation {
            obligation_id: "test-obligation".to_owned(),
            source_ref: "test".to_owned(),
            applies_to: vec!["test-channel".to_owned()],
            owner: "test".to_owned(),
            requirement: "test requirement".to_owned(),
            verification_method: "test fixture".to_owned(),
            acceptance_criterion: "test criterion".to_owned(),
            status,
            evidence_refs: Vec::new(),
            mandatory,
            undischarged_assumption: None,
            activation_restriction: None,
        }
    }

    fn definition_with_supplement(sha256: Option<String>) -> iws_ipp::definition::NodeDefinition {
        let mut definition = iws_ipp::validation::validate_json(include_bytes!(
            "../../../examples/ipp.offline.json"
        ))
        .unwrap()
        .definition;
        let channel_ids = definition
            .channels
            .iter()
            .map(|channel| channel.channel_id.clone())
            .collect();
        definition.system_engineering = Some(iws_ipp::definition::SystemEngineering {
            supplements: vec![iws_ipp::definition::SupplementReference {
                supplement_id: iws_ipp::definition::SupplementId::Agentic,
                version: "0.01".to_owned(),
                path: "agentic.md".to_owned(),
                sha256,
                channel_ids,
            }],
        });
        definition
    }

    #[test]
    fn optional_unresolved_obligations_do_not_block_activation() {
        for status in [
            ObligationStatus::Conditional,
            ObligationStatus::Unsupported,
            ObligationStatus::Conflicting,
        ] {
            assert!(require_activatable(&[obligation(status, false)]).is_ok());
        }
    }

    #[test]
    fn mandatory_conditional_obligations_block_activation() {
        assert!(matches!(
            require_activatable(&[obligation(ObligationStatus::Conditional, true)]),
            Err(SystemError::ConditionalConstruction)
        ));
    }

    #[test]
    fn mandatory_unsupported_or_conflicting_obligations_are_rejected() {
        for status in [ObligationStatus::Unsupported, ObligationStatus::Conflicting] {
            assert!(matches!(
                require_activatable(&[obligation(status, true)]),
                Err(SystemError::RejectedConstruction)
            ));
        }
    }

    #[test]
    fn supplement_verification_records_actual_digest_without_a_pin() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("agentic.md"), b"abc").unwrap();
        let ipp_path = root.path().join("ipp.json");
        let expected_digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

        let evidence = verify_supplements(&definition_with_supplement(None), &ipp_path).unwrap();
        assert_eq!(evidence.len(), 1);
        assert_eq!(evidence[0].supplement_id, "ipp.supplement.agentic");
        assert_eq!(evidence[0].version, "0.01");
        assert_eq!(evidence[0].path, "agentic.md");
        assert_eq!(evidence[0].actual_sha256, expected_digest);

        let pinned = definition_with_supplement(Some(expected_digest.to_ascii_uppercase()));
        assert_eq!(
            verify_supplements(&pinned, &ipp_path).unwrap()[0].actual_sha256,
            expected_digest
        );
    }

    #[test] // iws-system verify the current Agentic release without dropping legacy support 2026-12-29-19-01
    fn supplement_verification_accepts_agentic_v0_0_3() { // iws-system keep current Agentic declarations constructible 2026-12-29-19-01
        let root = tempfile::tempdir().unwrap(); // iws-system provide a local supplement fixture 2026-12-29-19-01
        std::fs::write(root.path().join("agentic.md"), b"current").unwrap(); // iws-system satisfy the existing resource read 2026-12-29-19-01
        let mut definition = definition_with_supplement(None); // iws-system reuse the supported Agentic declaration fixture 2026-12-29-19-01
        definition.system_engineering.as_mut().unwrap().supplements[0].version = "0.0.3".to_owned(); // iws-system select the current supplement release 2026-12-29-19-01
        let evidence = verify_supplements(&definition, &root.path().join("ipp.json")).unwrap(); // iws-system exercise normal construction verification 2026-12-29-19-01
        assert_eq!(evidence[0].version, "0.0.3"); // iws-system record the declared current version 2026-12-29-19-01
    } // iws-system finish current-version verification regression 2026-12-29-19-01

    #[test]
    fn supplement_verification_rejects_a_mismatched_pin() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("agentic.md"), b"abc").unwrap();

        let result = verify_supplements(
            &definition_with_supplement(Some("00".repeat(32))),
            &root.path().join("ipp.json"),
        );
        assert!(matches!(
            result,
            Err(SystemError::SupplementDigestMismatch(_))
        ));
    }

    #[tokio::test]
    async fn unresolved_agent_resources_fail_before_database_open() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("Cargo.toml"), "[workspace]\n").unwrap(); // iws-system identify the activation fixture as a workspace 2026-12-03-20-02
        for module in ["IWS_Agent", "IWS_IPP", "IWS_System", "IWS_UI"] { // iws-system enable workspace-root discovery in the fixture 2026-12-03-20-02
            std::fs::create_dir_all(root.path().join(module)).unwrap(); // iws-system create only fixture module roots 2026-12-03-20-02
        } // iws-system finish fixture workspace setup 2026-12-03-20-02
        let active_profile_path = root.path().join("IWS_System/runtime/active_profile.json"); // iws-system identify the previously active profile snapshot 2026-12-03-20-02
        std::fs::create_dir_all(active_profile_path.parent().unwrap()).unwrap(); // iws-system create the existing profile snapshot parent 2026-12-03-20-02
        let previous_profile = b"{\"profile_id\":\"previous\"}"; // iws-system retain a sentinel for preservation assertions 2026-12-03-20-02
        std::fs::write(&active_profile_path, previous_profile).unwrap(); // iws-system establish the previously active profile record 2026-12-03-20-02
        let mut settings: iws_settings::DeploymentSettings =
            toml::from_str(include_str!("../../../examples/deployment.offline.toml")).unwrap();
        settings.ipp_definition_path = PathBuf::from("ipp.json");
        settings.agent_manifest_path = PathBuf::from("agent.json");
        settings.data_directory = PathBuf::from("data");
        settings.agents.clear();
        std::fs::write(
            root.path().join("deployment.toml"),
            toml::to_string(&settings).unwrap(),
        )
        .unwrap();

        let mut definition: serde_json::Value =
            serde_json::from_str(include_str!("../../../examples/ipp.offline.json")).unwrap();
        definition
            .as_object_mut()
            .unwrap()
            .remove("system_engineering");
        std::fs::write(
            root.path().join("ipp.json"),
            serde_json::to_vec(&definition).unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.path().join("agent.json"),
            include_str!("../../../examples/agent.offline.json"),
        )
        .unwrap();

        let result = super::prepare(root.path().join("deployment.toml")).await;
        let error = match result {
            Err(error) => error,
            Ok(_) => panic!("missing Agent resources must block activation"),
        };
        assert!(matches!(error, SystemError::AgentResourceRead { .. }));
        assert!(!root.path().join("data").exists());
        for relative in [ // iws-system verify failed preflight did not create activation directories 2026-12-03-20-02
            "IWS_Agent/runtime", // iws-system check the Agent runtime output directory 2026-12-03-20-02
            "IWS_Agent/IWS_IPP_Agent_core/runtime", // iws-system check the Agent-core runtime output directory 2026-12-03-20-02
            "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime", // iws-system check the Agent-tools runtime output directory 2026-12-03-20-02
            "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime", // iws-system check the advanced-tools runtime output directory 2026-12-03-20-02
            "IWS_IPP/runtime", // iws-system check the IPP runtime output directory 2026-12-03-20-02
            "IWS_UI/runtime", // iws-system check the UI runtime output directory 2026-12-03-20-02
        ] { // iws-system finish the activation-directory test list 2026-12-03-20-02
            assert!(!root.path().join(relative).exists(), "{relative}"); // iws-system confirm mandatory preflight failure has no runtime artifacts 2026-12-03-20-02
        } // iws-system finish activation-directory assertions 2026-12-03-20-02
        assert_eq!(std::fs::read(active_profile_path).unwrap(), previous_profile); // iws-system preserve the previous active profile on preflight failure 2026-12-03-20-02
    }

    #[tokio::test] // iws-system verify failed snapshot activation releases resources and preserves profile state 2026-12-03-20-02
    async fn failed_snapshot_activation_releases_listener_and_preserves_active_profile() { // iws-system test late startup failure with isolated offline resources 2026-12-03-20-02
        let root = tempfile::tempdir().unwrap(); // iws-system isolate startup side effects in a temporary workspace 2026-12-03-20-02
        std::fs::write(root.path().join("Cargo.toml"), "[workspace]\n").unwrap(); // iws-system enable workspace-root discovery in the fixture 2026-12-03-20-02
        for module in ["IWS_Agent", "IWS_IPP", "IWS_System", "IWS_UI"] { // iws-system create the minimum workspace layout 2026-12-03-20-02
            std::fs::create_dir_all(root.path().join(module)).unwrap(); // iws-system prepare one temporary module root 2026-12-03-20-02
        } // iws-system finish temporary workspace layout 2026-12-03-20-02
        let profile_directory = root.path().join("IWS_System/runtime/profiles"); // iws-system keep generated profile inputs in the isolated workspace 2026-12-03-20-02
        crate::facilitation::initialize_profiles(&profile_directory, root.path()).unwrap(); // iws-system prepare valid deterministic Agent resources 2026-12-03-20-02
        let instruction_directory = root.path().join("IWS_Agent/IWS_IPP_and_Agent_instructions"); // iws-system isolate family instructions for local Agent construction 2026-12-03-20-02
        std::fs::create_dir_all(&instruction_directory).unwrap(); // iws-system create the temporary instruction resource directory 2026-12-03-20-02
        for (file, contents) in [ // iws-system provide local fixture copies of the four required Agent prompts 2026-12-03-20-02
            ("claude_prompt.md", include_str!("../../../IWS_Agent/IWS_IPP_and_Agent_instructions/claude_prompt.md")), // iws-system load the checked-in Claude prompt fixture 2026-12-03-20-02
            ("codex_prompt.md", include_str!("../../../IWS_Agent/IWS_IPP_and_Agent_instructions/codex_prompt.md")), // iws-system load the checked-in Codex prompt fixture 2026-12-03-20-02
            ("copilot_prompt.md", include_str!("../../../IWS_Agent/IWS_IPP_and_Agent_instructions/copilot_prompt.md")), // iws-system load the checked-in Copilot prompt fixture 2026-12-03-20-02
            ("grok_prompt.md", include_str!("../../../IWS_Agent/IWS_IPP_and_Agent_instructions/grok_prompt.md")), // iws-system load the checked-in Grok prompt fixture 2026-12-03-20-02
        ] { // iws-system finish the isolated prompt fixture list 2026-12-03-20-02
            std::fs::write(instruction_directory.join(file), contents).unwrap(); // iws-system keep Agent construction within the temporary workspace 2026-12-03-20-02
        } // iws-system finish temporary Agent prompt setup 2026-12-03-20-02
        let ipp_path = profile_directory.join("ipp.agents.json"); // iws-system select the generated IPP declaration 2026-12-03-20-02
        let mut definition: serde_json::Value = serde_json::from_slice(&std::fs::read(&ipp_path).unwrap()).unwrap(); // iws-system load only the fixture declaration 2026-12-03-20-02
        definition.as_object_mut().unwrap().remove("system_engineering"); // iws-system keep the fixture independent of external supplement files 2026-12-03-20-02
        std::fs::write(&ipp_path, serde_json::to_vec(&definition).unwrap()).unwrap(); // iws-system persist the self-contained fixture declaration 2026-12-03-20-02
        let offline_path = profile_directory.join("deployment.offline.toml"); // iws-system select the generated deterministic profile 2026-12-03-20-02
        let mut settings = DeploymentSettings::parse_toml(&std::fs::read_to_string(&offline_path).unwrap()).unwrap(); // iws-system load offline startup settings without a provider 2026-12-03-20-02
        settings.profile_id = "candidate-profile".to_owned(); // iws-system distinguish the candidate from the prior active profile 2026-12-03-20-02
        settings.env_file = None; // iws-system prevent external environment credentials in the fixture 2026-12-03-20-02
        settings.data_directory = root.path().join("runtime-data"); // iws-system isolate the temporary audit store 2026-12-03-20-02
        settings.server.host = "127.0.0.1".to_owned(); // iws-system bind only to a loopback test address 2026-12-03-20-02
        let reservation = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap(); // iws-system reserve a deterministic free listener port 2026-12-03-20-02
        let port = reservation.local_addr().unwrap().port(); // iws-system retain the temporary listener port 2026-12-03-20-02
        drop(reservation); // iws-system release the reservation before startup 2026-12-03-20-02
        settings.server.port = port; // iws-system configure the startup listener for cleanup verification 2026-12-03-20-02
        let candidate_path = profile_directory.join("deployment.candidate.toml"); // iws-system persist the candidate profile in the fixture 2026-12-03-20-02
        std::fs::write(&candidate_path, toml::to_string(&settings).unwrap()).unwrap(); // iws-system make the candidate profile available to prepare 2026-12-03-20-02
        for relative in [ // iws-system remove initialization-only runtime directories before activation 2026-12-03-20-02
            "IWS_Agent/runtime", // iws-system reset the Agent snapshot destination 2026-12-03-20-02
            "IWS_Agent/IWS_IPP_Agent_core/runtime", // iws-system reset the Agent-core snapshot destination 2026-12-03-20-02
            "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime", // iws-system reset the Agent-tools snapshot destination 2026-12-03-20-02
            "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime", // iws-system reset the advanced-tools snapshot destination 2026-12-03-20-02
            "IWS_IPP/runtime", // iws-system reset the IPP snapshot destination 2026-12-03-20-02
            "IWS_UI/runtime", // iws-system reset the UI snapshot destination 2026-12-03-20-02
        ] { // iws-system finish the runtime-directory reset list 2026-12-03-20-02
            std::fs::remove_dir_all(root.path().join(relative)).unwrap(); // iws-system remove only the named directories under the temporary fixture 2026-12-03-20-02
        } // iws-system finish runtime-directory reset 2026-12-03-20-02
        let active_profile_path = root.path().join("IWS_System/runtime/active_profile.json"); // iws-system identify the previously committed profile snapshot 2026-12-03-20-02
        let previous_profile = b"{\"profile_id\":\"previous-profile\"}"; // iws-system retain a sentinel profile payload 2026-12-03-20-02
        std::fs::write(&active_profile_path, previous_profile).unwrap(); // iws-system establish the old profile before candidate activation 2026-12-03-20-02
        let blocked_ui_runtime = root.path().join("IWS_UI/runtime"); // iws-system choose the final staged resource parent as a deterministic fault 2026-12-03-20-02
        std::fs::write(&blocked_ui_runtime, b"not a directory").unwrap(); // iws-system force a late artifact staging failure without external services 2026-12-03-20-02

        let error = match prepare(&candidate_path).await { // iws-system activate the candidate until the injected snapshot fault 2026-12-03-20-02
            Err(error) => error, // iws-system retain the expected late activation error 2026-12-03-20-02
            Ok(_) => panic!("a blocked runtime artifact parent must fail activation"), // iws-system reject unexpected successful startup 2026-12-03-20-02
        }; // iws-system finish the failed activation call 2026-12-03-20-02
        assert!(matches!(&error, SystemError::RuntimeDirectory(_)), "{error:?}"); // iws-system require the injected runtime artifact fault 2026-12-03-20-02
        assert_eq!(std::fs::read(&active_profile_path).unwrap(), previous_profile); // iws-system preserve the prior active profile after failed startup 2026-12-03-20-02
        assert_eq!(std::fs::read(&blocked_ui_runtime).unwrap(), b"not a directory"); // iws-system preserve the unrelated blocking fixture file 2026-12-03-20-02
        for relative in [ // iws-system verify all previously absent snapshot directories were cleaned 2026-12-03-20-02
            "IWS_Agent/runtime", // iws-system verify Agent staging cleanup 2026-12-03-20-02
            "IWS_Agent/IWS_IPP_Agent_core/runtime", // iws-system verify Agent-core staging cleanup 2026-12-03-20-02
            "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime", // iws-system verify Agent-tools staging cleanup 2026-12-03-20-02
            "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime", // iws-system verify advanced-tools staging cleanup 2026-12-03-20-02
            "IWS_IPP/runtime", // iws-system verify IPP staging cleanup 2026-12-03-20-02
        ] { // iws-system finish staged-directory assertion list 2026-12-03-20-02
            assert!(!root.path().join(relative).exists(), "{relative}"); // iws-system confirm no failed snapshot directory remains 2026-12-03-20-02
        } // iws-system finish staged-directory cleanup assertions 2026-12-03-20-02
        let rebound = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap(); // iws-system prove the failed startup dropped its listener 2026-12-03-20-02
        drop(rebound); // iws-system release the test's listener probe 2026-12-03-20-02
    } // iws-system finish partial startup cleanup regression 2026-12-03-20-02

    #[test] // iws-system verify inspection does not activate providers or runtime resources 2026-12-03-18-02
    fn inspection_is_read_only_for_provider_profiles() { // iws-system protect validation from startup side effects 2026-12-03-18-02
        let root = tempfile::tempdir().unwrap(); // iws-system isolate inspection side-effect assertions 2026-12-03-18-00
        std::fs::write(root.path().join("Cargo.toml"), "[workspace]\n").unwrap(); // iws-system make the fixture discoverable as a workspace 2026-12-03-18-00
        let profile_directory = root.path().join("IWS_System/runtime/profiles"); // iws-system keep generated profile inputs under the fixture 2026-12-03-18-00
        crate::facilitation::initialize_profiles(&profile_directory, root.path()).unwrap(); // iws-system prepare valid Agent inspection inputs 2026-12-03-18-00
        let runtime_directories = [ // iws-system track activation-only runtime directories 2026-12-03-18-00
            "IWS_Agent/runtime", // iws-system track Agent snapshots 2026-12-03-18-00
            "IWS_Agent/IWS_IPP_Agent_core/runtime", // iws-system track Agent-core snapshots 2026-12-03-18-00
            "IWS_Agent/IWS_IPP_Agent_basic_tools/runtime", // iws-system track basic-tool snapshots 2026-12-03-18-00
            "IWS_Aresenal/IWS_Agent_Advanced_Tools/runtime", // iws-system track advanced-tool snapshots 2026-12-03-18-00
            "IWS_IPP/runtime", // iws-system track IPP snapshots 2026-12-03-18-00
            "IWS_UI/runtime", // iws-system track UI snapshots 2026-12-03-18-00
        ]; // iws-system finish the activation-only path list 2026-12-03-18-00
        for relative in runtime_directories { // iws-system remove setup-only runtime directories before inspection 2026-12-03-18-00
            std::fs::remove_dir_all(root.path().join(relative)).unwrap(); // iws-system establish an observable no-creation baseline 2026-12-03-18-00
        } // iws-system finish resetting activation-only paths 2026-12-03-18-00
        let ipp_path = profile_directory.join("ipp.agents.json"); // iws-system select the generated IPP declaration 2026-12-03-18-00
        let mut definition: serde_json::Value = serde_json::from_slice( // iws-system make supplement paths local to this fixture 2026-12-03-18-00
            &std::fs::read(&ipp_path).unwrap(), // iws-system read the generated declaration 2026-12-03-18-00
        ) // iws-system finish decoding the declaration 2026-12-03-18-00
        .unwrap(); // iws-system require a valid generated declaration 2026-12-03-18-00
        definition // iws-system remove optional external supplement references 2026-12-03-18-00
            .as_object_mut() // iws-system edit only the fixture's top-level declaration 2026-12-03-18-00
            .unwrap() // iws-system require an object declaration 2026-12-03-18-00
            .remove("system_engineering"); // iws-system keep the fixture independent of external documents 2026-12-03-18-00
        std::fs::write(&ipp_path, serde_json::to_vec(&definition).unwrap()).unwrap(); // iws-system persist the self-contained fixture declaration 2026-12-03-18-00
        let mut settings = DeploymentSettings::parse_toml( // iws-system load the generated local Agent profile 2026-12-03-18-00
            &std::fs::read_to_string(profile_directory.join("deployment.offline.toml")).unwrap(), // iws-system read the generated profile 2026-12-03-18-00
        ) // iws-system finish loading offline settings 2026-12-03-18-00
        .unwrap(); // iws-system require valid fixture settings 2026-12-03-18-00
        let provider_settings = DeploymentSettings::parse_toml(include_str!( // iws-system use the checked-in provider profile shape 2026-12-03-18-00
            "../../runtime/profiles/deployment.deepseek.toml" // iws-system select a provider-backed fixture profile 2026-12-03-18-00
        )) // iws-system finish parsing the provider profile 2026-12-03-18-00
        .unwrap(); // iws-system require a valid provider fixture 2026-12-03-18-00
        let mut provider = match provider_settings.model { // iws-system select only the provider model binding 2026-12-03-18-00
            iws_settings::ModelBindingSettings::Provider(provider) => provider, // iws-system require a provider-backed model 2026-12-03-18-00
            _ => panic!("provider fixture must select a provider model"), // iws-system fail clearly if the fixture changes 2026-12-03-18-00
        }; // iws-system finish selecting the provider model 2026-12-03-18-00
        provider.credential_ref = Some( // iws-system ensure runtime construction cannot find a credential 2026-12-03-18-00
            iws_utility::secret::SecretReference::parse("secret://env/UNSUPPORTED_TEST_CREDENTIAL").unwrap(), // iws-system use a deterministic unavailable test reference 2026-12-03-18-00
        ); // iws-system finish configuring the unavailable credential 2026-12-03-18-00
        settings.model = iws_settings::ModelBindingSettings::Provider(provider); // iws-system make provider construction observable if attempted 2026-12-03-18-00
        settings.env_file = None; // iws-system prevent environment-file credentials in the fixture 2026-12-03-18-00
        settings.profile_id = "inspection-provider".to_owned(); // iws-system assert the inspected profile identity 2026-12-03-18-00
        settings.data_directory = root.path().join("unopened-data"); // iws-system track forbidden database creation 2026-12-03-18-00
        let occupied_listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap(); // iws-system reserve a port to detect listener activation 2026-12-03-18-00
        settings.server.port = occupied_listener.local_addr().unwrap().port(); // iws-system make accidental listener startup fail deterministically 2026-12-03-18-00
        let profile_path = profile_directory.join("deployment.inspection.toml"); // iws-system keep inspected settings in the fixture 2026-12-03-18-00
        std::fs::write(&profile_path, toml::to_string(&settings).unwrap()).unwrap(); // iws-system persist the provider-backed inspection profile 2026-12-03-18-00

        let report = super::inspect(&profile_path).unwrap(); // iws-system inspect without opening runtime resources 2026-12-03-18-00

        assert_eq!(report.profile_id, "inspection-provider"); // iws-system report the affected profile identity 2026-12-03-18-00
        assert_eq!(report.node_id, "iws-agents"); // iws-system report the validated IPP node 2026-12-03-18-00
        assert_eq!(report.channel_ids.len(), 4); // iws-system report all generated Agent channels 2026-12-03-18-00
        assert!(!settings.data_directory.exists()); // iws-system ensure inspection did not create storage 2026-12-03-18-00
        for relative in runtime_directories { // iws-system ensure inspection did not create runtime folders 2026-12-03-18-00
            assert!(!root.path().join(relative).exists()); // iws-system ensure no activation snapshots can be written 2026-12-03-18-00
        } // iws-system finish runtime directory assertions 2026-12-03-18-00
        assert!(!root.path().join("IWS_System/runtime/active_profile.json").exists()); // iws-system ensure no active-profile snapshot was written 2026-12-03-18-00
        assert!(occupied_listener.local_addr().is_ok()); // iws-system retain the existing listener without binding a second one 2026-12-03-18-00
    } // iws-system finish the read-only inspection regression 2026-12-03-18-00

    #[test]
    fn profile_discovery_caps_candidates_and_reports_truncation() {
        let root = tempfile::tempdir().unwrap();
        for index in 0..40 {
            std::fs::write(root.path().join(format!("deployment.{index:02}.toml")), "").unwrap();
        }

        let discovery = discover_model_profiles(root.path());
        assert_eq!(discovery.paths.len(), MAX_DISCOVERED_MODEL_PROFILE_FILES);
        assert_eq!(discovery.diagnostics.len(), 1);
        assert_eq!(
            discovery.diagnostics[0].reason_code,
            ModelProfileDiagnosticCode::DiscoveryLimitReached
        );
        assert_eq!(discovery.diagnostics[0].profile_file, "additional-profiles");
    }

    #[tokio::test]
    async fn runtime_profile_limit_reports_unloaded_siblings() {
        let root = tempfile::tempdir().unwrap();
        let base = DeploymentSettings::parse_toml(include_str!(
            "../../../examples/deployment.offline.toml"
        ))
        .unwrap();
        let active_path = root.path().join("deployment.active.toml");
        let mut active_settings = base.clone();
        active_settings.profile_id = "active".to_owned();
        std::fs::write(&active_path, toml::to_string(&active_settings).unwrap()).unwrap();
        let active_path = active_path.canonicalize().unwrap();

        for index in 0..MAX_RUNTIME_MODEL_PROFILES {
            let mut profile = base.clone();
            profile.profile_id = format!("candidate-{index:02}");
            std::fs::write(
                root.path()
                    .join(format!("deployment.candidate-{index:02}.toml")),
                toml::to_string(&profile).unwrap(),
            )
            .unwrap();
        }

        let initial_profiles = BTreeMap::from([(
            "active".to_owned(),
            (
                "active-node".to_owned(),
                "deterministic".to_owned(),
                "offline".to_owned(),
            ),
        )]);
        let (profiles, diagnostics) = load_model_profiles(
            discover_model_profiles(root.path()),
            &active_path,
            root.path(),
            &active_settings,
            &["active"],
            "copilot",
            initial_profiles,
            |settings| async move {
                Ok((
                    settings.profile_id.clone(),
                    "copilot".to_owned(),
                    "deterministic".to_owned(),
                    "offline".to_owned(),
                ))
            },
        )
        .await;

        assert_eq!(profiles.len(), MAX_RUNTIME_MODEL_PROFILES);
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.reason_code == ModelProfileDiagnosticCode::ProfileLimitReached
                })
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn optional_profile_failures_are_redacted_and_valid_siblings_load() {
        let root = tempfile::tempdir().unwrap();
        let base = DeploymentSettings::parse_toml(include_str!(
            "../../../examples/deployment.offline.toml"
        ))
        .unwrap();
        let active_path = root.path().join("deployment.active.toml");
        let mut active_settings = base.clone();
        active_settings.profile_id = "active".to_owned();
        std::fs::write(&active_path, toml::to_string(&active_settings).unwrap()).unwrap();
        let active_path = active_path.canonicalize().unwrap();

        let write_profile = |file: &str, profile_id: &str| {
            let mut profile = base.clone();
            profile.profile_id = profile_id.to_owned();
            profile.model = iws_settings::ModelBindingSettings::Deterministic;
            std::fs::write(root.path().join(file), toml::to_string(&profile).unwrap()).unwrap();
        };
        write_profile("deployment.valid.toml", "valid-sibling");
        write_profile("deployment.missing.toml", "missing-credential");
        write_profile("deployment.binding.toml", "invalid-binding");
        write_profile("deployment.duplicate-a.toml", "duplicate-id");
        write_profile("deployment.duplicate-b.toml", "duplicate-id");
        write_profile("deployment.active-copy.toml", "active");
        std::fs::write(root.path().join("deployment.invalid.toml"), "[invalid").unwrap();
        std::fs::create_dir(root.path().join("deployment.unreadable.toml")).unwrap();

        let initial_profiles = BTreeMap::from([(
            "active".to_owned(),
            (
                "active-node".to_owned(),
                "deterministic".to_owned(),
                "offline".to_owned(),
            ),
        )]);
        let (profiles, diagnostics) = load_model_profiles(
            discover_model_profiles(root.path()),
            &active_path,
            root.path(),
            &active_settings,
            &["active"],
            "copilot",
            initial_profiles,
            |settings| async move {
                match settings.profile_id.as_str() {
                    "valid-sibling" => Ok((
                        "valid-node".to_owned(),
                        "copilot".to_owned(),
                        "deterministic".to_owned(),
                        "offline".to_owned(),
                    )),
                    "missing-credential" => Err(SystemError::ProviderSecretUnavailable),
                    "invalid-binding" => Err(SystemError::AgentBinding(
                        "fixture-secret-must-not-escape".to_owned(),
                    )),
                    _ => panic!("duplicate profiles must not be constructed"),
                }
            },
        )
        .await;

        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles["valid-sibling"].0, "valid-node");
        assert!(!profiles.contains_key("missing-credential"));
        assert!(!profiles.contains_key("duplicate-id"));
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.reason_code == ModelProfileDiagnosticCode::CredentialUnavailable
                })
                .count(),
            1
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.reason_code == ModelProfileDiagnosticCode::ReadFailed
                })
                .count(),
            1
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.reason_code == ModelProfileDiagnosticCode::InvalidConfiguration
                })
                .count(),
            2
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.reason_code == ModelProfileDiagnosticCode::DuplicateProfileId
                })
                .count(),
            3
        );
        assert!(diagnostics.iter().all(|diagnostic| {
            diagnostic.profile_file.len() <= MODEL_PROFILE_LABEL_LIMIT
                && diagnostic.profile_file.chars().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_')
                })
        }));
        let encoded = serde_json::to_string(&diagnostics).unwrap();
        assert!(!encoded.contains(root.path().to_str().unwrap()));
        assert!(!encoded.contains("fixture-secret-must-not-escape"));
    }

    #[tokio::test]
    async fn active_profile_missing_credentials_still_fails_prepare() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("Cargo.toml"), "[workspace]\n").unwrap();
        let profile_directory = root.path().join("IWS_System/runtime/profiles");
        crate::facilitation::initialize_profiles(&profile_directory, root.path()).unwrap();

        let ipp_path = profile_directory.join("ipp.agents.json");
        let mut definition: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&ipp_path).unwrap()).unwrap();
        definition
            .as_object_mut()
            .unwrap()
            .remove("system_engineering");
        std::fs::write(&ipp_path, serde_json::to_vec(&definition).unwrap()).unwrap();

        let offline_path = profile_directory.join("deployment.offline.toml");
        let mut settings =
            DeploymentSettings::parse_toml(&std::fs::read_to_string(offline_path).unwrap())
                .unwrap();
        settings.profile_id = "active-missing-credential".to_owned();
        settings.env_file = None;
        settings.data_directory = root.path().join("active-data");
        settings.model =
            iws_settings::ModelBindingSettings::Provider(iws_settings::ProviderSettings {
                provider: iws_llm::providers::ProviderKind::Deepseek,
                model_id: "deepseek-flash".to_owned(),
                api_type: iws_llm::providers::ApiType::ChatCompletions,
                endpoint: None,
                credential_ref: None,
                timeout_ms: 1000,
                max_response_bytes: 4096,
                max_input_bytes: 8192,
                max_output_tokens: 256,
                tool_calling: true,
                vision: false,
                thinking: false,
                supports_reasoning_effort: Vec::new(),
                reasoning_effort_format: None,
                default_reasoning_effort: None,
                input_cost_per_1k_tokens_usd: 0.0,
                output_cost_per_1k_tokens_usd: 0.0,
                pricing_known: true,
                pricing_ref: "deployment://test".to_owned(),
                structured_output: false,
            });
        std::fs::create_dir_all(&settings.data_directory).unwrap();
        settings.server.port = std::net::TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        if let iws_settings::ModelBindingSettings::Provider(binding) = &mut settings.model {
            binding.credential_ref = Some(
                iws_utility::secret::SecretReference::parse(
                    "secret://env/UNSUPPORTED_TEST_CREDENTIAL",
                )
                .unwrap(),
            );
        } else {
            panic!("generated provider profile must use a provider binding");
        }
        let active_path = profile_directory.join("deployment.active.toml");
        std::fs::write(&active_path, toml::to_string(&settings).unwrap()).unwrap();

        let error = match prepare(&active_path).await {
            Err(error) => error,
            Ok(_) => panic!("the active profile must fail when its credential is unavailable"),
        };
        assert!(matches!(error, SystemError::ProviderSecretUnavailable));
    }
}
