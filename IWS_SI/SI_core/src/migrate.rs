use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::{archive, document, storage};

pub(crate) const CATALOG_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS corpora (
    corpus_key TEXT PRIMARY KEY,
    database_path TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    index_si_id TEXT,
    document_count INTEGER NOT NULL,
    asset_count INTEGER NOT NULL,
    source_bytes INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS document_locations (
    SI_ID TEXT PRIMARY KEY,
    corpus_key TEXT NOT NULL,
    database_path TEXT NOT NULL,
    source_path TEXT NOT NULL UNIQUE
);
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Corpus {
    pub corpus_key: String,
    pub database_path: String,
    pub title: String,
    pub index_si_id: Option<String>,
    pub document_count: i64,
    pub asset_count: i64,
    pub source_bytes: i64,
}

pub fn source_files(directory: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in WalkDir::new(directory).follow_links(false) {
        let entry = entry?;
        ensure!(
            !entry.file_type().is_symlink(),
            "Source symlinks are not supported: {}",
            entry.path().display()
        );
        if entry.file_type().is_file() {
            paths.push(entry.path().to_owned());
        }
    }
    paths.sort();
    Ok(paths)
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn check_source_snapshot(connection: &Connection, directory: &Path) -> Result<i64> {
    let paths = source_files(directory)?;
    let expected: i64 =
        connection.query_row("SELECT count(*) FROM source_inventory", [], |row| {
            row.get(0)
        })?;
    ensure!(
        expected == paths.len() as i64,
        "Source file count changed for {}",
        directory.display()
    );
    for path in &paths {
        let relative = slash(path.strip_prefix(directory)?);
        let expected_hash: String = connection
            .query_row(
                "SELECT sha256 FROM source_inventory WHERE path = ?1",
                [&relative],
                |row| row.get(0),
            )
            .with_context(|| format!("Source inventory has no entry for {relative}"))?;
        ensure!(
            document::checksum(&std::fs::read(path)?) == expected_hash,
            "Source changed: {}",
            path.display()
        );
    }
    Ok(expected)
}

fn import_book(directory: &Path, destination: &Path, corpus_key: &str) -> Result<()> {
    let parent = destination
        .parent()
        .context("Corpus has no parent directory")?;
    std::fs::create_dir_all(parent)?;
    let temporary = tempfile::Builder::new()
        .prefix("corpus-")
        .suffix(".sqlite")
        .tempfile_in(parent)?;
    let mut connection = storage::create(temporary.path())?;
    let transaction = connection.transaction()?;
    transaction.execute(
        "INSERT INTO metadata VALUES ('corpus_key', ?1)",
        [corpus_key],
    )?;
    let paths = source_files(directory)?;
    let documents = paths
        .iter()
        .filter(|path| document::is_si_filename(path))
        .collect::<Vec<_>>();
    ensure!(
        !documents.is_empty(),
        "No SI documents found in {}",
        directory.display()
    );
    for path in &documents {
        let mut document = document::parse(path, std::fs::read_to_string(path)?)?;
        document.source_path = slash(path.strip_prefix(directory)?);
        let bundle = archive::pack(
            &document.facsimile_markdown,
            path.parent().context("Document has no directory")?,
        )?;
        storage::insert_document(&transaction, &document, bundle.bytes.as_deref())?;
        for (relative, bytes) in bundle.images {
            let image_path = path.parent().unwrap().join(&relative);
            let asset_path = slash(image_path.strip_prefix(directory)?);
            let hash = document::checksum(&bytes);
            let existing: Option<String> = transaction
                .query_row(
                    "SELECT sha256 FROM assets WHERE path = ?1",
                    [&asset_path],
                    |row| row.get(0),
                )
                .optional()?;
            ensure!(
                existing.as_ref().is_none_or(|value| value == &hash),
                "Image changed during migration: {asset_path}"
            );
            transaction.execute("INSERT OR IGNORE INTO assets (path, sha256, size, archive_owner) VALUES (?1, ?2, ?3, ?4)", params![asset_path, hash, bytes.len() as i64, document.si_id])?;
        }
    }
    for path in paths {
        let relative = slash(path.strip_prefix(directory)?);
        let data = std::fs::read(&path)?;
        let hash = document::checksum(&data);
        let kind = if document::is_si_filename(&path) {
            "document"
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            ensure!(
                data.starts_with(b"\x89PNG\r\n\x1a\n"),
                "Invalid PNG signature: {relative}"
            );
            transaction.execute(
                "INSERT OR IGNORE INTO assets (path, sha256, size, data) VALUES (?1, ?2, ?3, ?4)",
                params![relative, hash, data.len() as i64, data],
            )?;
            "image"
        } else {
            storage::preserve_file(&transaction, &relative, &data)?;
            "supplement"
        };
        transaction.execute(
            "INSERT INTO source_inventory VALUES (?1, ?2, ?3, ?4)",
            params![relative, hash, data.len() as i64, kind],
        )?;
    }
    transaction.commit()?;
    connection.execute_batch(
        "INSERT INTO documents_fts(documents_fts) VALUES ('integrity-check'); PRAGMA optimize;",
    )?;
    connection.close().map_err(|(_, error)| error)?;
    temporary
        .persist_noclobber(destination)
        .map_err(|error| error.error)?;
    Ok(())
}

fn register(
    catalog: &mut Connection,
    connection: &Connection,
    corpus_key: &str,
    database_path: &str,
) -> Result<Corpus> {
    let indexes = connection
        .prepare(
            "SELECT SI_ID, SI_Section_1_1 FROM documents WHERE is_book_index = 1 ORDER BY SI_ID",
        )?
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(indexes.len() <= 1, "Multiple book indexes in {corpus_key}");
    let corpus = Corpus {
        corpus_key: corpus_key.into(),
        database_path: database_path.into(),
        title: indexes
            .first()
            .map(|(_, title)| title.lines().last().unwrap_or(title).trim().to_owned())
            .unwrap_or_else(|| corpus_key.into()),
        index_si_id: indexes.first().map(|(identifier, _)| identifier.clone()),
        document_count: connection
            .query_row("SELECT count(*) FROM documents", [], |row| row.get(0))?,
        asset_count: connection.query_row("SELECT count(*) FROM assets", [], |row| row.get(0))?,
        source_bytes: connection.query_row(
            "SELECT coalesce(sum(size), 0) FROM source_inventory",
            [],
            |row| row.get(0),
        )?,
    };
    let transaction = catalog.transaction()?;
    transaction.execute("INSERT INTO corpora VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT(corpus_key) DO UPDATE SET document_count = excluded.document_count, asset_count = excluded.asset_count, source_bytes = excluded.source_bytes", params![corpus.corpus_key, corpus.database_path, corpus.title, corpus.index_si_id, corpus.document_count, corpus.asset_count, corpus.source_bytes])?;
    let mut statement = connection.prepare("SELECT SI_ID, source_path FROM documents")?;
    for record in statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let (si_id, relative) = record?;
        let source_path = format!("{corpus_key}/{relative}");
        let existing: Option<String> = transaction
            .query_row(
                "SELECT source_path FROM document_locations WHERE SI_ID = ?1",
                [&si_id],
                |row| row.get(0),
            )
            .optional()?;
        ensure!(
            existing.as_ref().is_none_or(|path| path == &source_path),
            "SI_ID collision: {si_id}"
        );
        transaction.execute(
            "INSERT OR IGNORE INTO document_locations VALUES (?1, ?2, ?3, ?4)",
            params![si_id, corpus_key, database_path, source_path],
        )?;
    }
    transaction.commit()?;
    Ok(corpus)
}

pub fn migrate(source_root: &Path, runtime: &Path, selected: Option<&str>) -> Result<Vec<Corpus>> {
    let source_root = source_root.canonicalize()?;
    std::fs::create_dir_all(runtime)?;
    let runtime = runtime.canonicalize()?;
    for collection in ["SI_CFA", "SI_CFT"] {
        ensure!(
            !runtime.starts_with(source_root.join(collection)),
            "Runtime must not be inside an input collection"
        );
    }
    let mut catalog = storage::create(&runtime.join("corpus.sqlite"))?;
    catalog.execute_batch(CATALOG_SCHEMA)?;
    let mut books = BTreeMap::new();
    for collection in ["SI_CFA", "SI_CFT"] {
        let directory = source_root.join(collection);
        if !directory.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(&directory)? {
            let entry = entry?;
            ensure!(
                !entry.file_type()?.is_symlink(),
                "Source symlinks are not supported"
            );
            if entry.file_type()?.is_dir() {
                let key = format!("{collection}/{}", entry.file_name().to_string_lossy());
                if selected.is_none_or(|selected| selected == key) {
                    books.insert(key, entry.path());
                }
            } else if entry.file_type()?.is_file() {
                let relative = format!("{collection}/{}", entry.file_name().to_string_lossy());
                let data = std::fs::read(entry.path())?;
                if document::is_si_filename(&entry.path()) {
                    let mut document = document::parse(&entry.path(), String::from_utf8(data)?)?;
                    document.source_path = relative.clone();
                    let previous: Option<String> = catalog
                        .query_row(
                            "SELECT source_sha256 FROM documents WHERE SI_ID = ?1",
                            [&document.si_id],
                            |row| row.get(0),
                        )
                        .optional()?;
                    ensure!(
                        previous
                            .as_ref()
                            .is_none_or(|hash| hash == &document.source_sha256),
                        "Collection index changed: {relative}"
                    );
                    if previous.is_none() {
                        storage::insert_document(&catalog, &document, None)?;
                    }
                    catalog.execute("INSERT OR IGNORE INTO document_locations VALUES (?1, '__catalog__', 'corpus.sqlite', ?2)", params![document.si_id, relative])?;
                } else {
                    let previous: Option<String> = catalog
                        .query_row(
                            "SELECT sha256 FROM preserved_files WHERE path = ?1",
                            [&relative],
                            |row| row.get(0),
                        )
                        .optional()?;
                    ensure!(
                        previous
                            .as_ref()
                            .is_none_or(|hash| hash == &document::checksum(&data)),
                        "Collection metadata changed: {relative}"
                    );
                    storage::preserve_file(&catalog, &relative, &data)?;
                }
            }
        }
    }
    ensure!(!books.is_empty(), "No matching book directories found");
    let mut result = Vec::new();
    for (key, directory) in books {
        let database_path = format!("corpora/{key}/corpus.sqlite");
        let destination = runtime.join(&database_path);
        if destination.exists() {
            check_source_snapshot(&storage::open(&destination, false)?, &directory)?;
        } else {
            import_book(&directory, &destination, &key).with_context(|| format!("Import {key}"))?;
        }
        let corpus = register(
            &mut catalog,
            &storage::open(&destination, false)?,
            &key,
            &database_path,
        )?;
        eprintln!(
            "{}: {} documents, {} PNGs",
            corpus.corpus_key, corpus.document_count, corpus.asset_count
        );
        result.push(corpus);
    }
    Ok(result)
}

pub fn corpora(catalog: &Connection) -> Result<Vec<Corpus>> {
    let mut statement = catalog.prepare("SELECT corpus_key, database_path, title, index_si_id, document_count, asset_count, source_bytes FROM corpora ORDER BY corpus_key")?;
    Ok(statement
        .query_map([], |row| {
            Ok(Corpus {
                corpus_key: row.get(0)?,
                database_path: row.get(1)?,
                title: row.get(2)?,
                index_si_id: row.get(3)?,
                document_count: row.get(4)?,
                asset_count: row.get(5)?,
                source_bytes: row.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_is_lossless_resumable_and_preserves_unreferenced_pages() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let source = directory.path().join("source");
        let book = source.join("SI_CFA/Book");
        let runtime = directory.path().join("runtime");
        std::fs::create_dir_all(book.join("source_pages"))?;
        let name = "0123456789abcdef0123456789abcdef-ISBN123-example.md";
        let markdown = "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n# 2. Source Passage\n\nOriginal text\n\n# 3. Extraction and Verification\n\nPending\n\n# 4. Source Facsimiles\n\n![Page](source_pages/p0001.png)\n";
        std::fs::write(book.join(name), markdown)?;
        std::fs::write(
            book.join("source_pages/p0001.png"),
            b"\x89PNG\r\n\x1a\nfirst",
        )?;
        std::fs::write(
            book.join("source_pages/p0002.png"),
            b"\x89PNG\r\n\x1a\nunused",
        )?;
        std::fs::write(book.join("manifest.json"), "{\"status\":\"pending\"}")?;
        let first = migrate(&source, &runtime, None)?;
        assert_eq!(first[0].document_count, 1);
        assert_eq!(first[0].asset_count, 2);
        let connection = storage::open(&runtime.join(&first[0].database_path), false)?;
        let (original, processing, blob): (String, String, Vec<u8>) = connection.query_row(
            "SELECT original_markdown, SI_Section_4, SI_Section_5_2 FROM documents",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        assert_eq!(original, markdown);
        assert!(processing.is_empty());
        assert!(archive::unpack(&blob)?.contains_key("source_pages/p0001.png"));
        assert_eq!(
            connection.query_row(
                "SELECT count(*) FROM assets WHERE data IS NOT NULL",
                [],
                |row| row.get::<_, i64>(0)
            )?,
            1
        );
        assert_eq!(migrate(&source, &runtime, None)?.len(), 1);
        std::fs::write(book.join(name), "changed")?;
        assert!(migrate(&source, &runtime, None).is_err());
        Ok(())
    }
}
