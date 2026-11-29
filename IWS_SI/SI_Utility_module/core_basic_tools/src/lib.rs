use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

pub use iws_si::document::TEXT_SECTIONS;

#[derive(Debug, Serialize)]
pub struct Entry {
    pub id_i: i64,
    pub si_id: String,
    pub source_path: String,
    pub sections: BTreeMap<String, String>,
    pub facsimile_bytes: i64,
}

#[derive(Debug, Serialize)]
pub struct SearchHit {
    pub si_id: String,
    pub title: String,
    pub excerpt: String,
}

pub fn open_database(path: &Path, writable: bool) -> Result<Connection> {
    let connection = iws_si::storage::open(path, writable)?;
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

pub fn resolve_si_id(connection: &Connection, selector: &str) -> Result<String> {
    ensure!(!selector.trim().is_empty(), "SI_ID is required");
    let exact: Option<String> = connection
        .query_row(
            "SELECT SI_ID FROM documents WHERE SI_ID = ?1",
            [selector],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(si_id) = exact {
        return Ok(si_id);
    }
    ensure!(
        selector.len() >= 8,
        "Use a full SI_ID or a prefix of at least eight characters"
    );
    let matches = connection
        .prepare(
            "SELECT SI_ID FROM documents \
             WHERE substr(SI_ID, 1, length(?1)) = ?1 ORDER BY SI_ID LIMIT 2",
        )?
        .query_map([selector], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(
        matches.len() == 1,
        "SI_ID selector has {} matches: {selector}",
        matches.len()
    );
    Ok(matches.into_iter().next().unwrap())
}

pub fn read_entry(connection: &Connection, selector: &str) -> Result<Entry> {
    let si_id = resolve_si_id(connection, selector)?;
    let columns = TEXT_SECTIONS.join(", ");
    connection
        .query_row(
            &format!(
                "SELECT id_i, SI_ID, source_path, coalesce(length(SI_Section_5_2), 0), {columns} \
                 FROM documents WHERE SI_ID = ?1"
            ),
            [&si_id],
            |row| {
                let mut sections = BTreeMap::new();
                for (offset, label) in TEXT_SECTIONS.iter().enumerate() {
                    sections.insert((*label).to_owned(), row.get(offset + 4)?);
                }
                Ok(Entry {
                    id_i: row.get(0)?,
                    si_id: row.get(1)?,
                    source_path: row.get(2)?,
                    facsimile_bytes: row.get(3)?,
                    sections,
                })
            },
        )
        .context("Read SI v3.0.9 entry")
}

pub fn read_section(connection: &Connection, selector: &str, section: &str) -> Result<String> {
    ensure!(
        TEXT_SECTIONS.contains(&section),
        "Unknown SI v3.0.9 text entry: {section}"
    );
    let si_id = resolve_si_id(connection, selector)?;
    Ok(connection.query_row(
        &format!("SELECT {section} FROM documents WHERE SI_ID = ?1"),
        [&si_id],
        |row| row.get(0),
    )?)
}

pub fn list_entries(connection: &Connection, limit: u32, offset: u32) -> Result<Vec<SearchHit>> {
    ensure!(
        (1..=1000).contains(&limit),
        "Limit must be between 1 and 1000"
    );
    Ok(connection
        .prepare(
            "SELECT SI_ID, SI_Section_1_1, SI_Section_1_3 FROM documents \
             ORDER BY is_book_index DESC, SI_ID LIMIT ?1 OFFSET ?2",
        )?
        .query_map(params![limit, offset], |row| {
            Ok(SearchHit {
                si_id: row.get(0)?,
                title: row.get(1)?,
                excerpt: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn search_entries(connection: &Connection, query: &str, limit: u32) -> Result<Vec<SearchHit>> {
    ensure!(
        (1..=1000).contains(&limit),
        "Limit must be between 1 and 1000"
    );
    ensure!(!query.trim().is_empty(), "Search query must not be empty");
    Ok(connection
        .prepare(
            "SELECT SI_ID, title, snippet(documents_fts, 2, '[', ']', ' ... ', 24) \
             FROM documents_fts WHERE documents_fts MATCH ?1 ORDER BY rank LIMIT ?2",
        )?
        .query_map(params![query, limit], |row| {
            Ok(SearchHit {
                si_id: row.get(0)?,
                title: row.get(1)?,
                excerpt: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn extract_facsimiles(
    connection: &Connection,
    selector: &str,
    destination: &Path,
) -> Result<serde_json::Value> {
    let si_id = resolve_si_id(connection, selector)?;
    ensure!(
        !destination.exists(),
        "Destination already exists: {}",
        destination.display()
    );
    let blob: Option<Vec<u8>> = connection.query_row(
        "SELECT SI_Section_5_2 FROM documents WHERE SI_ID = ?1",
        [&si_id],
        |row| row.get(0),
    )?;
    let blob = blob.context("This SI entry has no SI_Section_5_2 facsimile BLOB")?;
    let entries = iws_si::archive::unpack(&blob)?;
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let temporary = tempfile::Builder::new()
        .prefix("si-facsimiles-")
        .tempdir_in(parent)?;
    let mut files = Vec::new();
    for (relative, bytes) in entries {
        let safe_relative = iws_si::archive::relative_path(&relative)?;
        let output = temporary.path().join(safe_relative);
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&output, bytes)?;
        files.push(relative);
    }
    files.sort();
    std::fs::rename(temporary.path(), destination)?;
    Ok(serde_json::json!({
        "SI_ID": si_id,
        "database": "SI_Section_5_2",
        "blob_bytes": blob.len(),
        "directory": destination,
        "files": files,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iws_si::document;

    fn sample_database(path: &Path) -> Result<()> {
        let connection = iws_si::storage::create(path)?;
        let name = "0123456789abcdef0123456789abcdef-ISBN123-demo.md";
        let markdown = "# 1. Abstract\n\n## 1.1. Title\n\nDemo title\n\n## 1.9. Version Log\n\nSL_V3.0.9\n\n# 2. Source Extraction\n\nPresent value text\n";
        let parsed = document::parse(Path::new(name), markdown.into())?;
        iws_si::storage::insert_document(&connection, &parsed, None)?;
        Ok(())
    }

    #[test]
    fn reads_current_section_map_and_supports_search() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("corpus.sqlite");
        sample_database(&path)?;
        let connection = open_database(&path, false)?;
        let entry = read_entry(&connection, "01234567")?;
        assert_eq!(entry.sections["SI_Section_1_1"], "Demo title");
        assert_eq!(entry.sections["SI_Section_1_9_1"], "SL_V3.0.9");
        assert!(entry.sections.contains_key("SI_Section_1_9_2"));
        assert_eq!(entry.sections["SI_Section_2"], "Present value text");
        assert_eq!(
            read_section(&connection, &entry.si_id, "SI_Section_2")?,
            "Present value text"
        );
        assert_eq!(search_entries(&connection, "present", 5)?.len(), 1);
        assert!(read_section(&connection, &entry.si_id, "SI_Section_5_2").is_err());
        Ok(())
    }
}
