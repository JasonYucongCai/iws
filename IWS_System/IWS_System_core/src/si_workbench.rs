use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf}; // iws-si live discovery 2026-12-01-22-40
use std::process::Command;

use async_trait::async_trait;
use iws_agent_tools::{ReplayPolicy, ToolDescriptor, ToolFault, ToolProvider};
use iws_si_system_core::FileMap;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const CATALOG_TOOL: &str = "iws_si.catalog";
const SEARCH_TOOL: &str = "iws_si.search";
const READ_TOOL: &str = "iws_si.read";
const INSPECT_TOOL: &str = "iws_si.inspect";
const VERIFY_TOOL: &str = "iws_si.verify";
const MAX_QUERY_CHARS: usize = 256;
const MAX_SELECTOR_CHARS: usize = 256;
const MAX_CONSTRUCT_SCAN_DEPTH: usize = 8;
const MAX_CONSTRUCT_SCAN_ENTRIES: usize = 20_000;
const MAX_CONSTRUCT_DATABASES: usize = 512;
const MAX_TOOL_OUTPUT_BYTES: usize = 1_048_576;

struct ConstructDatabase {
    title: String,
}

pub(crate) struct IwsSiTools {
    map: FileMap,
    construct_root: Option<PathBuf>,
    core_basic_executable: PathBuf,
    core_utility_executable: PathBuf,
    descriptors: Vec<ToolDescriptor>,
}

impl IwsSiTools {
    pub(crate) fn open(workspace: &Path) -> Option<Self> {
        let si_root = workspace.join("IWS_SI").canonicalize().ok()?;
        let map = FileMap::open(si_root.join("runtime/file_map_sql.sqlite")).ok()?;
        let (_, core_basic_executable) = map.tool("core_basic").ok()?;
        let (_, core_utility_executable) = map.tool("core_utility").ok()?;
        let construct_root = si_root.join("SI_construct").canonicalize().ok();

        Some(Self {
            map,
            construct_root,
            core_basic_executable,
            core_utility_executable,
            descriptors: tool_descriptors(),
        })
    }

    pub(crate) async fn run_ui(&self, input: &str) -> Result<Value, ToolFault> {
        let action: WorkbenchAction =
            serde_json::from_str(input).map_err(|_| ToolFault::InvalidRequest)?;
        let (tool_id, request) = match action {
            WorkbenchAction::Reader { database_key, selector } => {
                let path = self.database_path(&bounded_text(database_key, 512)?)?;
                let selector = selector.map(|value| bounded_text(value, MAX_SELECTOR_CHARS)).transpose()?;
                let record = tokio::task::spawn_blocking(move || read_corpus_page(&path, selector.as_deref()))
                    .await.map_err(|_| ToolFault::ExecutionFailed)??;
                let text = serde_json::to_string(&record).map_err(|_| ToolFault::InvalidResult)?;
                if text.len() > MAX_TOOL_OUTPUT_BYTES {
                    return Err(ToolFault::LimitExceeded);
                }
                return Ok(json!({"text": text}));
            }
            WorkbenchAction::Catalog => (CATALOG_TOOL, json!({})),
            WorkbenchAction::Search {
                database_key,
                query,
            } => (
                SEARCH_TOOL,
                json!({"database_key": database_key, "query": query}),
            ),
            WorkbenchAction::Read {
                database_key,
                selector,
            } => (
                READ_TOOL,
                json!({"database_key": database_key, "selector": selector}),
            ),
            WorkbenchAction::Inspect { database_key } => {
                (INSPECT_TOOL, json!({"database_key": database_key}))
            }
            WorkbenchAction::Verify { database_key } => {
                (VERIFY_TOOL, json!({"database_key": database_key}))
            }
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
                self.catalog()
            }
            SEARCH_TOOL => {
                let request: SearchRequest =
                    serde_json::from_value(request).map_err(|_| ToolFault::InvalidRequest)?;
                let database_key = bounded_text(request.database_key, 512)?;
                let query = bounded_text(request.query, MAX_QUERY_CHARS)?;
                self.execute(
                    Utility::CoreBasic,
                    &database_key,
                    vec!["search".into(), query],
                )
                .await
            }
            READ_TOOL => {
                let request: ReadRequest =
                    serde_json::from_value(request).map_err(|_| ToolFault::InvalidRequest)?;
                let database_key = bounded_text(request.database_key, 512)?;
                let selector = bounded_text(request.selector, MAX_SELECTOR_CHARS)?;
                self.execute(
                    Utility::CoreBasic,
                    &database_key,
                    vec!["get".into(), "--id".into(), selector],
                )
                .await
            }
            INSPECT_TOOL | VERIFY_TOOL => {
                let request: DatabaseRequest =
                    serde_json::from_value(request).map_err(|_| ToolFault::InvalidRequest)?;
                let database_key = bounded_text(request.database_key, 512)?;
                let arguments = if tool_id == INSPECT_TOOL {
                    vec!["info".into()]
                } else {
                    vec!["verify".into()]
                };
                self.execute(Utility::CoreUtility, &database_key, arguments)
                    .await
            }
            _ => Err(ToolFault::NotFound),
        }
    }

    fn catalog(&self) -> Result<Value, ToolFault> {
        let (mapped, missing): (Vec<_>, Vec<_>) = self // iws-si corpus inventory 2026-12-01-22-40
            .map
            .databases()
            .map_err(|_| ToolFault::ReadFailed)?
            .into_iter()
            .partition(|entry| self.map.database_path(&entry.database_key).is_ok()); // iws-si corpus inventory 2026-12-01-22-40
        let mut databases = mapped.into_iter().map(|entry| DatabaseSummary { // iws-si corpus inventory 2026-12-01-22-40
                database_key: entry.database_key.clone(),
                title: entry.title,
                collection: entry
                    .database_key
                    .split('/')
                    .next()
                    .unwrap_or("SI")
                    .to_owned(),
                document_count: Some(entry.document_count),
                constructed: false,
            })
            .collect::<Vec<_>>();

        databases.extend(
            self.construct_root.as_deref().map(discover_construct_databases).unwrap_or_default() // iws-si live discovery 2026-12-01-22-40
                .iter()
                .map(|(key, entry)| DatabaseSummary {
                    database_key: key.clone(),
                    title: entry.title.clone(),
                    collection: "SI_construct".into(),
                    document_count: None,
                    constructed: true,
                }),
        );
        databases.sort_by(|left, right| {
            left.collection
                .cmp(&right.collection)
                .then_with(|| left.title.cmp(&right.title))
                .then_with(|| left.database_key.cmp(&right.database_key))
        });

        Ok(json!({
            "protocol": "SL_V3.0.9",
            "databases": databases,
            "unavailable_mappings": missing.into_iter().map(|entry| json!({"database_key": entry.database_key, "title": entry.title})).collect::<Vec<_>>(), // iws-si corpus inventory 2026-12-01-22-40
            "utilities": [
                {"id":"core_basic", "name":"Core Basic Reader", "operations":["read", "search"], "read_only":true},
                {"id":"core_utility", "name":"Core Utility", "operations":["inspect", "verify"], "read_only":true}
            ]
        }))
    }

    async fn execute(
        &self,
        utility: Utility,
        database_key: &str,
        arguments: Vec<String>,
    ) -> Result<Value, ToolFault> {
        let database = self.database_path(database_key)?;
        let executable = match utility {
            Utility::CoreBasic => self.core_basic_executable.clone(),
            Utility::CoreUtility => self.core_utility_executable.clone(),
        };
        let output = tokio::task::spawn_blocking(move || {
            Command::new(executable)
                .args(arguments)
                .arg("--database")
                .arg(database)
                .output()
        })
        .await
        .map_err(|_| ToolFault::ExecutionFailed)?
        .map_err(|_| ToolFault::ExecutionFailed)?;

        if output.stdout.len() > MAX_TOOL_OUTPUT_BYTES {
            return Err(ToolFault::LimitExceeded);
        }
        let result = serde_json::from_slice::<Value>(&output.stdout).unwrap_or_else(|_| {
            Value::String(String::from_utf8_lossy(&output.stdout).into_owned())
        });
        let stderr: String = String::from_utf8_lossy(&output.stderr)
            .chars()
            .take(8192)
            .collect();
        Ok(json!({
            "ok": output.status.success(),
            "exit_code": output.status.code(),
            "result": result,
            "stderr": stderr
        }))
    }

    pub(crate) fn database_path(&self, key: &str) -> Result<PathBuf, ToolFault> {
        if let Some(relative) = key.strip_prefix("SI_construct/") { // iws-si live discovery 2026-12-01-22-40
            let root = self.construct_root.as_ref().ok_or(ToolFault::NotFound)?; // iws-si live discovery 2026-12-01-22-40
            return resolve_construct_database(root, relative); // iws-si live discovery 2026-12-01-22-40
        } // iws-si live discovery 2026-12-01-22-40
        self.map.database_path(key).map_err(|_| ToolFault::NotFound)
    }
}

#[async_trait]
impl ToolProvider for IwsSiTools {
    fn descriptors(&self) -> &[ToolDescriptor] {
        &self.descriptors
    }

    fn is_enabled(&self, tool_id: &str) -> bool {
        self.descriptors
            .iter()
            .any(|descriptor| descriptor.tool_id == tool_id)
    }

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        self.invoke_in("default", tool_id, request).await
    }

    async fn invoke_in(
        &self,
        _scope: &str,
        tool_id: &str,
        request: Value,
    ) -> Result<Value, ToolFault> {
        self.perform(tool_id, request).await
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum WorkbenchAction {
    Catalog,
    Reader {
        database_key: String,
        selector: Option<String>,
    },
    Search {
        database_key: String,
        query: String,
    },
    Read {
        database_key: String,
        selector: String,
    },
    Inspect {
        database_key: String,
    },
    Verify {
        database_key: String,
    },
}

#[derive(Clone, Serialize)]
struct ReaderEntry {
    id: String,
    title: String,
}

#[derive(Serialize)]
struct ReaderLink {
    href: String,
    label: String,
    direction: si_local_map::Direction,
    target: ReaderEntry,
}

fn read_corpus_page(path: &Path, selector: Option<&str>) -> Result<Value, ToolFault> {
    let failed = |_| ToolFault::ReadFailed;
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(failed)?;
    let index: Option<String> = connection.query_row(
        "SELECT SI_ID FROM documents WHERE is_book_index = 1 ORDER BY id_i LIMIT 1",
        [], |row| row.get(0),
    ).optional().map_err(failed)?;
    let selector = selector.or(index.as_deref());
    let mut statement = connection.prepare(
        "SELECT SI_ID, SI_Section_1_1, source_path,
            CASE WHEN length(CAST(original_markdown AS BLOB)) <= ?2 THEN original_markdown END,
                SI_Section_1_5, SI_Section_1_6
         FROM documents WHERE ?1 IS NULL OR SI_ID = ?1 OR substr(SI_ID, 1, length(?1)) = ?1
         ORDER BY SI_ID = ?1 DESC, SI_Section_1_1 COLLATE NOCASE, SI_ID LIMIT 2",
    ).map_err(failed)?;
    let mut rows = statement.query(params![selector, MAX_TOOL_OUTPUT_BYTES as i64 / 2]).map_err(failed)?;
    let row = rows.next().map_err(failed)?.ok_or(ToolFault::NotFound)?;
    let id: String = row.get(0).map_err(failed)?;
    let title: String = row.get(1).map_err(failed)?;
    let source: String = row.get(2).map_err(failed)?;
    let markdown: Option<String> = row.get(3).map_err(failed)?;
    let outgoing: String = row.get(4).map_err(failed)?;
    let incoming: String = row.get(5).map_err(failed)?;
    if selector.is_some_and(|value| value != id) && rows.next().map_err(failed)?.is_some() {
        return Err(ToolFault::InvalidRequest);
    }
    let markdown = markdown.ok_or(ToolFault::LimitExceeded)?;
    let links = reader_links(&connection, &source, &outgoing, &incoming)?;
    let contents = if let Some(index_id) = &index {
        let (source, outgoing): (String, String) = connection.query_row(
            "SELECT source_path, SI_Section_1_5 FROM documents WHERE SI_ID = ?1", [index_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).map_err(failed)?;
        let mut seen = std::collections::BTreeSet::from([index_id.clone()]);
        reader_links(&connection, &source, &outgoing, "")?.into_iter()
            .filter_map(|entry| seen.insert(entry.target.id.clone()).then_some(entry.target))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let (previous, next) = if index.as_deref() == Some(&id) && !contents.is_empty() {
        (None, contents.first().cloned())
    } else if let Some(position) = contents.iter().position(|entry| entry.id == id) {
        let previous = if position == 0 {
            index.as_ref().map(|id| ReaderEntry { id: id.clone(), title: "Book index".to_owned() })
        } else {
            contents.get(position - 1).cloned()
        };
        (previous, contents.get(position + 1).cloned())
    } else {
        let neighbor = |sql: &str| connection.query_row(sql, params![title, id], |row| {
            Ok(ReaderEntry { id: row.get(0)?, title: row.get(1)? })
        }).optional().map_err(failed);
        (
            neighbor("SELECT SI_ID, SI_Section_1_1 FROM documents
                WHERE (SI_Section_1_1 COLLATE NOCASE, SI_ID) < (?1, ?2)
                ORDER BY SI_Section_1_1 COLLATE NOCASE DESC, SI_ID DESC LIMIT 1")?,
            neighbor("SELECT SI_ID, SI_Section_1_1 FROM documents
                WHERE (SI_Section_1_1 COLLATE NOCASE, SI_ID) > (?1, ?2)
                ORDER BY SI_Section_1_1 COLLATE NOCASE, SI_ID LIMIT 1")?,
        )
    };
    Ok(json!({"id":id, "title":title, "markdown":markdown, "index":index,
        "previous":previous, "next":next, "links":links}))
}

fn reader_links(connection: &Connection, source: &str, outgoing: &str, incoming: &str) -> Result<Vec<ReaderLink>, ToolFault> {
    let parsed = si_local_map::parse_markdown(source.to_owned(), &format!(
        "## 1.4. Outgoing Local Map\n\n{outgoing}\n\n## 1.5. Incoming Local Map\n\n{incoming}"
    ));
    let mut lookup = connection.prepare_cached(
        "SELECT SI_ID, SI_Section_1_1 FROM documents WHERE source_path = ?1 OR SI_ID = ?2
         ORDER BY source_path = ?1 DESC LIMIT 1",
    ).map_err(|_| ToolFault::ReadFailed)?;
    let mut links = Vec::new();
    for entry in parsed.maps.into_iter().take(2048) {
        let href = entry.href.split(['#', '?']).next().unwrap_or_default();
        let href = href.trim_start_matches("./");
        if href.is_empty() || href.contains([':', '\\']) || href.starts_with('/') || href.split('/').any(|part| part == "..") {
            continue;
        }
        let folder = source.rsplit_once('/').map_or("", |(folder, _)| folder);
        let relative = if folder.is_empty() { href.to_owned() } else { format!("{folder}/{href}") };
        let target = lookup.query_row(params![relative, href.strip_suffix(".md").unwrap_or(href)], |row| {
            Ok(ReaderEntry { id: row.get(0)?, title: row.get(1)? })
        }).optional().map_err(|_| ToolFault::ReadFailed)?;
        if let Some(target) = target {
            links.push(ReaderLink { href: entry.href, label: entry.label, direction: entry.direction, target });
        }
    }
    Ok(links)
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

#[derive(Serialize)]
struct DatabaseSummary {
    database_key: String,
    title: String,
    collection: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    document_count: Option<i64>,
    constructed: bool,
}

enum Utility {
    CoreBasic,
    CoreUtility,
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

fn resolve_construct_database(root: &Path, relative: &str) -> Result<PathBuf, ToolFault> { // iws-si live discovery 2026-12-01-22-40
    if relative.is_empty() || relative.contains(['\\', ':']) || relative.split('/').any(|part| part.is_empty() || part == "." || part == "..") { // iws-si live discovery 2026-12-01-22-40
        return Err(ToolFault::InvalidRequest); // iws-si live discovery 2026-12-01-22-40
    } // iws-si live discovery 2026-12-01-22-40
    let relative_path = Path::new(relative); // iws-si live discovery 2026-12-01-22-40
    if !relative_path.components().all(|part| matches!(part, Component::Normal(_))) { return Err(ToolFault::InvalidRequest); } // iws-si live discovery 2026-12-01-22-40
    let candidate = root.join(relative_path).join("corpus.sqlite"); // iws-si live discovery 2026-12-01-22-40
    let path = candidate.canonicalize().map_err(|_| ToolFault::NotFound)?; // iws-si live discovery 2026-12-01-22-40
    if path != candidate || !path.is_file() { return Err(ToolFault::NotFound); } // iws-si live discovery 2026-12-01-22-40
    Ok(path) // iws-si live discovery 2026-12-01-22-40
} // iws-si live discovery 2026-12-01-22-40

fn discover_construct_databases(root: &Path) -> BTreeMap<String, ConstructDatabase> {
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    let mut databases = BTreeMap::new();
    let mut visited_entries = 0usize;

    while let Some((directory, depth)) = pending.pop() {
        if depth > MAX_CONSTRUCT_SCAN_DEPTH || databases.len() >= MAX_CONSTRUCT_DATABASES {
            continue;
        }
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        let mut entries = entries.filter_map(Result::ok).collect::<Vec<_>>();
        entries.sort_by_key(|entry| entry.file_name());

        for entry in entries {
            visited_entries += 1;
            if visited_entries > MAX_CONSTRUCT_SCAN_ENTRIES {
                return databases;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                pending.push((entry.path(), depth + 1));
                continue;
            }
            if !file_type.is_file() || entry.file_name() != OsStr::new("corpus.sqlite") {
                continue;
            }
            let Ok(path) = entry.path().canonicalize() else {
                continue;
            };
            if !path.starts_with(root) {
                continue;
            }
            let Some(parent) = path.parent() else {
                continue;
            };
            let Ok(relative_parent) = parent.strip_prefix(root) else {
                continue;
            };
            let relative = relative_parent.to_string_lossy().replace('\\', "/");
            if relative.is_empty() {
                continue;
            }
            let database_key = format!("SI_construct/{relative}");
            let title = parent
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            databases.insert(database_key, ConstructDatabase { title }); // iws-si live discovery 2026-12-01-22-41
        }
    }
    databases
}

fn tool_descriptors() -> Vec<ToolDescriptor> {
    vec![
        descriptor(
            CATALOG_TOOL,
            "List the local SI database catalog, including constructed corpora and read-only utilities.",
            json!({"type":"object", "additionalProperties":false}),
        ),
        descriptor(
            SEARCH_TOOL,
            "Search one selected SI corpus. The database key must come from iws_si.catalog.",
            json!({"type":"object", "required":["database_key", "query"], "properties":{"database_key":{"type":"string", "maxLength":512}, "query":{"type":"string", "minLength":1, "maxLength":256}}, "additionalProperties":false}),
        ),
        descriptor(
            READ_TOOL,
            "Read one SI document by selector from a selected corpus. The database key must come from iws_si.catalog.",
            json!({"type":"object", "required":["database_key", "selector"], "properties":{"database_key":{"type":"string", "maxLength":512}, "selector":{"type":"string", "minLength":1, "maxLength":256}}, "additionalProperties":false}),
        ),
        descriptor(
            INSPECT_TOOL,
            "Read metadata from one selected SI corpus without changing it.",
            database_request_schema(),
        ),
        descriptor(
            VERIFY_TOOL,
            "Verify the SQLite schema, integrity, foreign keys, and full-text coverage of one selected SI corpus.",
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
        version: "1".into(),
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
    fn reader_uses_index_order_and_only_resolves_corpus_documents() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("corpus.sqlite");
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("CREATE TABLE documents (
            id_i INTEGER PRIMARY KEY, SI_ID TEXT UNIQUE, SI_Section_1_1 TEXT,
            source_path TEXT UNIQUE, original_markdown TEXT, SI_Section_1_5 TEXT,
            SI_Section_1_6 TEXT, is_book_index INTEGER);").unwrap();
        for (id, title, source, links, index) in [
            ("index", "Contents", "index.md", "- [Zebra](zebra.md)\n- [Apple](apple.md)\n- [Missing](absent.md)", true),
            ("apple", "Apple", "apple.md", "", false),
            ("zebra", "Zebra", "zebra.md", "", false),
        ] {
            connection.execute("INSERT INTO documents VALUES (NULL, ?1, ?2, ?3, 'Document body', ?4, '', ?5)",
                params![id, title, source, links, index]).unwrap();
        }
        let index = read_corpus_page(&path, None).unwrap();
        assert_eq!(index["id"], "index");
        assert_eq!(index["links"].as_array().unwrap().len(), 2);
        assert_eq!(index["next"]["id"], "zebra");
        let chapter = read_corpus_page(&path, Some("zeb")).unwrap();
        assert_eq!(chapter["previous"]["id"], "index");
        assert_eq!(chapter["next"]["id"], "apple");
        assert_eq!(chapter["markdown"], "Document body");
        assert_eq!(read_corpus_page(&path, Some("absent")), Err(ToolFault::NotFound));
    }

    #[test]
    fn construct_discovery_is_recursive_and_uses_relative_database_keys() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path().join("SI_construct");
        let corpus = root.join("_CFA/L1_V1/corpus.sqlite");
        fs::create_dir_all(corpus.parent().expect("corpus parent")).expect("create corpus folder");
        fs::write(&corpus, b"database placeholder").expect("create corpus file");

        let discovered =
            discover_construct_databases(&root.canonicalize().expect("canonical root"));

        assert_eq!(discovered.len(), 1);
        assert!(discovered.contains_key("SI_construct/_CFA/L1_V1"));
        let canonical = root.canonicalize().unwrap(); // iws-si live discovery regression 2026-12-01-22-41
        assert_eq!(resolve_construct_database(&canonical, "_CFA/L1_V1").unwrap(), corpus.canonicalize().unwrap()); // iws-si live discovery regression 2026-12-01-22-41
        assert_eq!(resolve_construct_database(&canonical, "../elsewhere"), Err(ToolFault::InvalidRequest)); // iws-si live discovery regression 2026-12-01-22-41
        assert_eq!(resolve_construct_database(&canonical, "missing"), Err(ToolFault::NotFound)); // iws-si live discovery regression 2026-12-01-22-41
    }
}
