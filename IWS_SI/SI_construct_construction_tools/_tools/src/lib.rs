use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use async_trait::async_trait;
use iws_agent_tools::{ReplayPolicy, ToolDescriptor, ToolFault, ToolProvider};
use iws_si::{
    document::{self, TEXT_SECTIONS, checksum},
    storage,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use si_local_map::{Direction, MapKind, parse_markdown};
use walkdir::WalkDir;

pub const VERIFY_TOOL_ID: &str = "si_construct.verify";
const MAX_TOOL_RESULT_BYTES: usize = 256 * 1024;

pub struct SiConstructTools {
    workspace_root: PathBuf,
    descriptors: Vec<ToolDescriptor>,
}

impl SiConstructTools {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self {
            workspace_root,
            descriptors: vec![ToolDescriptor {
                tool_id: VERIFY_TOOL_ID.to_owned(),
                version: "1".to_owned(),
                description: "Verify the existing SI Construct corpus manifests and copied assets without modifying them.".to_owned(),
                request_schema: serde_json::json!({
                    "type":"object",
                    "properties":{},
                    "additionalProperties":false
                }),
                result_schema: serde_json::json!({"type":"object","required":["format","protocol","verified_corpus_count","corpora","failed_corpora"]}),
                authority_scope: "si_construct:verify".to_owned(),
                replay_policy: ReplayPolicy::Idempotent,
            }],
        }
    }
}

#[async_trait]
impl ToolProvider for SiConstructTools {
    fn descriptors(&self) -> &[ToolDescriptor] {
        &self.descriptors
    }

    async fn invoke(
        &self,
        tool_id: &str,
        request: serde_json::Value,
    ) -> std::result::Result<serde_json::Value, ToolFault> {
        if tool_id != VERIFY_TOOL_ID {
            return Err(ToolFault::NotFound);
        }
        let encoded = serde_json::to_vec(&request).map_err(|_| ToolFault::InvalidRequest)?;
        if encoded.len() > 4096 {
            return Err(ToolFault::LimitExceeded);
        }
        if !request.as_object().is_some_and(serde_json::Map::is_empty) {
            return Err(ToolFault::InvalidRequest);
        }

        let workspace_root = self.workspace_root.clone();
        let report = tokio::task::spawn_blocking(move || verify_corpora(Some(&workspace_root), true))
            .await
            .map_err(|_| ToolFault::ExecutionFailed)?
            .map_err(|_| ToolFault::ReadFailed)?;
        let result = serde_json::to_value(report).map_err(|_| ToolFault::InvalidResult)?;
        if serde_json::to_vec(&result)
            .map_err(|_| ToolFault::InvalidResult)?
            .len()
            > MAX_TOOL_RESULT_BYTES
        {
            return Err(ToolFault::LimitExceeded);
        }
        Ok(result)
    }
}

const PLAN_FORMAT: &str = "iws.si_construct.source_plan";
const MANIFEST_FORMAT: &str = "iws.si_construct_manifest";
const PROTOCOL_VERSION: &str = "SL_V3.0.9";
const EXPECTED_PROJECTS: usize = 6;

#[derive(Debug, Deserialize)]
struct SourcePlan {
    format: String,
    version: String,
    projects: Vec<ProjectPlan>,
}

#[derive(Debug, Clone, Deserialize)]
struct ProjectPlan {
    source_folder: String,
    corpus_folder: String,
    assets_folder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionManifest {
    pub format: String,
    pub version: String,
    pub protocol: String,
    pub generated_at_utc: String,
    pub source_root: String,
    pub repeated_source_entries: usize,
    pub corpora: Vec<CorpusManifest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorpusManifest {
    pub entry_number: usize,
    pub source_folder: String,
    pub source_directory: String,
    pub project_title: String,
    pub project_slug: String,
    pub project_updated: Option<String>,
    pub corpus_folder: String,
    pub assets_folder: String,
    pub database_path: String,
    pub assets_path: String,
    pub project_node_count: Option<usize>,
    pub project_edge_count: Option<usize>,
    #[serde(default)]
    pub si_document_count: usize,
    pub graph_node_count: usize,
    pub graph_edge_count: usize,
    pub markdown_note_count: usize,
    pub graph_only_node_count: usize,
    pub note_only_node_count: usize,
    pub source_note_link_count: usize,
    pub merged_edge_count: usize,
    pub resolved_edge_count: usize,
    pub unresolved_edge_count: usize,
    pub copied_file_count: usize,
    pub copied_bytes: u64,
    pub database_bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct VerificationReport {
    pub format: String,
    pub protocol: String,
    pub verified_corpus_count: usize,
    pub corpora: Vec<CorpusVerification>,
    pub failed_corpora: Vec<CorpusVerificationFailure>,
}

#[derive(Debug, Serialize)]
pub struct CorpusVerificationFailure {
    pub corpus_folder: String,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct CorpusVerification {
    pub corpus_folder: String,
    pub document_count: usize,
    pub source_file_count: usize,
    pub source_bytes: u64,
    pub resolved_edge_count: usize,
}

#[derive(Debug, Clone)]
struct SourceNode {
    id: String,
    title: String,
    category: String,
    description: String,
    source_date: String,
    version: String,
    tags: Vec<String>,
    note_markdown: Option<String>,
    note_path: Option<String>,
    graph_record: Option<Value>,
    source_sha256: String,
}

#[derive(Debug, Clone)]
struct GraphEdge {
    source_id: String,
    target_id: String,
    relation: String,
    edge_id: String,
    weight: Option<f64>,
    origin: String,
}

#[derive(Debug)]
struct NoteEdge {
    source_id: String,
    target_id: String,
    relation: String,
    source_path: String,
    line: usize,
}

#[derive(Debug)]
struct LoadedProject {
    source_folder: String,
    project_title: String,
    project_slug: String,
    project_updated: Option<String>,
    project_node_count: Option<usize>,
    project_edge_count: Option<usize>,
    graph_node_count: usize,
    graph_edge_count: usize,
    markdown_note_count: usize,
    graph_only_node_count: usize,
    note_only_node_count: usize,
    source_note_link_count: usize,
    nodes: BTreeMap<String, SourceNode>,
    edges: Vec<GraphEdge>,
}

struct BuildContext<'a> {
    output_root: &'a Path,
    assets_root: &'a Path,
    generated_at_utc: &'a str,
    resume: bool,
}

#[derive(Debug)]
struct FileInventory {
    relative_path: String,
    sha256: String,
    size: u64,
    kind: &'static str,
}

#[derive(Debug, Default)]
struct Frontmatter {
    fields: HashMap<String, String>,
    tags: Vec<String>,
}

pub fn default_workspace_root() -> Result<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .map(Path::to_path_buf)
        .context("Could not locate the workspace root from the SI construct crate")
}

pub fn build_all(
    database_root: &Path,
    workspace_root: Option<&Path>,
    resume: bool,
) -> Result<ConversionManifest> {
    let workspace_root = canonical_existing(workspace_root.unwrap_or(&default_workspace_root()?))?;
    let source_root = canonical_existing(database_root)?;
    let si_root = workspace_root.join("IWS_SI");
    let output_root = si_root.join("SI_construct");
    let assets_root = si_root.join("Assets");
    let tools_root = si_root.join("SI_construct_construction_tools");
    let aggregate_manifest_path = tools_root.join("conversion_manifest.json");
    let plan_path = tools_root.join("_methodologies").join("source_plan.json");
    let plan: SourcePlan = read_json(&plan_path)?;
    validate_plan(&plan)?;

    ensure!(
        !aggregate_manifest_path.exists(),
        "Refusing to overwrite existing manifest: {}",
        aggregate_manifest_path.display()
    );

    let mut prepared = Vec::with_capacity(plan.projects.len());
    let mut completed = HashMap::<String, CorpusManifest>::new();
    let mut corpus_names = HashSet::new();
    let mut asset_names = HashSet::new();
    for (index, project) in plan.projects.iter().enumerate() {
        validate_component(&project.source_folder, false)?;
        validate_component(&project.corpus_folder, true)?;
        validate_component(&project.assets_folder, true)?;
        ensure!(
            corpus_names.insert(project.corpus_folder.clone()),
            "Duplicate corpus folder in source plan: {}",
            project.corpus_folder
        );
        ensure!(
            asset_names.insert(project.assets_folder.clone()),
            "Duplicate Assets folder in source plan: {}",
            project.assets_folder
        );

        let source_directory = canonical_existing(&source_root.join(&project.source_folder))
            .with_context(|| format!("Missing source project {}", project.source_folder))?;
        ensure!(
            source_directory.starts_with(&source_root),
            "Source path escapes the database root: {}",
            source_directory.display()
        );
        for required in [
            "project.json",
            "categories.json",
            "graph_data/knowledge_graph.json",
            "nodes",
        ] {
            ensure!(
                source_directory.join(required).exists(),
                "Required source input is missing: {}",
                source_directory.join(required).display()
            );
        }

        let corpus_destination = output_root.join(&project.corpus_folder);
        let assets_destination = assets_root.join(&project.assets_folder);
        let database_path = corpus_destination.join("corpus.sqlite");
        let per_corpus_manifest_path = corpus_destination.join("conversion_manifest.json");
        if resume && (database_path.exists() || per_corpus_manifest_path.exists()) {
            ensure_real_directory(&corpus_destination)?;
            ensure_real_directory(&assets_destination)?;
            ensure!(
                database_path.is_file() && per_corpus_manifest_path.is_file(),
                "Incomplete prior corpus for {}; refusing to replace it",
                project.corpus_folder
            );
            let single: ConversionManifest = read_json(&per_corpus_manifest_path)?;
            ensure!(
                single.format == MANIFEST_FORMAT
                    && single.protocol == PROTOCOL_VERSION
                    && single.corpora.len() == 1,
                "Invalid per-corpus manifest for {}",
                project.corpus_folder
            );
            let mut manifest = single
                .corpora
                .into_iter()
                .next()
                .context("Per-corpus manifest unexpectedly has no corpus entry")?;
            ensure!(
                manifest.source_folder == project.source_folder
                    && manifest.corpus_folder == project.corpus_folder
                    && manifest.assets_folder == project.assets_folder
                    && manifest.source_directory == path_to_slash(&source_directory),
                "Prior output does not match the current source plan for {}",
                project.corpus_folder
            );
            if manifest.si_document_count == 0 {
                manifest.si_document_count =
                    manifest.graph_node_count + manifest.note_only_node_count;
            }
            verify_one(&workspace_root, &manifest)
                .with_context(|| format!("Verify existing output {}", project.corpus_folder))?;
            completed.insert(project.corpus_folder.clone(), manifest);
        } else if resume {
            if corpus_destination.exists() {
                ensure_real_directory(&corpus_destination)?;
                ensure!(
                    directory_is_empty(&corpus_destination)?,
                    "Refusing to resume nonempty corpus folder without a database manifest: {}",
                    corpus_destination.display()
                );
            }
            if assets_destination.exists() {
                ensure_real_directory(&assets_destination)?;
            }
        } else {
            ensure!(
                !corpus_destination.exists() && !assets_destination.exists(),
                "Refusing to overwrite an existing or partial output for {}",
                project.corpus_folder
            );
        }
        prepared.push((index + 1, project.clone(), source_directory));
    }

    let mut loaded = HashMap::<String, LoadedProject>::new();
    for (_, project, source_directory) in &prepared {
        if !loaded.contains_key(&project.source_folder) {
            loaded.insert(
                project.source_folder.clone(),
                load_project(&project.source_folder, source_directory)?,
            );
        }
    }

    fs::create_dir_all(&output_root)
        .with_context(|| format!("Create {}", output_root.display()))?;
    fs::create_dir_all(&assets_root)
        .with_context(|| format!("Create {}", assets_root.display()))?;

    let generated_at_utc = utc_timestamp();
    let build_context = BuildContext {
        output_root: &output_root,
        assets_root: &assets_root,
        generated_at_utc: &generated_at_utc,
        resume,
    };
    let mut corpora = Vec::with_capacity(prepared.len());
    for (entry_number, project, source_directory) in prepared {
        if let Some(existing) = completed.get(&project.corpus_folder) {
            corpora.push(existing.clone());
            continue;
        }
        let source = loaded
            .get(&project.source_folder)
            .context("Preflight source was not loaded")?;
        let manifest = build_one(
            entry_number,
            &project,
            source,
            &source_directory,
            &build_context,
        )
        .with_context(|| {
            format!(
                "Convert source entry {entry_number}: {}",
                project.source_folder
            )
        })?;
        corpora.push(manifest);
    }

    let repeated_source_entries = plan.projects.len()
        - plan
            .projects
            .iter()
            .map(|project| project.source_folder.as_str())
            .collect::<HashSet<_>>()
            .len();
    let manifest = ConversionManifest {
        format: MANIFEST_FORMAT.into(),
        version: "1".into(),
        protocol: PROTOCOL_VERSION.into(),
        generated_at_utc,
        source_root: path_to_slash(&source_root),
        repeated_source_entries,
        corpora,
    };
    write_json_new(&aggregate_manifest_path, &manifest)?;
    Ok(manifest)
}

pub fn verify_all(workspace_root: Option<&Path>) -> Result<VerificationReport> {
    verify_corpora(workspace_root, false)
}

fn verify_corpora(workspace_root: Option<&Path>, collect_failures: bool) -> Result<VerificationReport> {
    let workspace_root = canonical_existing(workspace_root.unwrap_or(&default_workspace_root()?))?;
    let manifest_path = workspace_root
        .join("IWS_SI")
        .join("SI_construct_construction_tools")
        .join("conversion_manifest.json");
    let manifest: ConversionManifest = read_json(&manifest_path)?;
    ensure!(
        manifest.format == MANIFEST_FORMAT,
        "Unsupported conversion manifest format: {}",
        manifest.format
    );
    ensure!(
        manifest.protocol == PROTOCOL_VERSION,
        "Unsupported SI protocol in manifest: {}",
        manifest.protocol
    );
    ensure!(
        manifest.corpora.len() == EXPECTED_PROJECTS,
        "Expected {EXPECTED_PROJECTS} corpus entries, found {}",
        manifest.corpora.len()
    );

    let mut corpora = Vec::with_capacity(manifest.corpora.len());
    let mut failed_corpora = Vec::new();
    let root_label = workspace_root.to_string_lossy();
    for corpus in &manifest.corpora {
        match verify_one(&workspace_root, corpus) {
            Ok(report) => corpora.push(report),
            Err(error) if collect_failures => failed_corpora.push(CorpusVerificationFailure {
                corpus_folder: corpus.corpus_folder.clone(),
                error: error.to_string().replace(root_label.as_ref(), "<workspace>"),
            }),
            Err(error) => return Err(error),
        }
    }
    Ok(VerificationReport {
        format: MANIFEST_FORMAT.into(),
        protocol: PROTOCOL_VERSION.into(),
        verified_corpus_count: corpora.len(),
        corpora,
        failed_corpora,
    })
}

fn validate_plan(plan: &SourcePlan) -> Result<()> {
    ensure!(
        plan.format == PLAN_FORMAT,
        "Unsupported source plan format: {}",
        plan.format
    );
    ensure!(plan.version == "1", "Unsupported source plan version");
    ensure!(
        plan.projects.len() == EXPECTED_PROJECTS,
        "Expected {EXPECTED_PROJECTS} source-plan entries, found {}",
        plan.projects.len()
    );
    Ok(())
}

fn validate_component(value: &str, require_underscore: bool) -> Result<()> {
    ensure!(!value.is_empty(), "Empty source-plan path component");
    ensure!(
        value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-')),
        "Unsafe source-plan path component: {value}"
    );
    ensure!(
        !require_underscore || value.starts_with('_'),
        "Output folder must start with an underscore: {value}"
    );
    Ok(())
}

fn ensure_real_directory(path: &Path) -> Result<()> {
    let metadata =
        fs::symlink_metadata(path).with_context(|| format!("Inspect {}", path.display()))?;
    ensure!(
        metadata.is_dir() && !metadata.file_type().is_symlink(),
        "Expected a real directory, not a file or symlink: {}",
        path.display()
    );
    Ok(())
}

fn directory_is_empty(path: &Path) -> Result<bool> {
    let mut entries = fs::read_dir(path).with_context(|| format!("Read {}", path.display()))?;
    match entries.next() {
        None => Ok(true),
        Some(entry) => {
            entry.with_context(|| format!("Read directory entry in {}", path.display()))?;
            Ok(false)
        }
    }
}

fn load_project(source_folder: &str, source_directory: &Path) -> Result<LoadedProject> {
    let project_json: Value = read_json(&source_directory.join("project.json"))?;
    let graph_path = source_directory
        .join("graph_data")
        .join("knowledge_graph.json");
    let graph_bytes = fs::read(&graph_path)
        .with_context(|| format!("Read graph export {}", graph_path.display()))?;
    let graph_json: Value = serde_json::from_slice(&graph_bytes)
        .with_context(|| format!("Parse graph export {}", graph_path.display()))?;
    let graph_nodes = graph_json
        .get("nodes")
        .and_then(Value::as_array)
        .context("Graph export has no `nodes` array")?;
    let graph_edges = graph_json
        .get("edges")
        .and_then(Value::as_array)
        .context("Graph export has no `edges` array")?;

    let project_title =
        string_field(&project_json, "name").unwrap_or_else(|| source_folder.to_owned());
    let project_slug =
        string_field(&project_json, "slug").unwrap_or_else(|| source_folder.to_owned());
    let project_updated =
        string_field(&project_json, "updated").or_else(|| string_field(&project_json, "created"));
    let project_node_count = usize_field(&project_json, "nodes");
    let project_edge_count = usize_field(&project_json, "edges");

    let mut nodes = BTreeMap::new();
    for (index, raw) in graph_nodes.iter().enumerate() {
        let id = string_field(raw, "node_id")
            .with_context(|| format!("Graph node {index} has no string `node_id`"))?;
        ensure!(!id.is_empty(), "Graph node {index} has an empty `node_id`");
        let title = string_field(raw, "entryname")
            .or_else(|| string_field(raw, "title"))
            .or_else(|| string_field(raw, "name"))
            .unwrap_or_else(|| id.clone());
        let category = string_field(raw, "category").unwrap_or_default();
        let description = string_field(raw, "description").unwrap_or_default();
        let source_date = raw
            .get("timestamps")
            .and_then(|value| string_field(value, "created"))
            .or_else(|| project_updated.clone())
            .unwrap_or_else(|| "Not recorded".into());
        let version = string_field(raw, "version").unwrap_or_default();
        let raw_node = serde_json::to_vec(raw)?;
        let source_sha256 = checksum(&raw_node);
        let node = SourceNode {
            id: id.clone(),
            title,
            category,
            description,
            source_date,
            version,
            tags: Vec::new(),
            note_markdown: None,
            note_path: None,
            graph_record: Some(raw.clone()),
            source_sha256,
        };
        ensure!(
            nodes.insert(id.clone(), node).is_none(),
            "Duplicate Graph JSON node ID: {id}"
        );
    }

    let nodes_directory = source_directory.join("nodes");
    let supplement_directory = source_directory.join("supplement");
    let mut note_roots = vec![nodes_directory.clone()];
    if supplement_directory.is_dir() {
        for entry in WalkDir::new(&supplement_directory).follow_links(false) {
            let entry =
                entry.with_context(|| format!("Walk {}", supplement_directory.display()))?;
            if entry.file_type().is_symlink() {
                bail!(
                    "Symlink is not inspected in the source supplement: {}",
                    entry.path().display()
                );
            }
            if entry.file_type().is_dir()
                && entry.file_name().to_string_lossy() == "supplement_nodes"
            {
                note_roots.push(entry.into_path());
            }
        }
    }

    let mut markdown_files = Vec::new();
    for note_root in note_roots {
        for entry in WalkDir::new(&note_root).follow_links(false) {
            let entry = entry.with_context(|| format!("Walk {}", note_root.display()))?;
            if entry.file_type().is_symlink() {
                bail!(
                    "Symlink is not copied from the source node tree: {}",
                    entry.path().display()
                );
            }
            if entry.file_type().is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            {
                markdown_files.push(entry.into_path());
            }
        }
    }
    markdown_files.sort();
    markdown_files.dedup();

    let mut note_edges = Vec::new();
    for path in &markdown_files {
        let markdown = fs::read_to_string(path)
            .with_context(|| format!("Read UTF-8 GraphRAG note {}", path.display()))?;
        let frontmatter = parse_frontmatter(&markdown);
        let id = frontmatter
            .fields
            .get("node_id")
            .cloned()
            .or_else(|| {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(str::to_owned)
            })
            .context("Could not derive a node ID from a source note")?;
        ensure!(
            !id.is_empty(),
            "Source note has an empty node ID: {}",
            path.display()
        );
        let relative_path = path_to_slash(
            path.strip_prefix(source_directory)
                .with_context(|| format!("Node path escapes source: {}", path.display()))?,
        );
        let mut parsed_links = parse_note_links(&id, &relative_path, &markdown)?;
        note_edges.append(&mut parsed_links);
        let note_title = frontmatter
            .fields
            .get("entryname")
            .cloned()
            .or_else(|| title_from_note(&markdown))
            .unwrap_or_else(|| id.clone());
        let note_category = frontmatter
            .fields
            .get("category")
            .cloned()
            .unwrap_or_default();
        let note_description = extract_note_description(&markdown);
        let note_date = frontmatter
            .fields
            .get("created")
            .cloned()
            .or_else(|| frontmatter.fields.get("updated").cloned());
        let note_version = frontmatter
            .fields
            .get("version")
            .cloned()
            .unwrap_or_default();
        let source_sha256 = checksum(markdown.as_bytes());
        let node = nodes.entry(id.clone()).or_insert_with(|| SourceNode {
            id: id.clone(),
            title: note_title.clone(),
            category: note_category.clone(),
            description: note_description.clone(),
            source_date: note_date
                .clone()
                .or_else(|| project_updated.clone())
                .unwrap_or_else(|| "Not recorded".into()),
            version: note_version.clone(),
            tags: frontmatter.tags.clone(),
            note_markdown: None,
            note_path: None,
            graph_record: None,
            source_sha256: source_sha256.clone(),
        });
        ensure!(
            node.note_markdown.is_none(),
            "Duplicate Markdown node ID `{id}` in {}",
            source_folder
        );
        if !note_title.is_empty() {
            node.title = note_title;
        }
        if !note_category.is_empty() {
            node.category = note_category;
        }
        if node.description.trim().is_empty() {
            node.description = note_description;
        }
        if let Some(note_date) = note_date {
            node.source_date = note_date;
        }
        if !note_version.is_empty() {
            node.version = note_version;
        }
        node.tags = frontmatter.tags;
        node.note_markdown = Some(markdown);
        node.note_path = Some(relative_path);
        node.source_sha256 = source_sha256;
    }

    let mut edges = parse_graph_edges(graph_edges)?;
    let graph_edge_count = edges.len();
    let source_note_link_count = note_edges.len();
    let mut remaining = HashMap::<(String, String, String), usize>::new();
    for edge in &edges {
        *remaining
            .entry((
                edge.source_id.clone(),
                edge.target_id.clone(),
                edge.relation.clone(),
            ))
            .or_default() += 1;
    }
    for (index, edge) in note_edges.into_iter().enumerate() {
        let key = (
            edge.source_id.clone(),
            edge.target_id.clone(),
            edge.relation.clone(),
        );
        if let Some(count) = remaining.get_mut(&key)
            && *count > 0
        {
            *count -= 1;
            continue;
        }
        edges.push(GraphEdge {
            source_id: edge.source_id.clone(),
            target_id: edge.target_id,
            relation: edge.relation,
            edge_id: format!(
                "note-{}-{}-{index}",
                safe_token(&edge.source_id, 24),
                edge.line
            ),
            weight: None,
            origin: format!("source note {}", edge.source_path),
        });
    }
    edges.sort_by(|left, right| {
        (
            &left.source_id,
            &left.target_id,
            &left.relation,
            &left.edge_id,
        )
            .cmp(&(
                &right.source_id,
                &right.target_id,
                &right.relation,
                &right.edge_id,
            ))
    });

    let graph_only_node_count = nodes
        .values()
        .filter(|node| node.graph_record.is_some() && node.note_markdown.is_none())
        .count();
    let note_only_node_count = nodes
        .values()
        .filter(|node| node.graph_record.is_none())
        .count();
    let graph_node_count = graph_nodes.len();
    let markdown_note_count = markdown_files.len();
    let project_slug = safe_token(&project_slug, 40);
    ensure!(
        !project_slug.is_empty(),
        "Project slug is empty after normalization"
    );

    Ok(LoadedProject {
        source_folder: source_folder.to_owned(),
        project_title,
        project_slug,
        project_updated,
        project_node_count,
        project_edge_count,
        graph_node_count,
        graph_edge_count,
        markdown_note_count,
        graph_only_node_count,
        note_only_node_count,
        source_note_link_count,
        nodes,
        edges,
    })
}

fn parse_graph_edges(values: &[Value]) -> Result<Vec<GraphEdge>> {
    let mut edges = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        let source_id = string_field(value, "source")
            .with_context(|| format!("Graph edge {index} has no string `source`"))?;
        let target_id = string_field(value, "target")
            .with_context(|| format!("Graph edge {index} has no string `target`"))?;
        let relation = string_field(value, "relation")
            .with_context(|| format!("Graph edge {index} has no string `relation`"))?;
        ensure!(
            !source_id.is_empty() && !target_id.is_empty() && !relation.is_empty(),
            "Graph edge {index} has an empty endpoint or relation"
        );
        edges.push(GraphEdge {
            source_id,
            target_id,
            relation,
            edge_id: string_field(value, "edge_id")
                .unwrap_or_else(|| format!("graph-edge-{index:08}")),
            weight: value.get("weight").and_then(Value::as_f64),
            origin: "graph export".into(),
        });
    }
    Ok(edges)
}

fn parse_note_links(source_id: &str, source_path: &str, markdown: &str) -> Result<Vec<NoteEdge>> {
    let mut edges = Vec::new();
    let mut in_links = false;
    let mut in_code_fence = false;
    for (index, line) in markdown.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if in_code_fence {
            continue;
        }
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim();
            if heading.eq_ignore_ascii_case("Links") {
                in_links = true;
            } else if in_links {
                in_links = false;
            }
            continue;
        }
        if !in_links || !trimmed.contains("[[") {
            continue;
        }
        let (relation, target_id) = parse_note_link_line(trimmed)
            .with_context(|| format!("Unsupported wikilink in {source_path}:{}", index + 1))?;
        edges.push(NoteEdge {
            source_id: source_id.to_owned(),
            target_id,
            relation,
            source_path: source_path.to_owned(),
            line: index + 1,
        });
    }
    Ok(edges)
}

fn parse_note_link_line(line: &str) -> Option<(String, String)> {
    let body = line.trim_start_matches(['-', '*', '+']).trim();
    let (left, right) = body.split_once('→').or_else(|| body.split_once("->"))?;
    let relation = left
        .trim()
        .trim_matches('`')
        .trim_matches('*')
        .trim()
        .to_owned();
    if relation.is_empty() {
        return None;
    }
    let link = right.split_once("[[")?.1.split_once("]]")?.0;
    let target_id = link.split('|').next()?.trim().to_owned();
    (!target_id.is_empty()).then_some((relation, target_id))
}

fn parse_frontmatter(markdown: &str) -> Frontmatter {
    let mut result = Frontmatter::default();
    let mut lines = markdown.lines();
    let first = lines
        .next()
        .unwrap_or_default()
        .trim_start_matches('\u{feff}')
        .trim();
    if first != "---" {
        return result;
    }
    let mut current_key = String::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if current_key == "tags"
            && let Some(tag) = trimmed.strip_prefix("- ")
        {
            result.tags.push(unquote(tag));
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            current_key = key.trim().to_owned();
            let value = unquote(value);
            if !value.is_empty() {
                result.fields.insert(current_key.clone(), value);
            }
        }
    }
    result
}

fn unquote(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_owned()
}

fn title_from_note(markdown: &str) -> Option<String> {
    let mut in_frontmatter = false;
    let mut passed_frontmatter = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if !passed_frontmatter && trimmed.trim_start_matches('\u{feff}') == "---" {
            in_frontmatter = !in_frontmatter;
            if !in_frontmatter {
                passed_frontmatter = true;
            }
            continue;
        }
        if in_frontmatter {
            continue;
        }
        if let Some(title) = trimmed.strip_prefix("# ") {
            return Some(title.trim().to_owned());
        }
    }
    None
}

fn extract_note_description(markdown: &str) -> String {
    let mut passed_frontmatter = false;
    let mut in_frontmatter = false;
    let mut saw_title = false;
    let mut lines = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if !passed_frontmatter && trimmed.trim_start_matches('\u{feff}') == "---" {
            in_frontmatter = !in_frontmatter;
            if !in_frontmatter {
                passed_frontmatter = true;
            }
            continue;
        }
        if in_frontmatter {
            continue;
        }
        if !saw_title && trimmed.starts_with("# ") {
            saw_title = true;
            continue;
        }
        if !saw_title {
            continue;
        }
        if trimmed.is_empty() {
            if !lines.is_empty() {
                break;
            }
            continue;
        }
        if trimmed.starts_with('#') {
            break;
        }
        lines.push(trimmed);
    }
    collapse_whitespace(&lines.join(" "))
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn usize_field(value: &Value, key: &str) -> Option<usize> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|number| usize::try_from(number).ok())
}

fn build_one(
    entry_number: usize,
    plan: &ProjectPlan,
    source: &LoadedProject,
    source_directory: &Path,
    context: &BuildContext<'_>,
) -> Result<CorpusManifest> {
    let corpus_directory = context.output_root.join(&plan.corpus_folder);
    let assets_directory = context.assets_root.join(&plan.assets_folder);
    if corpus_directory.exists() {
        ensure!(
            context.resume,
            "Refusing to reuse {}",
            corpus_directory.display()
        );
        ensure_real_directory(&corpus_directory)?;
        ensure!(
            directory_is_empty(&corpus_directory)?,
            "Refusing to reuse a nonempty corpus folder: {}",
            corpus_directory.display()
        );
    } else {
        fs::create_dir(&corpus_directory)
            .with_context(|| format!("Create {}", corpus_directory.display()))?;
    }
    if assets_directory.exists() {
        ensure!(
            context.resume,
            "Refusing to reuse {}",
            assets_directory.display()
        );
        ensure_real_directory(&assets_directory)?;
    } else {
        fs::create_dir(&assets_directory)
            .with_context(|| format!("Create {}", assets_directory.display()))?;
    }

    let inventory = copy_source_snapshot(source_directory, &assets_directory, context.resume)?;
    let node_ids: HashSet<String> = source.nodes.keys().cloned().collect();
    let resolved_edge_count = source
        .edges
        .iter()
        .filter(|edge| node_ids.contains(&edge.source_id) && node_ids.contains(&edge.target_id))
        .count();
    let unresolved_edge_count = source.edges.len() - resolved_edge_count;
    let database_relative = format!("IWS_SI/SI_construct/{}/corpus.sqlite", plan.corpus_folder);
    let assets_relative = format!("IWS_SI/Assets/{}", plan.assets_folder);
    let mut corpus_manifest = CorpusManifest {
        entry_number,
        source_folder: source.source_folder.clone(),
        source_directory: path_to_slash(source_directory),
        project_title: source.project_title.clone(),
        project_slug: source.project_slug.clone(),
        project_updated: source.project_updated.clone(),
        corpus_folder: plan.corpus_folder.clone(),
        assets_folder: plan.assets_folder.clone(),
        database_path: database_relative,
        assets_path: assets_relative,
        project_node_count: source.project_node_count,
        project_edge_count: source.project_edge_count,
        si_document_count: source.nodes.len(),
        graph_node_count: source.graph_node_count,
        graph_edge_count: source.graph_edge_count,
        markdown_note_count: source.markdown_note_count,
        graph_only_node_count: source.graph_only_node_count,
        note_only_node_count: source.note_only_node_count,
        source_note_link_count: source.source_note_link_count,
        merged_edge_count: source.edges.len(),
        resolved_edge_count,
        unresolved_edge_count,
        copied_file_count: inventory.len(),
        copied_bytes: inventory.iter().map(|file| file.size).sum(),
        database_bytes: 0,
    };

    let database_path = corpus_directory.join("corpus.sqlite");
    create_corpus_database(
        &database_path,
        &corpus_manifest,
        source,
        &inventory,
        context.generated_at_utc,
    )?;
    corpus_manifest.database_bytes = fs::metadata(&database_path)
        .with_context(|| format!("Stat {}", database_path.display()))?
        .len();
    let single_manifest = ConversionManifest {
        format: MANIFEST_FORMAT.into(),
        version: "1".into(),
        protocol: PROTOCOL_VERSION.into(),
        generated_at_utc: context.generated_at_utc.to_owned(),
        source_root: path_to_slash(source_directory.parent().unwrap_or(source_directory)),
        repeated_source_entries: 0,
        corpora: vec![corpus_manifest.clone()],
    };
    write_json_new(
        &corpus_directory.join("conversion_manifest.json"),
        &single_manifest,
    )?;
    Ok(corpus_manifest)
}

fn copy_source_snapshot(
    source_root: &Path,
    assets_root: &Path,
    resume: bool,
) -> Result<Vec<FileInventory>> {
    let candidates = [
        "nodes",
        "graph_data/knowledge_graph.json",
        "assets",
        "data",
        "supplement",
        "project.json",
        "categories.json",
        "arxiv_meta.json",
        "README.md",
        "README-corpus.md",
        "ANALYSIS.md",
    ];
    let mut copied = Vec::new();
    let mut copied_paths = HashSet::new();
    for candidate in candidates {
        let source = source_root.join(candidate);
        if !source.exists() {
            continue;
        }
        let metadata = fs::symlink_metadata(&source)
            .with_context(|| format!("Inspect source input {}", source.display()))?;
        if metadata.file_type().is_symlink() {
            bail!("Symlink is not copied: {}", source.display());
        }
        if metadata.is_file() {
            copy_one_file(
                source_root,
                &source,
                assets_root,
                &mut copied,
                &mut copied_paths,
                resume,
            )?;
            continue;
        }
        if !metadata.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&source).follow_links(false) {
            let entry = entry.with_context(|| format!("Walk source input {}", source.display()))?;
            if entry.file_type().is_symlink() {
                bail!("Symlink is not copied: {}", entry.path().display());
            }
            if entry.file_type().is_file() {
                copy_one_file(
                    source_root,
                    entry.path(),
                    assets_root,
                    &mut copied,
                    &mut copied_paths,
                    resume,
                )?;
            }
        }
    }
    copied.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    ensure!(!copied.is_empty(), "No source files were copied");
    for entry in WalkDir::new(assets_root).follow_links(false) {
        let entry =
            entry.with_context(|| format!("Walk existing Assets {}", assets_root.display()))?;
        ensure!(
            !entry.file_type().is_symlink(),
            "Symlink found in Assets: {}",
            entry.path().display()
        );
        if entry.file_type().is_file() {
            let relative = path_to_slash(
                entry
                    .path()
                    .strip_prefix(assets_root)
                    .context("Copied asset escaped its root")?,
            );
            ensure!(
                copied_paths.contains(&relative),
                "Untracked file exists in Assets and will not be overwritten: {relative}"
            );
        }
    }
    Ok(copied)
}

fn copy_one_file(
    source_root: &Path,
    source_path: &Path,
    assets_root: &Path,
    copied: &mut Vec<FileInventory>,
    copied_paths: &mut HashSet<String>,
    resume: bool,
) -> Result<()> {
    let relative_path = path_to_slash(
        source_path
            .strip_prefix(source_root)
            .with_context(|| format!("Source path escapes root: {}", source_path.display()))?,
    );
    ensure!(
        copied_paths.insert(relative_path.clone()),
        "Source snapshot selected the same path twice: {relative_path}"
    );
    let target_path = assets_root.join(Path::new(&relative_path));
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let source_size = fs::metadata(source_path)
        .with_context(|| format!("Stat source file {}", source_path.display()))?
        .len();
    let source_sha256 = sha256_file(source_path)?;
    if target_path.exists() {
        ensure!(
            resume,
            "Refusing to overwrite existing asset: {}",
            target_path.display()
        );
        let metadata = fs::symlink_metadata(&target_path)
            .with_context(|| format!("Inspect existing asset {}", target_path.display()))?;
        ensure!(
            metadata.is_file() && !metadata.file_type().is_symlink(),
            "Existing asset is not a regular file: {}",
            target_path.display()
        );
        let target_size = metadata.len();
        ensure!(
            target_size <= source_size,
            "Existing asset is larger than the source and will not be overwritten: {}",
            target_path.display()
        );
        if target_size < source_size {
            ensure!(
                is_exact_prefix(source_path, &target_path, target_size)?,
                "Existing asset is not an exact source prefix and will not be modified: {}",
                target_path.display()
            );
            append_source_tail(source_path, &target_path, target_size)?;
        } else {
            let target_sha256 = sha256_file(&target_path)?;
            ensure!(
                target_sha256 == source_sha256,
                "Existing asset does not match the source and will not be overwritten: {}",
                target_path.display()
            );
        }
    } else {
        fs::copy(source_path, &target_path).with_context(|| {
            format!(
                "Copy source file {} to {}",
                source_path.display(),
                target_path.display()
            )
        })?;
    }
    let size = fs::metadata(&target_path)?.len();
    let sha256 = sha256_file(&target_path)?;
    ensure!(
        size == source_size && sha256 == source_sha256,
        "Copied asset verification failed: {}",
        target_path.display()
    );
    copied.push(FileInventory {
        kind: source_kind(&relative_path),
        relative_path,
        sha256,
        size,
    });
    Ok(())
}

fn is_exact_prefix(source_path: &Path, partial_path: &Path, prefix_size: u64) -> Result<bool> {
    let mut source = BufReader::new(
        File::open(source_path).with_context(|| format!("Open {}", source_path.display()))?,
    );
    let mut partial = BufReader::new(
        File::open(partial_path).with_context(|| format!("Open {}", partial_path.display()))?,
    );
    let mut source_buffer = [0_u8; 64 * 1024];
    let mut partial_buffer = [0_u8; 64 * 1024];
    let mut remaining = prefix_size;
    while remaining > 0 {
        let chunk = usize::try_from(remaining.min(source_buffer.len() as u64))?;
        source.read_exact(&mut source_buffer[..chunk])?;
        partial.read_exact(&mut partial_buffer[..chunk])?;
        if source_buffer[..chunk] != partial_buffer[..chunk] {
            return Ok(false);
        }
        remaining -= chunk as u64;
    }
    Ok(true)
}

fn append_source_tail(source_path: &Path, target_path: &Path, offset: u64) -> Result<()> {
    let mut source = File::open(source_path)
        .with_context(|| format!("Open source file {}", source_path.display()))?;
    source.seek(SeekFrom::Start(offset))?;
    let mut target = OpenOptions::new()
        .append(true)
        .open(target_path)
        .with_context(|| format!("Open partial asset {}", target_path.display()))?;
    ensure!(
        target.metadata()?.len() == offset,
        "Partial asset changed before append; refusing to modify {}",
        target_path.display()
    );
    std::io::copy(&mut source, &mut target)
        .with_context(|| format!("Append remaining source bytes to {}", target_path.display()))?;
    target.flush()?;
    target.sync_all()?;
    Ok(())
}

fn source_kind(path: &str) -> &'static str {
    if path.starts_with("nodes/") {
        "source_markdown"
    } else if path.starts_with("graph_data/") {
        "source_graph"
    } else if path.starts_with("assets/") {
        "original_asset"
    } else if path.starts_with("data/") {
        "source_data"
    } else if path.starts_with("supplement/") {
        "source_supplement"
    } else {
        "source_metadata"
    }
}

fn create_corpus_database(
    database_path: &Path,
    manifest: &CorpusManifest,
    source: &LoadedProject,
    inventory: &[FileInventory],
    generated_at_utc: &str,
) -> Result<()> {
    let mut connection = storage::create(database_path)?;
    for (key, value) in [
        (
            "corpus_key",
            format!("SI_construct/{}", manifest.corpus_folder),
        ),
        ("corpus_title", manifest.project_title.clone()),
        ("source_folder", manifest.source_folder.clone()),
        (
            "assets_directory",
            format!("../../Assets/{}", manifest.assets_folder),
        ),
        ("conversion_generated_at_utc", generated_at_utc.to_owned()),
        ("conversion_tool", "iws-si-construct/0.1.0".into()),
    ] {
        connection.execute(
            "INSERT INTO metadata (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
    }

    let transaction = connection.transaction()?;
    for file in inventory {
        let database_relative_path = format!(
            "../../Assets/{}/{}",
            manifest.assets_folder, file.relative_path
        );
        transaction.execute(
            "INSERT INTO source_inventory (path, sha256, size, kind) VALUES (?1, ?2, ?3, ?4)",
            params![
                database_relative_path,
                file.sha256,
                i64::try_from(file.size).context("Source file is too large for SQLite size")?,
                file.kind,
            ],
        )?;
    }

    let si_ids = source
        .nodes
        .iter()
        .map(|(id, node)| {
            (
                id.clone(),
                make_si_id(&source.project_slug, node, generated_at_utc),
            )
        })
        .collect::<HashMap<_, _>>();
    let mut unique_si_ids = HashSet::new();
    for si_id in si_ids.values() {
        ensure!(
            unique_si_ids.insert(si_id.clone()),
            "Generated duplicate SI_ID: {si_id}"
        );
        ensure!(
            document::is_si_filename(Path::new(&format!("{si_id}.md"))),
            "Generated SI_ID does not follow the SI filename form: {si_id}"
        );
    }

    for node in source.nodes.values() {
        let si_id = si_ids
            .get(&node.id)
            .context("Missing generated SI_ID for source node")?;
        let markdown = render_si_markdown(
            source,
            node,
            si_id,
            &si_ids,
            &manifest.assets_folder,
            generated_at_utc,
        )?;
        let mut document = document::parse(Path::new(&format!("{si_id}.md")), markdown.clone())
            .with_context(|| format!("Parse generated SI document {si_id}"))?;
        document.source_path = source_reference_path(node, &manifest.assets_folder);
        let parsed_maps = parse_markdown(format!("{si_id}.md"), &markdown);
        let expected_outgoing = source
            .edges
            .iter()
            .filter(|edge| edge.source_id == node.id && source.nodes.contains_key(&edge.target_id))
            .count();
        let expected_incoming = source
            .edges
            .iter()
            .filter(|edge| edge.target_id == node.id && source.nodes.contains_key(&edge.source_id))
            .count();
        let parsed_outgoing = parsed_maps
            .maps
            .iter()
            .filter(|entry| {
                entry.direction == Direction::Outgoing && entry.kind == MapKind::Content
            })
            .count();
        let parsed_incoming = parsed_maps
            .maps
            .iter()
            .filter(|entry| {
                entry.direction == Direction::Incoming && entry.kind == MapKind::Content
            })
            .count();
        ensure!(
            parsed_outgoing == expected_outgoing && parsed_incoming == expected_incoming,
            "Generated local-map count mismatch for {si_id}: outgoing {parsed_outgoing}/{expected_outgoing}, incoming {parsed_incoming}/{expected_incoming}"
        );
        storage::insert_document(&transaction, &document, None)
            .with_context(|| format!("Insert SI document {si_id}"))?;
    }
    transaction.commit()?;

    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    ensure!(
        integrity == "ok",
        "SQLite integrity check failed: {integrity}"
    );
    let document_count: i64 =
        connection.query_row("SELECT count(*) FROM documents", [], |row| row.get(0))?;
    let fts_count: i64 =
        connection.query_row("SELECT count(*) FROM documents_fts", [], |row| row.get(0))?;
    let inventory_count: i64 =
        connection.query_row("SELECT count(*) FROM source_inventory", [], |row| {
            row.get(0)
        })?;
    ensure!(
        document_count == i64::try_from(source.nodes.len())?,
        "Database document count does not match the source node union"
    );
    ensure!(
        fts_count == document_count,
        "Full-text index count {fts_count} does not match document count {document_count}"
    );
    ensure!(
        inventory_count == i64::try_from(inventory.len())?,
        "Source inventory count does not match copied file count"
    );
    Ok(())
}

fn make_si_id(project_slug: &str, node: &SourceNode, date_stamp: &str) -> String {
    let identity = format!("{project_slug}\0{}\0{}", node.id, node.source_sha256);
    let digest = Sha256::digest(identity.as_bytes());
    let hash32 = hex(&digest[..16]);
    let sku = safe_token(&format!("GraphRAG_{project_slug}_{}", node.id), 72);
    let category = safe_token(&node.category, 32);
    let category = if category.is_empty() {
        "node".to_owned()
    } else {
        category
    };
    let sub_index = safe_token(&format!("node_{}", node.id), 48);
    let mut random_bytes = [0_u8; 8];
    random_bytes.copy_from_slice(&digest[24..32]);
    let random_number = u64::from_be_bytes(random_bytes) % 10_000_000_000;
    format!("{hash32}-{sku}-{date_stamp}-{category}-{sub_index}-{random_number:010}")
}

fn render_si_markdown(
    project: &LoadedProject,
    node: &SourceNode,
    si_id: &str,
    si_ids: &HashMap<String, String>,
    assets_folder: &str,
    generated_at_utc: &str,
) -> Result<String> {
    let title = collapse_whitespace(&node.title);
    let description = collapse_whitespace(&node.description);
    let description = if description.is_empty() {
        "No description was supplied; the source record is preserved in Section 2.".to_owned()
    } else {
        description
    };
    let keywords = render_keywords(project, node);
    let outgoing = render_edges(project, node, si_ids, true);
    let incoming = render_edges(project, node, si_ids, false);
    let raw_graph_record = node
        .graph_record
        .as_ref()
        .map(serde_json::to_string_pretty)
        .transpose()?
        .unwrap_or_default();
    let note_section = match &node.note_markdown {
        Some(markdown) => format!(
            "#### Original GraphRAG note (`{}`)\n\n{}\n\n",
            node.note_path.as_deref().unwrap_or("nodes/unknown.md"),
            fenced_block(markdown, "markdown")
        ),
        None => "No matching `nodes/*.md` source note exists for this graph record. The original graph JSON node is preserved below; this SI record is metadata-only.\n\n".into(),
    };
    let graph_section = if raw_graph_record.is_empty() {
        "No matching Graph JSON node record was supplied; the original Markdown note is preserved above.\n".to_owned()
    } else {
        format!(
            "#### Graph JSON node record\n\n{}\n",
            fenced_block(&raw_graph_record, "json")
        )
    };
    let source_location = source_reference_path(node, assets_folder);
    let raw_graph_path = format!("../../Assets/{assets_folder}/graph_data/knowledge_graph.json");
    let mut key_data = vec![
        format!("- **D1. GraphRAG node ID:** `{}`.", inline_value(&node.id)),
        format!(
            "- **D2. Source category:** `{}`.",
            inline_value(&node.category)
        ),
        format!(
            "- **D3. Source project:** `{}`.",
            inline_value(&project.project_title)
        ),
        format!(
            "- **D4. Source record date:** `{}`.",
            inline_value(&node.source_date)
        ),
    ];
    if !node.version.is_empty() {
        key_data.push(format!(
            "- **D5. Source record version:** `{}`.",
            inline_value(&node.version)
        ));
    }
    if let Some(stats) = node
        .graph_record
        .as_ref()
        .and_then(|record| record.get("stats"))
        && let Some(object) = stats.as_object()
    {
        for (index, (key, value)) in object.iter().enumerate() {
            key_data.push(format!(
                "- **G{}. {}:** `{}`.",
                index + 1,
                inline_value(key),
                inline_value(&value.to_string())
            ));
        }
    }
    let extraction_status = if node.note_markdown.is_some() {
        "A matching original GraphRAG Markdown note was found and preserved."
    } else {
        "No Markdown note was found; this record was built only from the verbatim Graph JSON node."
    };

    let mut markdown = format!(
        "{si_id}.md\n\n\
         # 1. Abstract\n\n\
         ## 1.1. Title\n\n\
         {title}\n\n\
         GraphRAG node `{}` from `{}`.\n\n\
         ## 1.2. Keywords\n\n\
         {keywords}\n\n\
         ## 1.3. Abstract\n\n\
         {description}\n\n\
         ## 1.4. Outgoing Local Map\n\n\
         ### 1.4.1. Source Map\n\n\
         Source file references are listed in Section 5.1; the source project supplied no SI-document Source Map edges.\n\n\
         ### 1.4.2. Content Map\n\n\
         {outgoing}\n\n\
         ## 1.5. Incoming Local Map\n\n\
         ### 1.5.1. Source Map\n\n\
         Source file references are listed in Section 5.1; the source project supplied no SI-document Source Map edges.\n\n\
         ### 1.5.2. Content Map\n\n\
         {incoming}\n\n\
         ## 1.6. References\n\n\
         - Original source record: `{source_location}`.\n\
         - GraphRAG graph export: `{raw_graph_path}`.\n\n\
         ## 1.7. Key Data and Mathematical Equations\n\n\
         {}\n\n\
         ## 1.8. Table of Contents\n\n\
         - [1. Abstract](#1-abstract)\n\
           - [1.1. Title](#11-title)\n\
           - [1.2. Keywords](#12-keywords)\n\
           - [1.3. Abstract](#13-abstract)\n\
           - [1.4. Outgoing Local Map](#14-outgoing-local-map)\n\
           - [1.5. Incoming Local Map](#15-incoming-local-map)\n\
           - [1.6. References](#16-references)\n\
           - [1.7. Key Data and Mathematical Equations](#17-key-data-and-mathematical-equations)\n\
           - [1.8. Table of Contents](#18-table-of-contents)\n\
           - [1.9. Version Log](#19-version-log)\n\
         - [2. Source Extraction](#2-source-extraction)\n\
         - [3. Extraction and Verification](#3-extraction-and-verification)\n\
         - [4. Post Processing](#4-post-processing)\n\
         - [5. Source Facsimiles](#5-source-facsimiles)\n\n\
         ## 1.9. Version Log\n\n\
         ### 1.9.1. Scientific Infrastructure Version\n\n\
         {PROTOCOL_VERSION}\n\n\
         ### 1.9.2. Document Versions and Changes\n\n\
         | Version | Date | Changes |\n\
         | --- | --- | --- |\n\
         | 1.0 | {generated_at_utc} | Constructed from the source snapshot; no AI post-processing. |\n\n\
         # 2. Source Extraction\n\n\
         {note_section}\
         {graph_section}\n\
         # 3. Extraction and Verification\n\n\
         - Source project: `{}` (project metadata updated: `{}`).\n\
         - Graph export: {} node records and {} typed edge records; source inventory: {} Markdown notes.\n\
         - {}.\n\
         - Source-note Links declarations: {}; merged directed edges: {}; resolved edges: {}; unresolved edges: {}.\n\
         - The original node note, when present, and the graph node JSON are retained in Section 2 and the matching Assets snapshot.\n\
         - The converter checked the SI schema, SQLite integrity, full-text index, and local-map parse. It did not independently verify source truth, citations, OCR, or relation semantics.\n\n\
         # 4. Post Processing\n\n\
         # 5. Source Facsimiles\n\n\
         ## 5.1. Source References\n\n\
         - GraphRAG source record: `{source_location}`.\n\
         - Graph JSON export: `{raw_graph_path}`.\n\
         - Related original source files are preserved under `../../Assets/{assets_folder}/` and listed in `source_inventory`.\n\
         - Page numbers: not applicable to this non-paginated GraphRAG node record.\n\n\
         ## 5.2. Source Pages\n\n\
         No source-page facsimile was generated. Original PDFs, images, and data files remain in the Assets snapshot.\n",
        inline_value(&node.id),
        inline_value(&project.source_folder),
        key_data.join("\n"),
        inline_value(&project.project_title),
        inline_value(project.project_updated.as_deref().unwrap_or("Not recorded")),
        project.graph_node_count,
        project.graph_edge_count,
        project.markdown_note_count,
        extraction_status,
        project.source_note_link_count,
        project.edges.len(),
        project
            .edges
            .iter()
            .filter(|edge| {
                project.nodes.contains_key(&edge.source_id)
                    && project.nodes.contains_key(&edge.target_id)
            })
            .count(),
        project
            .edges
            .iter()
            .filter(|edge| {
                !project.nodes.contains_key(&edge.source_id)
                    || !project.nodes.contains_key(&edge.target_id)
            })
            .count(),
    );
    // Keep source content inside fenced blocks so untrusted Markdown cannot alter SI section boundaries.
    markdown = markdown.replace("\r\n", "\n");
    Ok(markdown)
}

fn render_keywords(project: &LoadedProject, node: &SourceNode) -> String {
    let primary = [
        "Scientific Infrastructure".to_owned(),
        "GraphRAG".to_owned(),
        "knowledge graph".to_owned(),
    ];
    let mut additional = Vec::new();
    for keyword in std::iter::once(node.category.as_str())
        .chain(node.tags.iter().map(String::as_str))
        .chain(std::iter::once(project.project_slug.as_str()))
    {
        let keyword = collapse_whitespace(keyword);
        if keyword.is_empty()
            || primary
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&keyword))
            || additional
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&keyword))
        {
            continue;
        }
        additional.push(keyword);
        if additional.len() == 15 {
            break;
        }
    }
    let primary = primary
        .iter()
        .map(|word| format!("({}, 1)", keyword_value(word)))
        .collect::<Vec<_>>()
        .join(", ");
    let additional = additional
        .iter()
        .map(|word| format!("({}, 1)", keyword_value(word)))
        .collect::<Vec<_>>()
        .join(", ");
    if additional.is_empty() {
        format!("Primary keywords: {primary}\n\nAdditional keywords: None recorded.")
    } else {
        format!("Primary keywords: {primary}\n\nAdditional keywords: {additional}")
    }
}

fn keyword_value(value: &str) -> String {
    collapse_whitespace(value)
        .replace(',', ";")
        .replace(['(', ')'], "")
}

fn render_edges(
    project: &LoadedProject,
    node: &SourceNode,
    si_ids: &HashMap<String, String>,
    outgoing: bool,
) -> String {
    let edges = project.edges.iter().filter(|edge| {
        if outgoing {
            edge.source_id == node.id
        } else {
            edge.target_id == node.id
        }
    });
    let mut lines = Vec::new();
    for edge in edges {
        let endpoint_id = if outgoing {
            &edge.target_id
        } else {
            &edge.source_id
        };
        let endpoint_title = project
            .nodes
            .get(endpoint_id)
            .map(|endpoint| collapse_whitespace(&endpoint.title))
            .unwrap_or_else(|| endpoint_id.clone());
        let detail = edge_description(edge);
        if let Some(endpoint_si_id) = si_ids.get(endpoint_id) {
            lines.push(format!(
                "- [{}]({endpoint_si_id}.md) — {detail}",
                escape_link_label(&endpoint_title)
            ));
        } else {
            lines.push(format!(
                "- Unresolved `{}` edge `{}` to missing node `{}`.",
                inline_value(&edge.relation),
                inline_value(&edge.edge_id),
                inline_value(endpoint_id)
            ));
        }
    }
    if lines.is_empty() {
        "No content-map edges recorded.".into()
    } else {
        lines.join("\n")
    }
}

fn edge_description(edge: &GraphEdge) -> String {
    let mut detail = format!(
        "relation: `{}`; edge: `{}`; origin: {}",
        inline_value(&edge.relation),
        inline_value(&edge.edge_id),
        inline_value(&edge.origin)
    );
    if let Some(weight) = edge.weight {
        detail.push_str(&format!("; weight: {weight}"));
    }
    detail
}

fn source_reference_path(node: &SourceNode, assets_folder: &str) -> String {
    let source_path = node
        .note_path
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("graph_data/knowledge_graph.json#nodes/{}", node.id));
    format!("../../Assets/{assets_folder}/{source_path}")
}

fn fenced_block(content: &str, language: &str) -> String {
    let longest = longest_backtick_run(content);
    let fence = "`".repeat(usize::max(3, longest + 1));
    let content = content.trim_end_matches(['\r', '\n']);
    format!("{fence}{language}\n{content}\n{fence}")
}

fn longest_backtick_run(text: &str) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for character in text.chars() {
        if character == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    longest
}

fn escape_link_label(label: &str) -> String {
    label
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

fn inline_value(value: &str) -> String {
    collapse_whitespace(value).replace('`', "'")
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn safe_token(value: &str, max_length: usize) -> String {
    let mut token = String::new();
    let mut separator = false;
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            if separator && !token.is_empty() {
                token.push('-');
            }
            separator = false;
            token.push(character.to_ascii_lowercase());
        } else if matches!(character, '-' | '_') {
            if !token.is_empty() {
                separator = true;
            }
        } else if character.is_alphanumeric() {
            if separator && !token.is_empty() {
                token.push('-');
            }
            separator = false;
            token.push_str(&format!("u{:x}", character as u32));
        } else if !token.is_empty() {
            separator = true;
        }
        if token.len() >= max_length {
            break;
        }
    }
    token.trim_matches(['-', '_']).to_owned()
}

fn hex(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(result, "{byte:02x}");
    }
    result
}

fn utc_timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let days = (now.as_secs() / 86_400) as i64;
    let seconds = now.as_secs() % 86_400;
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    let second = seconds % 60;
    let fraction = now.subsec_nanos() / 10_000;
    let (year, month, day) = civil_date_from_days(days);
    format!("{year:04}-{month:02}-{day:02}-{hour:02}-{minute:02}-{second:02}-{fraction:05}")
}

fn civil_date_from_days(days_since_epoch: i64) -> (i64, i64, i64) {
    // Convert days since the Unix epoch to a Gregorian calendar date.
    let shifted = days_since_epoch + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    (year, month, day)
}

fn write_json_new(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Create manifest directory {}", parent.display()))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("Create new manifest {}", path.display()))?;
    serde_json::to_writer_pretty(&mut file, value)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).with_context(|| format!("Read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("Parse JSON {}", path.display()))
}

fn canonical_existing(path: &Path) -> Result<PathBuf> {
    path.canonicalize()
        .with_context(|| format!("Path does not exist: {}", path.display()))
}

fn path_to_slash(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn sha256_file(path: &Path) -> Result<String> {
    let file = File::open(path).with_context(|| format!("Open {}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let bytes_read = reader
            .read(&mut buffer)
            .with_context(|| format!("Read {}", path.display()))?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }
    Ok(hex(&hasher.finalize()))
}

fn verify_one(workspace_root: &Path, manifest: &CorpusManifest) -> Result<CorpusVerification> {
    let database_path = safe_workspace_path(workspace_root, &manifest.database_path)?;
    let assets_directory = safe_workspace_path(workspace_root, &manifest.assets_path)?;
    let database_directory = database_path
        .parent()
        .context("Corpus database has no parent directory")?;
    let assets_directory = canonical_existing(&assets_directory)?;
    let connection = storage::open(&database_path, false)
        .with_context(|| format!("Open SI corpus {}", database_path.display()))?;
    let protocol: String = connection.query_row(
        "SELECT value FROM metadata WHERE key = 'protocol'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        protocol == PROTOCOL_VERSION,
        "Unexpected SI protocol: {protocol}"
    );
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    ensure!(
        integrity == "ok",
        "SQLite integrity failed for {}: {integrity}",
        database_path.display()
    );

    let document_count: i64 =
        connection.query_row("SELECT count(*) FROM documents", [], |row| row.get(0))?;
    let fts_count: i64 =
        connection.query_row("SELECT count(*) FROM documents_fts", [], |row| row.get(0))?;
    let expected_document_count = if manifest.si_document_count == 0 {
        manifest.graph_node_count + manifest.note_only_node_count
    } else {
        manifest.si_document_count
    };
    ensure!(
        document_count == i64::try_from(expected_document_count)?,
        "SI document count does not match graph/note union for {}",
        manifest.corpus_folder
    );
    ensure!(
        fts_count == document_count,
        "FTS row count {fts_count} does not match documents {document_count}"
    );
    let nonempty_facsimile_blobs: i64 = connection.query_row(
        "SELECT count(*) FROM documents WHERE SI_Section_5_2 IS NOT NULL AND length(SI_Section_5_2) > 0",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        nonempty_facsimile_blobs == 0,
        "Unexpected facsimile BLOBs in a conversion with no page images"
    );

    let mut si_ids = HashSet::new();
    {
        let mut statement = connection.prepare("SELECT SI_ID FROM documents")?;
        for row in statement.query_map([], |row| row.get::<_, String>(0))? {
            si_ids.insert(row?);
        }
    }
    let mut outgoing_pairs = HashMap::<(String, String), usize>::new();
    let mut incoming_pairs = HashMap::<(String, String), usize>::new();
    let mut outgoing_count = 0;
    let mut incoming_count = 0;
    {
        let mut statement = connection.prepare(
            "SELECT SI_ID, source_path, source_sha256, original_markdown FROM documents ORDER BY id_i",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        for row in rows {
            let (si_id, source_path, source_sha256, markdown) = row?;
            let parsed_document =
                document::parse(Path::new(&format!("{si_id}.md")), markdown.clone())
                    .with_context(|| format!("Re-parse SI document {si_id}"))?;
            ensure!(
                parsed_document.source_sha256 == source_sha256,
                "SI source checksum mismatch for {si_id}"
            );
            ensure!(
                source_path.starts_with(&format!("../../Assets/{}/", manifest.assets_folder)),
                "Invalid source path for {si_id}: {source_path}"
            );
            for label in TEXT_SECTIONS {
                let stored: String = connection.query_row(
                    &format!("SELECT {label} FROM documents WHERE SI_ID = ?1"),
                    [&si_id],
                    |row| row.get(0),
                )?;
                ensure!(
                    parsed_document.sections[label] == stored,
                    "SI section {label} did not round-trip for {si_id}"
                );
            }
            let maps = parse_markdown(format!("{si_id}.md"), &markdown);
            for map in maps.maps {
                ensure!(
                    map.kind == MapKind::Content,
                    "Unexpected non-content SI map in {si_id}"
                );
                let destination = map.href.split('#').next().unwrap_or(&map.href);
                let target_id = Path::new(destination)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .context("Local-map destination has no SI_ID filename")?
                    .to_owned();
                ensure!(
                    si_ids.contains(&target_id),
                    "Local-map destination `{target_id}` does not resolve in {}",
                    manifest.corpus_folder
                );
                match map.direction {
                    Direction::Outgoing => {
                        outgoing_count += 1;
                        *outgoing_pairs
                            .entry((si_id.clone(), target_id))
                            .or_default() += 1;
                    }
                    Direction::Incoming => {
                        incoming_count += 1;
                        *incoming_pairs
                            .entry((target_id, si_id.clone()))
                            .or_default() += 1;
                    }
                }
            }
        }
    }
    ensure!(
        outgoing_count == manifest.resolved_edge_count,
        "Outgoing map count {outgoing_count} does not match resolved edges {}",
        manifest.resolved_edge_count
    );
    ensure!(
        incoming_count == manifest.resolved_edge_count,
        "Incoming map count {incoming_count} does not match resolved edges {}",
        manifest.resolved_edge_count
    );
    ensure!(
        outgoing_pairs == incoming_pairs,
        "Outgoing and incoming SI maps are not reciprocal in {}",
        manifest.corpus_folder
    );

    let mut source_file_count = 0;
    let mut source_bytes = 0_u64;
    {
        let mut statement =
            connection.prepare("SELECT path, sha256, size FROM source_inventory")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (relative_path, expected_sha, expected_size) = row?;
            let file_path = database_directory.join(&relative_path);
            let file_path = canonical_existing(&file_path)
                .with_context(|| format!("Missing source inventory file: {relative_path}"))?;
            ensure!(
                file_path.starts_with(&assets_directory),
                "Source inventory path escapes Assets: {relative_path}"
            );
            let actual_size = fs::metadata(&file_path)?.len();
            let actual_sha = sha256_file(&file_path)?;
            ensure!(
                actual_size == u64::try_from(expected_size)?,
                "Source inventory size mismatch: {relative_path}"
            );
            ensure!(
                actual_sha == expected_sha,
                "Source inventory SHA-256 mismatch: {relative_path}"
            );
            source_file_count += 1;
            source_bytes += actual_size;
        }
    }
    ensure!(
        source_file_count == manifest.copied_file_count,
        "Source inventory count does not match manifest for {}",
        manifest.corpus_folder
    );
    ensure!(
        source_bytes == manifest.copied_bytes,
        "Source inventory byte count does not match manifest for {}",
        manifest.corpus_folder
    );
    let mut actual_files = 0;
    for entry in WalkDir::new(&assets_directory).follow_links(false) {
        let entry = entry.with_context(|| format!("Walk {}", assets_directory.display()))?;
        ensure!(
            !entry.file_type().is_symlink(),
            "Symlink found in copied Assets: {}",
            entry.path().display()
        );
        if entry.file_type().is_file() {
            actual_files += 1;
        }
    }
    ensure!(
        actual_files == source_file_count,
        "Assets folder contains untracked or missing files for {}",
        manifest.corpus_folder
    );

    Ok(CorpusVerification {
        corpus_folder: manifest.corpus_folder.clone(),
        document_count: usize::try_from(document_count)?,
        source_file_count,
        source_bytes,
        resolved_edge_count: outgoing_count,
    })
}

fn safe_workspace_path(workspace_root: &Path, relative_path: &str) -> Result<PathBuf> {
    let relative = Path::new(relative_path);
    ensure!(
        !relative.is_absolute()
            && relative
                .components()
                .all(|component| matches!(component, Component::Normal(_))),
        "Unsafe workspace-relative manifest path: {relative_path}"
    );
    let path = canonical_existing(&workspace_root.join(relative))?;
    ensure!(
        path.starts_with(workspace_root),
        "Manifest path escapes the workspace: {relative_path}"
    );
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_id_uses_the_si_hash_and_date_stamp_shape() {
        let node = SourceNode {
            id: "node-01".into(),
            title: "Test".into(),
            category: "sample".into(),
            description: String::new(),
            source_date: "2026-11-27".into(),
            version: "v1".into(),
            tags: Vec::new(),
            note_markdown: None,
            note_path: None,
            graph_record: None,
            source_sha256: checksum(b"fixture"),
        };
        let date = "2026-11-27-03-23-16-32100";
        let si_id = make_si_id("sample_project", &node, date);
        assert!(document::is_si_filename(Path::new(&format!("{si_id}.md"))));
        assert!(si_id.contains(date));
        assert_eq!(si_id, make_si_id("sample_project", &node, date));
    }

    #[test]
    fn source_note_wikilinks_keep_relation_and_direction() -> Result<()> {
        let note = "# A\n\n## Links\n\n- `contains` → [[B]]\n";
        let links = parse_note_links("A", "nodes/a.md", note)?;
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].source_id, "A");
        assert_eq!(links[0].target_id, "B");
        assert_eq!(links[0].relation, "contains");
        Ok(())
    }

    #[test]
    fn resume_appends_verified_prefixes_and_refuses_mismatches() -> Result<()> {
        let temporary = tempfile::tempdir()?;
        let source_root = temporary.path().join("source");
        let assets_root = temporary.path().join("assets");
        fs::create_dir_all(source_root.join("nodes"))?;
        fs::create_dir_all(assets_root.join("nodes"))?;
        let source_path = source_root.join("nodes").join("record.md");
        let target_path = assets_root.join("nodes").join("record.md");
        fs::write(&source_path, b"trusted-complete")?;
        fs::write(&target_path, b"trusted")?;

        let mut copied = Vec::new();
        let mut copied_paths = HashSet::new();
        copy_one_file(
            &source_root,
            &source_path,
            &assets_root,
            &mut copied,
            &mut copied_paths,
            true,
        )?;
        assert_eq!(fs::read(&target_path)?, b"trusted-complete");

        fs::write(&target_path, b"mutated-complete")?;
        let error = copy_one_file(
            &source_root,
            &source_path,
            &assets_root,
            &mut Vec::new(),
            &mut HashSet::new(),
            true,
        )
        .expect_err("same-sized mismatched files must not be overwritten");
        assert!(error.to_string().contains("will not be overwritten"));
        assert_eq!(fs::read(&target_path)?, b"mutated-complete");

        fs::write(&target_path, b"corrupt")?;
        let error = copy_one_file(
            &source_root,
            &source_path,
            &assets_root,
            &mut Vec::new(),
            &mut HashSet::new(),
            true,
        )
        .expect_err("a mismatched prefix must not be appended");
        assert!(error.to_string().contains("not an exact source prefix"));
        assert_eq!(fs::read(&target_path)?, b"corrupt");
        Ok(())
    }

    #[test]
    fn si_sections_round_trip_and_keep_map_links_parseable() -> Result<()> {
        let source = LoadedProject {
            source_folder: "fixture".into(),
            project_title: "Fixture Graph".into(),
            project_slug: "fixture".into(),
            project_updated: Some("2026-01-01".into()),
            project_node_count: Some(2),
            project_edge_count: Some(1),
            graph_node_count: 2,
            graph_edge_count: 1,
            markdown_note_count: 2,
            graph_only_node_count: 0,
            note_only_node_count: 0,
            source_note_link_count: 0,
            nodes: BTreeMap::new(),
            edges: vec![GraphEdge {
                source_id: "a".into(),
                target_id: "b".into(),
                relation: "contains".into(),
                edge_id: "edge-1".into(),
                weight: Some(1.0),
                origin: "graph export".into(),
            }],
        };
        let a = SourceNode {
            id: "a".into(),
            title: "A".into(),
            category: "root".into(),
            description: "Source description.".into(),
            source_date: "2026-01-01".into(),
            version: "v1".into(),
            tags: vec![],
            note_markdown: Some("# A\n".into()),
            note_path: Some("nodes/a.md".into()),
            graph_record: None,
            source_sha256: checksum(b"# A\n"),
        };
        let b = SourceNode {
            id: "b".into(),
            title: "B".into(),
            category: "leaf".into(),
            description: "Target description.".into(),
            source_date: "2026-01-01".into(),
            version: "v1".into(),
            tags: vec![],
            note_markdown: Some("# B\n".into()),
            note_path: Some("nodes/b.md".into()),
            graph_record: None,
            source_sha256: checksum(b"# B\n"),
        };
        let mut nodes = BTreeMap::new();
        nodes.insert(a.id.clone(), a.clone());
        nodes.insert(b.id.clone(), b.clone());
        let source = LoadedProject { nodes, ..source };
        let ids = HashMap::from([
            (
                "a".to_owned(),
                "0123456789abcdef0123456789abcdef-a.md".replace(".md", ""),
            ),
            (
                "b".to_owned(),
                "fedcba9876543210fedcba9876543210-b.md".replace(".md", ""),
            ),
        ]);
        let markdown = render_si_markdown(
            &source,
            &a,
            ids.get("a").context("missing a")?,
            &ids,
            "_fixture",
            "2026-11-27-03-23-16-32100",
        )?;
        let parsed = document::parse(
            Path::new(&format!("{}.md", ids.get("a").context("missing a")?)),
            markdown.clone(),
        )?;
        assert!(parsed.sections["SI_Section_1_3"].contains("Source description"));
        let maps = parse_markdown("a.md".into(), &markdown);
        assert_eq!(
            maps.maps
                .iter()
                .filter(|entry| entry.direction == Direction::Outgoing)
                .count(),
            1
        );
        assert_eq!(
            maps.maps
                .iter()
                .filter(|entry| entry.direction == Direction::Incoming)
                .count(),
            0
        );
        Ok(())
    }

    #[test]
    fn utc_calendar_conversion_handles_epoch_and_leap_day() {
        assert_eq!(civil_date_from_days(0), (1970, 1, 1));
        assert_eq!(civil_date_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_date_from_days(20_144), (2025, 2, 25));
    }
}
