use std::path::Path;

use anyhow::{Context, Result, ensure};
use pulldown_cmark::{Event, Options, Parser, Tag};
use serde::Serialize;

use iws_si::document::{Document, TEXT_SECTIONS};

#[derive(Debug, Serialize)]
pub struct Extraction {
    pub si_id: String,
    pub source_path: String,
    pub sha256: String,
    pub sections: Document,
    pub facsimile_markdown: String,
    pub image_references: Vec<String>,
}

pub fn extract(path: &Path) -> Result<Extraction> {
    let path = path
        .canonicalize()
        .with_context(|| format!("Markdown source not found: {}", path.display()))?;
    ensure!(path.is_file(), "Markdown source is not a file");
    ensure!(
        path.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("md")),
        "Expected an .md SI source file"
    );
    let markdown = std::fs::read_to_string(&path)
        .with_context(|| format!("Read UTF-8 SI document {}", path.display()))?;
    let sections = iws_si::document::parse(&path, markdown)?;
    ensure!(
        sections.sections.len() == TEXT_SECTIONS.len(),
        "Unexpected SI section map"
    );
    let mut image_references = Vec::new();
    for event in Parser::new_ext(&sections.facsimile_markdown, Options::all()) {
        if let Event::Start(Tag::Image { dest_url, .. }) = event {
            image_references.push(dest_url.into_string());
        }
    }
    Ok(Extraction {
        si_id: sections.si_id.clone(),
        source_path: path.to_string_lossy().into_owned(),
        sha256: sections.source_sha256.clone(),
        facsimile_markdown: sections.facsimile_markdown.clone(),
        sections,
        image_references,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_v309_sections_and_legacy_source_pages_without_mutation() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory
            .path()
            .join("0123456789abcdef0123456789abcdef-ISBN123-example.md");
        let source = "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n## 1.9. Version Log\n\nSL_V3.0.9\n\n# 2. Source Passage\n\nOriginal text\n\n# 3. Extraction and Verification\n\nVerified\n\n# 4. Source Facsimiles\n\n**PDF page 1.** Source: [Book](book.pdf#page=1).\n\n![Page](source_pages/p0001.png)\n";
        std::fs::write(&path, source)?;
        let result = extract(&path)?;
        assert_eq!(result.sections.sections["SI_Section_1_9_1"], "SL_V3.0.9");
        assert_eq!(result.sections.sections["SI_Section_2"], "Original text");
        assert!(result.sections.sections["SI_Section_4"].is_empty());
        assert_eq!(result.image_references, ["source_pages/p0001.png"]);
        assert_eq!(std::fs::read_to_string(path)?, source);
        Ok(())
    }
}
