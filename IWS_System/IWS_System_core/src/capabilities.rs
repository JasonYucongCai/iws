use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use crate::si_workbench::IwsSiTools;
use iws_agent_core::instruction_pointer::AgentKind;
use iws_agent_tools::{ReplayPolicy, ToolDescriptor, ToolFault, ToolProvider};
use iws_agentic::manifest::{ToolContract, UntrustedInputKind};
use iws_arsenal_ipp_coordination::Registry;
use iws_ipp_runtime::ports::{ObjectFault, ProcessingObject};
use iws_ipp_runtime::records::ObjectRequest;
use iws_ipp_runtime::routing::ServiceCaller;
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
const SKILL: &str = "arsenal_skill";
const CAPABILITY_IDS: [&str; 10] = [OCR, SPEAR, RECURSIVE_IMPROVEMENT, MEDICAL_IMAGE,
    MULTI_AGENT_CONSTRUCT, NEWS_MONITOR, KNOWLEDGE_GRAPH, SI_CONSTRUCT, IWS_SI, SKILL];
const WORKBENCH_ACTION: &str = "iws.local.workbench";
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
    services: Arc<CapabilityServices>,
    registry: Registry,
    arsenal_root: Option<PathBuf>,
    updates: tokio::sync::Mutex<()>,
}

struct CapabilityServices {
    ocr_root: Option<PathBuf>,
    skill_root: Option<PathBuf>,
    providers: Vec<(String, Arc<dyn ToolProvider>)>,
    si_workbench: Option<Arc<IwsSiTools>>,
    news_monitor_state: Option<NewsAppState>,
}

struct CapabilityObject {
    id: &'static str,
    services: Arc<CapabilityServices>,
}

#[async_trait::async_trait]
impl ProcessingObject for CapabilityObject {
    async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
        let tool = request.payload["tool_id"].as_str().ok_or(ToolFault::InvalidRequest);
        let arguments = request.payload["arguments"].clone();
        let result = match tool {
            Ok(WORKBENCH_ACTION) if request.context.correlation_id.is_some() => Err(ToolFault::PermissionDenied),
            Ok(WORKBENCH_ACTION) => match arguments["input"].as_str() {
                Some(input) => self.services.run(self.id, input).await,
                None => Err(ToolFault::InvalidRequest),
            },
            Ok(tool) => self.services.invoke_tool(self.id, request.context.correlation_id.as_deref(), tool, arguments).await,
            Err(error) => Err(error),
        };
        result.map(|value| json!({"result": value})).map_err(|error| ObjectFault { code: error.protocol_code().into() })
    }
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
        let skill_root = workspace.and_then(crate::skill_arsenal::workspace_arsenal_root);
        let services = Arc::new(CapabilityServices { si_workbench, news_monitor_state, ocr_root, providers, skill_root });
        let mut registry = Registry::default();
        for id in CAPABILITY_IDS {
            let object = services.available(id).then(|| {
                Arc::new(CapabilityObject { id, services: services.clone() }) as Arc<dyn ProcessingObject>
            });
            let declaration = capability_declaration(id).ok_or(UiApplicationError::Unavailable)?;
            let enabled = store.local_preference(id.into()).await?;
            registry.register(id, declaration, object, store.clone(), enabled)
                .map_err(|_| UiApplicationError::Unavailable)?;
        }
        Ok(Self { store, services, registry, arsenal_root: workspace.map(|root| root.join("IWS_Aresenal")), updates: tokio::sync::Mutex::new(()) })
    }

    pub(crate) fn enabled(&self, id: &str) -> bool {
        self.registry.enabled(id)
    }

    pub(crate) fn arsenal_inventory(&self) -> Result<Value, UiApplicationError> {
        let root = self.arsenal_root.as_ref().ok_or(UiApplicationError::Unavailable)?;
        let mut inventory = iws_arsenal_ipp_coordination::discover(root).map_err(|_| UiApplicationError::Unavailable)?;
        for item in inventory.as_array_mut().ok_or(UiApplicationError::Unavailable)? {
            let id = item["capability"].as_str().unwrap_or_default();
            let available = self.registry.available(id).unwrap_or(false);
            let enabled = self.registry.enabled(id);
            item["available"] = json!(available);
            item["enabled"] = json!(enabled);
        }
        Ok(inventory)
    }

    pub fn status(&self) -> Value {
        json!(
            CAPABILITY_IDS
            .map(
                |id| json!({"id": id, "available": self.registry.available(id).unwrap_or(false), "enabled": self.enabled(id)})
            )
        )
    }

    pub async fn set(&self, id: String, enabled: bool) -> Result<Value, UiApplicationError> {
        let available = self.registry.available(&id).ok_or(UiApplicationError::NotFound)?;
        if enabled && !available {
            return Err(UiApplicationError::Unavailable);
        }
        let _update = self.updates.lock().await;
        self.store.set_local_preference(id.clone(), enabled).await?;
        self.registry.set_exposure(&id, enabled);
        Ok(self.status())
    }

    pub async fn run(&self, id: &str, input: &str) -> Result<Value, UiApplicationError> {
        if !matches!(id, OCR | SPEAR | NEWS_MONITOR | KNOWLEDGE_GRAPH | SI_CONSTRUCT | IWS_SI | SKILL) {
            return Err(UiApplicationError::NotFound);
        }
        if self.registry.available(id) != Some(true) {
            return Err(UiApplicationError::Unavailable);
        }
        let result = self.invoke(id, None, WORKBENCH_ACTION, json!({"input": input}), None).await;
        match result {
            Err(ToolFault::PermissionDenied) => Err(UiApplicationError::Unavailable),
            result => Ok(result.unwrap_or_else(|error| json!({"error": error.to_string()}))),
        }
    }

    async fn invoke(&self, id: &str, scope: Option<&str>, tool_id: &str, arguments: Value, caller: Option<&ServiceCaller>) -> Result<Value, ToolFault> {
        let payload = json!({"tool_id": tool_id, "arguments": arguments});
        let outcome = match caller {
            Some(caller) => self.registry.invoke_bound(id, caller, scope.ok_or(ToolFault::PermissionDenied)?, payload).await,
            None => self.registry.invoke(id, scope, payload).await,
        };
        let mut result = outcome.ok_or(ToolFault::NotFound)?.map_err(ToolFault::from_execute_fault)?;
        result.as_object_mut().and_then(|object| object.remove("result")).ok_or(ToolFault::InvalidResult)
    }
}

impl CapabilityServices {
    fn available(&self, id: &str) -> bool {
        match id {
            OCR => self.ocr_root.is_some(),
            SKILL => self.skill_root.is_some(),
            SPEAR => true,
            _ => self.provider_for_capability(id).is_some(),
        }
    }

    async fn run(&self, id: &str, input: &str) -> Result<Value, ToolFault> {
        match id {
            OCR => {
                recognize(
                    self.ocr_root
                        .as_deref()
                        .ok_or(ToolFault::NotFound)?,
                    input,
                )
                .await
            }
            SPEAR => self.run_spear(input).await,
            SKILL => crate::skill_arsenal::prepare(self.skill_root.as_deref().ok_or(ToolFault::NotFound)?, input).await,
            NEWS_MONITOR => self.run_news_monitor(input).await,
            KNOWLEDGE_GRAPH => self.run_knowledge_graph(input).await,
            SI_CONSTRUCT => self.run_si_construct(input).await,
            IWS_SI => self.run_iws_si(input).await,
            _ => Err(ToolFault::NotFound),
        }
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
        self.invoke_tool(capability, None, tool_id, request).await
    }

    async fn invoke_tool(&self, capability: &str, scope: Option<&str>, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        let built_in = local_tool_descriptors().into_iter().find(|desc| capability == tool_id && desc.tool_id == tool_id);
        let provider = self.provider_for_capability(capability);
        let descriptor = match &built_in {
            Some(descriptor) => descriptor,
            None => provider.and_then(|provider| provider.descriptors().iter().find(|desc| desc.tool_id == tool_id)).ok_or(ToolFault::NotFound)?,
        };
        if built_in.is_none() && !provider.is_some_and(|provider| provider.is_enabled(tool_id)) {
            return Err(ToolFault::PermissionDenied);
        }
        if !jsonschema::is_valid(&descriptor.request_schema, &request) {
            return Err(ToolFault::InvalidRequest);
        }
        let result = match tool_id {
            OCR if capability == OCR => recognize(self.ocr_root.as_deref().ok_or(ToolFault::NotFound)?, request["filename"].as_str().ok_or(ToolFault::InvalidRequest)?).await?,
            SPEAR if capability == SPEAR => spear(request["catalog"].as_str().ok_or(ToolFault::InvalidRequest)?)?,
            _ => {
                let provider = provider.ok_or(ToolFault::NotFound)?;
                match scope {
                    Some(scope) => provider.invoke_in(scope, tool_id, request).await?,
                    None => provider.invoke(tool_id, request).await?,
                }
            }
        };
        if !jsonschema::is_valid(&descriptor.result_schema, &result) {
            return Err(ToolFault::InvalidResult);
        }
        Ok(result)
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
    caller: Option<ServiceCaller>,
}

impl CapabilityTools {
    pub fn attach(
        inner: Arc<dyn ToolProvider>,
        state: Arc<Capabilities>,
        manifest: &mut iws_agentic::manifest::AgentManifest,
    ) -> Self {
        let mut descriptors = inner.descriptors().to_vec();
        let providers = state.services.providers.clone();
        for descriptor in local_tool_descriptors() {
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
            caller: None,
        }
    }

    pub(crate) fn with_caller(mut self, caller: ServiceCaller) -> Self {
        self.caller = Some(caller);
        self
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

fn local_tool_descriptors() -> [ToolDescriptor; 2] {
    [
        descriptor(OCR, "Extract text from a file in the local OCR inbox.", "filename",
            json!({"type":"string","minLength":1,"maxLength":200}), "text"),
        descriptor(SPEAR, "Read Spear's local data source catalog without fetching live data.",
            "catalog", json!({"enum":["overview","usa","china","global","realtime"]}), "markdown"),
    ]
}

fn capability_declaration(id: &str) -> Option<&'static str> {
    Some(match id {
        OCR => include_str!("../../../IWS_Aresenal/OCR_module_arsenal/_shared_system_and_IPP/ipp.node.json"),
        RECURSIVE_IMPROVEMENT => include_str!("../../../IWS_Aresenal/recursive_improvement/_shared_system_and_IPP/ipp.node.json"),
        MEDICAL_IMAGE => include_str!("../../../IWS_Aresenal/medical_image/_shared_system_and_IPP/ipp.node.json"),
        MULTI_AGENT_CONSTRUCT => include_str!("../../../IWS_Aresenal/multi_agent_constract/_shared_system_and_IPP/ipp.node.json"),
        NEWS_MONITOR => include_str!("../../../IWS_Aresenal/news_monitor/_shared_system_and_IPP/ipp.node.json"),
        KNOWLEDGE_GRAPH => include_str!("../../../IWS_Aresenal/knowledge_graph/_shared_system_and_IPP/ipp.node.json"),
        SPEAR => include_str!("../../../IWS_Spear/ipp.node.json"),
        IWS_SI => include_str!("../../../IWS_SI/ipp.node.json"),
        SI_CONSTRUCT => include_str!("../../../IWS_SI/SI_construct_construction_tools/ipp.node.json"),
        SKILL => include_str!("../../../IWS_Aresenal/skill_arsenal/_shared_system_and_IPP/ipp.node.json"),
        _ => return None,
    })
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
    if !workspace.join("IWS_Aresenal/knowledge_graph/_tools/Cargo.toml").is_file() {
        return None;
    }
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
            OCR | SPEAR => self.state.invoke(id, Some(scope), id, request, self.caller.as_ref()).await,
            _ => match self.provider_for(id) {
                Some((capability, _)) => self.state.invoke(capability, Some(scope), id, request, self.caller.as_ref()).await,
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
    use iws_ipp_runtime::ports::{AuditEvent, AuditFault, AuditReceipt, AuditStore, PolicyFault, PolicyGuard}; // iws-system verify bound capability continuations 2026-12-02-23-35
    use iws_ipp_runtime::records::{InputOrigin, InvocationContext, InvocationInput, ObjectRequest}; // iws-system verify bound capability continuations 2026-12-02-23-35
    use iws_ipp_runtime::routing::{ChannelBinding, RuntimeNode}; // iws-system verify bound capability continuations 2026-12-02-23-35
    use std::{collections::BTreeSet, sync::Mutex, time::Duration}; // iws-system verify bound capability continuations 2026-12-02-23-35

    #[test]
    fn capability_registry_has_exact_schema_valid_module_declarations() {
        for id in CAPABILITY_IDS {
            let declaration = capability_declaration(id).unwrap();
            let definition = iws_ipp::validation::validate_json(declaration.as_bytes()).unwrap().definition;
            assert_eq!(definition.node_id, id);
            assert_eq!(definition.channels.len(), 1);
            assert_eq!(definition.channels[0].channel_id, "invoke");
        }
        assert!(capability_declaration("unknown").is_none());
    }

    #[tokio::test]
    async fn si_construct_workbench_uses_linked_verifier_without_cli_or_target() { // iws-si verify workbench integration without local build artifacts 2026-12-02-09-53
        let directory = tempfile::tempdir().unwrap(); // iws-si isolate the verification fixture from production data 2026-12-02-09-53
        let workspace = directory.path(); // iws-si bind verification to the synthetic workspace 2026-12-02-09-53
        let construct = workspace.join("IWS_SI/SI_construct_construction_tools"); // iws-si supply only the verifier discovery path 2026-12-02-09-53
        std::fs::create_dir_all(&construct).unwrap(); // iws-si create no executable or corpus directories in the fixture 2026-12-02-09-53
        let corpus = json!({"source_folder":"fixture","source_directory":"fixture","project_title":"Fixture","project_slug":"fixture","assets_folder":"fixture","database_path":"missing.sqlite","assets_path":"missing","graph_node_count":0,"graph_edge_count":0,"markdown_note_count":0,"graph_only_node_count":0,"note_only_node_count":0,"source_note_link_count":0,"merged_edge_count":0,"resolved_edge_count":0,"unresolved_edge_count":0,"copied_file_count":0,"copied_bytes":0,"database_bytes":0}); // iws-si provide a synthetic record that only references absent data 2026-12-02-10-00
        let corpora: Vec<_> = (1..=6).map(|entry| { // iws-si exercise missing corpus reports with the required inventory size 2026-12-02-10-00
            let mut item = corpus.clone(); // iws-si give each synthetic entry an independent record 2026-12-02-10-00
            item["entry_number"] = json!(entry); // iws-si number each fixture entry 2026-12-02-10-00
            item["corpus_folder"] = json!(format!("_fixture_{entry}")); // iws-si assign distinct missing corpus names 2026-12-02-10-00
            item // iws-si return the isolated fixture record 2026-12-02-10-00
        }).collect(); // iws-si finish the read-only verification fixture 2026-12-02-10-00
        let manifest = json!({"format":"iws.si_construct_manifest","version":"1","protocol":"SL_V3.0.9","generated_at_utc":"fixture","source_root":"fixture","repeated_source_entries":0,"corpora":corpora}); // iws-si select the existing verifier contract with synthetic inventory only 2026-12-02-10-00
        let manifest_path = construct.join("conversion_manifest.json"); // iws-si locate the manifest in the test workspace 2026-12-02-09-53
        let original = serde_json::to_vec(&manifest).unwrap(); // iws-si snapshot the read-only verification input 2026-12-02-09-53
        std::fs::write(&manifest_path, &original).unwrap(); // iws-si install only the temporary manifest 2026-12-02-09-53
        let store = Arc::new(SqliteAuditStore::open(workspace.join("audit.sqlite")).await.unwrap()); // iws-si exercise the real IPP binding with temporary audit storage 2026-12-02-09-53
        let state = Capabilities::open(store, Some(workspace)).await.unwrap(); // iws-si discover the linked provider without a CLI 2026-12-02-09-53
        state.set(SI_CONSTRUCT.into(), true).await.unwrap(); // iws-si use the existing capability exposure control 2026-12-02-09-53
        let result = state.run(SI_CONSTRUCT, "verify").await.unwrap(); // iws-si invoke the registered workbench verification action 2026-12-02-09-53
        let report: Value = serde_json::from_str(result["text"].as_str().unwrap()).unwrap(); // iws-si require a real serialized verifier report 2026-12-02-09-53
        assert_eq!(report["verified_corpus_count"], 0); // iws-si avoid claiming nonexistent corpora were verified 2026-12-02-09-53
        assert_eq!(report["failed_corpora"].as_array().unwrap().len(), 6); // iws-si confirm every absent corpus was reported 2026-12-02-09-53
        assert!(state.run(SI_CONSTRUCT, "build-all").await.unwrap()["error"].is_string()); // iws-si keep construction unavailable through the workbench 2026-12-02-09-53
        assert_eq!(std::fs::read(&manifest_path).unwrap(), original); // iws-si prove the verifier did not rewrite its input 2026-12-02-09-53
    } // iws-si finish the artifact-independent verification regression 2026-12-02-09-53

    #[tokio::test] // iws-si retain the existing spear test registration 2026-12-02-09-53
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
        assert!(matches!(state.run(SPEAR, "global").await, Err(UiApplicationError::Unavailable)));
        assert_eq!(
            tools.invoke(SPEAR, request.clone()).await,
            Err(ToolFault::PermissionDenied)
        );
        state.set(SPEAR.into(), true).await.unwrap();
        assert!(tools.is_enabled(SPEAR));
        assert!(state.run(SPEAR, "global").await.unwrap()["markdown"].is_string());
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
        assert!(matches!(state.run(SPEAR, "global").await, Err(UiApplicationError::Unavailable)));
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

    const CONTINUATION_TOOL_ID: &str = "fixture.capability_lookup"; // iws-system identify the deterministic capability adapter tool 2026-12-02-23-35

    #[derive(Default)] // iws-system record both root and capability Executor events 2026-12-02-23-35
    struct CapabilityContinuationAudit(Mutex<Vec<AuditEvent>>); // iws-system retain typed audit identity evidence 2026-12-02-23-35

    #[async_trait::async_trait] // iws-system implement a deterministic in-memory audit boundary 2026-12-02-23-35
    impl AuditStore for CapabilityContinuationAudit { // iws-system capture continuation events without external storage 2026-12-02-23-35
        async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> { // iws-system record each guarded root and service transition 2026-12-02-23-35
            let mut events = self.0.lock().expect("capability audit lock"); // iws-system serialize fixture event insertion 2026-12-02-23-35
            events.push(event); // iws-system retain the Executor-assigned incidence 2026-12-02-23-35
            let sequence = events.len() as u64; // iws-system return a local append sequence 2026-12-02-23-35
            Ok(AuditReceipt { // iws-system acknowledge the deterministic append 2026-12-02-23-35
                sequence, // iws-system expose the fixture sequence 2026-12-02-23-35
                event_digest: format!("event-{sequence}"), // iws-system return a stable fixture digest 2026-12-02-23-35
                previous_digest: sequence.checked_sub(1).map(|previous| format!("event-{previous}")), // iws-system preserve fixture chain order 2026-12-02-23-35
            }) // iws-system finish the recording receipt 2026-12-02-23-35
        } // iws-system finish the audit append 2026-12-02-23-35
    } // iws-system finish the in-memory audit store 2026-12-02-23-35

    struct BoundCapabilityProvider { // iws-system hold deterministic service gates and observed business requests 2026-12-02-23-35
        descriptors: Vec<ToolDescriptor>, // iws-system expose one exact test capability contract 2026-12-02-23-35
        entered: tokio::sync::mpsc::UnboundedSender<(String, String)>, // iws-system signal each target admission and reused scope 2026-12-02-23-35
        release_first: Arc<tokio::sync::Notify>, // iws-system hold root A until root B settles 2026-12-02-23-35
        calls: Mutex<Vec<(String, Value)>>, // iws-system prove protected flow identity stays out of tool arguments 2026-12-02-23-35
    } // iws-system finish the deterministic capability provider state 2026-12-02-23-35

    #[async_trait::async_trait] // iws-system provide an offline service behind the real capability node 2026-12-02-23-35
    impl ToolProvider for BoundCapabilityProvider { // iws-system exercise CapabilityServices provider dispatch 2026-12-02-23-35
        fn descriptors(&self) -> &[ToolDescriptor] { &self.descriptors } // iws-system return the fixture's single bound contract 2026-12-02-23-35
        fn is_enabled(&self, id: &str) -> bool { id == CONTINUATION_TOOL_ID } // iws-system admit only the declared test tool 2026-12-02-23-35
        async fn invoke(&self, _: &str, _: Value) -> Result<Value, ToolFault> { Err(ToolFault::PermissionDenied) } // iws-system require the target adapter to preserve its explicit scope 2026-12-02-23-35
        async fn invoke_in(&self, scope: &str, id: &str, request: Value) -> Result<Value, ToolFault> { // iws-system record local target work through the capability Executor 2026-12-02-23-35
            if id != CONTINUATION_TOOL_ID { return Err(ToolFault::NotFound); } // iws-system reject undeclared fixture tools 2026-12-02-23-35
            let run = request.get("run").and_then(Value::as_str).ok_or(ToolFault::InvalidRequest)?.to_owned(); // iws-system read only the declared business marker 2026-12-02-23-35
            if !matches!(run.as_str(), "A" | "B") { return Err(ToolFault::InvalidRequest); } // iws-system keep the deterministic concurrency fixture bounded 2026-12-02-23-35
            self.calls.lock().expect("capability calls lock").push((scope.to_owned(), request)); // iws-system retain the scope separately from business arguments 2026-12-02-23-35
            self.entered.send((run.clone(), scope.to_owned())).map_err(|_| ToolFault::ExecutionFailed)?; // iws-system signal admission without network or sleeps 2026-12-02-23-35
            if run == "A" { self.release_first.notified().await; } // iws-system make root B complete before root A 2026-12-02-23-35
            Ok(json!({"run": run})) // iws-system return the result belonging to this exact request 2026-12-02-23-35
        } // iws-system finish scoped fixture execution 2026-12-02-23-35
    } // iws-system finish the deterministic capability provider 2026-12-02-23-35

    struct CapabilityRootPolicy; // iws-system admit only the test's local Agent roots 2026-12-02-23-35

    #[async_trait::async_trait] // iws-system implement the root's explicit local-origin guard 2026-12-02-23-35
    impl PolicyGuard for CapabilityRootPolicy { // iws-system keep caller authorization at the parent Executor 2026-12-02-23-35
        async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> { // iws-system validate the admitted root origin 2026-12-02-23-35
            if context.source == InputOrigin::Local { Ok(()) } else { Err(PolicyFault::Denied) } // iws-system reject non-local fixture admissions 2026-12-02-23-35
        } // iws-system finish the local root policy 2026-12-02-23-35
    } // iws-system finish the root policy fixture 2026-12-02-23-35

    struct CapabilityContinuationParent { // iws-system invoke the System adapter only from an active Object call 2026-12-02-23-35
        tools: Arc<CapabilityTools>, // iws-system retain the exact CapabilityTools instance bound to the Agent channel 2026-12-02-23-35
    } // iws-system finish the test Agent Object 2026-12-02-23-35

    #[async_trait::async_trait] // iws-system forward business input through the production capability adapter 2026-12-02-23-35
    impl ProcessingObject for CapabilityContinuationParent { // iws-system provide the root Object for the continuation regression 2026-12-02-23-35
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> { // iws-system exercise the adapter within the trusted Executor task local 2026-12-02-23-35
            let run = request.payload["arguments"]["run"].as_str().ok_or_else(|| ObjectFault { code: ToolFault::InvalidRequest.protocol_code().into() })?; // iws-system extract only declared tool business input 2026-12-02-23-35
            self.tools.invoke_in("reused-turn-scope", CONTINUATION_TOOL_ID, json!({"run": run})).await // iws-system reuse a non-authoritative scope across independent roots 2026-12-02-23-35
                .map(|result| json!({"result": result})) // iws-system preserve the matching target result 2026-12-02-23-35
                .map_err(|error| ObjectFault { code: error.protocol_code().into() }) // iws-system keep provider failures typed at the Object boundary 2026-12-02-23-35
        } // iws-system finish the parent Object invocation 2026-12-02-23-35
    } // iws-system finish the parent Object fixture 2026-12-02-23-35

    #[tokio::test] // iws-system verify the production capability adapter retains each admitted incidence 2026-12-02-23-35
    async fn capability_tools_continue_bound_incidence_across_concurrent_agent_roots() { // iws-system exercise caller binding, out-of-order results, and audit identity 2026-12-02-23-35
        let directory = tempfile::tempdir().unwrap(); // iws-system isolate audit and corpus state in a temporary directory 2026-12-02-23-35
        let audit = Arc::new(CapabilityContinuationAudit::default()); // iws-system observe both Executor boundaries 2026-12-02-23-35
        let store = Arc::new(SqliteAuditStore::open(directory.path().join("profile.sqlite3")).await.unwrap()); // iws-system satisfy capability state storage with temporary SQLite 2026-12-02-23-35
        let (entered_tx, mut entered_rx) = tokio::sync::mpsc::unbounded_channel(); // iws-system synchronize target admissions deterministically 2026-12-02-23-35
        let release_first = Arc::new(tokio::sync::Notify::new()); // iws-system keep the first service result pending 2026-12-02-23-35
        let provider = Arc::new(BoundCapabilityProvider { // iws-system bind one local fake provider to a real capability node 2026-12-02-23-35
            descriptors: vec![ToolDescriptor { // iws-system declare the exact business request/result contract 2026-12-02-23-35
                tool_id: CONTINUATION_TOOL_ID.into(), // iws-system use the stable fixture tool identity 2026-12-02-23-35
                version: "1".into(), // iws-system pin the fixture descriptor version 2026-12-02-23-35
                description: "Deterministic capability continuation fixture".into(), // iws-system keep the fixture purpose explicit 2026-12-02-23-35
                request_schema: json!({"type":"object","required":["run"],"properties":{"run":{"enum":["A","B"]}},"additionalProperties":false}), // iws-system reject identity or undeclared fields in business arguments 2026-12-02-23-35
                result_schema: json!({"type":"object","required":["run"],"properties":{"run":{"type":"string"}},"additionalProperties":false}), // iws-system validate the service's bounded result shape 2026-12-02-23-35
                authority_scope: "fixture.read".into(), // iws-system keep the local test scope non-privileged 2026-12-02-23-35
                replay_policy: ReplayPolicy::Idempotent, // iws-system avoid implying irreversible fixture effects 2026-12-02-23-35
            }], // iws-system finish the capability tool descriptor 2026-12-02-23-35
            entered: entered_tx, // iws-system observe calls at the target Object boundary 2026-12-02-23-35
            release_first: release_first.clone(), // iws-system retain root A's controlled completion gate 2026-12-02-23-35
            calls: Mutex::default(), // iws-system record requests without shared flow metadata 2026-12-02-23-35
        }); // iws-system finish deterministic provider construction 2026-12-02-23-35
        let provider_binding: Arc<dyn ToolProvider> = provider.clone(); // iws-system bind the fixture through the normal capability provider interface 2026-12-02-23-35
        let services = Arc::new(CapabilityServices { // iws-system construct only the test capability's local service set 2026-12-02-23-35
            ocr_root: None, // iws-system exclude OCR process execution from this test 2026-12-02-23-35
            skill_root: None, // iws-system exclude filesystem-backed skills from this test 2026-12-02-23-35
            providers: vec![(MEDICAL_IMAGE.to_owned(), provider_binding)], // iws-system bind the fake provider to one registered capability 2026-12-02-23-35
            si_workbench: None, // iws-system exclude corpus access from this test 2026-12-02-23-35
            news_monitor_state: None, // iws-system exclude network-capable news services from this test 2026-12-02-23-35
        }); // iws-system finish the isolated capability service set 2026-12-02-23-35
        let mut registry = Registry::default(); // iws-system install a real CapabilityNode registry 2026-12-02-23-35
        registry.register( // iws-system bind the capability through its production IPP declaration 2026-12-02-23-35
            MEDICAL_IMAGE, // iws-system select the locally registered capability identity 2026-12-02-23-35
            capability_declaration(MEDICAL_IMAGE).unwrap(), // iws-system use its checked-in one-channel IPP declaration 2026-12-02-23-35
            Some(Arc::new(CapabilityObject { id: MEDICAL_IMAGE, services: services.clone() })), // iws-system expose the real capability Object with a deterministic provider 2026-12-02-23-35
            audit.clone(), // iws-system append target events to the shared test audit 2026-12-02-23-35
            true, // iws-system enable the capability only within this fixture 2026-12-02-23-35
        ).unwrap(); // iws-system require valid capability-node construction 2026-12-02-23-35
        let state = Arc::new(Capabilities { // iws-system construct the same state consumed by CapabilityTools 2026-12-02-23-35
            store, // iws-system retain temporary capability preference storage 2026-12-02-23-35
            services, // iws-system share the registered test service implementations 2026-12-02-23-35
            registry, // iws-system use the real bound capability Executor 2026-12-02-23-35
            arsenal_root: None, // iws-system avoid external Arsenal discovery 2026-12-02-23-35
            updates: tokio::sync::Mutex::new(()), // iws-system initialize isolated preference coordination 2026-12-02-23-35
        }); // iws-system finish capability state construction 2026-12-02-23-35
        let inner = Arc::new(iws_agent_tools::ReadOnlySiTools::open(directory.path()).unwrap()); // iws-system reuse the standard inner Agent tool provider 2026-12-02-23-35
        let mut manifest = serde_json::from_str(include_str!("../../../examples/agent.offline.json")).unwrap(); // iws-system bind descriptors against the existing offline Agent manifest 2026-12-02-23-35
        let tools = Arc::new(CapabilityTools::attach(inner, state, &mut manifest).with_caller(ServiceCaller::new( // iws-system use the exact production caller-binding API 2026-12-02-23-35
            "iws-agent-basic-tools".into(), "invoke".into(), // iws-system bind the adapter to the active parent Object channel 2026-12-02-23-35
        ))); // iws-system finish trusted capability-tool binding 2026-12-02-23-35
        assert!(tools.is_enabled(CONTINUATION_TOOL_ID)); // iws-system verify the registered capability is available for this fixture 2026-12-02-23-35
        assert_eq!(tools.invoke_in("reused-turn-scope", CONTINUATION_TOOL_ID, json!({"run":"A"})).await, Err(ToolFault::PermissionDenied)); // iws-system reject a scope-only call outside its bound parent Object 2026-12-02-23-35
        assert!(provider.calls.lock().expect("capability calls lock").is_empty()); // iws-system prove the rejected standalone call never reaches the provider 2026-12-02-23-35
        let root = RuntimeNode::bind_local( // iws-system admit test roots through the Agent tool node's actual declaration 2026-12-02-23-35
            iws_agent_tools::ipp_node::DECLARATION, // iws-system preserve the standard root input/output contracts 2026-12-02-23-35
            "iws-agent-basic-tools", // iws-system bind the trusted caller node identity 2026-12-02-23-35
            "invoke", // iws-system bind the trusted caller channel identity 2026-12-02-23-35
            ChannelBinding { // iws-system compose the root Object and local-origin policy 2026-12-02-23-35
                object: Arc::new(CapabilityContinuationParent { tools: tools.clone() }), // iws-system route each root through CapabilityTools 2026-12-02-23-35
                policy: Arc::new(CapabilityRootPolicy), // iws-system protect test root admission 2026-12-02-23-35
            }, // iws-system finish the root channel binding 2026-12-02-23-35
            audit.clone(), // iws-system share append-only audit evidence across both Executors 2026-12-02-23-35
            Duration::from_secs(10), // iws-system use a finite root deadline 2026-12-02-23-35
        ).unwrap(); // iws-system require successful root construction 2026-12-02-23-35
        let make_input = |run: &str| InvocationInput { // iws-system create roots with intentionally reused request identifiers 2026-12-02-23-35
            context: InvocationContext { // iws-system define each independent root admission 2026-12-02-23-35
                node_id: "iws-agent-basic-tools".into(), // iws-system identify the standard test Agent node 2026-12-02-23-35
                channel_id: "invoke".into(), // iws-system identify its bound Object channel 2026-12-02-23-35
                invocation_id: "same-local-invocation".into(), // iws-system deliberately reuse the local invocation ID 2026-12-02-23-35
                correlation_id: Some("same-local-correlation".into()), // iws-system deliberately reuse the local correlation ID 2026-12-02-23-35
                source: InputOrigin::Local, // iws-system admit both as independent local roots 2026-12-02-23-35
                source_node_id: None, // iws-system omit untrusted caller source identity 2026-12-02-23-35
                source_channel_id: None, // iws-system omit untrusted caller channel identity 2026-12-02-23-35
                edge_id: None, // iws-system keep direct roots outside internal-edge settlement 2026-12-02-23-35
            }, // iws-system finish the root request context 2026-12-02-23-35
            payload: json!({"tool_id":"invoke","arguments":{"run":run}}), // iws-system send only ordinary Agent business input 2026-12-02-23-35
            expected_digest: None, // iws-system retain the normal local digest behavior 2026-12-02-23-35
        }; // iws-system finish root input construction 2026-12-02-23-35
        let executor = root.executor("invoke").unwrap(); // iws-system share the root Executor across concurrent admissions 2026-12-02-23-35
        let first = executor.clone(); // iws-system retain the first root executor handle 2026-12-02-23-35
        let root_a = tokio::spawn(async move { first.execute_traced(make_input("A")).await }); // iws-system leave root A pending at the capability service 2026-12-02-23-35
        let entered_a = tokio::time::timeout(Duration::from_secs(2), entered_rx.recv()).await.unwrap().unwrap(); // iws-system wait for A's actual target admission 2026-12-02-23-35
        assert_eq!(entered_a, ("A".into(), "reused-turn-scope".into())); // iws-system verify the first request retained the shared scope 2026-12-02-23-35
        let second = executor.clone(); // iws-system retain the second root executor handle 2026-12-02-23-35
        let root_b = tokio::spawn(async move { second.execute_traced(make_input("B")).await }); // iws-system admit root B while A remains pending 2026-12-02-23-35
        let entered_b = tokio::time::timeout(Duration::from_secs(2), entered_rx.recv()).await.unwrap().unwrap(); // iws-system wait for B's distinct target request 2026-12-02-23-35
        assert_eq!(entered_b, ("B".into(), "reused-turn-scope".into())); // iws-system prove scope reuse does not identify a flow 2026-12-02-23-35
        let (result_b, trace_b) = tokio::time::timeout(Duration::from_secs(2), root_b).await.unwrap().unwrap(); // iws-system settle B before releasing A 2026-12-02-23-35
        assert_eq!(result_b.unwrap().output, json!({"result":{"run":"B"}})); // iws-system verify B receives only its own result 2026-12-02-23-35
        assert!(!root_a.is_finished()); // iws-system prove B's completion did not settle A 2026-12-02-23-35
        release_first.notify_one(); // iws-system release A only after B has completed 2026-12-02-23-35
        let (result_a, trace_a) = tokio::time::timeout(Duration::from_secs(2), root_a).await.unwrap().unwrap(); // iws-system settle A after its own target result is released 2026-12-02-23-35
        assert_eq!(result_a.unwrap().output, json!({"result":{"run":"A"}})); // iws-system verify A receives only its own delayed result 2026-12-02-23-35
        let incidence_a = trace_a.unwrap().id.number(); // iws-system read A's Executor-assigned root incidence 2026-12-02-23-35
        let incidence_b = trace_b.unwrap().id.number(); // iws-system read B's Executor-assigned root incidence 2026-12-02-23-35
        assert_ne!(incidence_a, incidence_b); // iws-system require unique independent-root identities 2026-12-02-23-35
        let events = audit.0.lock().expect("capability audit lock"); // iws-system inspect the shared append-only execution evidence 2026-12-02-23-35
        let root_incidences = events.iter().filter(|event| event.node_id == "iws-agent-basic-tools").filter_map(|event| event.incidence_number).collect::<BTreeSet<_>>(); // iws-system collect parent Executor incidence identities 2026-12-02-23-35
        let target_events = events.iter().filter(|event| event.node_id == MEDICAL_IMAGE).collect::<Vec<_>>(); // iws-system isolate System capability Executor audit records 2026-12-02-23-35
        let target_incidences = target_events.iter().filter_map(|event| event.incidence_number).collect::<BTreeSet<_>>(); // iws-system collect target Executor incidence identities 2026-12-02-23-35
        let expected_incidences = BTreeSet::from([incidence_a, incidence_b]); // iws-system define the two admitted root identities 2026-12-02-23-35
        assert_eq!(root_incidences, expected_incidences); // iws-system verify the root audit retains both identities 2026-12-02-23-35
        assert_eq!(target_incidences, expected_incidences); // iws-system verify the capability Executor continues both identities 2026-12-02-23-35
        assert!(target_events.iter().all(|event| event.source_node_id.as_deref() == Some("iws-agent-basic-tools"))); // iws-system verify target audit attributes each call to the bound Agent Object 2026-12-02-23-35
        assert!(target_events.iter().all(|event| event.source_channel_id.as_deref() == Some("invoke"))); // iws-system verify target audit retains the caller channel 2026-12-02-23-35
        assert!(target_events.iter().all(|event| event.correlation_id.as_deref() == Some("reused-turn-scope"))); // iws-system prove identical adapter scopes are not used as root identity 2026-12-02-23-35
        let calls = provider.calls.lock().expect("capability calls lock"); // iws-system inspect exactly what reached the service Object 2026-12-02-23-35
        assert_eq!(calls.len(), 2); // iws-system ensure the outside-call denial made no provider call 2026-12-02-23-35
        assert!(calls.iter().all(|(scope, request)| scope == "reused-turn-scope" && request.as_object().is_some_and(|object| object.len() == 1 && object.contains_key("run")))); // iws-system keep incidence and other protected flow state out of tool arguments 2026-12-02-23-35
    } // iws-system finish bound System capability continuation regression 2026-12-02-23-35
}
