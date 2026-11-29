use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, params, types::Value};

use crate::document::{Document, TEXT_SECTIONS, checksum};

pub const SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT OR IGNORE INTO metadata VALUES ('schema_version', '1'), ('protocol', 'SL_V3.0.9');
CREATE TABLE IF NOT EXISTS documents (
    id_i INTEGER PRIMARY KEY AUTOINCREMENT,
    SI_ID TEXT NOT NULL UNIQUE,
    SI_Section_1_1 TEXT NOT NULL DEFAULT '',
    SI_Section_1_2 TEXT NOT NULL DEFAULT '',
    SI_Section_1_3 TEXT NOT NULL DEFAULT '',
    SI_Section_1_4 TEXT NOT NULL DEFAULT '',
    SI_Section_1_5 TEXT NOT NULL DEFAULT '',
    SI_Section_1_6 TEXT NOT NULL DEFAULT '',
    SI_Section_1_7 TEXT NOT NULL DEFAULT '',
    SI_Section_1_8 TEXT NOT NULL DEFAULT '',
    SI_Section_1_9_1 TEXT NOT NULL DEFAULT '',
    SI_Section_1_9_2 TEXT NOT NULL DEFAULT '',
    SI_Section_2 TEXT NOT NULL DEFAULT '',
    SI_Section_3 TEXT NOT NULL DEFAULT '',
    SI_Section_4 TEXT NOT NULL DEFAULT '',
    SI_Section_5_1 TEXT NOT NULL DEFAULT '',
    SI_Section_5_2 BLOB,
    source_path TEXT NOT NULL UNIQUE,
    source_sha256 TEXT NOT NULL,
    original_markdown TEXT NOT NULL,
    is_book_index INTEGER NOT NULL DEFAULT 0,
    facsimile_sha256 TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE TABLE IF NOT EXISTS assets (
    path TEXT PRIMARY KEY,
    sha256 TEXT NOT NULL,
    size INTEGER NOT NULL,
    archive_owner TEXT REFERENCES documents(SI_ID),
    data BLOB,
    CHECK (archive_owner IS NOT NULL OR data IS NOT NULL)
);
CREATE TABLE IF NOT EXISTS preserved_files (
    path TEXT PRIMARY KEY,
    sha256 TEXT NOT NULL,
    data BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS source_inventory (
    path TEXT PRIMARY KEY,
    sha256 TEXT NOT NULL,
    size INTEGER NOT NULL,
    kind TEXT NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS documents_fts USING fts5(SI_ID UNINDEXED, title, content);
CREATE TRIGGER IF NOT EXISTS documents_search_insert AFTER INSERT ON documents BEGIN
    INSERT INTO documents_fts VALUES (new.SI_ID, new.SI_Section_1_1,
        new.SI_Section_1_2 || char(10) || new.SI_Section_1_3 || char(10) ||
        new.SI_Section_1_7 || char(10) || new.SI_Section_2 || char(10) ||
        new.SI_Section_3 || char(10) || new.SI_Section_4 || char(10) || new.SI_Section_5_1);
END;
CREATE TRIGGER IF NOT EXISTS documents_search_update AFTER UPDATE ON documents BEGIN
    DELETE FROM documents_fts WHERE SI_ID = old.SI_ID;
    INSERT INTO documents_fts VALUES (new.SI_ID, new.SI_Section_1_1,
        new.SI_Section_1_2 || char(10) || new.SI_Section_1_3 || char(10) ||
        new.SI_Section_1_7 || char(10) || new.SI_Section_2 || char(10) ||
        new.SI_Section_3 || char(10) || new.SI_Section_4 || char(10) || new.SI_Section_5_1);
END;
CREATE TRIGGER IF NOT EXISTS documents_search_delete AFTER DELETE ON documents BEGIN
    DELETE FROM documents_fts WHERE SI_ID = old.SI_ID;
END;
CREATE TABLE IF NOT EXISTS processing_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    SI_ID TEXT NOT NULL REFERENCES documents(SI_ID),
    run_id TEXT NOT NULL,
    summary TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE(SI_ID, run_id)
);
CREATE TABLE IF NOT EXISTS section_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    SI_ID TEXT NOT NULL REFERENCES documents(SI_ID),
    section TEXT NOT NULL,
    previous_value TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
"#;

pub fn create(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let connection = Connection::open(path).with_context(|| format!("Open {}", path.display()))?;
    connection.busy_timeout(std::time::Duration::from_secs(30))?;
    connection.execute_batch(SCHEMA)?;
    Ok(connection)
}

pub fn open(path: &Path, writable: bool) -> Result<Connection> {
    let flags = if writable {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let connection = Connection::open_with_flags(path, flags)
        .with_context(|| format!("Open {}", path.display()))?;
    connection.busy_timeout(std::time::Duration::from_secs(30))?;
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;
    let version: String = connection.query_row(
        "SELECT value FROM metadata WHERE key = 'schema_version'",
        [],
        |row| row.get(0),
    )?;
    anyhow::ensure!(version == "1", "Unsupported SI database schema: {version}");
    Ok(connection)
}

pub fn insert_document(
    connection: &Connection,
    document: &Document,
    archive: Option<&[u8]>,
) -> Result<()> {
    insert_document_into(connection, document, archive, "documents")
}

pub(crate) fn insert_document_into(
    connection: &Connection,
    document: &Document,
    archive: Option<&[u8]>,
    table: &str,
) -> Result<()> {
    anyhow::ensure!(
        ["documents", "book.documents"].contains(&table),
        "Invalid document table"
    );
    let mut columns = vec!["SI_ID"];
    columns.extend(TEXT_SECTIONS);
    columns.extend([
        "SI_Section_5_2",
        "source_path",
        "source_sha256",
        "original_markdown",
        "is_book_index",
        "facsimile_sha256",
    ]);
    let mut values = vec![Value::Text(document.si_id.clone())];
    values.extend(
        TEXT_SECTIONS
            .iter()
            .map(|label| Value::Text(document.sections[*label].clone())),
    );
    values.extend([
        archive.map_or(Value::Null, |bytes| Value::Blob(bytes.to_vec())),
        Value::Text(document.source_path.clone()),
        Value::Text(document.source_sha256.clone()),
        Value::Text(document.original_markdown.clone()),
        Value::Integer(i64::from(
            document.si_id.contains("CD_level_1_tree_reference-index_0"),
        )),
        Value::Text(archive.map(checksum).unwrap_or_default()),
    ]);
    let placeholders = vec!["?"; columns.len()].join(", ");
    connection.execute(
        &format!(
            "INSERT INTO {table} ({}) VALUES ({placeholders})",
            columns.join(", ")
        ),
        rusqlite::params_from_iter(values),
    )?;
    Ok(())
}

pub fn preserve_file(connection: &Connection, path: &str, data: &[u8]) -> Result<()> {
    connection.execute(
        "INSERT OR IGNORE INTO preserved_files VALUES (?1, ?2, ?3)",
        params![path, checksum(data), data],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_has_current_split_version_log_and_blob() -> Result<()> {
        let connection = Connection::open_in_memory()?;
        connection.execute_batch(SCHEMA)?;
        let mut statement =
            connection.prepare("SELECT name, type FROM pragma_table_info('documents')")?;
        let columns = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert!(columns.contains(&("SI_Section_1_9_1".into(), "TEXT".into())));
        assert!(columns.contains(&("SI_Section_1_9_2".into(), "TEXT".into())));
        assert!(columns.contains(&("SI_Section_5_2".into(), "BLOB".into())));
        assert!(!columns.iter().any(|(name, _)| name == "SI_Section_1_9"));
        Ok(())
    }
}
