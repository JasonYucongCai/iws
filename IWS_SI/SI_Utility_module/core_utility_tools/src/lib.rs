use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

use iws_si::document::TEXT_SECTIONS;

#[derive(Debug, Serialize)]
pub struct DatabaseInfo {
    pub path: String,
    pub schema_version: String,
    pub protocol: String,
    pub document_count: i64,
    pub asset_count: i64,
    pub preserved_file_count: i64,
    pub processing_run_count: i64,
}

#[derive(Debug, Serialize)]
pub struct Verification {
    pub status: String,
    pub integrity: String,
    pub document_count: i64,
    pub search_index_count: i64,
    pub asset_count: i64,
    pub required_sections: Vec<String>,
}

fn open(path: &Path) -> Result<Connection> {
    let path = path
        .canonicalize()
        .with_context(|| format!("Database path not found: {}", path.display()))?;
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.busy_timeout(std::time::Duration::from_secs(30))?;
    Ok(connection)
}

pub fn inspect(path: &Path) -> Result<DatabaseInfo> {
    let connection = open(path)?;
    let schema_version: String = connection.query_row(
        "SELECT value FROM metadata WHERE key = 'schema_version'",
        [],
        |row| row.get(0),
    )?;
    let protocol: String = connection.query_row(
        "SELECT value FROM metadata WHERE key = 'protocol'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        schema_version == "1",
        "Unsupported schema version: {schema_version}"
    );
    ensure!(protocol == "SL_V3.0.9", "Unsupported SI format: {protocol}");
    Ok(DatabaseInfo {
        path: path.canonicalize()?.to_string_lossy().into_owned(),
        schema_version,
        protocol,
        document_count: connection
            .query_row("SELECT count(*) FROM documents", [], |row| row.get(0))?,
        asset_count: connection.query_row("SELECT count(*) FROM assets", [], |row| row.get(0))?,
        preserved_file_count: connection.query_row(
            "SELECT count(*) FROM preserved_files",
            [],
            |row| row.get(0),
        )?,
        processing_run_count: connection.query_row(
            "SELECT count(*) FROM processing_runs",
            [],
            |row| row.get(0),
        )?,
    })
}

pub fn verify(path: &Path) -> Result<Verification> {
    let connection = open(path)?;
    let info = inspect(path)?;
    let integrity: String = connection.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
    ensure!(integrity == "ok", "SQLite integrity check: {integrity}");
    ensure!(
        !connection
            .prepare("PRAGMA foreign_key_check")?
            .query([])?
            .next()?
            .is_some(),
        "SQLite foreign-key check failed"
    );
    let columns = connection
        .prepare("SELECT name FROM pragma_table_info('documents')")?
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    for label in TEXT_SECTIONS {
        ensure!(
            columns.contains(label),
            "Missing v3.0.9 entry column: {label}"
        );
    }
    ensure!(
        columns.contains("SI_Section_5_2"),
        "Missing facsimile BLOB entry"
    );
    let search_index_count: i64 =
        connection.query_row("SELECT count(*) FROM documents_fts", [], |row| row.get(0))?;
    ensure!(
        search_index_count == info.document_count,
        "FTS5 index has {search_index_count} rows for {} documents",
        info.document_count
    );
    let broken_titles: i64 = connection.query_row(
        "SELECT count(*) FROM documents LEFT JOIN documents_fts USING(SI_ID) \
         WHERE documents_fts.SI_ID IS NULL OR documents_fts.title != documents.SI_Section_1_1",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        broken_titles == 0,
        "FTS5 title entries do not match documents"
    );
    Ok(Verification {
        status: "ok".into(),
        integrity,
        document_count: info.document_count,
        search_index_count,
        asset_count: info.asset_count,
        required_sections: TEXT_SECTIONS.iter().map(|label| (*label).into()).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iws_si::{document, storage};

    #[test]
    fn inspects_and_verifies_a_v309_database_read_only() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("corpus.sqlite");
        let connection = storage::create(&path)?;
        let name = "0123456789abcdef0123456789abcdef-ISBN123-example.md";
        let parsed = document::parse(
            Path::new(name),
            "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n# 2. Source Extraction\n\nContent\n"
                .into(),
        )?;
        storage::insert_document(&connection, &parsed, None)?;
        drop(connection);
        assert_eq!(inspect(&path)?.document_count, 1);
        let report = verify(&path)?;
        assert_eq!(report.status, "ok");
        assert_eq!(report.search_index_count, 1);
        assert_eq!(report.required_sections.len(), TEXT_SECTIONS.len());
        Ok(())
    }
}
