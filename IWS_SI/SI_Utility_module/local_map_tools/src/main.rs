use anyhow::{Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;
use si_local_map::{
    Corpus, Direction, MapEntry, MapKind, Target, TargetStatus, default_root, is_markdown,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    version,
    about = "Read Scientific Infrastructure local maps without modifying documents"
)]
struct Arguments {
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read declared outgoing and incoming maps for a path, filename, or 32-character hash.
    Read { document: String },
    /// Follow declared maps for one to three hops, retaining edge direction and evidence.
    Graph {
        document: String,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
        depth: u8,
        #[arg(long, value_enum, default_value_t = Traversal::Outgoing)]
        direction: Traversal,
        #[arg(long, value_enum, default_value_t = KindFilter::All)]
        kind: KindFilter,
    },
    /// Check all Markdown map targets and summarize the corpus.
    Scan,
}

#[derive(Clone, Copy, ValueEnum)]
enum Traversal {
    Outgoing,
    Incoming,
    Both,
}

#[derive(Clone, Copy, ValueEnum)]
enum KindFilter {
    All,
    Source,
    Content,
    Unspecified,
}

impl KindFilter {
    fn accepts(self, kind: MapKind) -> bool {
        match self {
            Self::All => true,
            Self::Source => kind == MapKind::Source,
            Self::Content => kind == MapKind::Content,
            Self::Unspecified => kind == MapKind::Unspecified,
        }
    }
}

#[derive(Serialize)]
struct ResolvedEntry<'entry> {
    #[serde(flatten)]
    entry: &'entry MapEntry,
    target: Target,
}

#[derive(Serialize)]
struct Node {
    path: String,
    title: String,
    depth: u8,
}

#[derive(Serialize)]
struct Evidence {
    document: String,
    direction: Direction,
    kind: MapKind,
    line: usize,
    href: String,
}

#[derive(Serialize)]
struct Edge {
    source: String,
    target: String,
    evidence: Vec<Evidence>,
}

#[derive(Serialize)]
struct Unresolved {
    document: String,
    entry: MapEntry,
    target: Target,
}

#[derive(Serialize)]
struct Graph {
    root: String,
    max_depth: u8,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    unresolved: Vec<Unresolved>,
}

fn graph(
    corpus: &Corpus,
    start: PathBuf,
    max_depth: u8,
    traversal: Traversal,
    filter: KindFilter,
) -> Result<Graph> {
    let mut queue = VecDeque::from([(start.clone(), 0)]);
    let mut visited = BTreeSet::from([start.clone()]);
    let mut nodes = Vec::new();
    let mut edges: BTreeMap<(String, String), Edge> = BTreeMap::new();
    let mut unresolved = Vec::new();
    while let Some((path, depth)) = queue.pop_front() {
        let document = corpus.read(&path)?;
        nodes.push(Node {
            path: document.path.clone(),
            title: document.title,
            depth,
        });
        if depth == max_depth {
            continue;
        }
        for entry in document.maps {
            let selected = match traversal {
                Traversal::Outgoing => entry.direction == Direction::Outgoing,
                Traversal::Incoming => entry.direction == Direction::Incoming,
                Traversal::Both => true,
            };
            if !selected || !filter.accepts(entry.kind) {
                continue;
            }
            let mut target = corpus.resolve(&path, &entry.href);
            if target.status == TargetStatus::Local
                && target
                    .path
                    .as_ref()
                    .is_some_and(|path| !is_markdown(Path::new(path)))
            {
                target.status = TargetStatus::Unsupported;
                target.detail = Some("Map target is not a Markdown document".into());
            }
            if target.status != TargetStatus::Local {
                unresolved.push(Unresolved {
                    document: document.path.clone(),
                    entry,
                    target,
                });
                continue;
            }
            let target_path = target.path.unwrap();
            let (source, destination) = match entry.direction {
                Direction::Outgoing => (document.path.clone(), target_path.clone()),
                Direction::Incoming => (target_path.clone(), document.path.clone()),
            };
            edges
                .entry((source.clone(), destination.clone()))
                .or_insert_with(|| Edge {
                    source,
                    target: destination,
                    evidence: Vec::new(),
                })
                .evidence
                .push(Evidence {
                    document: document.path.clone(),
                    direction: entry.direction,
                    kind: entry.kind,
                    line: entry.line,
                    href: entry.href,
                });
            let next = corpus.root.join(target_path).canonicalize()?;
            if visited.insert(next.clone()) {
                queue.push_back((next, depth + 1));
            }
        }
    }
    Ok(Graph {
        root: corpus.relative(&start),
        max_depth,
        nodes,
        edges: edges.into_values().collect(),
        unresolved,
    })
}

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let corpus = Corpus::new(match arguments.root {
        Some(root) => root,
        None => default_root()?,
    })?;
    match arguments.command {
        Command::Read { document } => {
            let path = corpus.find(&document)?;
            let document = corpus.read(&path)?;
            let entries: Vec<_> = document
                .maps
                .iter()
                .map(|entry| ResolvedEntry {
                    entry,
                    target: corpus.resolve(&path, &entry.href),
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "document": document.path, "title": document.title, "maps": entries, "image_count": document.images.len()
                }))?
            );
        }
        Command::Graph {
            document,
            depth,
            direction,
            kind,
        } => {
            let result = graph(&corpus, corpus.find(&document)?, depth, direction, kind)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::Scan => {
            let files = corpus.files()?;
            let mut map_entries = 0;
            let mut image_references = 0;
            let mut statuses = BTreeMap::<String, usize>::new();
            let mut kinds = BTreeMap::<String, usize>::new();
            let mut failures = Vec::new();
            for path in &files {
                let document = corpus.read(path)?;
                image_references += document.images.len();
                for entry in document.maps {
                    map_entries += 1;
                    let mut target = corpus.resolve(path, &entry.href);
                    if target.status == TargetStatus::Local
                        && target
                            .path
                            .as_ref()
                            .is_some_and(|path| !is_markdown(Path::new(path)))
                    {
                        target.status = TargetStatus::Unsupported;
                        target.detail = Some("Map target is not Markdown".into());
                    }
                    *statuses
                        .entry(
                            serde_json::to_value(target.status)?
                                .as_str()
                                .unwrap()
                                .to_owned(),
                        )
                        .or_default() += 1;
                    *kinds
                        .entry(
                            serde_json::to_value(entry.kind)?
                                .as_str()
                                .unwrap()
                                .to_owned(),
                        )
                        .or_default() += 1;
                    if matches!(
                        target.status,
                        TargetStatus::Missing
                            | TargetStatus::OutsideRoot
                            | TargetStatus::Unsupported
                    ) {
                        failures.push(Unresolved {
                            document: document.path.clone(),
                            entry,
                            target,
                        });
                    }
                }
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "documents": files.len(), "map_entries": map_entries, "map_kinds": kinds,
                    "target_statuses": statuses, "image_references": image_references, "failures": failures,
                }))?
            );
            if !failures.is_empty() {
                bail!("Map scan found {} invalid local targets", failures.len());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_reverses_incoming_edges_deduplicates_and_stops_cycles() -> Result<()> {
        let directory = tempfile::tempdir()?;
        std::fs::write(
            directory.path().join("a.md"),
            "## 1.4. Outgoing Local Map\n[b](b.md)\n## 1.5. Incoming Local Map\n[c](c.md)",
        )?;
        std::fs::write(
            directory.path().join("b.md"),
            "## 1.5. Incoming Local Map\n[a](a.md)",
        )?;
        std::fs::write(
            directory.path().join("c.md"),
            "## 1.4. Outgoing Local Map\n[a](a.md)",
        )?;
        let corpus = Corpus::new(directory.path())?;
        let result = graph(
            &corpus,
            corpus.find("a.md")?,
            3,
            Traversal::Both,
            KindFilter::All,
        )?;
        assert_eq!(result.nodes.len(), 3);
        assert_eq!(result.edges.len(), 2);
        assert!(
            result
                .edges
                .iter()
                .any(|edge| edge.source == "c.md" && edge.target == "a.md")
        );
        assert!(result.edges.iter().all(|edge| edge.evidence.len() == 2));
        Ok(())
    }

    #[test]
    fn graph_depth_and_kind_filters_are_honored() -> Result<()> {
        let directory = tempfile::tempdir()?;
        std::fs::write(
            directory.path().join("a.md"),
            "## 1.4. Outgoing Local Map\n### 1.4.1. Source Map\n[b](b.md)\n### 1.4.2. Content Map\n[c](c.md)",
        )?;
        std::fs::write(
            directory.path().join("b.md"),
            "## 1.4. Outgoing Local Map\n[c](c.md)",
        )?;
        std::fs::write(directory.path().join("c.md"), "")?;
        let corpus = Corpus::new(directory.path())?;
        let result = graph(
            &corpus,
            corpus.find("a.md")?,
            1,
            Traversal::Outgoing,
            KindFilter::Source,
        )?;
        assert_eq!(result.nodes.len(), 2);
        assert_eq!(result.edges.len(), 1);
        assert!(!result.nodes.iter().any(|node| node.path == "c.md"));
        Ok(())
    }
}
