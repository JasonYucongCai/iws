use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAP_SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS metadata (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
INSERT OR IGNORE INTO metadata VALUES ('schema_version', '1');
INSERT OR IGNORE INTO metadata VALUES ('protocol', 'SL_V3.0.9');
CREATE TABLE IF NOT EXISTS database_map (
    database_key TEXT PRIMARY KEY,
    database_path TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    index_si_id TEXT,
    document_count INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE TABLE IF NOT EXISTS tool_map (
    tool_key TEXT PRIMARY KEY,
    executable_path TEXT NOT NULL,
    database_option TEXT,
    protocol TEXT NOT NULL DEFAULT 'iws-si-tool-v1',
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseEntry {
    pub database_key: String,
    pub database_path: String,
    pub title: String,
    pub index_si_id: Option<String>,
    pub document_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolEntry {
    pub tool_key: String,
    pub executable_path: String,
    pub database_option: Option<String>,
    pub protocol: String,
}

#[derive(Debug, Deserialize)]
pub struct ToolRequest {
    #[serde(default)]
    pub request_id: Option<String>,
    pub tool: String,
    #[serde(default)]
    pub database_key: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug)]
pub struct FileMap {
    path: PathBuf,
}

impl FileMap {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path
            .as_ref()
            .canonicalize()
            .with_context(|| format!("Cannot open file map: {}", path.as_ref().display()))?;
        let connection = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let schema_version: String = connection.query_row(
            "SELECT value FROM metadata WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )?;
        ensure!(
            schema_version == "1",
            "Unsupported file-map schema: {schema_version}"
        );
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn connect(&self, writable: bool) -> Result<Connection> {
        let flags = if writable {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        let connection = Connection::open_with_flags(&self.path, flags)?;
        connection.busy_timeout(std::time::Duration::from_secs(30))?;
        Ok(connection)
    }

    fn resolve(&self, stored_path: &str) -> Result<PathBuf> {
        let stored = Path::new(stored_path);
        let candidate = if stored.is_absolute() {
            stored.to_owned()
        } else {
            self.path
                .parent()
                .context("File map has no containing directory")?
                .join(stored)
        };
        candidate
            .canonicalize()
            .with_context(|| format!("Mapped path does not exist: {stored_path}"))
    }

    pub fn databases(&self) -> Result<Vec<DatabaseEntry>> {
        let connection = self.connect(false)?;
        let mut statement = connection.prepare(
            "SELECT database_key, database_path, title, index_si_id, document_count \
             FROM database_map ORDER BY database_key",
        )?;
        Ok(statement
            .query_map([], |row| {
                Ok(DatabaseEntry {
                    database_key: row.get(0)?,
                    database_path: row.get(1)?,
                    title: row.get(2)?,
                    index_si_id: row.get(3)?,
                    document_count: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn tools(&self) -> Result<Vec<ToolEntry>> {
        let connection = self.connect(false)?;
        let mut statement = connection.prepare(
            "SELECT tool_key, executable_path, database_option, protocol \
             FROM tool_map ORDER BY tool_key",
        )?;
        Ok(statement
            .query_map([], |row| {
                Ok(ToolEntry {
                    tool_key: row.get(0)?,
                    executable_path: row.get(1)?,
                    database_option: row.get(2)?,
                    protocol: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn database_path(&self, key: &str) -> Result<PathBuf> {
        let connection = self.connect(false)?;
        let stored: String = connection
            .query_row(
                "SELECT database_path FROM database_map WHERE database_key = ?1",
                [key],
                |row| row.get(0),
            )
            .with_context(|| format!("No database mapping for {key}"))?;
        let path = self.resolve(&stored)?;
        validate_corpus_database(&path, Some(key))?;
        Ok(path)
    }

    pub fn tool(&self, key: &str) -> Result<(ToolEntry, PathBuf)> {
        let connection = self.connect(false)?;
        let entry = connection
            .query_row(
                "SELECT tool_key, executable_path, database_option, protocol \
                 FROM tool_map WHERE tool_key = ?1",
                [key],
                |row| {
                    Ok(ToolEntry {
                        tool_key: row.get(0)?,
                        executable_path: row.get(1)?,
                        database_option: row.get(2)?,
                        protocol: row.get(3)?,
                    })
                },
            )
            .with_context(|| format!("Tool is not registered: {key}"))?;
        let executable = self.resolve(&entry.executable_path)?;
        ensure!(
            executable.is_file(),
            "Mapped tool is not a file: {}",
            executable.display()
        );
        Ok((entry, executable))
    }

    pub fn update_database_path(&self, key: &str, path: &Path) -> Result<()> {
        let resolved =
            resolve_input_path(self.path.parent().context("File map has no parent")?, path)?;
        validate_corpus_database(&resolved, Some(key))?;
        let stored = store_path_relative_to(self.path.parent().unwrap(), &resolved);
        let mut connection = self.connect(true)?;
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE database_map SET database_path = ?1, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
             WHERE database_key = ?2",
            params![stored, key],
        )?;
        ensure!(changed == 1, "No database mapping for {key}");
        transaction.commit()?;
        Ok(())
    }

    pub fn update_tool_path(&self, key: &str, path: &Path) -> Result<()> {
        let resolved =
            resolve_input_path(self.path.parent().context("File map has no parent")?, path)?;
        ensure!(
            resolved.is_file(),
            "Tool executable is not a file: {}",
            resolved.display()
        );
        let stored = store_path_relative_to(self.path.parent().unwrap(), &resolved);
        let connection = self.connect(true)?;
        let changed = connection.execute(
            "UPDATE tool_map SET executable_path = ?1, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE tool_key = ?2",
            params![stored, key],
        )?;
        ensure!(changed == 1, "Tool is not registered: {key}");
        Ok(())
    }

    pub fn dispatch(&self, request: ToolRequest) -> Result<Value> {
        ensure!(!request.tool.trim().is_empty(), "Tool key is required");
        ensure!(
            request.args.len() <= 64,
            "At most 64 tool arguments are permitted"
        );
        ensure!(
            request.args.iter().map(String::len).sum::<usize>() <= 65_536,
            "Tool argument payload exceeds 64 KiB"
        );
        let (tool, executable) = self.tool(&request.tool)?;
        let mut command = Command::new(executable);
        let mut mapped_database = None;
        if let Some(database_option) = &tool.database_option {
            let key = request
                .database_key
                .as_deref()
                .context("This tool requires a database_key")?;
            let database = self.database_path(key)?;
            ensure!(
                !request.args.iter().any(|argument| {
                    argument == database_option
                        || argument.starts_with(&format!("{database_option}="))
                }),
                "Database paths must be selected by database_key, not tool arguments"
            );
            mapped_database = Some((database_option.clone(), database));
        } else {
            ensure!(
                request.database_key.is_none(),
                "This tool does not accept a corpus database mapping"
            );
        }
        command.args(&request.args);
        if let Some((database_option, database)) = mapped_database {
            command.arg(database_option).arg(database);
        }
        let output = command.output().context("Could not start mapped utility")?;
        let stdout = match serde_json::from_slice::<Value>(&output.stdout) {
            Ok(value) => value,
            Err(_) => Value::String(String::from_utf8_lossy(&output.stdout).into_owned()),
        };
        Ok(json!({
            "request_id": request.request_id,
            "tool": request.tool,
            "ok": output.status.success(),
            "exit_code": output.status.code(),
            "result": stdout,
            "stderr": String::from_utf8_lossy(&output.stderr),
        }))
    }
}

pub fn initialize_map(map_path: &Path, database_root: &Path, tool_root: &Path) -> Result<FileMap> {
    let map_path = prepare_map_path(map_path)?;
    let map_parent = map_path.parent().context("File map has no parent")?;
    let database_root_resolved = resolve_input_path(map_parent, database_root)?;
    ensure!(
        database_root_resolved.is_dir(),
        "Database root is not a directory"
    );
    let database_root_spec = preserve_or_absolute(database_root, &database_root_resolved);
    let tool_root_resolved = resolve_input_path(map_parent, tool_root)?;
    ensure!(tool_root_resolved.is_dir(), "Tool root is not a directory");
    let tool_root_spec = preserve_or_absolute(tool_root, &tool_root_resolved);

    let connection = Connection::open(&map_path)?;
    connection.execute_batch(MAP_SCHEMA)?;
    for collection in ["SI_CFA", "SI_CFT"] {
        let collection_path = database_root_resolved.join(collection);
        if !collection_path.is_dir() {
            continue;
        }
        let mut books = std::fs::read_dir(&collection_path)?
            .filter_map(std::result::Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .collect::<Vec<_>>();
        books.sort_by_key(std::fs::DirEntry::file_name);
        for book in books {
            let database_path = book.path().join("corpus.sqlite");
            if !database_path.is_file() {
                continue;
            }
            let key = format!("{collection}/{}", book.file_name().to_string_lossy());
            validate_corpus_database(&database_path, Some(&key))
                .with_context(|| format!("Validate {}", database_path.display()))?;
            let relative_book_path = database_path.strip_prefix(&database_root_resolved)?;
            let stored_path = join_path_spec(&database_root_spec, relative_book_path);
            let (title, index_si_id, document_count) = corpus_metadata(&database_path)?;
            connection.execute(
                "INSERT INTO database_map (database_key, database_path, title, index_si_id, document_count) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(database_key) DO UPDATE SET title = excluded.title, \
                 index_si_id = excluded.index_si_id, document_count = excluded.document_count, \
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
                params![key, stored_path, title, index_si_id, document_count],
            )?;
        }
    }
    ensure!(
        connection.query_row("SELECT count(*) FROM database_map", [], |row| row
            .get::<_, i64>(0))?
            > 0,
        "No book corpus.sqlite files found under {}",
        database_root_resolved.display()
    );

    for (key, binary, database_option) in registered_tools() {
        let executable = tool_root_resolved.join(binary);
        ensure!(
            executable.is_file(),
            "Required tool executable is missing: {}",
            executable.display()
        );
        let relative_executable = executable.strip_prefix(&tool_root_resolved)?;
        let stored_path = join_path_spec(&tool_root_spec, relative_executable);
        connection.execute(
            "INSERT INTO tool_map (tool_key, executable_path, database_option, protocol) \
             VALUES (?1, ?2, ?3, 'iws-si-tool-v1') \
             ON CONFLICT(tool_key) DO UPDATE SET protocol = excluded.protocol, \
             database_option = excluded.database_option, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            params![key, stored_path, database_option],
        )?;
    }
    drop(connection);
    FileMap::open(map_path)
}

fn registered_tools() -> [(&'static str, &'static str, Option<&'static str>); 4] {
    [
        ("core_basic", "iws_si_core_basic.exe", Some("--database")),
        (
            "core_utility",
            "iws_si_core_utility.exe",
            Some("--database"),
        ),
        ("extraction", "iws_si_extraction.exe", None),
        (
            "ai_adjustment_write",
            "iws_si_ai_adjustment_write.exe",
            Some("--database"),
        ),
    ]
}

fn prepare_map_path(path: &Path) -> Result<PathBuf> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if path.exists() {
        return Ok(path.canonicalize()?);
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    Ok(parent.join(path.file_name().context("File map filename is required")?))
}

fn resolve_input_path(base: &Path, path: &Path) -> Result<PathBuf> {
    let candidate = if path.is_absolute() {
        path.to_owned()
    } else {
        base.join(path)
    };
    candidate
        .canonicalize()
        .with_context(|| format!("Path does not exist: {}", candidate.display()))
}

fn preserve_or_absolute(input: &Path, resolved: &Path) -> PathBuf {
    if input.is_absolute() {
        resolved.to_owned()
    } else {
        input.to_owned()
    }
}

fn join_path_spec(root_spec: &Path, relative: &Path) -> String {
    root_spec
        .join(relative)
        .to_string_lossy()
        .replace('\\', "/")
}

fn corpus_metadata(path: &Path) -> Result<(String, Option<String>, i64)> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let document_count: i64 =
        connection.query_row("SELECT count(*) FROM documents", [], |row| row.get(0))?;
    let index: Option<(String, String)> = connection
        .query_row(
            "SELECT SI_ID, SI_Section_1_1 FROM documents \
             WHERE is_book_index = 1 ORDER BY SI_ID LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let index_si_id = index.as_ref().map(|(id, _)| id.clone());
    let title = index
        .map(|(_, title)| title.lines().last().unwrap_or(&title).trim().to_owned())
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| {
            path.parent()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    Ok((title, index_si_id, document_count))
}

fn validate_corpus_database(path: &Path, expected_key: Option<&str>) -> Result<()> {
    ensure!(
        path.is_file(),
        "Corpus database is not a file: {}",
        path.display()
    );
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let schema_version: String = connection.query_row(
        "SELECT value FROM metadata WHERE key = 'schema_version'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        schema_version == "1",
        "Unsupported corpus schema: {schema_version}"
    );
    let protocol: String = connection.query_row(
        "SELECT value FROM metadata WHERE key = 'protocol'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        protocol == "SL_V3.0.9",
        "Unsupported SI protocol: {protocol}"
    );
    if let Some(expected_key) = expected_key {
        let corpus_key: String = connection.query_row(
            "SELECT value FROM metadata WHERE key = 'corpus_key'",
            [],
            |row| row.get(0),
        )?;
        ensure!(
            corpus_key == expected_key,
            "Database belongs to {corpus_key}, not {expected_key}"
        );
    }
    Ok(())
}

pub fn serve_json_lines<R: BufRead, W: Write>(
    map_path: &Path,
    reader: R,
    mut writer: W,
) -> Result<()> {
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<ToolRequest>(&line) {
            Ok(request) => {
                let request_id = request.request_id.clone();
                match FileMap::open(map_path).and_then(|map| map.dispatch(request)) {
                    Ok(response) => response,
                    Err(error) => json!({
                        "request_id": request_id,
                        "ok": false,
                        "error": format!("{error:#}"),
                    }),
                }
            }
            Err(error) => json!({"ok": false, "error": format!("Invalid request JSON: {error}")}),
        };
        serde_json::to_writer(&mut writer, &response)?;
        writer.write_all(b"\n")?;
        writer.flush()?;
    }
    Ok(())
}

pub fn database_key_for_path(path: &Path) -> Result<String> {
    let file = path.file_name().context("Database path has no filename")?;
    ensure!(file == "corpus.sqlite", "Expected a corpus.sqlite file");
    let book = path
        .parent()
        .context("Database path has no book directory")?;
    let collection = book
        .parent()
        .context("Database path has no collection directory")?;
    let collection_name = collection.file_name().context("Missing collection name")?;
    let book_name = book
        .file_name()
        .context("Missing book name")?
        .to_string_lossy();
    let collection = collection_name.to_string_lossy();
    ensure!(
        collection == "SI_CFA" || collection == "SI_CFT",
        "Database is not under an SI_CFA or SI_CFT folder"
    );
    Ok(format!("{collection}/{book_name}").replace('\\', "/"))
}

pub fn store_path_relative_to(base: &Path, target: &Path) -> String {
    if let Ok(relative) = target.strip_prefix(base) {
        return relative.to_string_lossy().replace('\\', "/");
    }
    #[cfg(windows)]
    {
        let base_components = base.components().collect::<Vec<_>>();
        let target_components = target.components().collect::<Vec<_>>();
        let common = base_components
            .iter()
            .zip(target_components.iter())
            .take_while(|(left, right)| left == right)
            .count();
        if common > 0 {
            let mut relative = PathBuf::new();
            for _ in common..base_components.len() {
                relative.push("..");
            }
            for component in &target_components[common..] {
                relative.push(component.as_os_str());
            }
            return relative.to_string_lossy().replace('\\', "/");
        }
    }
    target.to_string_lossy().replace('\\', "/")
}

pub fn ensure_supported_tool_key(key: &str) -> Result<()> {
    if registered_tools()
        .iter()
        .any(|(registered, _, _)| *registered == key)
    {
        return Ok(());
    }
    bail!("Unknown tool key: {key}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_corpus(path: &Path) -> Result<()> {
        std::fs::create_dir_all(path.parent().unwrap())?;
        let connection = Connection::open(path)?;
        connection.execute_batch(
            "CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL); \
             CREATE TABLE documents (id_i INTEGER PRIMARY KEY, SI_ID TEXT, SI_Section_1_1 TEXT, is_book_index INTEGER); \
               INSERT INTO documents VALUES (1,'abc','Demo Book',1);",
                )?;
        let corpus_key = database_key_for_path(path)?;
        connection.execute(
                        "INSERT INTO metadata (key, value) VALUES ('schema_version','1'),('protocol','SL_V3.0.9'),('corpus_key',?1)",
                        [corpus_key],
                )?;
        Ok(())
    }

    #[test]
    fn file_map_resolves_relative_paths_and_database_moves_without_rebuild() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let map_dir = directory.path().join("runtime");
        std::fs::create_dir_all(map_dir.join("bin"))?;
        let original_root = directory.path().join("corpus-original");
        let original_database = original_root.join("SI_CFA/Demo/corpus.sqlite");
        make_corpus(&original_database)?;
        for (_, executable, _) in registered_tools() {
            std::fs::write(map_dir.join("bin").join(executable), b"test tool")?;
        }
        let map_path = map_dir.join("file_map_sql.sqlite");
        let map = initialize_map(&map_path, Path::new("../corpus-original"), Path::new("bin"))?;
        assert_eq!(map.databases()?.len(), 1);
        assert_eq!(
            map.database_path("SI_CFA/Demo")?,
            original_database.canonicalize()?
        );

        let moved_root = directory.path().join("corpus-moved");
        std::fs::rename(&original_root, &moved_root)?;
        let moved_database = moved_root.join("SI_CFA/Demo/corpus.sqlite");
        map.update_database_path("SI_CFA/Demo", &moved_database)?;
        let fresh_map = FileMap::open(&map_path)?;
        assert_eq!(
            fresh_map.database_path("SI_CFA/Demo")?,
            moved_database.canonicalize()?
        );
        Ok(())
    }

    #[test]
    fn database_keys_are_collection_scoped_and_tool_names_are_allowlisted() -> Result<()> {
        assert_eq!(
            database_key_for_path(Path::new("root/SI_CFT/Demo/corpus.sqlite"))?,
            "SI_CFT/Demo"
        );
        assert!(database_key_for_path(Path::new("root/elsewhere/Demo/corpus.sqlite")).is_err());
        assert!(ensure_supported_tool_key("core_basic").is_ok());
        assert!(ensure_supported_tool_key("arbitrary-shell").is_err());
        Ok(())
    }

    #[test]
    fn json_lines_server_returns_one_response_per_request_and_keeps_serving() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let runtime = directory.path().join("runtime");
        let database_root = directory.path().join("corpora");
        let tool_root = runtime.join("bin");
        std::fs::create_dir_all(&tool_root)?;
        make_corpus(&database_root.join("SI_CFA/Demo/corpus.sqlite"))?;
        for (_, executable, _) in registered_tools() {
            std::fs::write(tool_root.join(executable), b"not executed in this test")?;
        }
        let map_path = runtime.join("file_map_sql.sqlite");
        initialize_map(&map_path, Path::new("../corpora"), Path::new("bin"))?;

        let requests = concat!(
            "{\"request_id\":\"unknown\",\"tool\":\"not-registered\"}\n",
            "this is not JSON\n",
            "{\"request_id\":\"unknown-again\",\"tool\":\"not-registered\"}\n"
        );
        let mut response = Vec::new();
        serve_json_lines(&map_path, requests.as_bytes(), &mut response)?;
        let lines = String::from_utf8(response)?;
        let values = lines
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<serde_json::Result<Vec<_>>>()?;
        assert_eq!(values.len(), 3);
        assert!(values.iter().all(|value| value["ok"] == false));
        assert_eq!(values[0]["request_id"], "unknown");
        assert_eq!(values[2]["request_id"], "unknown-again");
        Ok(())
    }
}
