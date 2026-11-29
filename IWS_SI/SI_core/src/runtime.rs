use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{
    archive,
    document::{self, TEXT_SECTIONS},
    migrate::{self, Corpus},
    storage,
};

#[derive(Debug, Serialize, Deserialize)]
pub struct Record {
    pub id_i: i64,
    pub si_id: String,
    pub corpus_key: String,
    pub source_path: String,
    pub source_sha256: String,
    pub sections: BTreeMap<String, String>,
    pub facsimile_bytes: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchHit {
    pub corpus_key: String,
    pub si_id: String,
    pub title: String,
    pub excerpt: String,
}

#[derive(Debug, Serialize)]
pub struct Link {
    pub relation: String,
    pub destination: String,
    pub target_si_id: Option<String>,
    pub target_corpus: Option<String>,
}

pub struct Runtime {
    pub root: PathBuf,
}

impl Runtime {
    pub fn open(root: &Path) -> Result<Self> {
        let runtime = Self {
            root: root
                .canonicalize()
                .with_context(|| format!("Runtime not found: {}", root.display()))?,
        };
        runtime.catalog(false)?;
        Ok(runtime)
    }

    pub fn initialize(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        let connection = storage::create(&root.join("corpus.sqlite"))?;
        connection.execute_batch(migrate::CATALOG_SCHEMA)?;
        Self::open(root)
    }

    pub fn catalog(&self, writable: bool) -> Result<Connection> {
        storage::open(&self.root.join("corpus.sqlite"), writable)
    }

    pub fn books(&self) -> Result<Vec<Corpus>> {
        migrate::corpora(&self.catalog(false)?)
    }

    pub fn database_path(&self, relative: &str) -> Result<PathBuf> {
        let relative = archive::relative_path(relative)?;
        let runtime_path = self.root.join(&relative);
        if let Ok(path) = runtime_path.canonicalize() {
            ensure!(
                path.starts_with(&self.root),
                "Database path escapes runtime: {relative:?}"
            );
            return Ok(path);
        }

        let corpus_relative = relative
            .strip_prefix("corpora")
            .context("Database path must be under the corpora directory")?;
        let parent = self
            .root
            .parent()
            .context("Runtime directory has no parent for sibling corpora")?;
        for sibling in ["corpora", "SI_database_sqlite_corpus_version"] {
            let Ok(corpus_root) = parent.join(sibling).canonicalize() else {
                continue;
            };
            let Ok(path) = corpus_root.join(corpus_relative).canonicalize() else {
                continue;
            };
            ensure!(
                path.starts_with(&corpus_root),
                "Database path escapes the sibling corpus directory: {relative:?}"
            );
            return Ok(path);
        }
        anyhow::bail!(
            "Database was not found under runtime/corpora or its sibling SI_database_sqlite_corpus_version directory: {relative:?}"
        )
    }

    pub fn corpus(&self, key: &str, writable: bool) -> Result<Connection> {
        if key == "__catalog__" {
            return self.catalog(writable);
        }
        let relative: String = self
            .catalog(false)?
            .query_row(
                "SELECT database_path FROM corpora WHERE corpus_key = ?1",
                [key],
                |row| row.get(0),
            )
            .with_context(|| format!("Unknown corpus: {key}"))?;
        storage::open(&self.database_path(&relative)?, writable)
    }

    pub fn create_corpus(&self, key: &str, title: &str) -> Result<()> {
        let relative = archive::relative_path(key)?;
        ensure!(
            relative.components().count() == 2,
            "Corpus key must have two components, e.g. SI_CFA/My_Book"
        );
        ensure!(!title.trim().is_empty(), "Corpus title must not be empty");
        let database_relative = format!(
            "corpora/{}/corpus.sqlite",
            relative.to_string_lossy().replace('\\', "/")
        );
        let destination = self.root.join(&database_relative);
        ensure!(!destination.exists(), "Corpus already exists: {key}");
        let mut catalog = self.catalog(true)?;
        let transaction =
            catalog.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let parent = destination.parent().context("Corpus has no parent")?;
        std::fs::create_dir_all(parent)?;
        ensure!(
            parent.canonicalize()?.starts_with(&self.root),
            "Corpus path escapes runtime"
        );
        let connection = storage::create(&destination)?;
        connection.execute("INSERT INTO metadata VALUES ('corpus_key', ?1)", [key])?;
        transaction.execute(
            "INSERT INTO corpora VALUES (?1, ?2, ?3, NULL, 0, 0, 0)",
            params![key, database_relative, title],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn locate(&self, identifier: &str) -> Result<(String, String)> {
        ensure!(!identifier.is_empty(), "SI identifier must not be empty");
        let catalog = self.catalog(false)?;
        let exact: Option<(String, String)> = catalog
            .query_row(
                "SELECT corpus_key, SI_ID FROM document_locations WHERE SI_ID = ?1",
                [identifier],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some(record) = exact {
            return Ok(record);
        }
        ensure!(
            identifier.len() >= 8,
            "Use a full SI_ID or a prefix of at least eight characters"
        );
        let records = catalog.prepare("SELECT corpus_key, SI_ID FROM document_locations WHERE substr(SI_ID, 1, length(?1)) = ?1 LIMIT 2")?
            .query_map([identifier], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        ensure!(
            records.len() == 1,
            "SI identifier has {} matches: {identifier}",
            records.len()
        );
        Ok(records.into_iter().next().unwrap())
    }

    pub fn get(&self, identifier: &str) -> Result<Record> {
        let (key, identifier) = self.locate(identifier)?;
        let connection = self.corpus(&key, false)?;
        let columns = TEXT_SECTIONS.join(", ");
        let record = connection.query_row(&format!("SELECT id_i, SI_ID, source_path, source_sha256, coalesce(length(SI_Section_5_2), 0), {columns} FROM documents WHERE SI_ID = ?1"), [&identifier], |row| {
            let mut sections = BTreeMap::new();
            for (position, label) in TEXT_SECTIONS.iter().enumerate() {
                sections.insert((*label).to_owned(), row.get(position + 5)?);
            }
            Ok(Record { id_i: row.get(0)?, si_id: row.get(1)?, corpus_key: key.clone(), source_path: row.get(2)?, source_sha256: row.get(3)?, sections, facsimile_bytes: row.get(4)? })
        })?;
        Ok(record)
    }

    pub fn list(&self, key: &str, limit: u32, offset: u32) -> Result<Vec<SearchHit>> {
        ensure!(
            (1..=1000).contains(&limit),
            "Limit must be between 1 and 1000"
        );
        let connection = self.corpus(key, false)?;
        Ok(connection.prepare("SELECT SI_ID, SI_Section_1_1, SI_Section_1_3 FROM documents ORDER BY is_book_index DESC, SI_ID LIMIT ?1 OFFSET ?2")?
            .query_map(params![limit, offset], |row| Ok(SearchHit { corpus_key: key.into(), si_id: row.get(0)?, title: row.get(1)?, excerpt: row.get(2)? }))?.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn search(&self, query: &str, key: Option<&str>, limit: u32) -> Result<Vec<SearchHit>> {
        ensure!(
            (1..=1000).contains(&limit),
            "Limit must be between 1 and 1000"
        );
        ensure!(!query.trim().is_empty(), "Search query must not be empty");
        let keys = match key {
            Some(key) => vec![key.to_owned()],
            None => self
                .books()?
                .into_iter()
                .map(|corpus| corpus.corpus_key)
                .chain(std::iter::once("__catalog__".into()))
                .collect(),
        };
        let mut hits = Vec::new();
        for key in keys {
            let connection = self.corpus(&key, false)?;
            let remaining = limit as usize - hits.len();
            if remaining == 0 {
                break;
            }
            let records = connection.prepare("SELECT SI_ID, title, snippet(documents_fts, 2, '[', ']', ' ... ', 24) FROM documents_fts WHERE documents_fts MATCH ?1 ORDER BY rank LIMIT ?2")?
                .query_map(params![query, remaining as i64], |row| Ok(SearchHit { corpus_key: key.clone(), si_id: row.get(0)?, title: row.get(1)?, excerpt: row.get(2)? }))?.collect::<rusqlite::Result<Vec<_>>>()?;
            hits.extend(records);
        }
        Ok(hits)
    }

    pub fn set_section(&self, identifier: &str, section: &str, value: &str) -> Result<()> {
        ensure!(
            TEXT_SECTIONS.contains(&section),
            "Unknown or non-text section: {section}"
        );
        ensure!(
            section != "SI_Section_4",
            "Use append-run to preserve Post Processing history"
        );
        let (key, identifier) = self.locate(identifier)?;
        let mut connection = self.corpus(&key, true)?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let previous: String = transaction.query_row(
            &format!("SELECT {section} FROM documents WHERE SI_ID = ?1"),
            [&identifier],
            |row| row.get(0),
        )?;
        transaction.execute(
            "INSERT INTO section_history (SI_ID, section, previous_value) VALUES (?1, ?2, ?3)",
            params![identifier, section, previous],
        )?;
        transaction.execute(&format!("UPDATE documents SET {section} = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE SI_ID = ?2"), params![value, identifier])?;
        transaction.commit()?;
        Ok(())
    }

    pub fn append_run(&self, identifier: &str, run_id: &str, summary: &str) -> Result<()> {
        ensure!(
            !run_id.trim().is_empty()
                && run_id.len() <= 200
                && !run_id.chars().any(char::is_control),
            "Invalid run ID"
        );
        ensure!(
            !summary.trim().is_empty(),
            "A processing run must include its actual summary"
        );
        let (key, identifier) = self.locate(identifier)?;
        let mut connection = self.corpus(&key, true)?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let previous: String = transaction.query_row(
            "SELECT SI_Section_4 FROM documents WHERE SI_ID = ?1",
            [&identifier],
            |row| row.get(0),
        )?;
        transaction.execute(
            "INSERT INTO processing_runs (SI_ID, run_id, summary) VALUES (?1, ?2, ?3)",
            params![identifier, run_id, summary],
        )?;
        transaction.execute("INSERT INTO section_history (SI_ID, section, previous_value) VALUES (?1, 'SI_Section_4', ?2)", params![identifier, previous])?;
        let next = format!(
            "{}### Run: {run_id}\n\n{}",
            if previous.is_empty() {
                String::new()
            } else {
                format!("{previous}\n\n")
            },
            summary.trim()
        );
        transaction.execute("UPDATE documents SET SI_Section_4 = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE SI_ID = ?2", params![next, identifier])?;
        transaction.commit()?;
        Ok(())
    }

    pub fn history(&self, identifier: &str) -> Result<serde_json::Value> {
        let (key, identifier) = self.locate(identifier)?;
        let connection = self.corpus(&key, false)?;
        let revisions = connection.prepare("SELECT section, previous_value, created_at FROM section_history WHERE SI_ID = ?1 ORDER BY id")?
            .query_map([&identifier], |row| Ok(serde_json::json!({"section": row.get::<_, String>(0)?, "previous_value": row.get::<_, String>(1)?, "created_at": row.get::<_, String>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let runs = connection.prepare("SELECT run_id, summary, created_at FROM processing_runs WHERE SI_ID = ?1 ORDER BY id")?
            .query_map([&identifier], |row| Ok(serde_json::json!({"run_id": row.get::<_, String>(0)?, "summary": row.get::<_, String>(1)?, "created_at": row.get::<_, String>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(
            serde_json::json!({"si_id": identifier, "revisions": revisions, "processing_runs": runs}),
        )
    }

    pub fn add(&self, key: &str, path: &Path) -> Result<String> {
        ensure!(
            key != "__catalog__",
            "Add content documents to a book corpus"
        );
        let document = document::parse(path, std::fs::read_to_string(path)?)?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let bundle = archive::pack(&document.facsimile_markdown, parent)?;
        let mut catalog = self.catalog(true)?;
        let database_relative: String = catalog.query_row(
            "SELECT database_path FROM corpora WHERE corpus_key = ?1",
            [key],
            |row| row.get(0),
        )?;
        let database_path = self.database_path(&database_relative)?;
        catalog.execute(
            "ATTACH DATABASE ?1 AS book",
            [database_path.to_string_lossy().as_ref()],
        )?;
        let transaction =
            catalog.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let collision: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM document_locations WHERE SI_ID = ?1)",
            [&document.si_id],
            |row| row.get(0),
        )?;
        ensure!(!collision, "SI_ID already exists: {}", document.si_id);
        let is_index = document.si_id.contains("CD_level_1_tree_reference-index_0");
        if is_index {
            let indexes: i64 = transaction.query_row(
                "SELECT count(*) FROM book.documents WHERE is_book_index = 1",
                [],
                |row| row.get(0),
            )?;
            ensure!(indexes == 0, "Corpus already has a book index: {key}");
        }
        storage::insert_document_into(
            &transaction,
            &document,
            bundle.bytes.as_deref(),
            "book.documents",
        )?;
        for (path, data) in bundle.images {
            let hash = document::checksum(&data);
            let previous: Option<String> = transaction
                .query_row(
                    "SELECT sha256 FROM book.assets WHERE path = ?1",
                    [&path],
                    |row| row.get(0),
                )
                .optional()?;
            ensure!(
                previous.as_ref().is_none_or(|previous| previous == &hash),
                "Asset path collision: {path}"
            );
            transaction.execute("INSERT OR IGNORE INTO book.assets (path, sha256, size, archive_owner) VALUES (?1, ?2, ?3, ?4)", params![path, hash, data.len() as i64, document.si_id])?;
        }
        transaction.execute(
            "INSERT INTO document_locations VALUES (?1, ?2, ?3, ?4)",
            params![
                document.si_id,
                key,
                database_relative,
                format!("{key}/{}", document.source_path)
            ],
        )?;
        let count: i64 =
            transaction.query_row("SELECT count(*) FROM book.documents", [], |row| row.get(0))?;
        let assets: i64 =
            transaction.query_row("SELECT count(*) FROM book.assets", [], |row| row.get(0))?;
        transaction.execute(
            "UPDATE corpora SET document_count = ?1, asset_count = ?2 WHERE corpus_key = ?3",
            params![count, assets, key],
        )?;
        if is_index {
            transaction.execute(
                "UPDATE corpora SET index_si_id = ?1 WHERE corpus_key = ?2",
                params![document.si_id, key],
            )?;
        }
        transaction.commit()?;
        Ok(document.si_id)
    }

    pub fn links(&self, identifier: &str) -> Result<Vec<Link>> {
        let record = self.get(identifier)?;
        let catalog = self.catalog(false)?;
        let mut links = Vec::new();
        for (section, relation) in [
            ("SI_Section_1_4", "outgoing"),
            ("SI_Section_1_5", "incoming"),
        ] {
            for event in Parser::new_ext(&record.sections[section], Options::all()) {
                if let Event::Start(Tag::Link { dest_url, .. }) = event {
                    let decoded =
                        percent_decode_str(dest_url.split('#').next().unwrap_or(&dest_url))
                            .decode_utf8()?
                            .replace('\\', "/");
                    let stem = Path::new(&decoded)
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("");
                    let target: Option<(String, String)> = catalog
                        .query_row(
                            "SELECT SI_ID, corpus_key FROM document_locations WHERE SI_ID = ?1",
                            [stem],
                            |row| Ok((row.get(0)?, row.get(1)?)),
                        )
                        .optional()?;
                    links.push(Link {
                        relation: relation.into(),
                        destination: dest_url.into_string(),
                        target_si_id: target.as_ref().map(|target| target.0.clone()),
                        target_corpus: target.map(|target| target.1),
                    });
                }
            }
        }
        Ok(links)
    }

    pub fn export(&self, identifier: &str, destination: &Path, original: bool) -> Result<PathBuf> {
        ensure!(
            !destination.exists(),
            "Export destination already exists; choose a new directory"
        );
        let record = self.get(identifier)?;
        let connection = self.corpus(&record.corpus_key, false)?;
        let (source, blob): (String, Option<Vec<u8>>) = connection.query_row(
            "SELECT original_markdown, SI_Section_5_2 FROM documents WHERE SI_ID = ?1",
            [&record.si_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let entries = blob
            .as_deref()
            .map(archive::unpack)
            .transpose()?
            .unwrap_or_default();
        let markdown = if original {
            source
        } else {
            render(&record, entries.get("source_facsimiles.md"))?
        };
        let parent = destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let temporary = tempfile::Builder::new()
            .prefix("si-export-")
            .tempdir_in(parent)?;
        let filename = format!("{}.md", record.si_id);
        std::fs::write(temporary.path().join(&filename), markdown)?;
        for (relative, bytes) in entries {
            let path = temporary.path().join(archive::relative_path(&relative)?);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, bytes)?;
        }
        std::fs::rename(temporary.path(), destination)?;
        Ok(destination.join(filename))
    }
}

fn render(record: &Record, facsimile_markdown: Option<&Vec<u8>>) -> Result<String> {
    let headings = [
        ("## 1.1. Title", "SI_Section_1_1"),
        ("## 1.2. Keywords", "SI_Section_1_2"),
        ("## 1.3. Abstract", "SI_Section_1_3"),
        ("## 1.4. Outgoing Local Map", "SI_Section_1_4"),
        ("## 1.5. Incoming Local Map", "SI_Section_1_5"),
        ("## 1.6. References", "SI_Section_1_6"),
        (
            "## 1.7. Key Data and Mathematical Equations",
            "SI_Section_1_7",
        ),
        ("## 1.8. Table of Contents", "SI_Section_1_8"),
        (
            "## 1.9. Version Log\n\n### 1.9.1. Scientific Infrastructure Version",
            "SI_Section_1_9_1",
        ),
        (
            "### 1.9.2. Document Versions and Changes",
            "SI_Section_1_9_2",
        ),
        (
            if record.si_id.contains("CD_level_1_tree_reference-index_0") {
                "# 2. Book Structure"
            } else {
                "# 2. Source Extraction"
            },
            "SI_Section_2",
        ),
        ("# 3. Extraction and Verification", "SI_Section_3"),
        ("# 4. Post Processing", "SI_Section_4"),
        (
            "# 5. Source Facsimiles\n\n## 5.1. Source References",
            "SI_Section_5_1",
        ),
    ];
    let filename = record.si_id.split_once('-').context("Invalid SI_ID")?.1;
    let mut markdown = format!("{filename}.md\n\n# 1. Abstract\n\n");
    let mut contents_offset = 0;
    for (heading, label) in headings {
        markdown.push_str(&format!("{heading}\n\n"));
        if label == "SI_Section_1_8" {
            contents_offset = markdown.len();
        } else {
            markdown.push_str(&record.sections[label]);
        }
        markdown.push_str("\n\n");
    }
    markdown.push_str("## 5.2. Source Pages\n\n");
    if let Some(bytes) = facsimile_markdown {
        markdown.push_str(std::str::from_utf8(bytes)?);
        markdown.push('\n');
    }
    markdown = markdown
        .replace(
            "](\u{23}4-source-facsimiles)",
            "](\u{23}5-source-facsimiles)",
        )
        .replace(
            "](\u{23}3-source-facsimiles)",
            "](\u{23}5-source-facsimiles)",
        );
    let contents = table_of_contents(&markdown);
    markdown.insert_str(contents_offset, &contents);
    Ok(markdown)
}

fn table_of_contents(markdown: &str) -> String {
    let mut contents = String::new();
    let mut title = String::new();
    let mut level = 0;
    let mut used = BTreeMap::<String, usize>::new();
    for event in Parser::new_ext(markdown, Options::all()) {
        match event {
            Event::Start(Tag::Heading {
                level: heading_level,
                ..
            }) => {
                level = heading_level as usize;
                title.clear();
            }
            Event::Text(text) | Event::Code(text) if level > 0 => title.push_str(&text),
            Event::End(TagEnd::Heading(_)) => {
                let base: String = title
                    .to_lowercase()
                    .chars()
                    .filter(|character| {
                        character.is_alphanumeric() || [' ', '-', '_'].contains(character)
                    })
                    .map(|character| if character == ' ' { '-' } else { character })
                    .collect();
                let count = used.entry(base.clone()).or_default();
                let slug = if *count == 0 {
                    base
                } else {
                    format!("{base}-{count}")
                };
                *count += 1;
                contents.push_str(&format!(
                    "{}- [{title}](#{slug})\n",
                    "  ".repeat(level.saturating_sub(1))
                ));
                level = 0;
            }
            _ => {}
        }
    }
    contents
}

pub fn default_runtime() -> PathBuf {
    if let Some(path) = std::env::var_os("IWS_SI_RUNTIME") {
        return PathBuf::from(path);
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(parent) = executable.parent()
    {
        for directory in parent.ancestors().take(5) {
            if directory.join("corpus.sqlite").is_file() {
                return directory.to_owned();
            }
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../runtime")
}

pub fn section_value(record: &Record, section: &str) -> Result<String> {
    match record.sections.get(section) {
        Some(value) => Ok(value.clone()),
        None => bail!("Unknown text section: {section}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_corpora_moved_next_to_runtime() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let source_root = directory.path().join("source");
        let book = source_root.join("SI_CFA/Test");
        std::fs::create_dir_all(&book)?;
        let filename = "0123456789abcdef0123456789abcdef-ISBN123-example.md";
        std::fs::write(
            book.join(filename),
            "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n# 2. Source Passage\n\nText\n",
        )?;
        let runtime_path = directory.path().join("runtime");
        crate::migrate::migrate(&source_root, &runtime_path, None)?;
        std::fs::rename(
            runtime_path.join("corpora"),
            directory.path().join("corpora"),
        )?;

        let runtime = Runtime::open(&runtime_path)?;
        let record = runtime.get("0123456789abcdef0123456789abcdef")?;
        assert_eq!(record.corpus_key, "SI_CFA/Test");
        assert_eq!(record.sections["SI_Section_1_1"], "Example");

        std::fs::rename(
            directory.path().join("corpora"),
            directory.path().join("SI_database_sqlite_corpus_version"),
        )?;
        let record = runtime.get("0123456789abcdef0123456789abcdef")?;
        assert_eq!(record.corpus_key, "SI_CFA/Test");
        Ok(())
    }

    #[test]
    fn standalone_management_preserves_processing_and_edit_history() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let runtime = Runtime::initialize(&directory.path().join("runtime"))?;
        runtime.create_corpus("SI_CFT/Test", "Test book")?;
        let path = directory
            .path()
            .join("0123456789abcdef0123456789abcdef-ISBN123-example.md");
        std::fs::write(
            &path,
            "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n# 2. Source Passage\n\nOriginal text\n",
        )?;
        let identifier = runtime.add("SI_CFT/Test", &path)?;
        runtime.set_section(&identifier, "SI_Section_1_3", "New abstract")?;
        assert_eq!(runtime.search("abstract", None, 10)?.len(), 1);
        runtime.append_run(&identifier, "first", "First summary")?;
        runtime.append_run(&identifier, "second", "Second summary")?;
        assert!(
            runtime
                .append_run(&identifier, "first", "Duplicate")
                .is_err()
        );
        assert!(
            runtime
                .set_section(&identifier, "SI_Section_4", "overwrite")
                .is_err()
        );
        let record = runtime.get(&identifier[..32])?;
        assert!(record.sections["SI_Section_4"].contains("First summary"));
        assert!(record.sections["SI_Section_4"].contains("Second summary"));
        assert_eq!(
            runtime.history(&identifier)?["processing_runs"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(
            runtime
                .set_section(&identifier, "SI_Section_2; DROP TABLE documents", "bad")
                .is_err()
        );
        let exported = runtime.export(&identifier, &directory.path().join("export"), false)?;
        let exported_markdown = std::fs::read_to_string(exported)?;
        assert!(exported_markdown.contains("Second summary"));
        assert!(exported_markdown.contains("[4. Post Processing](#4-post-processing)"));
        assert!(exported_markdown.contains("[5. Source Facsimiles](#5-source-facsimiles)"));
        let original = runtime.export(&identifier, &directory.path().join("original"), true)?;
        assert_eq!(std::fs::read(original)?, std::fs::read(path)?);
        Ok(())
    }
}
