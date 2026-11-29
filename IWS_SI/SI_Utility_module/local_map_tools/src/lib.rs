use anyhow::{Context, Result, bail, ensure};
use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
use serde::Serialize;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Outgoing,
    Incoming,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MapKind {
    Source,
    Content,
    Unspecified,
}

#[derive(Clone, Debug, Serialize)]
pub struct MapEntry {
    pub direction: Direction,
    pub kind: MapKind,
    pub label: String,
    pub href: String,
    pub line: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImageLink {
    pub alt: String,
    pub href: String,
    pub line: usize,
    pub preceding_paragraph: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Document {
    pub path: String,
    pub title: String,
    pub maps: Vec<MapEntry>,
    pub images: Vec<ImageLink>,
}

fn heading_parts(text: &str) -> (&str, &str) {
    let (number, title) = text
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or((text, ""));
    (number.trim_end_matches('.'), title.trim())
}

pub fn parse_markdown(path: String, text: &str) -> Document {
    let mut document = Document {
        path,
        title: String::new(),
        maps: vec![],
        images: vec![],
    };
    let mut heading: Option<(HeadingLevel, String)> = None;
    let mut active_map: Option<Direction> = None;
    let mut map_kind = MapKind::Unspecified;
    let mut in_title = false;
    let mut title_finished = false;
    let mut link: Option<(String, String, usize)> = None;
    let mut image: Option<(String, String, usize, Option<String>)> = None;
    let mut paragraph_start = None;
    let mut paragraph_has_image = false;
    let mut previous_paragraph = None;

    for (event, range) in Parser::new(text).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => heading = Some((level, String::new())),
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, label)) = heading.take() {
                    let (number, title) = heading_parts(&label);
                    if level <= HeadingLevel::H2 {
                        active_map = match (number, title) {
                            ("1.4", title) if title.eq_ignore_ascii_case("Outgoing Local Map") => {
                                Some(Direction::Outgoing)
                            }
                            ("1.5", title) if title.eq_ignore_ascii_case("Incoming Local Map") => {
                                Some(Direction::Incoming)
                            }
                            _ => None,
                        };
                        map_kind = MapKind::Unspecified;
                        in_title = number == "1.1" && title.eq_ignore_ascii_case("Title");
                        if in_title {
                            title_finished = false;
                        }
                    } else if level == HeadingLevel::H3 && active_map.is_some() {
                        map_kind = match (active_map, number, title) {
                            (Some(Direction::Outgoing), "1.4.1", title)
                            | (Some(Direction::Incoming), "1.5.1", title)
                                if title.eq_ignore_ascii_case("Source Map") =>
                            {
                                MapKind::Source
                            }
                            (Some(Direction::Outgoing), "1.4.2", title)
                            | (Some(Direction::Incoming), "1.5.2", title)
                                if title.eq_ignore_ascii_case("Content Map") =>
                            {
                                MapKind::Content
                            }
                            _ => MapKind::Unspecified,
                        };
                    }
                }
            }
            Event::Start(Tag::Paragraph) => {
                paragraph_start = Some(range.start);
                paragraph_has_image = false;
            }
            Event::End(TagEnd::Paragraph) => {
                if in_title {
                    title_finished = true;
                }
                if let Some(start) = paragraph_start.take()
                    && !paragraph_has_image
                {
                    previous_paragraph = Some(text[start..range.end].trim().to_owned());
                }
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                link = Some((dest_url.into_string(), String::new(), range.start));
            }
            Event::End(TagEnd::Link) => {
                if let Some((href, label, start)) = link.take()
                    && let Some(direction) = active_map
                {
                    document.maps.push(MapEntry {
                        direction,
                        kind: map_kind,
                        label,
                        href,
                        line: line_number(text, start),
                    });
                }
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                paragraph_has_image = true;
                image = Some((
                    dest_url.into_string(),
                    String::new(),
                    range.start,
                    previous_paragraph.clone(),
                ));
            }
            Event::End(TagEnd::Image) => {
                if let Some((href, alt, start, preceding_paragraph)) = image.take() {
                    document.images.push(ImageLink {
                        href,
                        alt,
                        line: line_number(text, start),
                        preceding_paragraph,
                    });
                }
            }
            Event::Text(value) | Event::Code(value) => {
                if let Some((_, label)) = &mut heading {
                    label.push_str(&value);
                }
                if let Some((_, label, _)) = &mut link {
                    label.push_str(&value);
                }
                if let Some((_, alt, _, _)) = &mut image {
                    alt.push_str(&value);
                }
                if in_title && !title_finished && heading.is_none() {
                    document.title.push_str(&value);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if in_title && heading.is_none() {
                    title_finished = true;
                }
                if let Some((_, label)) = &mut heading {
                    label.push(' ');
                }
                if let Some((_, label, _)) = &mut link {
                    label.push(' ');
                }
                if let Some((_, alt, _, _)) = &mut image {
                    alt.push(' ');
                }
            }
            _ => {}
        }
    }
    document
}

fn line_number(text: &str, byte_offset: usize) -> usize {
    text[..byte_offset]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetStatus {
    Local,
    Missing,
    External,
    Anchor,
    OutsideRoot,
    Unsupported,
}

#[derive(Debug, Serialize)]
pub struct Target {
    pub status: TargetStatus,
    pub path: Option<String>,
    pub fragment: Option<String>,
    pub detail: Option<String>,
}

pub struct Corpus {
    pub root: PathBuf,
}

#[derive(Debug, Eq, PartialEq)]
pub enum FileListing {
    Complete(Vec<PathBuf>),
    DocumentLimitExceeded,
    TraversalLimitExceeded,
}

impl Corpus {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        let root = root
            .as_ref()
            .canonicalize()
            .context("Cannot open corpus root; supply --root")?;
        ensure!(root.is_dir(), "Corpus root is not a directory");
        Ok(Self { root })
    }

    pub fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    pub fn files(&self) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for entry in WalkDir::new(&self.root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                !(entry.file_type().is_dir() && entry.file_name() == "source_pages")
            })
        {
            let entry = entry.context("Cannot enumerate corpus")?;
            if entry.file_type().is_file() && is_markdown(entry.path()) {
                files.push(entry.into_path());
            }
        }
        files.sort();
        Ok(files)
    }

    /// Return a complete, sorted Markdown listing only while both budgets remain.
    pub fn files_limited(&self, max_files: usize, max_entries: usize) -> Result<FileListing> {
        let mut files = Vec::new();
        let mut entries = WalkDir::new(&self.root).follow_links(false).into_iter();
        let mut visited_entries = 0usize;
        while let Some(entry) = entries.next() {
            visited_entries = visited_entries.saturating_add(1);
            if visited_entries >= max_entries {
                return Ok(FileListing::TraversalLimitExceeded);
            }
            let entry = entry.context("Cannot enumerate corpus")?;
            if entry.file_type().is_dir() && entry.file_name() == "source_pages" {
                entries.skip_current_dir();
                continue;
            }
            if entry.file_type().is_file() && is_markdown(entry.path()) {
                if files.len() == max_files {
                    return Ok(FileListing::DocumentLimitExceeded);
                }
                files.push(entry.into_path());
            }
        }
        files.sort();
        Ok(FileListing::Complete(files))
    }

    pub fn find(&self, selector: &str) -> Result<PathBuf> {
        let candidate = self.root.join(selector);
        if candidate.is_file() {
            return self.checked_markdown(&candidate);
        }
        let is_hash = selector.len() == 32 && selector.bytes().all(|byte| byte.is_ascii_hexdigit());
        let matches: Vec<_> = self
            .files()?
            .into_iter()
            .filter(|path| {
                let filename = path.file_name().unwrap_or_default().to_string_lossy();
                filename == selector || (is_hash && filename.starts_with(&format!("{selector}-")))
            })
            .collect();
        ensure!(
            matches.len() <= 1,
            "Ambiguous document selector: {selector}; use a root-relative path"
        );
        let path = matches
            .first()
            .with_context(|| format!("Document not found: {selector}"))?;
        self.checked_markdown(path)
    }

    fn checked_markdown(&self, path: &Path) -> Result<PathBuf> {
        let path = path.canonicalize().context("Cannot resolve document")?;
        ensure!(
            path.starts_with(&self.root),
            "Document is outside corpus root"
        );
        ensure!(is_markdown(&path), "Document must be a Markdown file");
        Ok(path)
    }

    pub fn read(&self, path: &Path) -> Result<Document> {
        let path = self.checked_markdown(path)?;
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("Cannot read UTF-8 document {}", path.display()))?;
        Ok(parse_markdown(self.relative(&path), &text))
    }

    pub fn resolve(&self, document: &Path, href: &str) -> Target {
        let (location, fragment) = href
            .split_once('#')
            .map_or((href, None), |(path, fragment)| {
                (path, Some(fragment.to_owned()))
            });
        let mut target = Target {
            status: TargetStatus::Unsupported,
            path: None,
            fragment,
            detail: None,
        };
        if location.is_empty() {
            target.status = TargetStatus::Anchor;
            return target;
        }
        if location.starts_with("//")
            || location.split_once(':').is_some_and(|(scheme, _)| {
                scheme.starts_with(|character: char| character.is_ascii_alphabetic())
                    && scheme.chars().all(|character| {
                        character.is_ascii_alphanumeric() || "+-.".contains(character)
                    })
            })
        {
            target.status = TargetStatus::External;
            return target;
        }
        let decoded = match percent_decode_str(location).decode_utf8() {
            Ok(decoded) => decoded,
            Err(error) => {
                target.detail = Some(error.to_string());
                return target;
            }
        };
        if decoded.contains('\0')
            || decoded.contains('?')
            || decoded.contains(':')
            || Path::new(decoded.as_ref()).is_absolute()
        {
            target.detail = Some("Only relative local paths without queries are supported".into());
            return target;
        }
        let path = document
            .parent()
            .unwrap_or(&self.root)
            .join(decoded.as_ref());
        match path.canonicalize() {
            Ok(path) if !path.starts_with(&self.root) => {
                target.status = TargetStatus::OutsideRoot;
                target.detail = Some("Target escapes corpus root; not opened".into());
            }
            Ok(path) if path.is_file() => {
                target.status = TargetStatus::Local;
                target.path = Some(self.relative(&path));
            }
            Ok(_) => {
                target.detail = Some("Target is not a file".into());
            }
            Err(error) => {
                target.status = TargetStatus::Missing;
                target.detail = Some(error.to_string());
            }
        }
        target
    }
}

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

pub fn default_root() -> Result<PathBuf> {
    let current = std::env::current_dir()?;
    let executable = std::env::current_exe()?;
    for start in [current.as_path(), executable.parent().unwrap_or(&current)] {
        for ancestor in start.ancestors() {
            let candidate = ancestor.join("Assets/SI_CFA");
            if candidate.is_dir() {
                return Ok(candidate);
            }
        }
    }
    bail!("Cannot discover Assets/SI_CFA; supply --root")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_maps_exclude_references_toc_and_fenced_examples() {
        let text = "## 1.1. Title\n\nA title  \nBook hierarchy\n\n## 1.4. Outgoing Local Map\n\n- [Child](child.md#part)\n\n```md\n- [Fake](fake.md)\n```\n\n## 1.5. Incoming Local Map\n\n- [Parent][parent]\n\n## 1.6. References\n\n[Not a map](reference.md)\n\n[parent]: parent.md\n\n# 4. Source Facsimiles\n\n**PDF page 159.** Source: [Book](book.pdf#page=159).\n\n![Source PDF page 159](source_pages/p0159.png)\n";
        let document = parse_markdown("book.md".into(), text);
        assert_eq!(document.title, "A title");
        assert_eq!(document.maps.len(), 2);
        assert_eq!(document.maps[0].direction, Direction::Outgoing);
        assert_eq!(document.maps[0].kind, MapKind::Unspecified);
        assert_eq!(document.maps[1].direction, Direction::Incoming);
        assert_eq!(document.maps[1].href, "parent.md");
        assert_eq!(document.images.len(), 1);
        assert_eq!(document.images[0].line, 28);
        assert!(
            document.images[0]
                .preceding_paragraph
                .as_ref()
                .unwrap()
                .contains("page 159")
        );
    }

    #[test]
    fn v308_maps_preserve_four_categories_and_empty_sections() {
        let text = "## 1.4. Outgoing Local Map\n### 1.4.1. Source Map\n[s](source.md)\n### 1.4.2. Content Map\n[c](content.md)\n## 1.5. Incoming Local Map\n### 1.5.1. Source Map\n[p](parent.md)\n### 1.5.2. Content Map\nNone recorded.\n## 1.6. References\n[x](ignore.md)";
        let document = parse_markdown("book.md".into(), text);
        assert_eq!(document.maps.len(), 3);
        assert_eq!(document.maps[0].kind, MapKind::Source);
        assert_eq!(document.maps[1].kind, MapKind::Content);
        assert_eq!(document.maps[2].direction, Direction::Incoming);
        assert_eq!(document.maps[2].kind, MapKind::Source);
    }

    #[test]
    fn bounded_file_list_reports_overflow_and_accepts_exact_limit() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        std::fs::create_dir(root.join("nested"))?;
        std::fs::create_dir(root.join("source_pages"))?;
        for path in [
            "a.md",
            "b.md",
            "c.md",
            "nested/d.md",
            "source_pages/ignored.md",
        ] {
            std::fs::write(root.join(path), "")?;
        }
        std::fs::write(root.join("notes.txt"), "")?;
        let corpus = Corpus::new(root)?;

        assert_eq!(
            corpus.files_limited(2, 32)?,
            super::FileListing::DocumentLimitExceeded
        );

        let super::FileListing::Complete(all) = corpus.files_limited(4, 32)? else {
            panic!("in-budget corpus returns a complete listing");
        };
        assert_eq!(all.len(), 4);

        assert_eq!(
            corpus.files_limited(0, 32)?,
            super::FileListing::DocumentLimitExceeded
        );
        Ok(())
    }

    #[test]
    fn bounded_file_list_rejects_non_markdown_tree_at_entry_budget() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        for index in 0..4 {
            let folder = root.join(format!("folder-{index}"));
            std::fs::create_dir(&folder)?;
            std::fs::write(folder.join("notes.txt"), "")?;
        }
        let corpus = Corpus::new(root)?;

        assert_eq!(
            corpus.files_limited(2, 4)?,
            super::FileListing::TraversalLimitExceeded
        );
        Ok(())
    }

    #[test]
    fn images_keep_markdown_order_and_unicode_labels() {
        let document = parse_markdown(
            "book.md".into(),
            "![Page 2](p2.png)\n\n![\u{9875} 1](p1.png)",
        );
        assert_eq!(document.images[0].href, "p2.png");
        assert_eq!(document.images[1].alt, "\u{9875} 1");
    }

    #[test]
    fn formatted_title_preserves_all_text_without_the_hierarchy_line() {
        let document = parse_markdown(
            "book.md".into(),
            "## 1.1. Title\n\n**Return** and `Growth`  \nBook - Module\n\n## 1.2. Keywords\n\nIgnored",
        );
        assert_eq!(document.title, "Return and Growth");
    }

    #[test]
    fn selectors_accept_hashes_but_reject_ambiguous_filenames() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let hash = "0123456789abcdef0123456789abcdef";
        for folder in ["first", "second"] {
            std::fs::create_dir(directory.path().join(folder))?;
            std::fs::write(directory.path().join(folder).join("same.md"), "")?;
        }
        std::fs::write(directory.path().join(format!("{hash}-note.md")), "")?;
        let corpus = Corpus::new(directory.path())?;
        assert!(corpus.find(hash).is_ok());
        assert!(corpus.find("same.md").is_err());
        assert!(corpus.find("first/same.md").is_ok());
        Ok(())
    }

    #[test]
    fn resolver_decodes_fragments_and_refuses_escape() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path().join("corpus");
        std::fs::create_dir(&root)?;
        std::fs::write(root.join("book.md"), "")?;
        std::fs::write(root.join("a b.md"), "")?;
        std::fs::write(directory.path().join("private.md"), "private")?;
        let corpus = Corpus::new(&root)?;
        let book = corpus.find("book.md")?;
        let target = corpus.resolve(&book, "a%20b.md#section");
        assert_eq!(target.status, TargetStatus::Local);
        assert_eq!(target.fragment.as_deref(), Some("section"));
        assert_eq!(
            corpus.resolve(&book, "../private.md").status,
            TargetStatus::OutsideRoot
        );
        assert_eq!(
            corpus.resolve(&book, "https://example.org/x.png").status,
            TargetStatus::External
        );
        assert_eq!(
            corpus.resolve(&book, "missing.md").status,
            TargetStatus::Missing
        );
        assert_eq!(
            corpus.resolve(&book, "#section").status,
            TargetStatus::Anchor
        );
        assert!(
            corpus
                .find(directory.path().join("private.md").to_str().unwrap())
                .is_err()
        );
        Ok(())
    }
}
