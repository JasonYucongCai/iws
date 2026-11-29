use std::path::Path;

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use serde::Serialize;

const EDITABLE_SECTIONS: [&str; 13] = [
    "SI_Section_1_1",
    "SI_Section_1_2",
    "SI_Section_1_3",
    "SI_Section_1_4",
    "SI_Section_1_5",
    "SI_Section_1_6",
    "SI_Section_1_7",
    "SI_Section_1_8",
    "SI_Section_1_9_2",
    "SI_Section_2",
    "SI_Section_3",
    "SI_Section_5_1",
    "SI_Section_4",
];

#[derive(Debug, Serialize)]
pub struct WriteResult {
    pub si_id: String,
    pub section: String,
    pub status: String,
}

fn begin_write(path: &Path) -> Result<Connection> {
    let path = path
        .canonicalize()
        .with_context(|| format!("Database path not found: {}", path.display()))?;
    let connection =
        Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    connection.busy_timeout(std::time::Duration::from_secs(30))?;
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
    Ok(connection)
}

pub fn set_section(
    database: &Path,
    selector: &str,
    section: &str,
    value: &str,
) -> Result<WriteResult> {
    ensure!(
        EDITABLE_SECTIONS.contains(&section),
        "Section is not writable by AI adjustment: {section}"
    );
    ensure!(
        section != "SI_Section_4",
        "Use append_run to preserve Post Processing history"
    );
    ensure!(
        value.len() <= 4 * 1024 * 1024,
        "Section content exceeds 4 MiB"
    );
    let mut connection = begin_write(database)?;
    let transaction =
        connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let si_id = iws_si_core_basic::resolve_si_id(&transaction, selector)?;
    let previous: String = transaction.query_row(
        &format!("SELECT {section} FROM documents WHERE SI_ID = ?1"),
        [&si_id],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT INTO section_history (SI_ID, section, previous_value) VALUES (?1, ?2, ?3)",
        params![si_id, section, previous],
    )?;
    transaction.execute(
        &format!(
            "UPDATE documents SET {section} = ?1, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE SI_ID = ?2"
        ),
        params![value, si_id],
    )?;
    transaction.commit()?;
    Ok(WriteResult {
        si_id,
        section: section.into(),
        status: "updated_with_history".into(),
    })
}

pub fn append_run(
    database: &Path,
    selector: &str,
    run_id: &str,
    summary: &str,
) -> Result<WriteResult> {
    ensure!(
        !run_id.trim().is_empty() && run_id.len() <= 200 && !run_id.chars().any(char::is_control),
        "Invalid run ID"
    );
    ensure!(!summary.trim().is_empty(), "AI summary must not be empty");
    ensure!(summary.len() <= 4 * 1024 * 1024, "AI summary exceeds 4 MiB");
    let mut connection = begin_write(database)?;
    let transaction =
        connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let si_id = iws_si_core_basic::resolve_si_id(&transaction, selector)?;
    let previous: String = transaction.query_row(
        "SELECT SI_Section_4 FROM documents WHERE SI_ID = ?1",
        [&si_id],
        |row| row.get(0),
    )?;
    transaction.execute(
        "INSERT INTO processing_runs (SI_ID, run_id, summary) VALUES (?1, ?2, ?3)",
        params![si_id, run_id, summary],
    )?;
    transaction.execute(
        "INSERT INTO section_history (SI_ID, section, previous_value) VALUES (?1, 'SI_Section_4', ?2)",
        params![si_id, previous],
    )?;
    let appended = format!(
        "{}### Run: {run_id}\n\n{}",
        if previous.is_empty() {
            String::new()
        } else {
            format!("{previous}\n\n")
        },
        summary.trim()
    );
    transaction.execute(
        "UPDATE documents SET SI_Section_4 = ?1, \
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE SI_ID = ?2",
        params![appended, si_id],
    )?;
    transaction.commit()?;
    Ok(WriteResult {
        si_id,
        section: "SI_Section_4".into(),
        status: "run_appended".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iws_si::{document, storage};

    #[test]
    fn writes_allowed_sections_with_history_and_appends_runs_only() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("corpus.sqlite");
        let connection = storage::create(&path)?;
        let name = "0123456789abcdef0123456789abcdef-ISBN123-example.md";
        let parsed = document::parse(
            Path::new(name),
            "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n# 2. Source Extraction\n\nOriginal text\n".into(),
        )?;
        storage::insert_document(&connection, &parsed, None)?;
        drop(connection);

        set_section(
            &path,
            &parsed.si_id,
            "SI_Section_2",
            "Adjusted source section",
        )?;
        append_run(&path, &parsed.si_id, "run-1", "First summary")?;
        append_run(&path, &parsed.si_id, "run-2", "Second summary")?;
        assert!(append_run(&path, &parsed.si_id, "run-1", "Duplicate").is_err());
        assert!(set_section(&path, &parsed.si_id, "SI_Section_4", "overwrite").is_err());
        assert!(set_section(&path, &parsed.si_id, "SI_Section_5_2", "blob rewrite").is_err());

        let connection = Connection::open(&path)?;
        let (source, post_processing, runs, history): (String, String, i64, i64) = connection
            .query_row(
                "SELECT SI_Section_2, SI_Section_4, \
             (SELECT count(*) FROM processing_runs), \
             (SELECT count(*) FROM section_history) FROM documents",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
        assert_eq!(source, "Adjusted source section");
        assert!(post_processing.contains("First summary"));
        assert!(post_processing.contains("Second summary"));
        assert_eq!(runs, 2);
        assert_eq!(history, 3);
        Ok(())
    }
}
