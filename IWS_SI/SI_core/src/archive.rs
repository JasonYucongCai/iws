use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, ensure};
use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, Options, Parser, Tag};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub struct Bundle {
    pub bytes: Option<Vec<u8>>,
    pub images: BTreeMap<String, Vec<u8>>,
}

pub fn relative_path(value: &str) -> Result<PathBuf> {
    let decoded = percent_decode_str(value.split('#').next().unwrap_or(value))
        .decode_utf8()?
        .replace('\\', "/");
    let path = Path::new(&decoded);
    ensure!(
        !decoded.contains(':') && !decoded.is_empty(),
        "Not a local relative path: {value}"
    );
    ensure!(
        path.components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir)),
        "Unsafe relative path: {value}"
    );
    Ok(path.to_owned())
}

pub fn image_paths(markdown: &str) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    for event in Parser::new_ext(markdown, Options::all()) {
        if let Event::Start(Tag::Image { dest_url, .. }) = event {
            let path = relative_path(&dest_url)?
                .to_string_lossy()
                .replace('\\', "/");
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    Ok(paths)
}

pub fn pack(markdown: &str, directory: &Path) -> Result<Bundle> {
    if markdown.trim().is_empty() {
        return Ok(Bundle {
            bytes: None,
            images: BTreeMap::new(),
        });
    }
    let directory = directory.canonicalize()?;
    let mut images = BTreeMap::new();
    for relative in image_paths(markdown)? {
        let path = directory.join(&relative).canonicalize().with_context(|| {
            format!(
                "Missing facsimile image {relative} in {}",
                directory.display()
            )
        })?;
        ensure!(
            path.starts_with(&directory),
            "Facsimile image escapes the book directory: {relative}"
        );
        let bytes = std::fs::read(path)?;
        if relative.to_lowercase().ends_with(".png") {
            ensure!(
                bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
                "Invalid PNG signature: {relative}"
            );
        }
        images.insert(relative, bytes);
    }
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("source_facsimiles.md", options)?;
    writer.write_all(markdown.as_bytes())?;
    for (path, bytes) in &images {
        writer.start_file(path, options)?;
        writer.write_all(bytes)?;
    }
    Ok(Bundle {
        bytes: Some(writer.finish()?.into_inner()),
        images,
    })
}

pub fn unpack(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut entries = BTreeMap::new();
    for position in 0..archive.len() {
        let mut entry = archive.by_index(position)?;
        ensure!(
            !entry.is_dir(),
            "Unexpected directory entry in facsimile BLOB"
        );
        let name = relative_path(entry.name())?
            .to_string_lossy()
            .replace('\\', "/");
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        ensure!(
            entries.insert(name, data).is_none(),
            "Duplicate entry in facsimile BLOB"
        );
    }
    ensure!(
        entries.contains_key("source_facsimiles.md"),
        "Missing source_facsimiles.md in facsimile BLOB"
    );
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_external_and_traversal_paths() {
        for path in [
            "../escape.png",
            "%2e%2e/escape.png",
            "C:/escape.png",
            "https://example.com/image.png",
            "/absolute.png",
        ] {
            assert!(relative_path(path).is_err(), "{path}");
        }
        assert_eq!(
            relative_path("source_pages/page%201.png").unwrap(),
            Path::new("source_pages/page 1.png")
        );
    }

    #[test]
    fn archive_retains_markdown_and_image_bytes() -> Result<()> {
        let directory = tempfile::tempdir()?;
        std::fs::create_dir(directory.path().join("source_pages"))?;
        let image = b"\x89PNG\r\n\x1a\nfixture";
        std::fs::write(directory.path().join("source_pages/page 1.png"), image)?;
        let markdown = "![Page](source_pages/page%201.png)";
        let bundle = pack(markdown, directory.path())?;
        let entries = unpack(bundle.bytes.as_deref().unwrap())?;
        assert_eq!(entries["source_facsimiles.md"], markdown.as_bytes());
        assert_eq!(entries["source_pages/page 1.png"], image);
        Ok(())
    }
}
