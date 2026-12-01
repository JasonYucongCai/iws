use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use crate::si_workbench::IwsSiTools;
use iws_agent_core::instruction_pointer::AgentKind;
use iws_agent_tools::{ReplayPolicy, ToolDescriptor, ToolFault, ToolProvider};
use iws_agentic::manifest::{ToolContract, UntrustedInputKind};
use iws_knowledge_graph::{database as knowledge_graph_database, provider::KnowledgeGraphTools};
use iws_multi_agent_construct::provider::IwsMultiAgentTools;
use iws_news_monitor::{
    AppConfig as NewsAppConfig, AppState as NewsAppState, Database as NewsDatabase,
    config::build_http_client as build_news_http_client,
    provider::{NewsMonitorTools, POLL_ONCE_TOOL_ID, SOURCES_TOOL_ID, STATUS_TOOL_ID},
    server::render_dashboard_representation,
};
use iws_recursive_improvement::RecursiveImprovementTools;
use iws_si_construct::{SiConstructTools, VERIFY_TOOL_ID as SI_CONSTRUCT_VERIFY_TOOL_ID};
use iws_spear::{FETCH_PUBLIC_SAMPLE_TOOL_ID, SpearTools};
use iws_system_utility::audit::SqliteAuditStore;
use iws_ui_connection::UiApplicationError;
use medical_image_graph::MedicalImageGraphTools;
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;

const OCR: &str = "arsenal_ocr";
const SPEAR: &str = "spear_catalog";
const RECURSIVE_IMPROVEMENT: &str = "arsenal_recursive_improvement";
const MEDICAL_IMAGE: &str = "arsenal_medical_image";
const MULTI_AGENT_CONSTRUCT: &str = "arsenal_multi_agent_construct";
const NEWS_MONITOR: &str = "arsenal_news_monitor";
const KNOWLEDGE_GRAPH: &str = "arsenal_knowledge_graph";
const SI_CONSTRUCT: &str = "arsenal_si_construct";
const IWS_SI: &str = "iws_si";
const OCR_ROOT: &str = "IWS_Aresenal/OCR_module_arsenal";
const OCR_RUNNER: &str = "RapidOCR_source_tools/rapidocr_tool.py";
const OCR_CODE: &str = r#"
import argparse, json, runpy, sys
from PIL import Image
with Image.open(sys.argv[2]) as image:
    if image.width * image.height > 25000000:
        raise ValueError('image too large')
    image.verify()
engine = runpy.run_path(sys.argv[1])['RapidTextOCR'](argparse.Namespace(threads=2))
result = engine(sys.argv[2])
print(json.dumps({'text': result['text'][:12000], 'review_required': True}))
"#;

pub(crate) struct Capabilities {
    store: Arc<SqliteAuditStore>,
    ocr_root: Option<PathBuf>,
    providers: Vec<(String, Arc<dyn ToolProvider>)>,
    ocr: AtomicBool,
    spear: AtomicBool,
    recursive_improvement: AtomicBool,
    medical_image: AtomicBool,
    multi_agent_construct: AtomicBool,
    news_monitor: AtomicBool,
    knowledge_graph: AtomicBool,
    si_construct: AtomicBool,
    iws_si: AtomicBool,
    si_workbench: Option<Arc<IwsSiTools>>,
    news_monitor_state: Option<NewsAppState>,
    updates: tokio::sync::Mutex<()>,
}

impl Capabilities {
    pub async fn open(
        store: Arc<SqliteAuditStore>,
        workspace: Option<&Path>,
    ) -> Result<Self, UiApplicationError> {
        let ocr_root = workspace.map(|path| path.join(OCR_ROOT)).filter(|path| {
            path.join(OCR_RUNNER).is_file()
                && std::fs::create_dir_all(path.join("runtime/inbox")).is_ok()
        });
        let mut providers: Vec<(String, Arc<dyn ToolProvider>)> = vec![
            (
                MEDICAL_IMAGE.to_owned(),
                Arc::new(MedicalImageGraphTools::new()),
            ),
            (
                MULTI_AGENT_CONSTRUCT.to_owned(),
                Arc::new(build_multi_agent_tools()),
            ),
        ];
        if let Some(provider) = workspace.and_then(|path| {
            RecursiveImprovementTools::open(path.join("IWS_Aresenal/recursive_improvement")).ok()
        }) {
            providers.push((RECURSIVE_IMPROVEMENT.to_owned(), Arc::new(provider)));
        }
        let si_workbench = workspace.and_then(|path| IwsSiTools::open(path).map(Arc::new));
        if let Some(provider) = &si_workbench {
            providers.push((IWS_SI.to_owned(), provider.clone()));
        }
        let mut news_monitor_state = None;
        if let Some(workspace) = workspace {
            if let Some(provider) = open_spear(workspace) {
                providers.push((SPEAR.to_owned(), provider));
            }
            if let Some(state) = open_news_monitor(workspace).await {
                providers.push((
                    NEWS_MONITOR.to_owned(),
                    Arc::new(NewsMonitorTools::new(state.clone())),
                ));
                news_monitor_state = Some(state);
            }
            if let Some(provider) = open_knowledge_graph(workspace) {
                providers.push((KNOWLEDGE_GRAPH.to_owned(), provider));
            }
            if let Some(provider) = open_si_construct(workspace) {
                providers.push((SI_CONSTRUCT.to_owned(), provider));
            }
        }
        Ok(Self {
            ocr: AtomicBool::new(store.local_preference(OCR.into()).await?),
            spear: AtomicBool::new(store.local_preference(SPEAR.into()).await?),
            recursive_improvement: AtomicBool::new(
                store.local_preference(RECURSIVE_IMPROVEMENT.into()).await?,
            ),
            medical_image: AtomicBool::new(store.local_preference(MEDICAL_IMAGE.into()).await?),
            multi_agent_construct: AtomicBool::new(
                store.local_preference(MULTI_AGENT_CONSTRUCT.into()).await?,
            ),
            news_monitor: AtomicBool::new(store.local_preference(NEWS_MONITOR.into()).await?),
            knowledge_graph: AtomicBool::new(store.local_preference(KNOWLEDGE_GRAPH.into()).await?),
            si_construct: AtomicBool::new(store.local_preference(SI_CONSTRUCT.into()).await?),
            iws_si: AtomicBool::new(store.local_preference(IWS_SI.into()).await?),
            si_workbench,
            news_monitor_state,
            store,
            ocr_root,
            providers,
            updates: tokio::sync::Mutex::new(()),
        })
    }

    fn available(&self, id: &str) -> bool {
        match id {
            OCR => self.ocr_root.is_some(),
            SPEAR => true,
            RECURSIVE_IMPROVEMENT
            | MEDICAL_IMAGE
            | MULTI_AGENT_CONSTRUCT
            | NEWS_MONITOR
            | KNOWLEDGE_GRAPH
            | SI_CONSTRUCT
            | IWS_SI => self.provider_for_capability(id).is_some(),
            _ => false,
        }
    }

    fn flag(&self, id: &str) -> Option<&AtomicBool> {
        match id {
            OCR => Some(&self.ocr),
            SPEAR => Some(&self.spear),
            RECURSIVE_IMPROVEMENT => Some(&self.recursive_improvement),
            MEDICAL_IMAGE => Some(&self.medical_image),
            MULTI_AGENT_CONSTRUCT => Some(&self.multi_agent_construct),
            NEWS_MONITOR => Some(&self.news_monitor),
            KNOWLEDGE_GRAPH => Some(&self.knowledge_graph),
            SI_CONSTRUCT => Some(&self.si_construct),
            IWS_SI => Some(&self.iws_si),
            _ => None,
        }
    }

    pub(crate) fn enabled(&self, id: &str) -> bool {
        self.available(id)
            && self
                .flag(id)
                .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    pub fn status(&self) -> Value {
        json!(
            [
                OCR,
                SPEAR,
                RECURSIVE_IMPROVEMENT,
                MEDICAL_IMAGE,
                MULTI_AGENT_CONSTRUCT,
                NEWS_MONITOR,
                KNOWLEDGE_GRAPH,
                SI_CONSTRUCT,
                IWS_SI
            ]
            .map(
                |id| json!({"id": id, "available": self.available(id), "enabled": self.enabled(id)})
            )
        )
    }

    pub async fn set(&self, id: String, enabled: bool) -> Result<Value, UiApplicationError> {
        let flag = self.flag(&id).ok_or(UiApplicationError::NotFound)?;
        if enabled && !self.available(&id) {
            return Err(UiApplicationError::Unavailable);
        }
        let _update = self.updates.lock().await;
        self.store.set_local_preference(id, enabled).await?;
        flag.store(enabled, Ordering::Release);
        Ok(self.status())
    }

    pub async fn run(&self, id: &str, input: &str) -> Result<Value, UiApplicationError> {
        let result = match id {
            OCR => {
                recognize(
                    self.ocr_root
                        .as_deref()
                        .ok_or(UiApplicationError::Unavailable)?,
                    input,
                )
                .await
            }
            SPEAR => self.run_spear(input).await,
            NEWS_MONITOR => self.run_news_monitor(input).await,
            KNOWLEDGE_GRAPH => self.run_knowledge_graph(input).await,
            SI_CONSTRUCT => self.run_si_construct(input).await,
            IWS_SI => self.run_iws_si(input).await,
            _ => return Err(UiApplicationError::NotFound),
        };
        Ok(result.unwrap_or_else(|error| json!({"error": error.to_string()})))
    }

    fn provider_for_capability(&self, capability: &str) -> Option<&Arc<dyn ToolProvider>> {
        self.providers
            .iter()
            .find(|(id, _)| id == capability)
            .map(|(_, provider)| provider)
    }

    async fn invoke_provider(
        &self,
        capability: &str,
        tool_id: &str,
        request: Value,
    ) -> Result<Value, ToolFault> {
        let provider = self
            .provider_for_capability(capability)
            .ok_or(ToolFault::NotFound)?;
        provider.invoke(tool_id, request).await
    }

    async fn run_news_monitor(&self, action: &str) -> Result<Value, ToolFault> {
        if action == "dashboard" {
            let state = self
                .news_monitor_state
                .as_ref()
                .ok_or(ToolFault::NotFound)?;
            let html = render_dashboard_representation(state)
                .await
                .map_err(|_| ToolFault::ExecutionFailed)?;
            return Ok(json!({"text":html}));
        }
        let tool_id = match action {
            "status" => STATUS_TOOL_ID,
            "sources" => SOURCES_TOOL_ID,
            "fetch" => POLL_ONCE_TOOL_ID,
            _ => return Err(ToolFault::InvalidRequest),
        };
        let result = self
            .invoke_provider(NEWS_MONITOR, tool_id, json!({}))
            .await?;
        if action == "dashboard" {
            let html = result
                .get("html")
                .and_then(Value::as_str)
                .ok_or(ToolFault::InvalidResult)?;
            return Ok(json!({"text":html}));
        }
        Ok(
            json!({"text":serde_json::to_string_pretty(&result).map_err(|_| ToolFault::InvalidResult)?}),
        )
    }

    async fn run_spear(&self, input: &str) -> Result<Value, ToolFault> {
        if let Some(dataset) = input.strip_prefix("fetch:") {
            if !matches!(
                dataset,
                "bls_cpi_2024" | "qcew_ca_2024_q1" | "owid_life_expectancy"
            ) {
                return Err(ToolFault::InvalidRequest);
            }
            let result = self
                .invoke_provider(
                    SPEAR,
                    FETCH_PUBLIC_SAMPLE_TOOL_ID,
                    json!({"dataset":dataset}),
                )
                .await?;
            return Ok(json!({
                "text":serde_json::to_string_pretty(&result).map_err(|_| ToolFault::InvalidResult)?
            }));
        }
        spear(input)
    }

    async fn run_knowledge_graph(&self, input: &str) -> Result<Value, ToolFault> {
        let (tool_id, request) = if input == "overview" {
            (iws_knowledge_graph::provider::INFO_TOOL_ID, json!({}))
        } else if let Some(selector) = input.strip_prefix("read:") {
            if selector.trim().is_empty() {
                return Err(ToolFault::InvalidRequest);
            }
            (
                iws_knowledge_graph::provider::READ_DOCUMENT_TOOL_ID,
                json!({"selector":selector.trim()}),
            )
        } else {
            let (action, selector) = input.split_once(':').ok_or(ToolFault::InvalidRequest)?;
            match action {
                "search" if !selector.trim().is_empty() => (
                    iws_knowledge_graph::provider::SEARCH_TOOL_ID,
                    json!({"query":selector.trim(),"limit":20}),
                ),
                "view" if !selector.trim().is_empty() => (
                    iws_knowledge_graph::provider::VIEW_TOOL_ID,
                    json!({"anchor":selector.trim(),"depth":1,"direction":"both","kind":"all"}),
                ),
                "graph" if !selector.trim().is_empty() => (
                    iws_knowledge_graph::provider::VIEW_TOOL_ID,
                    serde_json::from_str(selector).map_err(|_| ToolFault::InvalidRequest)?,
                ),
                _ => return Err(ToolFault::InvalidRequest),
            }
        };
        let result = self
            .invoke_provider(KNOWLEDGE_GRAPH, tool_id, request)
            .await?;
        Ok(
            json!({"text":serde_json::to_string_pretty(&result).map_err(|_| ToolFault::InvalidResult)?}),
        )
    }

    async fn run_si_construct(&self, action: &str) -> Result<Value, ToolFault> {
        if action != "verify" {
            return Err(ToolFault::InvalidRequest);
        }
        let result = self
            .invoke_provider(SI_CONSTRUCT, SI_CONSTRUCT_VERIFY_TOOL_ID, json!({}))
            .await?;
        Ok(
            json!({"text":serde_json::to_string_pretty(&result).map_err(|_| ToolFault::InvalidResult)?}),
        )
    }

    async fn run_iws_si(&self, input: &str) -> Result<Value, ToolFault> {
        self.si_workbench
            .as_ref()
            .ok_or(ToolFault::NotFound)?
            .run_ui(input)
            .await
    }
}

pub(crate) struct CapabilityTools {
    inner: Arc<dyn ToolProvider>,
    state: Arc<Capabilities>,
    providers: Vec<(String, Arc<dyn ToolProvider>)>,
    descriptors: Vec<ToolDescriptor>,
}

impl CapabilityTools {
    pub fn attach(
        inner: Arc<dyn ToolProvider>,
        state: Arc<Capabilities>,
        manifest: &mut iws_agentic::manifest::AgentManifest,
    ) -> Self {
        let mut descriptors = inner.descriptors().to_vec();
        let providers = state.providers.clone();
        for descriptor in [
            descriptor(
                OCR,
                "Extract text from an image in the local OCR inbox. Input is a filename, not a path.",
                "filename",
                json!({"type":"string","minLength":1,"maxLength":200}),
                "text",
            ),
            descriptor(
                SPEAR,
                "Read Spear's local data source catalog. This does not fetch live data or run forecasts.",
                "catalog",
                json!({"enum":["overview","usa","china","global","realtime"]}),
                "markdown",
            ),
        ] {
            register_tool_contract(manifest, &descriptor);
            descriptors.push(descriptor);
        }
        for (_, provider) in &providers {
            for descriptor in provider.descriptors() {
                register_tool_contract(manifest, descriptor);
                descriptors.push(descriptor.clone());
            }
        }
        if !manifest
            .prompt_contract
            .untrusted_inputs
            .contains(&UntrustedInputKind::ToolResults)
        {
            manifest
                .prompt_contract
                .untrusted_inputs
                .push(UntrustedInputKind::ToolResults);
        }
        Self {
            inner,
            state,
            providers,
            descriptors,
        }
    }

    fn provider_for<'a>(&'a self, tool_id: &str) -> Option<(&'a str, &'a Arc<dyn ToolProvider>)> {
        self.providers
            .iter()
            .find(|(_, provider)| {
                provider
                    .descriptors()
                    .iter()
                    .any(|descriptor| descriptor.tool_id == tool_id)
            })
            .map(|(capability, provider)| (capability.as_str(), provider))
    }
}

fn build_multi_agent_tools() -> IwsMultiAgentTools {
    let agent_ids = AgentKind::ALL
        .into_iter()
        .map(|kind| format!("iws-{}", kind.id()))
        .collect::<Vec<_>>();
    IwsMultiAgentTools::new(agent_ids).expect("the built-in IWS agent registry is valid")
}

fn open_spear(workspace: &Path) -> Option<Arc<dyn ToolProvider>> {
    let spear_root = workspace.join("IWS_Spear").join("Spear");
    if !spear_root.join("Cargo.toml").is_file() {
        return None;
    }
    Some(Arc::new(SpearTools::new(spear_root).ok()?))
}

async fn open_news_monitor(workspace: &Path) -> Option<NewsAppState> {
    let root = workspace.join("IWS_Aresenal").join("news_monitor");
    if !root.join("_tools").join("Cargo.toml").is_file() {
        return None;
    }
    let mut config = NewsAppConfig::from_env().ok()?;
    config.ai = None;
    let database = NewsDatabase::new(config.database_path.clone());
    database.initialize().await.ok()?;
    let client = build_news_http_client().ok()?;
    Some(NewsAppState::new(config, database, client))
}

fn open_knowledge_graph(workspace: &Path) -> Option<Arc<dyn ToolProvider>> {
    let construct_root = workspace.join("IWS_SI/SI_construct").canonicalize().ok()?;
    let database_path = construct_root.join("_CFA/L1_V1/corpus.sqlite").canonicalize().ok()?;
    if !database_path.starts_with(&construct_root) || !database_path.is_file() {
        return None;
    }
    if knowledge_graph_database::open_database(&database_path, false).is_err() {
        return None;
    }
    Some(Arc::new(KnowledgeGraphTools::new(database_path)))
}

fn open_si_construct(workspace: &Path) -> Option<Arc<dyn ToolProvider>> {
    let manifest = workspace
        .join("IWS_SI")
        .join("SI_construct_construction_tools")
        .join("conversion_manifest.json");
    manifest
        .is_file()
        .then(|| Arc::new(SiConstructTools::new(workspace.to_path_buf())) as Arc<dyn ToolProvider>)
}

fn register_tool_contract(
    manifest: &mut iws_agentic::manifest::AgentManifest,
    descriptor: &ToolDescriptor,
) {
    if manifest
        .tool_contracts
        .iter()
        .any(|contract| contract.tool_id == descriptor.tool_id)
    {
        return;
    }
    manifest.tool_contracts.push(ToolContract {
        tool_id: descriptor.tool_id.clone(),
        version: descriptor.version.clone(),
        request_schema_ref: format!("rust-tool://{}/input", descriptor.tool_id),
        result_schema_ref: format!("rust-tool://{}/output", descriptor.tool_id),
        authority_scope: descriptor.authority_scope.clone(),
        replay_policy: match descriptor.replay_policy {
            ReplayPolicy::Idempotent => iws_agentic::manifest::ReplayPolicy::Idempotent,
            ReplayPolicy::NonIdempotent => iws_agentic::manifest::ReplayPolicy::NonIdempotent,
            ReplayPolicy::Unknown => iws_agentic::manifest::ReplayPolicy::Unknown,
        },
    });
}

fn descriptor(
    id: &str,
    description: &str,
    field: &str,
    field_schema: Value,
    result: &str,
) -> ToolDescriptor {
    ToolDescriptor {
        tool_id: id.into(),
        version: "1".into(),
        description: description.into(),
        request_schema: json!({"type":"object", "required":[field], "properties":{(field):field_schema}, "additionalProperties":false}),
        result_schema: json!({"type":"object", "required":[result], "properties":{(result):{"type":"string"}, "review_required":{"type":"boolean"}}, "additionalProperties":false}),
        authority_scope: "workspace_read".into(),
        replay_policy: ReplayPolicy::Idempotent,
    }
}

#[async_trait::async_trait]
impl ToolProvider for CapabilityTools {
    fn descriptors(&self) -> &[ToolDescriptor] {
        &self.descriptors
    }

    fn begin_turn(&self, session: &str) -> Result<Option<iws_agent_tools::ToolTurn>, ToolFault> {
        self.inner.begin_turn(session)
    }

    fn is_enabled(&self, id: &str) -> bool {
        match id {
            OCR | SPEAR => self.state.enabled(id),
            _ => self
                .provider_for(id)
                .map(|(capability, provider)| {
                    self.state.enabled(capability) && provider.is_enabled(id)
                })
                .unwrap_or_else(|| self.inner.is_enabled(id)),
        }
    }

    async fn completion_ready(&self, scope: &str) -> bool {
        self.inner.completion_ready(scope).await
    }

    async fn invoke(&self, id: &str, request: Value) -> Result<Value, ToolFault> {
        self.invoke_in("default", id, request).await
    }

    async fn invoke_in(&self, scope: &str, id: &str, request: Value) -> Result<Value, ToolFault> {
        if !self.is_enabled(id) {
            return Err(ToolFault::PermissionDenied);
        }
        match id {
            OCR => {
                recognize(
                    self.state
                        .ocr_root
                        .as_deref()
                        .ok_or(ToolFault::PermissionDenied)?,
                    request["filename"]
                        .as_str()
                        .ok_or(ToolFault::InvalidRequest)?,
                )
                .await
            }
            SPEAR => spear(
                request["catalog"]
                    .as_str()
                    .ok_or(ToolFault::InvalidRequest)?,
            ),
            _ => match self.provider_for(id) {
                Some((_, provider)) => provider.invoke_in(scope, id, request).await,
                None => self.inner.invoke_in(scope, id, request).await,
            },
        }
    }
}

fn spear(catalog: &str) -> Result<Value, ToolFault> {
    let source = match catalog {
        "overview" => include_str!("../../../IWS_Spear/20261016 Spear/README.md"),
        "usa" => include_str!(
            "../../../IWS_Spear/20261016 Spear/project_documentation/usa-historical.md"
        ),
        "china" => include_str!("../../../IWS_Spear/20261016 Spear/project_documentation/china.md"),
        "global" => {
            include_str!("../../../IWS_Spear/20261016 Spear/project_documentation/global.md")
        }
        "realtime" => {
            include_str!("../../../IWS_Spear/20261016 Spear/project_documentation/realtime.md")
        }
        _ => return Err(ToolFault::InvalidRequest),
    };
    Ok(json!({"markdown": source.chars().take(15000).collect::<String>()}))
}

async fn recognize(root: &Path, filename: &str) -> Result<Value, ToolFault> {
    let candidate = Path::new(filename);
    if filename.len() > 200
        || filename.contains(['/', '\\', ':'])
        || !matches!(candidate.components().next(), Some(Component::Normal(_)))
        || !candidate
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "webp" | "tiff" | "tif" | "bmp"
                )
            })
    {
        return Err(ToolFault::InvalidRequest);
    }
    let root = root.canonicalize().map_err(|_| ToolFault::ReadFailed)?;
    let inbox = root
        .join("runtime/inbox")
        .canonicalize()
        .map_err(|_| ToolFault::ReadFailed)?;
    let image = inbox
        .join(candidate)
        .canonicalize()
        .map_err(|_| ToolFault::ReadFailed)?;
    let metadata = image.metadata().map_err(|_| ToolFault::ReadFailed)?;
    if !inbox.starts_with(&root) || image.parent() != Some(inbox.as_path()) || !metadata.is_file() {
        return Err(ToolFault::PermissionDenied);
    }
    if metadata.len() > 20 * 1024 * 1024 {
        return Err(ToolFault::LimitExceeded);
    }
    let python = std::env::var_os("IWS_OCR_PYTHON").unwrap_or_else(|| "python".into());
    let mut command = tokio::process::Command::new(python);
    command.env_clear();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "TMP",
        "TEMP",
        "LANG",
        "LD_LIBRARY_PATH",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut child = command
        .args(["-I", "-c", OCR_CODE])
        .arg(root.join(OCR_RUNNER))
        .arg(image)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| ToolFault::ExecutionFailed)?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or(ToolFault::ExecutionFailed)?
        .take(128 * 1024 + 1);
    tokio::time::timeout(Duration::from_secs(40), async {
        let mut output = Vec::new();
        stdout
            .read_to_end(&mut output)
            .await
            .map_err(|_| ToolFault::ExecutionFailed)?;
        if output.len() > 128 * 1024 {
            return Err(ToolFault::LimitExceeded);
        }
        if !child
            .wait()
            .await
            .map_err(|_| ToolFault::ExecutionFailed)?
            .success()
        {
            return Err(ToolFault::ExecutionFailed);
        }
        serde_json::from_slice(
            output
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .next_back()
                .ok_or(ToolFault::InvalidResult)?,
        )
        .map_err(|_| ToolFault::InvalidResult)
    })
    .await
    .map_err(|_| ToolFault::ExecutionFailed)?
}

pub async fn recognize_ocr_inbox(workspace: &Path, filename: &str) -> Result<Value, ToolFault> {
    recognize(&workspace.join(OCR_ROOT), filename).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn spear_tool_gate_persists_and_rejects_disabled_invocations() {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(
            SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
                .await
                .unwrap(),
        );
        let state = Arc::new(Capabilities::open(store.clone(), None).await.unwrap());
        let inner = Arc::new(iws_agent_tools::ReadOnlySiTools::open(directory.path()).unwrap());
        let mut manifest =
            serde_json::from_str(include_str!("../../../examples/agent.offline.json")).unwrap();
        let tools = CapabilityTools::attach(inner, state.clone(), &mut manifest);
        let request = json!({"catalog": "global"});
        assert!(!tools.is_enabled(SPEAR));
        assert_eq!(
            tools.invoke(SPEAR, request.clone()).await,
            Err(ToolFault::PermissionDenied)
        );
        state.set(SPEAR.into(), true).await.unwrap();
        assert!(tools.is_enabled(SPEAR));
        assert!(
            tools.invoke(SPEAR, request.clone()).await.unwrap()["markdown"]
                .as_str()
                .unwrap()
                .contains("World Bank")
        );
        assert!(
            Capabilities::open(store, None)
                .await
                .unwrap()
                .enabled(SPEAR)
        );
        state.set(SPEAR.into(), false).await.unwrap();
        assert_eq!(
            tools.invoke(SPEAR, request).await,
            Err(ToolFault::PermissionDenied)
        );
        assert_eq!(
            recognize(directory.path(), "../private.png").await,
            Err(ToolFault::InvalidRequest)
        );
    }

    #[tokio::test]
    async fn ready_arsenal_providers_are_registered_and_capability_gated() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(directory.path().join("IWS_Aresenal/recursive_improvement"))
            .unwrap();
        let store = Arc::new(
            SqliteAuditStore::open(directory.path().join("profile.sqlite3"))
                .await
                .unwrap(),
        );
        let state = Arc::new(
            Capabilities::open(store, Some(directory.path()))
                .await
                .unwrap(),
        );
        let inner = Arc::new(iws_agent_tools::ReadOnlySiTools::open(directory.path()).unwrap());
        let mut manifest =
            serde_json::from_str(include_str!("../../../examples/agent.offline.json")).unwrap();
        let tools = CapabilityTools::attach(inner, state.clone(), &mut manifest);

        for (capability, tool_id) in [
            (
                RECURSIVE_IMPROVEMENT,
                "recursive_improvement.agent_evaluate",
            ),
            (MEDICAL_IMAGE, medical_image_graph::TOOL_ID),
            (
                MULTI_AGENT_CONSTRUCT,
                iws_multi_agent_construct::provider::VALIDATE_IPP_TOOL_ID,
            ),
        ] {
            assert!(
                tools
                    .descriptors()
                    .iter()
                    .any(|descriptor| descriptor.tool_id == tool_id)
            );
            assert!(
                manifest
                    .tool_contracts
                    .iter()
                    .any(|contract| contract.tool_id == tool_id)
            );
            assert!(!state.enabled(capability));
            assert_eq!(
                tools.invoke(tool_id, json!({})).await,
                Err(ToolFault::PermissionDenied)
            );

            state.set(capability.to_owned(), true).await.unwrap();
            assert!(tools.is_enabled(tool_id));
            assert_eq!(
                tools.invoke(tool_id, json!({})).await,
                Err(ToolFault::InvalidRequest)
            );
            state.set(capability.to_owned(), false).await.unwrap();
        }
    }
}
