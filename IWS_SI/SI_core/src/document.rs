use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const TEXT_SECTIONS: [&str; 14] = [
    "SI_Section_1_1",
    "SI_Section_1_2",
    "SI_Section_1_3",
    "SI_Section_1_4",
    "SI_Section_1_5",
    "SI_Section_1_6",
    "SI_Section_1_7",
    "SI_Section_1_8",
    "SI_Section_1_9_1",
    "SI_Section_1_9_2",
    "SI_Section_2",
    "SI_Section_3",
    "SI_Section_4",
    "SI_Section_5_1",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub si_id: String,
    pub source_path: String,
    pub source_sha256: String,
    pub original_markdown: String,
    pub sections: BTreeMap<String, String>,
    pub facsimile_markdown: String,
}

#[derive(Debug)]
struct Heading {
    level: usize,
    title: String,
    start: usize,
    body_start: usize,
}

fn headings(markdown: &str) -> Vec<Heading> {
    let mut result = Vec::new();
    let mut current: Option<Heading> = None;
    for (event, range) in Parser::new_ext(markdown, Options::all()).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                current = Some(Heading {
                    level: level as usize,
                    title: String::new(),
                    start: range.start,
                    body_start: range.end,
                });
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some(heading) = current.as_mut() {
                    heading.title.push_str(&text);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(mut heading) = current.take() {
                    heading.body_start = range.end;
                    result.push(heading);
                }
            }
            _ => {}
        }
    }
    result
}

fn number(heading: &Heading) -> &str {
    heading
        .title
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches('.')
}

fn body(markdown: &str, headings: &[Heading], position: usize) -> String {
    let heading = &headings[position];
    let end = headings[position + 1..]
        .iter()
        .find(|candidate| candidate.level <= heading.level)
        .map_or(markdown.len(), |candidate| candidate.start);
    markdown[heading.body_start..end].trim().to_owned()
}

pub fn checksum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn is_si_filename(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "md")
        && path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| {
                stem.len() > 33
                    && stem.as_bytes()[32] == b'-'
                    && stem.as_bytes()[..32].iter().all(u8::is_ascii_hexdigit)
            })
}

pub fn parse(path: &Path, markdown: String) -> Result<Document> {
    if !is_si_filename(path) {
        bail!("Not an SI filename: {}", path.display());
    }
    let si_id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .context("Invalid UTF-8 SI filename")?
        .to_owned();
    let headings = headings(&markdown);
    let mut sections: BTreeMap<String, String> = TEXT_SECTIONS
        .iter()
        .map(|label| ((*label).to_owned(), String::new()))
        .collect();
    for (position, heading) in headings.iter().enumerate() {
        let heading_number = number(heading);
        let label = format!("SI_Section_{}", heading_number.replace('.', "_"));
        if sections.contains_key(&label) && heading_number.starts_with("1.") {
            sections.insert(label, body(&markdown, &headings, position));
        }
    }
    if sections["SI_Section_1_9_2"].is_empty()
        && let Some(position) = headings.iter().position(|heading| number(heading) == "1.9")
    {
        sections.insert(
            "SI_Section_1_9_2".into(),
            body(&markdown, &headings, position),
        );
    }
    if sections["SI_Section_1_9_1"].is_empty() {
        let version = regex::Regex::new(r"(?i)\bSL[ _-]*v(\d+\.\d+\.\d+)")?;
        if let Some(found) = version.captures(&sections["SI_Section_1_9_2"]) {
            sections.insert("SI_Section_1_9_1".into(), format!("SL_V{}", &found[1]));
        }
    }
    let mut facsimile_markdown = String::new();
    for (position, heading) in headings
        .iter()
        .enumerate()
        .filter(|(_, heading)| heading.level == 1)
    {
        let title = heading.title.to_lowercase();
        if title.contains("source facsimiles") {
            facsimile_markdown = body(&markdown, &headings, position);
        } else if ["2", "3", "4"].contains(&number(heading)) {
            sections.insert(
                format!("SI_Section_{}", number(heading)),
                body(&markdown, &headings, position),
            );
        }
    }
    if !facsimile_markdown.is_empty() {
        let facsimile_headings = headings_in_facsimiles(&facsimile_markdown);
        if let Some((references, images)) = facsimile_headings {
            sections.insert("SI_Section_5_1".into(), references);
            facsimile_markdown = images;
        } else {
            let references = facsimile_markdown
                .lines()
                .filter(|line| !line.trim_start().starts_with("![") && !line.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            sections.insert("SI_Section_5_1".into(), references);
        }
    }
    Ok(Document {
        si_id,
        source_path: path
            .file_name()
            .context("Missing filename")?
            .to_string_lossy()
            .into_owned(),
        source_sha256: checksum(markdown.as_bytes()),
        original_markdown: markdown,
        sections,
        facsimile_markdown,
    })
}

fn headings_in_facsimiles(markdown: &str) -> Option<(String, String)> {
    let headings = headings(markdown);
    let references = headings
        .iter()
        .position(|heading| number(heading) == "5.1")?;
    let images = headings
        .iter()
        .position(|heading| number(heading) == "5.2")?;
    Some((
        body(markdown, &headings, references),
        body(markdown, &headings, images),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILENAME: &str = "0123456789abcdef0123456789abcdef-ISBN123-example.md";

    #[test]
    fn legacy_facsimiles_are_not_post_processing() -> Result<()> {
        let source = "# 1. Abstract\n\n## 1.1. Title\n\nExample\n\n## 1.9. Version Log\n\nSL v3.0.5\n\n# 2. Source Passage\n\nOriginal text\n\n```text\n# 4. Not a heading\n```\n\n# 3. Extraction and Verification\n\nVerification pending\n\n# 4. Source Facsimiles\n\n**PDF page 1.** Source: [Book](book.pdf#page=1).\n\n![Page](source_pages/p0001.png)\n";
        let document = parse(Path::new(FILENAME), source.into())?;
        assert_eq!(document.original_markdown, source);
        assert_eq!(document.sections["SI_Section_1_1"], "Example");
        assert_eq!(document.sections["SI_Section_1_9_1"], "SL_V3.0.5");
        assert!(document.sections["SI_Section_2"].contains("# 4. Not a heading"));
        assert_eq!(document.sections["SI_Section_3"], "Verification pending");
        assert!(document.sections["SI_Section_4"].is_empty());
        assert!(document.sections["SI_Section_5_1"].contains("book.pdf#page=1"));
        assert!(
            document
                .facsimile_markdown
                .contains("source_pages/p0001.png")
        );
        Ok(())
    }

    #[test]
    fn current_version_log_and_post_processing_remain_separate() -> Result<()> {
        let source = "# 1. Abstract\n\n## 1.9. Version Log\n\n### 1.9.1. Scientific Infrastructure Version\n\nSL_V3.0.9\n\n### 1.9.2. Document Versions and Changes\n\nVersion history\n\n# 2. Source Extraction\n\nText\n\n# 3. Extraction and Verification\n\nChecked\n\n# 4. Post Processing\n\nRun one summary\n\n# 5. Source Facsimiles\n\n## 5.1. References\n\nbook.pdf, pages 1-2\n\n## 5.2. Images\n\n![Page](source_pages/p0001.png)\n";
        let document = parse(Path::new(FILENAME), source.into())?;
        assert_eq!(document.sections["SI_Section_1_9_1"], "SL_V3.0.9");
        assert_eq!(document.sections["SI_Section_1_9_2"], "Version history");
        assert_eq!(document.sections["SI_Section_4"], "Run one summary");
        assert_eq!(document.sections["SI_Section_5_1"], "book.pdf, pages 1-2");
        Ok(())
    }
}
