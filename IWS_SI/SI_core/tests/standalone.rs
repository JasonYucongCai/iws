use std::path::Path;
use std::process::{Command, Output};

use anyhow::{Result, ensure};
use iws_si::{document, runtime::Runtime};
use serde_json::Value;

fn execute(executable: &Path, directory: &Path, arguments: &[&str]) -> Result<Output> {
    let output = Command::new(executable)
        .current_dir(directory)
        .env_remove("IWS_SI_RUNTIME")
        .args(arguments)
        .output()?;
    ensure!(
        output.status.success(),
        "Command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output)
}

#[test]
fn copied_runtime_and_executable_work_without_sources_or_repository() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("source");
    let book = source.join("SI_CFT/Test");
    std::fs::create_dir_all(book.join("source_pages"))?;
    let filename = "0123456789abcdef0123456789abcdef-ISBN123-example.md";
    let markdown = "# 1. Abstract\n\n## 1.1. Title\n\nPortable example\n\n# 2. Source Passage\n\nPortable content\n\n# 3. Extraction and Verification\n\nReview pending\n\n# 4. Source Facsimiles\n\n![Page](source_pages/p0001.png)\n";
    let image = b"\x89PNG\r\n\x1a\nfixture";
    std::fs::write(book.join(filename), markdown)?;
    std::fs::write(book.join("source_pages/p0001.png"), image)?;
    let original_runtime = directory.path().join("runtime");
    iws_si::migrate::migrate(&source, &original_runtime, None)?;
    let portable = directory.path().join("portable");
    std::fs::rename(&original_runtime, &portable)?;
    std::fs::remove_dir_all(&source)?;
    std::fs::create_dir(portable.join("bin"))?;
    let executable = portable
        .join("bin")
        .join(format!("iws-si{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_iws-si"), &executable)?;
    let books: Value =
        serde_json::from_slice(&execute(&executable, directory.path(), &["books"])?.stdout)?;
    assert_eq!(books.as_array().unwrap().len(), 1);
    let hits: Value = serde_json::from_slice(
        &execute(&executable, directory.path(), &["search", "portable"])?.stdout,
    )?;
    assert_eq!(hits.as_array().unwrap().len(), 1);
    let result: Value =
        serde_json::from_slice(&execute(&executable, directory.path(), &["verify"])?.stdout)?;
    assert_eq!(result["status"], "ok");
    assert_eq!(result["screenshots"], 1);
    let export = directory.path().join("export");
    let export_string = export.to_str().unwrap();
    execute(
        &executable,
        directory.path(),
        &[
            "export",
            "--id",
            "0123456789abcdef0123456789abcdef",
            "--output",
            export_string,
            "--original",
        ],
    )?;
    assert_eq!(std::fs::read(export.join(filename))?, markdown.as_bytes());
    assert_eq!(std::fs::read(export.join("source_pages/p0001.png"))?, image);
    Ok(())
}

#[test]
fn failed_add_rolls_back_both_catalog_and_book() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let runtime = Runtime::initialize(&directory.path().join("runtime"))?;
    runtime.create_corpus("SI_CFT/Test", "Test")?;
    std::fs::create_dir(directory.path().join("source_pages"))?;
    let first = directory
        .path()
        .join("0123456789abcdef0123456789abcdef-ISBN123-first.md");
    let second = directory
        .path()
        .join("abcdef0123456789abcdef0123456789-ISBN123-second.md");
    let source = "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n# 2. Source Passage\n\nContent\n\n# 4. Source Facsimiles\n\n![Page](source_pages/p0001.png)\n";
    let image = directory.path().join("source_pages/p0001.png");
    std::fs::write(&image, b"\x89PNG\r\n\x1a\nfirst")?;
    std::fs::write(&first, source)?;
    runtime.add("SI_CFT/Test", &first)?;
    std::fs::write(&image, b"\x89PNG\r\n\x1a\nconflict")?;
    std::fs::write(&second, source)?;
    assert!(runtime.add("SI_CFT/Test", &second).is_err());
    let identifier = document::parse(&second, source.into())?.si_id;
    assert!(runtime.locate(&identifier).is_err());
    let connection = runtime.corpus("SI_CFT/Test", false)?;
    assert_eq!(
        connection.query_row("SELECT count(*) FROM documents", [], |row| row
            .get::<_, i64>(0))?,
        1
    );
    assert_eq!(runtime.books()?[0].document_count, 1);
    Ok(())
}
