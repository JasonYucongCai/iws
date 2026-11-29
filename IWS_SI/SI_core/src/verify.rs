use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::{archive, document, migrate, runtime::Runtime};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub status: String,
    pub corpora: i64,
    pub documents: i64,
    pub screenshots: i64,
    pub facsimile_archives: i64,
    pub preserved_files: i64,
    pub processing_runs: i64,
    pub original_source_files_checked: i64,
}

fn verify_database(connection: &Connection, report: &mut Report) -> Result<()> {
    let integrity: String = connection.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
    ensure!(
        integrity == "ok",
        "SQLite integrity check failed: {integrity}"
    );
    ensure!(
        !connection
            .prepare("PRAGMA foreign_key_check")?
            .query([])?
            .next()?
            .is_some(),
        "Foreign-key check failed"
    );
    let documents: i64 =
        connection.query_row("SELECT count(*) FROM documents", [], |row| row.get(0))?;
    let indexed: i64 =
        connection.query_row("SELECT count(*) FROM documents_fts", [], |row| row.get(0))?;
    ensure!(documents == indexed, "Search index count mismatch");
    let bad_titles: i64 = connection.query_row("SELECT count(*) FROM documents LEFT JOIN documents_fts USING(SI_ID) WHERE documents_fts.SI_ID IS NULL OR documents_fts.title != documents.SI_Section_1_1", [], |row| row.get(0))?;
    ensure!(bad_titles == 0, "Search index title mismatch");
    let mut assets = BTreeMap::new();
    for row in connection
        .prepare("SELECT path, sha256, size FROM assets")?
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?
    {
        let (path, hash, size) = row?;
        assets.insert(path, (hash, size));
    }
    let mut verified_assets = BTreeSet::new();
    let mut statement = connection.prepare("SELECT SI_ID, source_path, source_sha256, original_markdown, SI_Section_5_2, facsimile_sha256 FROM documents ORDER BY SI_ID")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let identifier: String = row.get(0)?;
        let path: String = row.get(1)?;
        let original_hash: String = row.get(2)?;
        let original: String = row.get(3)?;
        ensure!(
            document::checksum(original.as_bytes()) == original_hash,
            "Original document checksum mismatch: {identifier}"
        );
        let blob: Option<Vec<u8>> = row.get(4)?;
        let blob_hash: String = row.get(5)?;
        if let Some(blob) = blob {
            ensure!(
                document::checksum(&blob) == blob_hash,
                "Facsimile BLOB checksum mismatch: {identifier}"
            );
            let entries = archive::unpack(&blob)?;
            let markdown = std::str::from_utf8(&entries["source_facsimiles.md"])?;
            let parsed = document::parse(Path::new(&path), original.clone())?;
            ensure!(
                parsed.facsimile_markdown == markdown,
                "Facsimile Markdown differs from original: {identifier}"
            );
            let parent = Path::new(&path).parent().unwrap_or(Path::new(""));
            for image in archive::image_paths(markdown)? {
                let bytes = entries
                    .get(&image)
                    .with_context(|| format!("Missing embedded image {image} in {identifier}"))?;
                let asset_path = parent.join(&image).to_string_lossy().replace('\\', "/");
                let (hash, size) = assets
                    .get(&asset_path)
                    .with_context(|| format!("Missing asset metadata for {asset_path}"))?;
                ensure!(
                    document::checksum(bytes) == *hash && bytes.len() as i64 == *size,
                    "Embedded image checksum mismatch: {asset_path}"
                );
                verified_assets.insert(asset_path);
            }
            report.facsimile_archives += 1;
        } else {
            let parsed = document::parse(Path::new(&path), original)?;
            ensure!(
                parsed.facsimile_markdown.is_empty(),
                "Missing facsimile BLOB: {identifier}"
            );
        }
        report.documents += 1;
    }
    let mut statement =
        connection.prepare("SELECT path, sha256, size, data FROM assets WHERE data IS NOT NULL")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let path: String = row.get(0)?;
        let hash: String = row.get(1)?;
        let size: i64 = row.get(2)?;
        let data: Vec<u8> = row.get(3)?;
        ensure!(
            document::checksum(&data) == hash && data.len() as i64 == size,
            "Preserved PNG checksum mismatch: {path}"
        );
        verified_assets.insert(path);
    }
    ensure!(
        verified_assets.len() == assets.len(),
        "Some screenshots have no verified BLOB data"
    );
    report.screenshots += assets.len() as i64;
    let mut statement = connection.prepare("SELECT path, sha256, data FROM preserved_files")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let path: String = row.get(0)?;
        let hash: String = row.get(1)?;
        let data: Vec<u8> = row.get(2)?;
        ensure!(
            document::checksum(&data) == hash,
            "Preserved file checksum mismatch: {path}"
        );
        report.preserved_files += 1;
    }
    report.processing_runs +=
        connection.query_row("SELECT count(*) FROM processing_runs", [], |row| {
            row.get::<_, i64>(0)
        })?;
    Ok(())
}

pub fn verify(runtime: &Runtime, source_root: Option<&Path>) -> Result<Report> {
    let mut report = Report::default();
    let catalog = runtime.catalog(false)?;
    verify_database(&catalog, &mut report).context("Verify top-level catalog")?;
    let mut expected_locations: i64 =
        catalog.query_row("SELECT count(*) FROM documents", [], |row| row.get(0))?;
    for corpus in runtime.books()? {
        let connection = runtime.corpus(&corpus.corpus_key, false)?;
        verify_database(&connection, &mut report)
            .with_context(|| format!("Verify {}", corpus.corpus_key))?;
        let count: i64 =
            connection.query_row("SELECT count(*) FROM documents", [], |row| row.get(0))?;
        let assets: i64 =
            connection.query_row("SELECT count(*) FROM assets", [], |row| row.get(0))?;
        ensure!(
            count == corpus.document_count && assets == corpus.asset_count,
            "Catalog count mismatch: {}",
            corpus.corpus_key
        );
        let mut statement = connection.prepare("SELECT SI_ID, source_path FROM documents")?;
        for row in statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })? {
            let (identifier, path) = row?;
            let location: (String, String, String) = catalog.query_row("SELECT corpus_key, database_path, source_path FROM document_locations WHERE SI_ID = ?1", [&identifier], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            ensure!(
                location
                    == (
                        corpus.corpus_key.clone(),
                        corpus.database_path.clone(),
                        format!("{}/{path}", corpus.corpus_key)
                    ),
                "Catalog location mismatch: {identifier}"
            );
        }
        if let Some(source_root) = source_root {
            report.original_source_files_checked +=
                migrate::check_source_snapshot(&connection, &source_root.join(&corpus.corpus_key))?;
        }
        expected_locations += count;
        report.corpora += 1;
        eprintln!("Verified {}", corpus.corpus_key);
    }
    let actual_locations: i64 =
        catalog.query_row("SELECT count(*) FROM document_locations", [], |row| {
            row.get(0)
        })?;
    ensure!(
        actual_locations == expected_locations,
        "Top-level document location count mismatch"
    );
    report.status = "ok".into();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_needs_no_original_sources_and_detects_corruption() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let source_root = directory.path().join("source");
        let book = source_root.join("SI_CFA/Book");
        std::fs::create_dir_all(book.join("source_pages"))?;
        let filename = "0123456789abcdef0123456789abcdef-ISBN123-example.md";
        std::fs::write(
            book.join(filename),
            "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n# 2. Source Passage\n\nText\n\n# 4. Source Facsimiles\n\n![Page](source_pages/p0001.png)\n",
        )?;
        std::fs::write(
            book.join("source_pages/p0001.png"),
            b"\x89PNG\r\n\x1a\nfixture",
        )?;
        let root = directory.path().join("runtime");
        migrate::migrate(&source_root, &root, None)?;
        let runtime = Runtime::open(&root)?;
        assert_eq!(
            verify(&runtime, Some(&source_root))?.original_source_files_checked,
            2
        );
        std::fs::remove_dir_all(&source_root)?;
        let report = verify(&runtime, None)?;
        assert_eq!(report.documents, 1);
        assert_eq!(report.screenshots, 1);
        runtime
            .corpus("SI_CFA/Book", true)?
            .execute("UPDATE documents SET SI_Section_5_2 = x'0000'", [])?;
        assert!(verify(&runtime, None).is_err());
        Ok(())
    }
}
