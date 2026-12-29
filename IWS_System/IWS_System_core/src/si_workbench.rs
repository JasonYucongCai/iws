//! Read-only bridge from the System capability registry to the C++ SI v4.0.0 kernel (`iws_si`).
//! All SI behaviour (file map, corpus access, search, reader navigation, verification) lives in
//! `IWS_Kernel/SI_protocol/si_core` and `si_operation`; this module only selects read operations,
//! bounds their inputs and outputs, and adapts results for the UI and agent tool contracts.
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use iws_agent_tools::{ReplayPolicy, ToolDescriptor, ToolFault, ToolProvider};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;

const CATALOG_TOOL: &str = "iws_si.catalog";
const SEARCH_TOOL: &str = "iws_si.search";
const READ_TOOL: &str = "iws_si.read";
const INSPECT_TOOL: &str = "iws_si.inspect";
const VERIFY_TOOL: &str = "iws_si.verify";
const PROTOCOL: &str = "SL_V4.0.0";
const KERNEL_EXECUTABLE_ENV: &str = "IWS_SI_EXECUTABLE";
#[cfg(windows)]
const KERNEL_BUILD_PATH: &str = "IWS_Kernel/SI_protocol/si_core/build/iws_si.exe";
#[cfg(not(windows))]
const KERNEL_BUILD_PATH: &str = "IWS_Kernel/SI_protocol/si_core/build/iws_si";
const FILE_MAP_PATH: &str = "IWS_SI/runtime/si_file_map.sqlite";
const KERNEL_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_QUERY_CHARS: usize = 256;
const MAX_SELECTOR_CHARS: usize = 256;
const MAX_KEY_CHARS: usize = 512;
const MAX_SEARCH_HITS: i64 = 50;
const MAX_TOOL_OUTPUT_BYTES: usize = 1_048_576;

pub(crate) struct IwsSiTools {
    executable: PathBuf,
    map: PathBuf,
    descriptors: Vec<ToolDescriptor>,
}

impl IwsSiTools {
    /// Binds the kernel executable (`IWS_SI_EXECUTABLE`, else the si_core build output) and the
    /// workspace SI file map. Returns `None` when either is missing, leaving the capability unavailable.
    pub(crate) fn open(workspace: &Path) -> Option<Self> {
        let executable = std::env::var_os(KERNEL_EXECUTABLE_ENV)
            .map(PathBuf::from)
            .unwrap_or_else(|| workspace.join(KERNEL_BUILD_PATH));
        Self::with_paths(executable, workspace.join(FILE_MAP_PATH))
    }

    fn with_paths(executable: PathBuf, map: PathBuf) -> Option<Self> {
        (executable.is_file() && map.is_file()).then(|| Self { executable, map, descriptors: tool_descriptors() })
    }

    pub(crate) async fn run_ui(&self, input: &str) -> Result<Value, ToolFault> {
        let action: WorkbenchAction = serde_json::from_str(input).map_err(|_| ToolFault::InvalidRequest)?;
        let (tool_id, request) = match action {
            WorkbenchAction::Reader { database_key, selector } => {
                let key = bounded_text(database_key, MAX_KEY_CHARS)?;
                let mut arguments = json!({});
                if let Some(selector) = selector {
                    arguments["si_id"] = json!(bounded_text(selector, MAX_SELECTOR_CHARS)?);
                }
                let page = self.kernel("reader-page", Some(&key), arguments).await?.map_err(|_| ToolFault::NotFound)?;
                let text = serde_json::to_string(&page).map_err(|_| ToolFault::InvalidResult)?;
                return Ok(json!({"text": text}));
            }
            WorkbenchAction::Catalog => (CATALOG_TOOL, json!({})),
            WorkbenchAction::Search { database_key, query } => {
                (SEARCH_TOOL, json!({"database_key": database_key, "query": query}))
            }
            WorkbenchAction::Read { database_key, selector } => {
                (READ_TOOL, json!({"database_key": database_key, "selector": selector}))
            }
            WorkbenchAction::Inspect { database_key } => (INSPECT_TOOL, json!({"database_key": database_key})),
            WorkbenchAction::Verify { database_key } => (VERIFY_TOOL, json!({"database_key": database_key})),
        };
        let result = self.perform(tool_id, request).await?;
        let text = serde_json::to_string_pretty(&result).map_err(|_| ToolFault::InvalidResult)?;
        Ok(json!({"text": text}))
    }

    async fn perform(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        match tool_id {
            CATALOG_TOOL => {
                if !request.as_object().is_some_and(|object| object.is_empty()) {
                    return Err(ToolFault::InvalidRequest);
                }
                let listing = self.kernel("map-list", None, json!({})).await?.map_err(|_| ToolFault::ReadFailed)?;
                catalog_from_map_list(&listing, self.map.parent().unwrap_or(Path::new(".")))
            }
            SEARCH_TOOL => {
                let request: SearchRequest = serde_json::from_value(request).map_err(|_| ToolFault::InvalidRequest)?;
                let key = bounded_text(request.database_key, MAX_KEY_CHARS)?;
                let query = bounded_text(request.query, MAX_QUERY_CHARS)?;
                let reply = self.kernel("search", Some(&key), json!({"query": query, "limit": MAX_SEARCH_HITS})).await?;
                Ok(envelope(reply.and_then(search_hits)))
            }
            READ_TOOL => {
                let request: ReadRequest = serde_json::from_value(request).map_err(|_| ToolFault::InvalidRequest)?;
                let key = bounded_text(request.database_key, MAX_KEY_CHARS)?;
                let selector = bounded_text(request.selector, MAX_SELECTOR_CHARS)?;
                Ok(envelope(self.kernel("get", Some(&key), json!({"si_id": selector})).await?))
            }
            INSPECT_TOOL | VERIFY_TOOL => {
                let request: DatabaseRequest = serde_json::from_value(request).map_err(|_| ToolFault::InvalidRequest)?;
                let key = bounded_text(request.database_key, MAX_KEY_CHARS)?;
                let operation = if tool_id == INSPECT_TOOL { "info" } else { "verify" };
                Ok(envelope(self.kernel(operation, Some(&key), json!({})).await?))
            }
            _ => Err(ToolFault::NotFound),
        }
    }

    /// Runs one kernel operation. The outer error is a transport fault; the inner error is the
    /// kernel's own failure message (unknown corpus key, unknown SI_ID, ...).
    async fn kernel(&self, operation: &str, corpus: Option<&str>, arguments: Value) -> Result<Result<Value, String>, ToolFault> {
        let mut command = tokio::process::Command::new(&self.executable);
        command.arg(operation).arg("--map").arg(&self.map);
        if let Some(corpus) = corpus {
            command.arg("--corpus").arg(corpus);
        }
        if arguments.as_object().is_some_and(|object| !object.is_empty()) {
            command.arg("--args-json").arg(arguments.to_string());
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        let mut child = command.spawn().map_err(|_| ToolFault::ExecutionFailed)?;
        let mut stdout = child.stdout.take().ok_or(ToolFault::ExecutionFailed)?;
        let run = async move {
            let mut bytes = Vec::new();
            (&mut stdout)
                .take(MAX_TOOL_OUTPUT_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .await
                .map_err(|_| ToolFault::ExecutionFailed)?;
            if bytes.len() > MAX_TOOL_OUTPUT_BYTES {
                return Err(ToolFault::LimitExceeded);
            }
            child.wait().await.map_err(|_| ToolFault::ExecutionFailed)?;
            Ok(bytes)
        };
        let bytes = tokio::time::timeout(KERNEL_TIMEOUT, run).await.map_err(|_| ToolFault::ExecutionFailed)??;
        parse_reply(&bytes)
    }
}

#[async_trait]
impl ToolProvider for IwsSiTools {
    fn descriptors(&self) -> &[ToolDescriptor] {
        &self.descriptors
    }

    fn is_enabled(&self, tool_id: &str) -> bool {
        self.descriptors.iter().any(|descriptor| descriptor.tool_id == tool_id)
    }

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        self.invoke_in("default", tool_id, request).await
    }

    async fn invoke_in(&self, _scope: &str, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        self.perform(tool_id, request).await
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum WorkbenchAction {
    Catalog,
    Reader { database_key: String, selector: Option<String> },
    Search { database_key: String, query: String },
    Read { database_key: String, selector: String },
    Inspect { database_key: String },
    Verify { database_key: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DatabaseRequest {
    database_key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchRequest {
    database_key: String,
    query: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadRequest {
    database_key: String,
    selector: String,
}

fn parse_reply(bytes: &[u8]) -> Result<Result<Value, String>, ToolFault> {
    let mut reply: Value = serde_json::from_slice(bytes).map_err(|_| ToolFault::InvalidResult)?;
    match reply["ok"].as_bool() {
        Some(true) => Ok(Ok(reply["result"].take())),
        Some(false) => Ok(Err(reply["error"].as_str().unwrap_or("SI kernel operation failed").chars().take(2048).collect())),
        None => Err(ToolFault::InvalidResult),
    }
}

fn envelope(reply: Result<Value, String>) -> Value {
    match reply {
        Ok(result) => json!({"ok": true, "result": result}),
        Err(error) => json!({"ok": false, "error": error}),
    }
}

fn search_hits(result: Value) -> Result<Value, String> {
    let hits = result["hits"].as_array().ok_or_else(|| "SI kernel returned no search hits".to_owned())?;
    Ok(Value::Array(
        hits.iter()
            .map(|hit| json!({"si_id": hit["SI_ID"], "title": hit["title"], "excerpt": hit["snippet"]}))
            .collect(),
    ))
}

fn catalog_from_map_list(listing: &Value, map_directory: &Path) -> Result<Value, ToolFault> {
    let corpora = listing["corpora"].as_array().ok_or(ToolFault::InvalidResult)?;
    let mut databases = Vec::new();
    let mut unavailable = Vec::new();
    for entry in corpora {
        let key = entry["corpus_key"].as_str().ok_or(ToolFault::InvalidResult)?;
        let title = entry["title"].as_str().filter(|title| !title.is_empty()).unwrap_or(key);
        let stored = Path::new(entry["path"].as_str().ok_or(ToolFault::InvalidResult)?);
        if !map_directory.join(stored).is_file() {
            unavailable.push(json!({"database_key": key, "title": title}));
            continue;
        }
        let collection = key.split('/').next().unwrap_or("SI");
        let mut database = json!({"database_key": key, "title": title, "collection": collection,
            "constructed": collection == "SI_construct"});
        if let Some(count) = entry["document_count"].as_i64() {
            database["document_count"] = json!(count);
        }
        databases.push(database);
    }
    let order = |value: &Value, field: &str| value[field].as_str().unwrap_or_default().to_owned();
    databases.sort_by_key(|entry| (order(entry, "collection"), order(entry, "title"), order(entry, "database_key")));
    Ok(json!({
        "protocol": PROTOCOL,
        "databases": databases,
        "unavailable_mappings": unavailable,
        "utilities": [
            {"id": "iws_si", "name": "SI v4.0.0 kernel (C++)", "operations": ["read", "search", "inspect", "verify"], "read_only": true}
        ]
    }))
}

fn bounded_text(value: String, max_chars: usize) -> Result<String, ToolFault> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > max_chars
        || trimmed.chars().any(char::is_control)
        || trimmed.starts_with('-')
    {
        return Err(ToolFault::InvalidRequest);
    }
    Ok(trimmed.to_owned())
}

fn tool_descriptors() -> Vec<ToolDescriptor> {
    vec![
        descriptor(
            CATALOG_TOOL,
            "List the SI v4.0.0 corpora registered in the IWS_SI file map, with document counts.",
            json!({"type":"object", "additionalProperties":false}),
        ),
        descriptor(
            SEARCH_TOOL,
            "Full-text search of one SI corpus. The database key must come from iws_si.catalog.",
            json!({"type":"object", "required":["database_key", "query"], "properties":{"database_key":{"type":"string", "maxLength":512}, "query":{"type":"string", "minLength":1, "maxLength":256}}, "additionalProperties":false}),
        ),
        descriptor(
            READ_TOOL,
            "Read one SI document's sections by SI_ID or unique SI_ID prefix. The database key must come from iws_si.catalog.",
            json!({"type":"object", "required":["database_key", "selector"], "properties":{"database_key":{"type":"string", "maxLength":512}, "selector":{"type":"string", "minLength":1, "maxLength":256}}, "additionalProperties":false}),
        ),
        descriptor(INSPECT_TOOL, "Read metadata and document counts of one SI corpus without changing it.", database_request_schema()),
        descriptor(
            VERIFY_TOOL,
            "Verify one SI corpus against SI v4.0.0: schema, SQLite integrity, full-text index, SI_IDs, classification, local maps, and facsimile BLOBs.",
            database_request_schema(),
        ),
    ]
}

fn database_request_schema() -> Value {
    json!({"type":"object", "required":["database_key"], "properties":{"database_key":{"type":"string", "maxLength":512}}, "additionalProperties":false})
}

fn descriptor(id: &str, description: &str, request_schema: Value) -> ToolDescriptor {
    ToolDescriptor {
        tool_id: id.into(),
        version: "2".into(),
        description: description.into(),
        request_schema,
        result_schema: json!({"type":"object", "additionalProperties":true}),
        authority_scope: "workspace_read".into(),
        replay_policy: ReplayPolicy::Idempotent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_reports_v4_corpora_and_unresolvable_mappings() {
        let directory = tempfile::tempdir().unwrap();
        let runtime = directory.path().join("runtime");
        std::fs::create_dir_all(directory.path().join("SI_construct/_CFA/L1_V1")).unwrap();
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(directory.path().join("SI_construct/_CFA/L1_V1/corpus.sqlite"), b"placeholder").unwrap();
        let listing = json!({"corpora": [
            {"corpus_key": "SI_construct/_CFA/L1_V1", "path": "../SI_construct/_CFA/L1_V1/corpus.sqlite", "title": "_CFA/L1_V1", "document_count": 181},
            {"corpus_key": "SI_construct/_gone", "path": "../SI_construct/_gone/corpus.sqlite", "title": "_gone", "document_count": 3},
        ]});
        let catalog = catalog_from_map_list(&listing, &runtime).unwrap();
        assert_eq!(catalog["protocol"], PROTOCOL);
        assert_eq!(catalog["databases"].as_array().unwrap().len(), 1);
        assert_eq!(catalog["databases"][0]["collection"], "SI_construct");
        assert_eq!(catalog["databases"][0]["constructed"], true);
        assert_eq!(catalog["databases"][0]["document_count"], 181);
        assert_eq!(catalog["unavailable_mappings"][0]["database_key"], "SI_construct/_gone");
    }

    #[test]
    fn kernel_replies_map_to_tool_envelopes() {
        let hits = parse_reply(br#"{"ok":true,"operation":"search","result":{"query":"\"x\"","hits":[{"SI_ID":"a","title":"A","snippet":"[x]"}]}}"#)
            .unwrap()
            .and_then(search_hits);
        assert_eq!(envelope(hits), json!({"ok": true, "result": [{"si_id": "a", "title": "A", "excerpt": "[x]"}]}));
        let failed = parse_reply(br#"{"ok":false,"operation":"get","error":"Unknown SI_ID"}"#).unwrap();
        assert_eq!(envelope(failed), json!({"ok": false, "error": "Unknown SI_ID"}));
        assert_eq!(parse_reply(b"not json"), Err(ToolFault::InvalidResult));
        assert_eq!(bounded_text("--map".into(), 64), Err(ToolFault::InvalidRequest));
    }

    /// End-to-end through the real kernel when it has been built (`IWS_Kernel/SI_protocol/si_core/build.ps1`).
    #[tokio::test]
    async fn workbench_reads_a_corpus_through_the_cpp_kernel() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let executable = workspace.join(KERNEL_BUILD_PATH);
        if !executable.is_file() {
            eprintln!("skipping: SI kernel not built at {}", executable.display());
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let map = directory.path().join("runtime/si_file_map.sqlite");
        let corpus = directory.path().join("SI_construct/_fixture/corpus.sqlite");
        std::fs::create_dir_all(corpus.parent().unwrap()).unwrap();
        let cli = |arguments: &[&str]| {
            let output = std::process::Command::new(&executable).args(arguments).arg("--map").arg(&map).output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            serde_json::from_slice::<Value>(&output.stdout).unwrap()["result"].take()
        };
        cli(&["create-corpus", "--path", corpus.to_str().unwrap(), "--corpus-key", "SI_construct/_fixture", "--title", "Fixture", "--register", "true"]);
        let created = cli(&["create-document", "--corpus", "SI_construct/_fixture", "--sku", "ISBN9780000000000",
            "--category", "finance", "--sub-index", "bonds", "--title", "Bond duration", "--abstract", "Macaulay duration"]);
        let si_id = created["SI_ID"].as_str().unwrap().to_owned();

        let tools = IwsSiTools::with_paths(executable.clone(), map.clone()).unwrap();
        let text = |value: Value| serde_json::from_str::<Value>(value["text"].as_str().unwrap()).unwrap();
        let catalog = text(tools.run_ui(r#"{"action":"catalog"}"#).await.unwrap());
        assert_eq!(catalog["databases"][0]["database_key"], "SI_construct/_fixture");
        assert_eq!(catalog["databases"][0]["document_count"], 1);
        let search = tools.invoke(SEARCH_TOOL, json!({"database_key": "SI_construct/_fixture", "query": "Macaulay"})).await.unwrap();
        assert_eq!(search["ok"], true);
        assert_eq!(search["result"][0]["si_id"], si_id.as_str());
        let page = text(tools.run_ui(r#"{"action":"reader","database_key":"SI_construct/_fixture"}"#).await.unwrap());
        assert_eq!(page["id"], si_id.as_str());
        assert!(page["markdown"].as_str().unwrap().contains("Bond duration"));
        let verify = tools.invoke(VERIFY_TOOL, json!({"database_key": "SI_construct/_fixture"})).await.unwrap();
        assert_eq!(verify["ok"], true);
        assert_eq!(verify["result"]["ok"], true);
        let missing = tools.invoke(READ_TOOL, json!({"database_key": "SI_construct/_absent", "selector": "abc"})).await.unwrap();
        assert_eq!(missing["ok"], false);
    }
}
