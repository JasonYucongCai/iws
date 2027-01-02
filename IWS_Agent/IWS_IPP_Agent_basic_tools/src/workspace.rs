use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering}; //DeepSeek-V4-flash
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH}; //DeepSeek-V4-flash

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt; //DeepSeek-V4-flash
use tokio::sync::Mutex;

use crate::{ReplayPolicy, ToolConfigurationError, ToolDescriptor, ToolFault, ToolProvider};

const FILE_LIMIT: usize = 1024 * 1024;
const RESULT_LIMIT: usize = 64 * 1024;
const LIST_SCAN_ENTRY_LIMIT: usize = 4096; //DeepSeek-V4-flash
const DIRECTORY_ENTRY_LIMIT: usize = 256;
const SEARCH_MATCH_LIMIT: usize = 200; //DeepSeek-V4-flash
const SEARCH_TEXT_LIMIT: usize = 512;
const SEARCH_TOTAL_BYTES_LIMIT: usize = 16 * 1024 * 1024;
// Many matches with long excerpts can outweigh the whole result cap, so the //DeepSeek-V4-flash
// accumulated match payload has its own budget. Leaving headroom below //DeepSeek-V4-flash
// RESULT_LIMIT keeps the final JSON encodable. //DeepSeek-V4-flash
const SEARCH_RESULT_BYTE_LIMIT: usize = RESULT_LIMIT / 2; //DeepSeek-V4-flash
// Find/Search traverse a whole scope, unlike List which reads one directory. //DeepSeek-V4-flash
// A real workspace can hold tens of thousands of entries, so the traversal //DeepSeek-V4-flash
// budget is far above the per-directory scan budget. Exceeding it stops the //DeepSeek-V4-flash
// walk and reports truncation instead of failing the whole call. //DeepSeek-V4-flash
const TRAVERSAL_ENTRY_LIMIT: usize = 120_000; //DeepSeek-V4-flash
const SHELL_OUTPUT_BYTE_LIMIT: usize = RESULT_LIMIT / 4;
const SHELL_TIMEOUT_DEFAULT_MS: u64 = 30_000; //DeepSeek-V4-flash
const SHELL_TIMEOUT_MIN_MS: u64 = 1_000; //DeepSeek-V4-flash
const SHELL_TIMEOUT_MAX_MS: u64 = 120_000; //DeepSeek-V4-flash
const SHELL_CAPTURE_BYTE_LIMIT: usize = SHELL_OUTPUT_BYTE_LIMIT; //DeepSeek-V4-flash
const SHELL_DRAIN_GRACE: Duration = Duration::from_millis(500); //DeepSeek-V4-flash
const SHELL_TREE_CLEANUP_GRACE: Duration = Duration::from_secs(2); //DeepSeek-V4-flash
// Deliberately narrow: a cleared environment is restored only with names that //DeepSeek-V4-flash
// ordinary local toolchains need, plus the documented OCR interpreter hook. //DeepSeek-V4-flash
const SHELL_ENV_ALLOWLIST: [&str; 22] = [
    //DeepSeek-V4-flash
    "PATH",
    "PATHEXT",
    "SystemRoot",
    "SystemDrive",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "HOMEDRIVE",
    "HOMEPATH",
    "HOME",
    "USERNAME",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "LANG",
    "LC_ALL",
    "PYTHONIOENCODING",
    "IWS_OCR_PYTHON",
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSet {
    Claude,
    Codex,
    Copilot,
    Grok,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ToolPermissions {
    pub allow_write: bool,
    pub allow_shell: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Action {
    Read,
    Write,
    Create,
    Edit,
    Patch,
    List,
    Directory,
    Find,
    Search,
    Shell,
    Time,
}

#[derive(Clone, Copy)]
pub(crate) struct ToolSpec {
    name: &'static str,
    action: Action,
}

impl ToolSpec {
    pub const fn new(name: &'static str, action: Action) -> Self {
        Self { name, action }
    }

    fn descriptor(self) -> ToolDescriptor {
        let string = json!({"type": "string", "minLength": 1, "maxLength": 32768});
        let path = json!({"type": "string", "minLength": 1, "maxLength": 2048});
        let (description, properties, required, mutating) = match self.action {
            Action::Read => (
                "Read bounded UTF-8 text in the approved workspace.",
                json!({"path": path, "start_line": {"type": "integer", "minimum": 1, "maximum": u64::MAX}, "end_line": {"type": "integer", "minimum": 1, "maximum": u64::MAX}}), // iws-agent align read inputs with their representable output range 2026-12-05-19-44
                vec!["path"],
                false,
            ),
            Action::Write | Action::Create => (
                "Write UTF-8 text with explicit deployment write permission.",
                json!({"path": path, "content": {"type": "string", "maxLength": 32768}}),
                vec!["path", "content"],
                true,
            ),
            Action::Edit => (
                "Replace exactly one matching string in an approved file.",
                json!({"path": path, "old_string": string, "new_string": {"type": "string", "maxLength": 32768}}),
                vec!["path", "old_string", "new_string"],
                true,
            ),
            Action::Patch => (
                "Apply a unified diff to one approved file, checking all hunks.",
                json!({"path": path, "patch": string}),
                vec!["path", "patch"],
                true,
            ),
            Action::List => (
                "List at most 256 visible entries; omit and count names that cannot be represented as UTF-8. A directory exceeding 4,096 scanned entries or 256 visible entries returns a limit error.", // iws-agent disclose exact-name listing omissions and limits 2027-01-01-19-00
                json!({"path": path}),
                vec![],
                false,
            ),
            Action::Directory => (
                "Create a directory within an existing approved parent.",
                json!({"path": path}),
                vec!["path"],
                true,
            ),
            Action::Find => (
                //DeepSeek-V4-flash
                "Find relative file paths matching a glob inside an optional scope. Secret and generated directories are excluded. Paths not representable as UTF-8 are omitted. Results stop at the 200-match, traversal-entry, or serialized match-array byte budget and report bounded truncation instead of failing; stopped_because identifies complete, matches, entries, or bytes.", //DeepSeek-V4-flash // iws-agent disclose omission of paths that cannot be represented safely 2026-12-31-19-25
                json!({"pattern": string, "path": path}), //DeepSeek-V4-flash
                vec!["pattern"],                          //DeepSeek-V4-flash
                false,                                    //DeepSeek-V4-flash
            ), //DeepSeek-V4-flash
            Action::Search => (
                //DeepSeek-V4-flash
                "Search bounded UTF-8 text files using a regular expression inside an optional scope; secrets are excluded. Each result is one non-overlapping match, including repeated matches on the same line, with at most 512 characters around it when possible. match_start and text_start are zero-based Unicode-scalar offsets in the full line; match_length is the match length. text_truncated is true when the excerpt omits line content. Unreadable or oversized files, and files whose paths are not representable as UTF-8, are counted in skipped_file_count. Results stop at 200 matches, the serialized match-array byte budget, the traversal-entry budget, or 16 MiB read and report truncated/stopped_because instead of failing.", //DeepSeek-V4-flash // iws-agent disclose unrepresentable path skips in bounded search results 2026-12-31-19-25
                json!({"query": string, "path": path}), //DeepSeek-V4-flash
                vec!["query"],                          //DeepSeek-V4-flash
                false,                                  //DeepSeek-V4-flash
            ), //DeepSeek-V4-flash
            Action::Shell => (
                //DeepSeek-V4-flash
                "Execute a bounded noninteractive shell command. Requires explicit shell permission; not an OS sandbox. Optional cwd is confined to the approved workspace; timeout_ms is bounded to 1000-120000 ms (default 30000). On Windows, command timeout and post-exit stream-drain timeout attempt bounded process-tree termination; failure to confirm cleanup returns an execution fault. Other platforms terminate only the shell process on command timeout. Output beyond the declared limits or not captured through EOF within the bounded drain is returned as a prefix and flagged as truncated.", //DeepSeek-V4-flash
                json!({ //DeepSeek-V4-flash
                    "command": string, //DeepSeek-V4-flash
                    "cwd": path, //DeepSeek-V4-flash
                    "timeout_ms": {"type": "integer", "minimum": SHELL_TIMEOUT_MIN_MS, "maximum": SHELL_TIMEOUT_MAX_MS} //DeepSeek-V4-flash
                }), //DeepSeek-V4-flash
                vec!["command"], //DeepSeek-V4-flash
                true,            //DeepSeek-V4-flash
            ), //DeepSeek-V4-flash
            Action::Time => (
                "Read the current Unix time in milliseconds.",
                json!({}),
                vec![],
                false,
            ),
        };
        let version = match self.action {
            Action::List => "4", // iws-agent version the exact UTF-8 listing result contract 2027-01-01-19-00
            Action::Find => "7",    //DeepSeek-V4-flash // iws-agent version the explicit unrepresentable-path behavior 2026-12-31-19-25
            Action::Search => "11", //DeepSeek-V4-flash // iws-agent version the explicit unrepresentable-path behavior 2026-12-31-19-25
            Action::Shell => "5",   //DeepSeek-V4-flash
            _ => "2",
        };
        ToolDescriptor {
            tool_id: self.name.to_owned(),
            version: version.to_owned(),
            description: description.to_owned(),
            request_schema: json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false}),
            result_schema: result_schema(self.action),
            authority_scope: if mutating {
                "session-or-workspace:explicit-grants"
            } else {
                "read-only:configured-workspace"
            }
            .to_owned(),
            replay_policy: if mutating {
                ReplayPolicy::NonIdempotent
            } else {
                ReplayPolicy::Idempotent
            },
        }
    }
}

fn result_schema(action: Action) -> Value {
    match action {
        Action::Read => json!({
            "type": "object",
            "required": ["content", "start_line", "total_lines"],
            "properties": {
                "content": {"type": "string", "maxLength": FILE_LIMIT},
                "start_line": {"type": "integer", "minimum": 1, "maximum": u64::MAX},
                "total_lines": {"type": "integer", "minimum": 0, "maximum": FILE_LIMIT}
            },
            "additionalProperties": false
        }),
        Action::Write | Action::Create | Action::Edit | Action::Patch => json!({
            "type": "object",
            "required": ["written_bytes"],
            "properties": {
                "written_bytes": {"type": "integer", "minimum": 0, "maximum": FILE_LIMIT}
            },
            "additionalProperties": false
        }),
        Action::Directory => json!({
            "type": "object",
            "required": ["created"],
            "properties": {"created": {"type": "boolean", "const": true}},
            "additionalProperties": false
        }),
        Action::List => json!({
            "type": "object",
            "required": ["entries", "skipped_entry_count"], // iws-agent require disclosure of names omitted to preserve path identity 2027-01-01-19-00
            "properties": {
                "entries": {
                    "type": "array",
                    "maxItems": DIRECTORY_ENTRY_LIMIT,
                    "items": {"type": "string", "minLength": 1}
                }, // iws-agent close entry schema before declaring the omission count 2027-01-01-19-00
                "skipped_entry_count": {"type": "integer", "minimum": 0, "maximum": LIST_SCAN_ENTRY_LIMIT} // iws-agent bound the number of unrepresentable names reported 2027-01-01-19-00
            },
            "additionalProperties": false
        }),
        Action::Find => json!({ //DeepSeek-V4-flash
            "type": "object", //DeepSeek-V4-flash
            "required": ["matches", "truncated", "stopped_because"], //DeepSeek-V4-flash
            "properties": { //DeepSeek-V4-flash
                "matches": { //DeepSeek-V4-flash
                    "type": "array", //DeepSeek-V4-flash
                    "maxItems": SEARCH_MATCH_LIMIT, //DeepSeek-V4-flash
                    "items": { //DeepSeek-V4-flash
                        "type": "object", //DeepSeek-V4-flash
                        "required": ["path"], //DeepSeek-V4-flash
                        "properties": { //DeepSeek-V4-flash
                            "path": {"type": "string", "minLength": 1, "maxLength": RESULT_LIMIT} //DeepSeek-V4-flash
                        }, //DeepSeek-V4-flash
                        "additionalProperties": false //DeepSeek-V4-flash
                    } //DeepSeek-V4-flash
                }, //DeepSeek-V4-flash
                "truncated": {"type": "boolean", "description": "True when the scope was not fully traversed, the match cap was reached, or the serialized match-array byte budget stopped the walk."}, //DeepSeek-V4-flash
                "stopped_because": { //DeepSeek-V4-flash
                    "type": "string", //DeepSeek-V4-flash
                    "enum": ["complete", "matches", "entries", "bytes"], //DeepSeek-V4-flash
                    "description": "Complete when the whole scope was searched; otherwise the budget that ended the walk." //DeepSeek-V4-flash
                } //DeepSeek-V4-flash
            }, //DeepSeek-V4-flash
            "additionalProperties": false //DeepSeek-V4-flash
        }), //DeepSeek-V4-flash
        Action::Search => json!({
            "type": "object",
            "required": ["matches", "skipped_file_count", "truncated", "stopped_because"],
            "properties": {
                "matches": {
                    "type": "array",
                    "maxItems": SEARCH_MATCH_LIMIT,
                    "items": {
                        "type": "object",
                        "required": ["path", "line", "text", "match_start", "match_length", "text_start", "text_truncated"],
                        "properties": {
                            "path": {"type": "string", "minLength": 1, "maxLength": RESULT_LIMIT},
                            "line": {"type": "integer", "minimum": 1, "maximum": FILE_LIMIT},
                            "text": {"type": "string", "maxLength": SEARCH_TEXT_LIMIT},
                            "match_start": {"type": "integer", "minimum": 0, "maximum": FILE_LIMIT, "description": "Zero-based Unicode-scalar index in the full line where this regex match starts."},
                            "match_length": {"type": "integer", "minimum": 0, "maximum": FILE_LIMIT, "description": "Unicode-scalar length of this regex match."},
                            "text_start": {"type": "integer", "minimum": 0, "maximum": FILE_LIMIT, "description": "Zero-based Unicode-scalar index in the full line where this excerpt starts."},
                            "text_truncated": {"type": "boolean", "description": "True when the excerpt omits any content from the full line."}
                        },
                        "additionalProperties": false
                    }
                },
                "skipped_file_count": {"type": "integer", "minimum": 0, "maximum": TRAVERSAL_ENTRY_LIMIT}, //DeepSeek-V4-flash
                "truncated": {"type": "boolean", "description": "True when the scope was not fully searched."}, //DeepSeek-V4-flash
                "stopped_because": { //DeepSeek-V4-flash
                    "type": "string", //DeepSeek-V4-flash
                    "enum": ["complete", "matches", "entries", "bytes"], //DeepSeek-V4-flash
                    "description": "Complete when the whole scope was searched; otherwise the budget that ended the walk." //DeepSeek-V4-flash
                } //DeepSeek-V4-flash
            },
            "additionalProperties": false
        }),
        Action::Shell => json!({ //DeepSeek-V4-flash
            "type": "object", //DeepSeek-V4-flash
            "required": ["exit_code", "stdout", "stderr", "stdout_truncated", "stderr_truncated", "timed_out", "duration_ms"], //DeepSeek-V4-flash
            "properties": { //DeepSeek-V4-flash
                "exit_code": { //DeepSeek-V4-flash
                    "type": ["integer", "null"], //DeepSeek-V4-flash
                    "minimum": i32::MIN, //DeepSeek-V4-flash
                    "maximum": i32::MAX, //DeepSeek-V4-flash
                    "description": "Null when the process was killed by the timeout or ended without an exit code." //DeepSeek-V4-flash
                }, //DeepSeek-V4-flash
                "stdout": {"type": "string", "maxLength": SHELL_OUTPUT_BYTE_LIMIT}, //DeepSeek-V4-flash
                "stderr": {"type": "string", "maxLength": SHELL_OUTPUT_BYTE_LIMIT}, //DeepSeek-V4-flash
                "stdout_truncated": {"type": "boolean", "description": "True when stdout exceeded its byte bound or could not be captured through EOF within the bounded drain."}, //DeepSeek-V4-flash
                "stderr_truncated": {"type": "boolean", "description": "True when stderr exceeded its byte bound or could not be captured through EOF within the bounded drain."}, //DeepSeek-V4-flash
                "timed_out": {"type": "boolean", "description": "True only when the command execution timeout expired; a stream-drain timeout may also trigger process-tree cleanup."}, //DeepSeek-V4-flash
                "duration_ms": {"type": "integer", "minimum": 0, "maximum": u64::MAX} //DeepSeek-V4-flash
            }, //DeepSeek-V4-flash
            "additionalProperties": false //DeepSeek-V4-flash
        }), //DeepSeek-V4-flash
        Action::Time => json!({
            "type": "object",
            "required": ["unix_ms"],
            "properties": {
                "unix_ms": {"type": "integer", "minimum": 0, "maximum": u64::MAX}
            },
            "additionalProperties": false
        }),
    }
}

enum SearchReadError {
    Skipped(usize),
    LimitExceeded,
    Fault(ToolFault),
}

struct SearchExcerpt {
    text: String,
    match_start: usize,
    match_length: usize,
    text_start: usize,
    text_truncated: bool,
}

fn relative_path_selector(relative: &Path) -> Option<String> { // iws-agent preserve exact workspace path identity in string results 2026-12-31-19-25
    relative.to_str().map(|path| path.replace('\\', "/")) // iws-agent reject lossy replacement paths instead of naming another file 2026-12-31-19-25
} // iws-agent finish exact relative path conversion 2026-12-31-19-25

fn search_excerpt(line: &str, matched: regex::Match<'_>) -> SearchExcerpt {
    let line_length = line.chars().count();
    let match_start = line[..matched.start()].chars().count();
    let match_length = matched.as_str().chars().count();
    let preferred_start =
        match_start.saturating_sub(SEARCH_TEXT_LIMIT.saturating_sub(match_length) / 2);
    let text_start = preferred_start.min(line_length.saturating_sub(SEARCH_TEXT_LIMIT));
    let text = line
        .chars()
        .skip(text_start)
        .take(SEARCH_TEXT_LIMIT)
        .collect::<String>();
    let text_end = text_start + text.chars().count();
    let text_truncated = text_start > 0 || text_end < line_length;

    SearchExcerpt {
        text,
        match_start,
        match_length,
        text_start,
        text_truncated,
    }
}

#[derive(Clone)]
pub struct WorkspaceTools {
    root: Arc<PathBuf>,
    permissions: ToolPermissions,
    specs: &'static [ToolSpec],
    descriptors: Vec<ToolDescriptor>,
    files: Arc<Mutex<()>>,
}

impl WorkspaceTools {
    pub fn open(
        kind: ToolSet,
        root: impl AsRef<Path>,
        permissions: ToolPermissions,
    ) -> Result<Self, ToolConfigurationError> {
        let root = root
            .as_ref()
            .canonicalize()
            .map_err(|_| ToolConfigurationError::InvalidRoot)?;
        if !root.is_dir() {
            return Err(ToolConfigurationError::InvalidRoot);
        }
        let specs = match kind {
            ToolSet::Claude => crate::claude::TOOLS,
            ToolSet::Codex => crate::codex::TOOLS,
            ToolSet::Copilot => crate::copilot::TOOLS,
            ToolSet::Grok => crate::grok::TOOLS,
        };
        Ok(Self {
            root: Arc::new(root),
            permissions,
            specs,
            descriptors: specs.iter().map(|spec| spec.descriptor()).collect(),
            files: Arc::new(Mutex::new(())),
        })
    }

    fn path(&self, selector: &str, creating: bool) -> Result<PathBuf, ToolFault> {
        let relative = Path::new(selector);
        if relative.is_absolute()
            || relative
                .components()
                .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
            || blocked(relative)
        {
            return Err(ToolFault::PermissionDenied);
        }
        let candidate = self.root.join(relative);
        let resolved = if creating {
            match std::fs::symlink_metadata(&candidate) {
                Ok(metadata) => candidate.canonicalize().map_err(|_| {
                    if metadata.file_type().is_symlink() {
                        ToolFault::PermissionDenied
                    } else {
                        ToolFault::ReadFailed
                    }
                })?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let parent = candidate
                        .parent()
                        .ok_or(ToolFault::InvalidRequest)?
                        .canonicalize()
                        .map_err(|_| ToolFault::ReadFailed)?;
                    parent.join(candidate.file_name().ok_or(ToolFault::InvalidRequest)?)
                }
                Err(_) => return Err(ToolFault::ReadFailed),
            }
        } else {
            candidate
                .canonicalize()
                .map_err(|_| ToolFault::ReadFailed)?
        };
        let inside = resolved
            .strip_prefix(self.root.as_ref())
            .map_err(|_| ToolFault::PermissionDenied)?;
        if blocked(inside) {
            return Err(ToolFault::PermissionDenied);
        }
        Ok(resolved)
    }

    fn read(&self, selector: &str) -> Result<String, ToolFault> {
        let path = self.path(selector, false)?;
        let file = std::fs::File::open(path).map_err(|_| ToolFault::ReadFailed)?;
        let metadata = file.metadata().map_err(|_| ToolFault::ReadFailed)?;
        if !metadata.is_file() || metadata.len() > FILE_LIMIT as u64 {
            return Err(ToolFault::LimitExceeded);
        }
        let mut content = String::new();
        file.take(FILE_LIMIT as u64 + 1)
            .read_to_string(&mut content)
            .map_err(|_| ToolFault::ReadFailed)?;
        if content.len() > FILE_LIMIT {
            return Err(ToolFault::LimitExceeded);
        }
        Ok(content)
    }

    fn read_search_file(
        &self,
        selector: &str,
        remaining_bytes: usize,
    ) -> Result<(String, usize), SearchReadError> {
        let path = match self.path(selector, false) {
            Ok(path) => path,
            Err(ToolFault::ReadFailed) => return Err(SearchReadError::Skipped(0)),
            Err(fault) => return Err(SearchReadError::Fault(fault)),
        };
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(_) => return Err(SearchReadError::Skipped(0)),
        };
        let metadata = match file.metadata() {
            Ok(metadata) => metadata,
            Err(_) => return Err(SearchReadError::Skipped(0)),
        };
        if !metadata.is_file() || metadata.len() > FILE_LIMIT as u64 {
            return Err(SearchReadError::Skipped(0));
        }
        if metadata.len() > remaining_bytes as u64 {
            return Err(SearchReadError::LimitExceeded);
        }

        let read_limit = remaining_bytes.min(FILE_LIMIT);
        let mut bytes = Vec::new();
        let read_result = file.take(read_limit as u64 + 1).read_to_end(&mut bytes);
        let bytes_read = bytes.len();
        if bytes_read > remaining_bytes {
            return Err(SearchReadError::LimitExceeded);
        }
        if read_result.is_err() || bytes_read > FILE_LIMIT {
            return Err(SearchReadError::Skipped(bytes_read));
        }
        let content = String::from_utf8(bytes).map_err(|_| SearchReadError::Skipped(bytes_read))?;
        Ok((content, bytes_read))
    }

    fn filesystem(&self, action: Action, request: &Value) -> Result<Value, ToolFault> {
        let selector = request["path"].as_str().unwrap_or(".");
        match action {
            Action::Read => {
                let start = match request.get("start_line") { // iws-agent distinguish absent defaults from unrepresentable read bounds 2026-12-05-19-44
                    Some(value) => unsigned_json_integer(value).ok_or(ToolFault::InvalidRequest)?, // iws-agent honor schema-valid integral JSON numbers 2026-12-05-22-06
                    None => 1, // iws-agent preserve the optional first-line default 2026-12-05-19-44
                }; // iws-agent finish explicit start-line parsing 2026-12-05-19-44
                let end = match request.get("end_line") { // iws-agent distinguish absent end bounds from malformed numeric values 2026-12-05-19-44
                    Some(value) => unsigned_json_integer(value).ok_or(ToolFault::InvalidRequest)?, // iws-agent honor schema-valid integral JSON numbers 2026-12-05-22-06
                    None => start.saturating_add(399), // iws-agent preserve the bounded default read window 2026-12-05-19-44
                }; // iws-agent finish explicit end-line parsing 2026-12-05-19-44
                if start == 0 || end < start {
                    return Err(ToolFault::InvalidRequest);
                }
                let content = self.read(selector)?; // iws-agent validate the complete read range before filesystem access 2026-12-05-20-48
                let skip = usize::try_from(start - 1).unwrap_or(usize::MAX);
                let take = usize::try_from(end.saturating_sub(start).saturating_add(1))
                    .unwrap_or(usize::MAX);
                let lines: Vec<_> = content.lines().skip(skip).take(take).collect();
                Ok(
                    json!({"content": lines.join("\n"), "start_line": start, "total_lines": content.lines().count()}),
                )
            }
            Action::Create | Action::Write | Action::Edit | Action::Patch => {
                if !self.permissions.allow_write {
                    return Err(ToolFault::PermissionDenied);
                }
                let path = self.path(selector, true)?;
                let content = match action {
                    Action::Edit => {
                        let content = self.read(selector)?;
                        let old = text(request, "old_string")?;
                        if content.matches(old).count() != 1 {
                            return Err(ToolFault::InvalidRequest);
                        }
                        content.replacen(old, text(request, "new_string")?, 1)
                    }
                    Action::Patch => {
                        let original = self.read(selector)?;
                        let patch = diffy::Patch::from_str(text(request, "patch")?)
                            .map_err(|_| ToolFault::InvalidRequest)?;
                        diffy::apply(&original, &patch).map_err(|_| ToolFault::InvalidRequest)?
                    }
                    _ => text(request, "content")?.to_owned(),
                };
                if content.len() > FILE_LIMIT {
                    return Err(ToolFault::LimitExceeded);
                }
                use std::io::Write;
                let mut options = std::fs::OpenOptions::new();
                options.write(true);
                if matches!(action, Action::Create) {
                    options.create_new(true);
                } else {
                    options.create(true).truncate(true);
                }
                options
                    .open(path)
                    .and_then(|mut file| file.write_all(content.as_bytes()))
                    .map_err(|_| ToolFault::WriteFailed)?;
                Ok(json!({"written_bytes": content.len()}))
            }
            Action::Directory => {
                if !self.permissions.allow_write {
                    return Err(ToolFault::PermissionDenied);
                }
                std::fs::create_dir(self.path(selector, true)?)
                    .map_err(|_| ToolFault::WriteFailed)?;
                Ok(json!({"created": true}))
            }
            Action::List => {
                let directory = self.path(selector, false)?;
                let mut entries = Vec::new();
                let mut skipped_entry_count = 0; // iws-agent account for directory names that cannot be returned exactly 2027-01-01-19-00
                let mut scanned_entries = 0;
                for entry in std::fs::read_dir(directory).map_err(|_| ToolFault::ReadFailed)? {
                    let entry = entry.map_err(|_| ToolFault::ReadFailed)?;
                    scanned_entries += 1;
                    if scanned_entries > LIST_SCAN_ENTRY_LIMIT {
                        return Err(ToolFault::LimitExceeded);
                    }
                    let file_name = entry.file_name();
                    if blocked(Path::new(&file_name)) {
                        continue;
                    }
                    let Some(file_name) = file_name.to_str() else { // iws-agent avoid lossy filename aliases in model-facing results 2027-01-01-19-00
                        skipped_entry_count += 1; // iws-agent disclose each omitted unrepresentable directory entry 2027-01-01-19-00
                        continue; // iws-agent preserve the exact identity of every returned path 2027-01-01-19-00
                    }; // iws-agent finish exact filename representation check 2027-01-01-19-00
                    if entries.len() >= DIRECTORY_ENTRY_LIMIT {
                        return Err(ToolFault::LimitExceeded);
                    }
                    entries.push(file_name.to_owned()); // iws-agent return only addressable UTF-8 directory names 2027-01-01-19-00
                }
                entries.sort();
                Ok(json!({"entries": entries, "skipped_entry_count": skipped_entry_count})) // iws-agent report names omitted to prevent lossy aliases 2027-01-01-19-00
            }
            Action::Find | Action::Search => {
                let glob = if matches!(action, Action::Find) {
                    Some(
                        globset::Glob::new(text(request, "pattern")?)
                            .map_err(|_| ToolFault::InvalidRequest)?
                            .compile_matcher(),
                    )
                } else {
                    None
                };
                let regex = if matches!(action, Action::Search) {
                    let pattern = text(request, "query")?;
                    Some(
                        regex::RegexBuilder::new(pattern)
                            .size_limit(1024 * 1024)
                            .build()
                            .map_err(|_| ToolFault::InvalidRequest)?,
                    )
                } else {
                    None
                };
                // An optional scope keeps a search bounded by the directory the //DeepSeek-V4-flash
                // caller actually cares about instead of the whole workspace. //DeepSeek-V4-flash
                let scope_selector = request.get("path").and_then(Value::as_str).unwrap_or("."); //DeepSeek-V4-flash
                let scope = self.path(scope_selector, false)?; //DeepSeek-V4-flash
                if !scope.is_dir() {
                    //DeepSeek-V4-flash
                    return Err(ToolFault::InvalidRequest); //DeepSeek-V4-flash
                } //DeepSeek-V4-flash
                let mut found = Vec::new(); //DeepSeek-V4-flash
                let mut skipped_file_count = 0; //DeepSeek-V4-flash
                let mut scanned_bytes = 0usize; //DeepSeek-V4-flash
                let mut found_bytes = 2usize; //DeepSeek-V4-flash
                let mut stop = StopReason::Complete; //DeepSeek-V4-flash
                let mut visit_file = |path: &Path| -> Result<bool, ToolFault> {
                    //DeepSeek-V4-flash
                    let relative = path
                        .strip_prefix(self.root.as_ref())
                        .map_err(|_| ToolFault::ReadFailed)?;
                    let Some(selector) = relative_path_selector(relative) else { // iws-agent refuse ambiguous lossy path identities in model results 2026-12-31-19-25
                        if matches!(action, Action::Search) { // iws-agent keep skipped-file reporting accurate for text search 2026-12-31-19-25
                            skipped_file_count += 1; // iws-agent disclose non-UTF-8 paths through the existing result counter 2026-12-31-19-25
                        } // iws-agent finish path-representation skip accounting 2026-12-31-19-25
                        return Ok(true); // iws-agent continue traversal without reopening a lossy alias 2026-12-31-19-25
                    }; // iws-agent finish safe path selection
                    if let Some(glob) = &glob {
                        if glob.is_match(relative) {
                            if found.len() >= SEARCH_MATCH_LIMIT {
                                stop = StopReason::Matches;
                                return Ok(false);
                            }
                            let matched = json!({"path": selector});
                            let Some(next_found_bytes) =
                                next_match_array_size(found_bytes, &matched, found.is_empty())?
                            else {
                                stop = StopReason::Bytes;
                                return Ok(false);
                            };
                            found_bytes = next_found_bytes;
                            found.push(matched);
                        }
                        return Ok(true);
                    }
                    let remaining_bytes = SEARCH_TOTAL_BYTES_LIMIT.saturating_sub(scanned_bytes);
                    if remaining_bytes == 0 {
                        stop = StopReason::Bytes;
                        return Ok(false);
                    }
                    let content = match self.read_search_file(&selector, remaining_bytes) {
                        Ok((content, bytes_read)) => {
                            scanned_bytes = scanned_bytes.saturating_add(bytes_read);
                            content
                        }
                        Err(SearchReadError::Skipped(bytes_read)) => {
                            scanned_bytes = scanned_bytes.saturating_add(bytes_read);
                            skipped_file_count += 1;
                            return Ok(true);
                        }
                        Err(SearchReadError::LimitExceeded) => {
                            stop = StopReason::Bytes;
                            return Ok(false);
                        }
                        Err(SearchReadError::Fault(fault)) => return Err(fault),
                    };
                    if let Some(regex) = &regex {
                        for (line, content) in content.lines().enumerate() {
                            for matched in regex.find_iter(content) {
                                if found.len() >= SEARCH_MATCH_LIMIT {
                                    stop = StopReason::Matches;
                                    return Ok(false);
                                }
                                let excerpt = search_excerpt(content, matched);
                                let matched = json!({
                                    "path": selector,
                                    "line": line + 1,
                                    "text": excerpt.text,
                                    "match_start": excerpt.match_start,
                                    "match_length": excerpt.match_length,
                                    "text_start": excerpt.text_start,
                                    "text_truncated": excerpt.text_truncated
                                });
                                let Some(next_found_bytes) =
                                    next_match_array_size(found_bytes, &matched, found.is_empty())?
                                else {
                                    stop = StopReason::Bytes;
                                    return Ok(false);
                                };
                                found_bytes = next_found_bytes;
                                found.push(matched);
                            }
                        }
                    }
                    Ok(true)
                };
                let traversal_reason = traverse_scope(&scope, &mut visit_file)?; //DeepSeek-V4-flash
                let stopped_because = if stop == StopReason::Complete {
                    //DeepSeek-V4-flash
                    traversal_reason //DeepSeek-V4-flash
                } else {
                    //DeepSeek-V4-flash
                    stop //DeepSeek-V4-flash
                }; //DeepSeek-V4-flash
                let truncated = stopped_because != StopReason::Complete; //DeepSeek-V4-flash
                if matches!(action, Action::Search) {
                    //DeepSeek-V4-flash
                    Ok(json!({ //DeepSeek-V4-flash
                        "matches": found, //DeepSeek-V4-flash
                        "skipped_file_count": skipped_file_count, //DeepSeek-V4-flash
                        "truncated": truncated, //DeepSeek-V4-flash
                        "stopped_because": stopped_because.as_str() //DeepSeek-V4-flash
                    })) //DeepSeek-V4-flash
                } else {
                    //DeepSeek-V4-flash
                    Ok(json!({ //DeepSeek-V4-flash
                        "matches": found, //DeepSeek-V4-flash
                        "truncated": truncated, //DeepSeek-V4-flash
                        "stopped_because": stopped_because.as_str() //DeepSeek-V4-flash
                    })) //DeepSeek-V4-flash
                } //DeepSeek-V4-flash
            } //DeepSeek-V4-flash
            _ => Err(ToolFault::NotFound),
        }
    }

    async fn shell(
        &self,
        request: &Value,
        workspace_lock: tokio::sync::OwnedMutexGuard<()>,
    ) -> Result<Value, ToolFault> {
        if !self.permissions.allow_shell {
            return Err(ToolFault::PermissionDenied);
        }
        let command_text = text(request, "command")?;
        let cwd = match request.get("cwd").and_then(Value::as_str) {
            Some(selector) => self.path(selector, false)?,
            None => self.root.as_ref().clone(),
        };
        let timeout_ms = shell_timeout_ms(request)?; // iws-agent preserve schema-valid timeout values and absent-only defaults 2026-12-05-22-06
        let started = Instant::now();
        let child = self.spawn_shell(command_text, &cwd)?;
        let shell_pid = child.id();
        let (cancel_sender, cancelled) = tokio::sync::oneshot::channel();
        let mut cancellation_guard = ShellCancellationGuard {
            sender: Some(cancel_sender),
        };
        let result = tokio::spawn(run_shell_process(
            child,
            shell_pid,
            timeout_ms,
            started,
            cancelled,
            workspace_lock,
        ))
        .await;
        cancellation_guard.disarm();
        result.map_err(|_| ToolFault::ExecutionFailed)?
    } //DeepSeek-V4-flash

    fn spawn_shell(
        &self,
        command_text: &str,
        cwd: &Path,
    ) -> Result<tokio::process::Child, ToolFault> {
        for program in shell_programs() {
            let mut command = tokio::process::Command::new(*program);
            if cfg!(windows) {
                command.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]);
            } else {
                command.arg("-c");
            }
            command
                .arg(command_text)
                .current_dir(cwd)
                .env_clear()
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true);
            for name in SHELL_ENV_ALLOWLIST {
                if let Some(value) = std::env::var_os(name) {
                    command.env(name, value);
                }
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt as _;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                command.as_std_mut().creation_flags(CREATE_NO_WINDOW);
            }
            if let Ok(child) = command.spawn() {
                return Ok(child);
            }
        }
        Err(ToolFault::ExecutionFailed)
    }
}

struct ShellCancellationGuard {
    sender: Option<tokio::sync::oneshot::Sender<()>>,
}

impl ShellCancellationGuard {
    fn disarm(&mut self) {
        self.sender = None;
    }
}

impl Drop for ShellCancellationGuard {
    fn drop(&mut self) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(());
        }
    }
}

async fn run_shell_process(
    mut child: tokio::process::Child,
    _shell_pid: Option<u32>,
    timeout_ms: u64,
    started: Instant,
    mut cancelled: tokio::sync::oneshot::Receiver<()>,
    _workspace_lock: tokio::sync::OwnedMutexGuard<()>,
) -> Result<Value, ToolFault> {
    #[cfg(windows)]
    let shell_pid = _shell_pid.ok_or(ToolFault::ExecutionFailed)?;
    let stdout = child.stdout.take().ok_or(ToolFault::ExecutionFailed)?;
    let stderr = child.stderr.take().ok_or(ToolFault::ExecutionFailed)?;
    let stdout_sink = Arc::new(Mutex::new(Vec::new()));
    let stderr_sink = Arc::new(Mutex::new(Vec::new()));
    let stdout_overflow = Arc::new(AtomicBool::new(false));
    let stderr_overflow = Arc::new(AtomicBool::new(false));
    let mut capture_tasks = ShellCaptureTasks {
        stdout: tokio::spawn(capture_pipe(
            stdout,
            stdout_sink.clone(),
            stdout_overflow.clone(),
        )),
        stderr: tokio::spawn(capture_pipe(
            stderr,
            stderr_sink.clone(),
            stderr_overflow.clone(),
        )),
    };
    let mut timed_out = false;
    let wait = tokio::select! {
        biased;
        _ = &mut cancelled => {
            if let Err(error) = terminate_timed_out_shell(&mut child).await {
                #[cfg(windows)]
                terminate_exited_shell_descendants(shell_pid).await?;
                return Err(error);
            }
            return Err(ToolFault::ExecutionFailed);
        }
        wait = tokio::time::timeout(Duration::from_millis(timeout_ms), child.wait()) => wait,
    };
    let status = match wait {
        Ok(Ok(status)) => Some(status),
        Ok(Err(_)) => {
            let _ = terminate_timed_out_shell(&mut child).await;
            return Err(ToolFault::ExecutionFailed);
        }
        Err(_) => {
            timed_out = true;
            if terminate_timed_out_shell(&mut child).await.is_err() {
                return Err(ToolFault::ExecutionFailed);
            }
            None
        }
    };
    let stdout_capture = tokio::select! {
        biased;
        _ = &mut cancelled => {
            #[cfg(windows)]
            if !timed_out
                && (!capture_tasks.stdout.is_finished() || !capture_tasks.stderr.is_finished())
            {
                terminate_exited_shell_descendants(shell_pid).await?;
            }
            return Err(ToolFault::ExecutionFailed);
        }
        capture = finish_shell_capture(&mut capture_tasks.stdout) => capture,
    };
    let stdout_capture = stdout_capture?;
    let stderr_capture = tokio::select! {
        biased;
        _ = &mut cancelled => {
            #[cfg(windows)]
            if !timed_out
                && (!capture_tasks.stdout.is_finished() || !capture_tasks.stderr.is_finished())
            {
                terminate_exited_shell_descendants(shell_pid).await?;
            }
            return Err(ToolFault::ExecutionFailed);
        }
        capture = finish_shell_capture(&mut capture_tasks.stderr) => capture,
    };
    let stderr_capture = stderr_capture?;
    #[cfg(windows)]
    if stdout_capture == ShellCaptureOutcome::DrainTimedOut
        || stderr_capture == ShellCaptureOutcome::DrainTimedOut
    {
        terminate_exited_shell_descendants(shell_pid).await?;
    }
    let (stdout, stdout_truncated) = bounded_shell_text(
        //DeepSeek-V4-flash
        stdout_sink.lock().await.clone(), //DeepSeek-V4-flash
        stdout_overflow.load(Ordering::SeqCst) || stdout_capture.is_incomplete(), //DeepSeek-V4-flash
    ); //DeepSeek-V4-flash
    let (stderr, stderr_truncated) = bounded_shell_text(
        //DeepSeek-V4-flash
        stderr_sink.lock().await.clone(), //DeepSeek-V4-flash
        stderr_overflow.load(Ordering::SeqCst) || stderr_capture.is_incomplete(), //DeepSeek-V4-flash
    ); //DeepSeek-V4-flash
    Ok(json!({ //DeepSeek-V4-flash
        "exit_code": status.and_then(|status| status.code()), //DeepSeek-V4-flash
        "stdout": stdout, //DeepSeek-V4-flash
        "stderr": stderr, //DeepSeek-V4-flash
        "stdout_truncated": stdout_truncated, //DeepSeek-V4-flash
        "stderr_truncated": stderr_truncated, //DeepSeek-V4-flash
        "timed_out": timed_out, //DeepSeek-V4-flash
        "duration_ms": u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX) //DeepSeek-V4-flash
    })) //DeepSeek-V4-flash
}

#[async_trait]
impl ToolProvider for WorkspaceTools {
    fn descriptors(&self) -> &[ToolDescriptor] {
        &self.descriptors
    }

    fn is_enabled(&self, tool_id: &str) -> bool {
        let Some(spec) = self.specs.iter().find(|spec| spec.name == tool_id) else {
            return false;
        };
        match spec.action {
            Action::Shell => self.permissions.allow_shell,
            Action::Create | Action::Write | Action::Edit | Action::Patch | Action::Directory => {
                self.permissions.allow_write
            }
            _ => true,
        }
    }

    async fn invoke(&self, tool_id: &str, request: Value) -> Result<Value, ToolFault> {
        self.invoke_in("default", tool_id, request).await
    }

    async fn invoke_in(
        &self,
        scope: &str,
        tool_id: &str,
        request: Value,
    ) -> Result<Value, ToolFault> {
        if scope.trim().is_empty() || scope.len() > 256 {
            return Err(ToolFault::LimitExceeded);
        }
        crate::serialized_json_size(&request, RESULT_LIMIT)?;
        let index = self
            .specs
            .iter()
            .position(|spec| spec.name == tool_id)
            .ok_or(ToolFault::NotFound)?;
        let action = self.specs[index].action;
        if !jsonschema::is_valid(&self.descriptors[index].request_schema, &request) {
            return Err(ToolFault::InvalidRequest);
        }
        let result = match action {
            Action::Shell => {
                let workspace_lock = self.files.clone().lock_owned().await;
                self.shell(&request, workspace_lock).await?
            }
            Action::Read
            | Action::Write
            | Action::Create
            | Action::Edit
            | Action::Patch
            | Action::List
            | Action::Directory
            | Action::Find
            | Action::Search => {
                let tools = self.clone();
                run_locked_blocking(Arc::clone(&self.files), move || {
                    tools.filesystem(action, &request)
                })
                .await?
            }
            Action::Time => {
                let elapsed = SystemTime::now() // iws-agent retain the current wall-clock time for the declared Time result 2026-12-05-22-52
                    .duration_since(UNIX_EPOCH) // iws-agent preserve the existing pre-epoch failure behavior 2026-12-05-22-52
                    .map_err(|_| ToolFault::ExecutionFailed)?; // iws-agent keep clock errors explicit 2026-12-05-22-52
                json!({"unix_ms": unix_ms(elapsed)?}) // iws-agent reject milliseconds outside the declared u64 result range 2026-12-05-22-52
            }
        };
        crate::serialized_json_size(&result, RESULT_LIMIT)?;
        Ok(result)
    }
}

async fn run_locked_blocking<T, F>(files: Arc<Mutex<()>>, operation: F) -> Result<T, ToolFault>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, ToolFault> + Send + 'static,
{
    let files = files.lock_owned().await;
    tokio::task::spawn_blocking(move || {
        let _files = files;
        operation()
    })
    .await
    .map_err(|_| ToolFault::ExecutionFailed)?
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, ToolFault> {
    value[key].as_str().ok_or(ToolFault::InvalidRequest)
}

fn unsigned_json_integer(value: &Value) -> Option<u64> { // iws-agent align JSON Schema integer values with exact u64 parsing 2026-12-05-22-06
    let number = value.as_number()?; // iws-agent reject nonnumeric JSON values 2026-12-05-22-06
    if let Some(integer) = number.as_u64() { // iws-agent preserve exact unsigned integer values 2026-12-05-22-06
        return Some(integer); // iws-agent return already exact u64 values 2026-12-05-22-06
    } // iws-agent finish exact integer fast path 2026-12-05-22-06
    let value = number.as_f64()?; // iws-agent inspect schema-valid decimal representations 2026-12-05-22-06
    if !value.is_finite() // iws-agent reject non-finite numeric values 2026-12-05-22-06
        || value < 0.0 // iws-agent reject negative integer values 2026-12-05-22-06
        || value.fract() != 0.0 // iws-agent reject fractional values 2026-12-05-22-06
        || value >= 18_446_744_073_709_551_616.0 // iws-agent exclude the first value above u64::MAX 2026-12-05-22-06
    { // iws-agent begin bounded conversion rejection 2026-12-05-22-06
        return None; // iws-agent reject unrepresentable integer values 2026-12-05-22-06
    } // iws-agent finish bounded conversion rejection 2026-12-05-22-06
    let integer = value as u64; // iws-agent convert only the validated exact integer 2026-12-05-22-06
    (integer as f64 == value).then_some(integer) // iws-agent require a lossless numeric round trip 2026-12-05-22-06
} // iws-agent finish exact unsigned JSON integer parsing 2026-12-05-22-06

fn shell_timeout_ms(request: &Value) -> Result<u64, ToolFault> { // iws-agent distinguish missing timeout from invalid integer input 2026-12-05-22-06
    let timeout_ms = match request.get("timeout_ms") { // iws-agent apply the timeout default only when omitted 2026-12-05-22-06
        Some(value) => unsigned_json_integer(value).ok_or(ToolFault::InvalidRequest)?, // iws-agent parse schema-valid integer representations 2026-12-05-22-06
        None => SHELL_TIMEOUT_DEFAULT_MS, // iws-agent preserve the documented omitted-timeout default 2026-12-05-22-06
    }; // iws-agent finish timeout input parsing 2026-12-05-22-06
    if (SHELL_TIMEOUT_MIN_MS..=SHELL_TIMEOUT_MAX_MS).contains(&timeout_ms) { // iws-agent enforce the documented timeout interval 2026-12-05-22-06
        Ok(timeout_ms) // iws-agent return a validated shell timeout 2026-12-05-22-06
    } else { // iws-agent handle out-of-range timeout values 2026-12-05-22-06
        Err(ToolFault::InvalidRequest) // iws-agent reject out-of-range timeout values 2026-12-05-22-06
    } // iws-agent finish shell timeout validation 2026-12-05-22-06
} // iws-agent finish shell timeout parsing 2026-12-05-22-06

fn unix_ms(d: Duration) -> Result<u64, ToolFault> { // iws-agent guard time range 2026-12-05-22-52
    u64::try_from(d.as_millis()).map_err(|_| ToolFault::LimitExceeded) // iws-agent reject lossy millisecond narrowing explicitly 2026-12-05-22-52
} // iws-agent finish checked Unix-millisecond conversion 2026-12-05-22-52

#[derive(Clone, Copy, Debug, Eq, PartialEq)] //DeepSeek-V4-flash
enum StopReason {
    //DeepSeek-V4-flash
    Complete, //DeepSeek-V4-flash
    Matches,  //DeepSeek-V4-flash
    Entries,  //DeepSeek-V4-flash
    Bytes,    //DeepSeek-V4-flash
} //DeepSeek-V4-flash

fn next_match_array_size(
    current_size: usize,
    matched: &Value,
    is_first: bool,
) -> Result<Option<usize>, ToolFault> {
    let matched_size = match crate::serialized_json_size(matched, SEARCH_RESULT_BYTE_LIMIT) {
        Ok(size) => size,
        Err(ToolFault::LimitExceeded) => return Ok(None),
        Err(error) => return Err(error),
    };
    let separator_size = usize::from(!is_first);
    let Some(next_size) = current_size
        .checked_add(separator_size)
        .and_then(|size| size.checked_add(matched_size))
        .filter(|size| *size <= SEARCH_RESULT_BYTE_LIMIT)
    else {
        return Ok(None);
    };
    Ok(Some(next_size))
}

impl StopReason {
    //DeepSeek-V4-flash
    fn as_str(self) -> &'static str {
        //DeepSeek-V4-flash
        match self {
            //DeepSeek-V4-flash
            Self::Complete => "complete", //DeepSeek-V4-flash
            Self::Matches => "matches",   //DeepSeek-V4-flash
            Self::Entries => "entries",   //DeepSeek-V4-flash
            Self::Bytes => "bytes",       //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
} //DeepSeek-V4-flash

/// Walk `scope` depth-first, calling `visit_file` for every visible file. //DeepSeek-V4-flash
/// `visit_file` returns false to stop early (the caller records why). The walk //DeepSeek-V4-flash
/// stops on the traversal-entry budget and reports that instead of failing, so //DeepSeek-V4-flash
/// a large workspace yields bounded partial results rather than an error. //DeepSeek-V4-flash
fn traverse_scope(
    //DeepSeek-V4-flash
    scope: &Path,                                                 //DeepSeek-V4-flash
    mut visit_file: impl FnMut(&Path) -> Result<bool, ToolFault>, //DeepSeek-V4-flash
) -> Result<StopReason, ToolFault> {
    //DeepSeek-V4-flash
    let mut pending_directories = vec![scope.to_path_buf()]; //DeepSeek-V4-flash
    let mut scanned_entries = 0usize; //DeepSeek-V4-flash

    while let Some(directory) = pending_directories.pop() {
        //DeepSeek-V4-flash
        for entry in std::fs::read_dir(directory).map_err(|_| ToolFault::ReadFailed)? {
            //DeepSeek-V4-flash
            let entry = entry.map_err(|_| ToolFault::ReadFailed)?; //DeepSeek-V4-flash
            scanned_entries += 1; //DeepSeek-V4-flash
            if scanned_entries > TRAVERSAL_ENTRY_LIMIT {
                //DeepSeek-V4-flash
                return Ok(StopReason::Entries); //DeepSeek-V4-flash
            } //DeepSeek-V4-flash

            let file_name = entry.file_name(); //DeepSeek-V4-flash
            if blocked(Path::new(&file_name)) {
                //DeepSeek-V4-flash
                continue; //DeepSeek-V4-flash
            } //DeepSeek-V4-flash

            let file_type = entry.file_type().map_err(|_| ToolFault::ReadFailed)?; //DeepSeek-V4-flash
            let path = entry.path(); //DeepSeek-V4-flash
            if file_type.is_dir() {
                //DeepSeek-V4-flash
                pending_directories.push(path); //DeepSeek-V4-flash
            } else if file_type.is_file() && !visit_file(&path)? {
                //DeepSeek-V4-flash
                return Ok(StopReason::Matches); //DeepSeek-V4-flash
            } //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    Ok(StopReason::Complete) //DeepSeek-V4-flash
} //DeepSeek-V4-flash

fn blocked(path: &Path) -> bool {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .any(|name| {
            name.starts_with(".env")
                || name.ends_with(".pem")
                || name.ends_with(".key")
                || name.contains(':')
                || matches!(
                    name.as_str(),
                    ".git"
                        | ".ssh"
                        | ".aws"
                        | ".venv"
                        | "target"
                        | "node_modules"
                        | "credentials"
                        | "secrets"
                )
        })
}

fn shell_programs() -> &'static [&'static str] {
    //DeepSeek-V4-flash
    if cfg!(windows) {
        //DeepSeek-V4-flash
        &["pwsh", "powershell.exe"] //DeepSeek-V4-flash
    } else {
        //DeepSeek-V4-flash
        &["sh"] //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
} //DeepSeek-V4-flash

#[cfg(windows)]
async fn terminate_shell_tree(pid: u32) -> Result<(), ToolFault> {
    let system_root = std::env::var_os("SystemRoot").ok_or(ToolFault::ExecutionFailed)?;
    let mut command = tokio::process::Command::new(
        PathBuf::from(system_root.clone())
            .join("System32")
            .join("taskkill.exe"),
    );
    command
        .args(["/T", "/F", "/PID"])
        .arg(pid.to_string())
        .env_clear()
        .env("SystemRoot", &system_root)
        .env("WINDIR", &system_root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.as_std_mut().creation_flags(CREATE_NO_WINDOW);

    let status = tokio::time::timeout(SHELL_DRAIN_GRACE, command.status())
        .await
        .map_err(|_| ToolFault::ExecutionFailed)?
        .map_err(|_| ToolFault::ExecutionFailed)?;
    if status.success() {
        Ok(())
    } else {
        Err(ToolFault::ExecutionFailed)
    }
}

#[cfg(windows)]
async fn terminate_exited_shell_descendants(root_pid: u32) -> Result<(), ToolFault> {
    let system_root = std::env::var_os("SystemRoot").ok_or(ToolFault::ExecutionFailed)?;
    let powershell = PathBuf::from(system_root.clone())
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    let script = format!(
        "$rootProcessId = [uint32]{root_pid};\n{}",
        r#"
$deadline = [DateTime]::UtcNow.AddMilliseconds(1500)
$known = [System.Collections.Generic.HashSet[uint32]]::new()
$parentById = [System.Collections.Generic.Dictionary[uint32, uint32]]::new()
[void]$known.Add($rootProcessId)
$found = $false
while ([DateTime]::UtcNow -lt $deadline) {
    $processes = @(Get-CimInstance -ClassName Win32_Process -ErrorAction Stop)
    $new = [System.Collections.Generic.List[uint32]]::new()
    $added = $true
    while ($added) {
        $added = $false
        foreach ($process in $processes) {
            $processId = [uint32]$process.ProcessId
            $parentId = [uint32]$process.ParentProcessId
            if ($processId -ne $rootProcessId -and $known.Contains($parentId) -and $known.Add($processId)) {
                $parentById.Add($processId, $parentId)
                $new.Add($processId)
                $found = $true
                $added = $true
            }
        }
    }

    $new.Reverse()
    foreach ($processId in $new) {
        $candidate = Get-CimInstance -ClassName Win32_Process -Filter "ProcessId = $processId" -ErrorAction Stop
        if ($null -ne $candidate -and [uint32]$candidate.ParentProcessId -eq [uint32]$parentById[$processId]) {
            Stop-Process -Id ([int]$processId) -Force -ErrorAction Stop
        }
    }

    $current = @(Get-CimInstance -ClassName Win32_Process -ErrorAction Stop)
    $remaining = @($current | Where-Object {
        $processId = [uint32]$_.ProcessId
        $parentId = [uint32]$_.ParentProcessId
        $parentById.ContainsKey($processId) -and [uint32]$parentById[$processId] -eq $parentId
    })
    if ($found -and $remaining.Count -eq 0) {
        exit 0
    }
    Start-Sleep -Milliseconds 10
}
exit 1
"#
    );
    let mut command = tokio::process::Command::new(powershell);
    command
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(script)
        .env_clear()
        .env("SystemRoot", &system_root)
        .env("WINDIR", &system_root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.as_std_mut().creation_flags(CREATE_NO_WINDOW);

    let status = tokio::time::timeout(SHELL_TREE_CLEANUP_GRACE, command.status())
        .await
        .map_err(|_| ToolFault::ExecutionFailed)?
        .map_err(|_| ToolFault::ExecutionFailed)?;
    if status.success() {
        Ok(())
    } else {
        Err(ToolFault::ExecutionFailed)
    }
}

async fn terminate_timed_out_shell(child: &mut tokio::process::Child) -> Result<(), ToolFault> {
    #[cfg(windows)]
    {
        let pid = child.id().ok_or(ToolFault::ExecutionFailed)?;
        if terminate_shell_tree(pid).await.is_err() {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(SHELL_DRAIN_GRACE, child.wait()).await;
            return Err(ToolFault::ExecutionFailed);
        }
    }

    #[cfg(not(windows))]
    child.start_kill().map_err(|_| ToolFault::ExecutionFailed)?;

    match tokio::time::timeout(SHELL_DRAIN_GRACE, child.wait()).await {
        Ok(Ok(_)) => Ok(()),
        _ => {
            let _ = child.start_kill();
            Err(ToolFault::ExecutionFailed)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ShellCaptureOutcome {
    Complete,
    ReadFailed,
    DrainTimedOut,
}

struct ShellCaptureTasks {
    stdout: tokio::task::JoinHandle<ShellCaptureOutcome>,
    stderr: tokio::task::JoinHandle<ShellCaptureOutcome>,
}

impl Drop for ShellCaptureTasks {
    fn drop(&mut self) {
        self.stdout.abort();
        self.stderr.abort();
    }
}

impl ShellCaptureOutcome {
    fn is_incomplete(self) -> bool {
        self != Self::Complete
    }
}

async fn capture_pipe(
    //DeepSeek-V4-flash
    mut pipe: impl tokio::io::AsyncRead + Unpin, //DeepSeek-V4-flash
    sink: Arc<Mutex<Vec<u8>>>,                   //DeepSeek-V4-flash
    overflow: Arc<AtomicBool>,                   //DeepSeek-V4-flash
) -> ShellCaptureOutcome {
    //DeepSeek-V4-flash
    let mut buffer = [0u8; 8192]; //DeepSeek-V4-flash
    loop {
        //DeepSeek-V4-flash
        match pipe.read(&mut buffer).await {
            //DeepSeek-V4-flash
            Ok(0) => return ShellCaptureOutcome::Complete, //DeepSeek-V4-flash
            Err(_) => return ShellCaptureOutcome::ReadFailed, //DeepSeek-V4-flash
            Ok(read) => {
                //DeepSeek-V4-flash
                let mut sink = sink.lock().await; //DeepSeek-V4-flash
                let remaining = SHELL_CAPTURE_BYTE_LIMIT.saturating_sub(sink.len()); //DeepSeek-V4-flash
                if read > remaining {
                    //DeepSeek-V4-flash
                    sink.extend_from_slice(&buffer[..remaining]); //DeepSeek-V4-flash
                    overflow.store(true, Ordering::SeqCst); //DeepSeek-V4-flash
                } else {
                    //DeepSeek-V4-flash
                    sink.extend_from_slice(&buffer[..read]); //DeepSeek-V4-flash
                } //DeepSeek-V4-flash
            } //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
} //DeepSeek-V4-flash

async fn finish_shell_capture(
    task: &mut tokio::task::JoinHandle<ShellCaptureOutcome>,
) -> Result<ShellCaptureOutcome, ToolFault> {
    match tokio::time::timeout(SHELL_DRAIN_GRACE, &mut *task).await {
        Ok(Ok(outcome)) => Ok(outcome),
        Ok(Err(_)) => Err(ToolFault::ExecutionFailed),
        Err(_) => {
            task.abort();
            match tokio::time::timeout(SHELL_DRAIN_GRACE, &mut *task).await {
                Ok(Ok(outcome)) => Ok(outcome),
                Ok(Err(error)) if error.is_cancelled() => Ok(ShellCaptureOutcome::DrainTimedOut),
                _ => Err(ToolFault::ExecutionFailed),
            }
        }
    }
}

/// Keep a bounded prefix that still fits the declared JSON string bound, so a
/// stream full of escape-heavy bytes cannot make the whole result unencodable.
fn bounded_shell_text(bytes: Vec<u8>, already_truncated: bool) -> (String, bool) {
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let encoded_fits = |candidate: &str| {
        serde_json::to_string(candidate)
            .map(|encoded| encoded.len() <= SHELL_OUTPUT_BYTE_LIMIT)
            .unwrap_or(false)
    };
    if encoded_fits(&text) {
        return (text, already_truncated);
    }
    let characters = text.chars().collect::<Vec<_>>(); //DeepSeek-V4-flash
    let (mut low, mut high) = (0usize, characters.len()); //DeepSeek-V4-flash
    while low < high {
        //DeepSeek-V4-flash
        let middle = low + (high - low + 1) / 2; //DeepSeek-V4-flash
        let candidate = characters[..middle].iter().collect::<String>(); //DeepSeek-V4-flash
        if encoded_fits(&candidate) {
            //DeepSeek-V4-flash
            low = middle; //DeepSeek-V4-flash
        } else {
            //DeepSeek-V4-flash
            high = middle - 1; //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
    } //DeepSeek-V4-flash
    (characters[..low].iter().collect(), true) //DeepSeek-V4-flash
} //DeepSeek-V4-flash

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn workspace_result_contracts_match_bounded_outputs() {
        for kind in [
            ToolSet::Claude,
            ToolSet::Codex,
            ToolSet::Copilot,
            ToolSet::Grok,
        ] {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("seed.txt"), "needle\nsecond\n").unwrap();
            let tools = WorkspaceTools::open(
                kind,
                root.path(),
                ToolPermissions {
                    allow_write: true,
                    allow_shell: false,
                },
            )
            .unwrap();

            for (index, (spec, descriptor)) in
                tools.specs.iter().zip(&tools.descriptors).enumerate()
            {
                let result = match spec.action {
                    Action::Read => tools
                        .invoke(spec.name, json!({"path": "seed.txt"}))
                        .await
                        .unwrap(),
                    Action::Write => tools
                        .invoke(
                            spec.name,
                            json!({"path": format!("write-{index}.txt"), "content": "payload"}),
                        )
                        .await
                        .unwrap(),
                    Action::Create => tools
                        .invoke(
                            spec.name,
                            json!({"path": format!("create-{index}.txt"), "content": "payload"}),
                        )
                        .await
                        .unwrap(),
                    Action::Edit => {
                        let path = format!("edit-{index}.txt");
                        std::fs::write(root.path().join(&path), "before\n").unwrap();
                        tools
                            .invoke(
                                spec.name,
                                json!({"path": path, "old_string": "before", "new_string": "after"}),
                            )
                            .await
                            .unwrap()
                    }
                    Action::Patch => {
                        let path = format!("patch-{index}.txt");
                        std::fs::write(root.path().join(&path), "before\n").unwrap();
                        let patch = diffy::create_patch("before\n", "after\n").to_string();
                        tools
                            .invoke(spec.name, json!({"path": path, "patch": patch}))
                            .await
                            .unwrap()
                    }
                    Action::List => tools.invoke(spec.name, json!({"path": "."})).await.unwrap(),
                    Action::Directory => tools
                        .invoke(spec.name, json!({"path": format!("directory-{index}")}))
                        .await
                        .unwrap(),
                    Action::Find => tools
                        .invoke(spec.name, json!({"pattern": "*.txt"}))
                        .await
                        .unwrap(),
                    Action::Search => tools
                        .invoke(spec.name, json!({"query": "needle"}))
                        .await
                        .unwrap(),
                    Action::Shell => json!({
                        "exit_code": null,
                        "stdout": "",
                        "stderr": "",
                        "stdout_truncated": false,
                        "stderr_truncated": false,
                        "timed_out": false,
                        "duration_ms": 0
                    }),
                    Action::Time => tools.invoke(spec.name, json!({})).await.unwrap(),
                };
                assert!(
                    jsonschema::is_valid(&descriptor.result_schema, &result),
                    "{} returned a result outside its contract: {result}",
                    descriptor.tool_id
                );

                let malformed = match spec.action {
                    Action::Read => {
                        json!({"content": false, "start_line": 1, "total_lines": 1})
                    }
                    Action::Write | Action::Create | Action::Edit | Action::Patch => {
                        json!({"written_bytes": "7"})
                    }
                    Action::Directory => json!({"created": false}),
                    Action::List => json!({"entries": [1], "skipped_entry_count": 0}), // iws-agent isolate malformed entry validation from omission reporting 2027-01-01-19-00
                    Action::Find => json!({"matches": [{"path": false}]}),
                    Action::Search => {
                        json!({"matches": [{"path": false, "line": 1, "text": "needle", "match_start": 0, "match_length": 6, "text_start": 0, "text_truncated": false}], "skipped_file_count": 0})
                    }
                    Action::Shell => json!({"exit_code": "0", "stdout": "", "stderr": ""}),
                    Action::Time => json!({"unix_ms": "0"}),
                };
                assert!(
                    !jsonschema::is_valid(&descriptor.result_schema, &malformed),
                    "{} accepted a malformed result: {malformed}",
                    descriptor.tool_id
                );
                let mut missing_required = result.clone();
                let required = descriptor.result_schema["required"]
                    .as_array()
                    .expect("workspace result schemas require fields");
                let field = required[0]
                    .as_str()
                    .expect("required field names are strings");
                assert!(
                    missing_required
                        .as_object_mut()
                        .unwrap()
                        .remove(field)
                        .is_some()
                );
                assert!(
                    !jsonschema::is_valid(&descriptor.result_schema, &missing_required),
                    "{} accepted a result missing {field}",
                    descriptor.tool_id
                );
                let mut extra_field = result.clone();
                extra_field["unexpected"] = json!(true);
                assert!(
                    !jsonschema::is_valid(&descriptor.result_schema, &extra_field),
                    "{} accepted an unexpected result field",
                    descriptor.tool_id
                );
                let expected_version = match spec.action {
                    Action::List => "4", // iws-agent keep the tested List contract version current 2027-01-01-19-00
                    Action::Find => "7", // iws-agent keep the tested Find contract version current 2026-12-31-19-25
                    Action::Search => "11", // iws-agent keep the tested Search contract version current 2026-12-31-19-25
                    Action::Shell => "5",
                    _ => "2",
                };
                assert_eq!(
                    descriptor.version, expected_version,
                    "{}",
                    descriptor.tool_id
                );
            }
        }
    }

    #[tokio::test]
    async fn workspace_search_reports_match_offsets_and_bounded_excerpts() {
        let root = tempfile::tempdir().unwrap();
        let exact_multibyte_line = format!("needle{}", "é".repeat(SEARCH_TEXT_LIMIT - 6));
        let over_limit_multibyte_line = format!("needle{}", "é".repeat(SEARCH_TEXT_LIMIT - 5));
        let late_match_line = format!("{}needle", "é".repeat(SEARCH_TEXT_LIMIT));
        let long_match_line = "λ".repeat(SEARCH_TEXT_LIMIT + 88);
        std::fs::write(root.path().join("short.txt"), "needle short").unwrap();
        std::fs::write(root.path().join("exact.txt"), &exact_multibyte_line).unwrap();
        std::fs::write(root.path().join("over.txt"), &over_limit_multibyte_line).unwrap();
        std::fs::write(root.path().join("late.txt"), &late_match_line).unwrap();
        std::fs::write(root.path().join("long.txt"), &long_match_line).unwrap();

        for (kind, search_tool) in [
            (ToolSet::Claude, "Grep"),
            (ToolSet::Codex, "grep_search"),
            (ToolSet::Copilot, "grep_search"),
            (ToolSet::Grok, "grep_search"),
        ] {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let result = tools
                .invoke(search_tool, json!({"query": "needle"}))
                .await
                .unwrap();
            assert!(jsonschema::is_valid(
                &tools.descriptors[tools
                    .specs
                    .iter()
                    .position(|spec| spec.name == search_tool)
                    .unwrap()]
                .result_schema,
                &result
            ));

            let matches = result["matches"].as_array().unwrap();
            assert_eq!(matches.len(), 4);
            let find_match = |path: &str| {
                matches
                    .iter()
                    .find(|item| item["path"].as_str() == Some(path))
                    .unwrap_or_else(|| panic!("missing search result for {path}"))
            };
            for (path, line, match_start, text_start, match_length, truncated) in [
                ("short.txt", "needle short", 0, 0, 6, false),
                ("exact.txt", exact_multibyte_line.as_str(), 0, 0, 6, false),
                (
                    "over.txt",
                    over_limit_multibyte_line.as_str(),
                    0,
                    0,
                    6,
                    true,
                ),
                (
                    "late.txt",
                    late_match_line.as_str(),
                    SEARCH_TEXT_LIMIT,
                    6,
                    6,
                    true,
                ),
            ] {
                let item = find_match(path);
                let excerpt = item["text"].as_str().unwrap();
                let expected_excerpt = line
                    .chars()
                    .skip(text_start)
                    .take(SEARCH_TEXT_LIMIT)
                    .collect::<String>();
                assert_eq!(excerpt, expected_excerpt, "{path}");
                assert_eq!(
                    excerpt.chars().count(),
                    line.chars()
                        .count()
                        .saturating_sub(text_start)
                        .min(SEARCH_TEXT_LIMIT),
                    "{path}"
                );
                assert_eq!(item["match_start"], json!(match_start), "{path}");
                assert_eq!(item["match_length"], json!(match_length), "{path}");
                assert_eq!(item["text_start"], json!(text_start), "{path}");
                assert_eq!(item["text_truncated"], json!(truncated), "{path}");
            }

            let long_match = tools
                .invoke(search_tool, json!({"query": "λ+"}))
                .await
                .unwrap();
            let long_item = &long_match["matches"][0];
            assert_eq!(long_match["matches"].as_array().unwrap().len(), 1);
            assert_eq!(long_item["match_start"], 0);
            assert_eq!(long_item["match_length"], SEARCH_TEXT_LIMIT + 88);
            assert_eq!(long_item["text_start"], 0);
            assert_eq!(
                long_item["text"],
                json!(
                    long_match_line
                        .chars()
                        .take(SEARCH_TEXT_LIMIT)
                        .collect::<String>()
                )
            );
            assert_eq!(long_item["text_truncated"], true);
        }
    }

    #[tokio::test]
    async fn workspace_search_returns_each_match_on_a_line() {
        let root = tempfile::tempdir().unwrap();
        let line = "λneedle and needle";
        std::fs::write(root.path().join("multiple.txt"), line).unwrap();
        let tool_sets = [
            (ToolSet::Claude, "Grep"),
            (ToolSet::Codex, "grep_search"),
            (ToolSet::Copilot, "grep_search"),
            (ToolSet::Grok, "grep_search"),
        ];

        for (kind, search_tool) in tool_sets {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let result = tools
                .invoke(search_tool, json!({"query": "needle"}))
                .await
                .unwrap();
            let matches = result["matches"].as_array().unwrap();

            assert_eq!(matches.len(), 2, "{kind:?}");
            for (matched, expected_start) in matches.iter().zip([1, 12]) {
                assert_eq!(matched["path"], json!("multiple.txt"), "{kind:?}");
                assert_eq!(matched["line"], json!(1), "{kind:?}");
                assert_eq!(matched["text"], json!(line), "{kind:?}");
                assert_eq!(matched["match_start"], json!(expected_start), "{kind:?}");
                assert_eq!(matched["match_length"], json!(6), "{kind:?}");
                assert_eq!(matched["text_start"], json!(0), "{kind:?}");
                assert_eq!(matched["text_truncated"], json!(false), "{kind:?}");
            }
        }
    }

    #[test]
    fn workspace_result_schemas_enforce_output_bounds() {
        let too_many = |limit: usize| {
            (0..=limit)
                .map(|index| json!({"path": format!("file-{index}.txt")}))
                .collect::<Vec<_>>()
        };
        let cases = [
            (
                Action::Read,
                json!({"content": "x".repeat(FILE_LIMIT + 1), "start_line": 1, "total_lines": 1}),
            ),
            (Action::Write, json!({"written_bytes": FILE_LIMIT + 1})),
            (
                Action::List,
                json!({"entries": vec!["file.txt"; DIRECTORY_ENTRY_LIMIT + 1], "skipped_entry_count": 0}), // iws-agent verify List still rejects oversized entry arrays 2027-01-01-19-00
            ),
            ( // iws-agent test the omission-count result ceiling 2027-01-01-19-00
                Action::List, // iws-agent select the List schema for count validation 2027-01-01-19-00
                json!({"entries": [], "skipped_entry_count": LIST_SCAN_ENTRY_LIMIT + 1}), // iws-agent enforce the bounded skipped-entry result count 2027-01-01-19-00
            ), // iws-agent finish the skipped-entry result ceiling case 2027-01-01-19-00
            ( // iws-agent test that List requires omission reporting 2027-01-01-19-00
                Action::List, // iws-agent select the List schema for missing-field validation 2027-01-01-19-00
                json!({"entries": []}), // iws-agent require listing results to disclose skipped names 2027-01-01-19-00
            ), // iws-agent finish the required omission-count case 2027-01-01-19-00
            (
                Action::Find,
                json!({"matches": too_many(SEARCH_MATCH_LIMIT), "truncated": false, "stopped_because": "complete"}),
            ),
            (
                Action::Search,
                json!({"matches": too_many(SEARCH_MATCH_LIMIT), "skipped_file_count": 0, "truncated": false, "stopped_because": "complete"}),
            ),
            (
                Action::Search,
                json!({"matches": [], "skipped_file_count": 0, "truncated": false, "stopped_because": "exhausted"}),
            ),
            (
                Action::Search,
                json!({"matches": [{"path": "file.txt", "line": 1, "text": "x".repeat(SEARCH_TEXT_LIMIT + 1), "match_start": 0, "match_length": 1, "text_start": 0, "text_truncated": true}], "skipped_file_count": 0, "truncated": false, "stopped_because": "complete"}),
            ),
            (
                Action::Search,
                json!({"matches": [{"path": "file.txt", "line": FILE_LIMIT + 1, "text": "x", "match_start": 0, "match_length": 1, "text_start": 0, "text_truncated": false}], "skipped_file_count": 0, "truncated": false, "stopped_because": "complete"}),
            ),
            (
                Action::Search,
                json!({"matches": [{"path": "file.txt", "line": 1, "text": "x", "match_start": FILE_LIMIT + 1, "match_length": 1, "text_start": 0, "text_truncated": false}], "skipped_file_count": 0, "truncated": false, "stopped_because": "complete"}),
            ),
            (
                Action::Search,
                json!({"matches": [{"path": "file.txt", "line": 1, "text": "x", "match_start": 0, "match_length": FILE_LIMIT + 1, "text_start": 0, "text_truncated": false}], "skipped_file_count": 0, "truncated": false, "stopped_because": "complete"}),
            ),
            (
                Action::Search,
                json!({"matches": [{"path": "file.txt", "line": 1, "text": "x", "match_start": 0, "match_length": 1, "text_start": FILE_LIMIT + 1, "text_truncated": false}], "skipped_file_count": 0, "truncated": false, "stopped_because": "complete"}),
            ),
            // A result that omits the mandatory truncation fields is rejected.
            (
                Action::Search,
                json!({"matches": [], "skipped_file_count": 0}),
            ),
            (Action::Find, json!({"matches": [], "truncated": false})),
            (
                Action::Find,
                json!({"matches": [], "truncated": false, "stopped_because": "exhausted"}),
            ),
            (Action::Find, json!({"matches": []})),
            (
                Action::Search,
                json!({"matches": [], "skipped_file_count": TRAVERSAL_ENTRY_LIMIT + 1, "truncated": false, "stopped_because": "complete"}),
            ),
            (
                Action::Shell,
                json!({
                    "exit_code": 0,
                    "stdout": "x".repeat(SHELL_OUTPUT_BYTE_LIMIT + 1),
                    "stderr": "",
                    "stdout_truncated": true,
                    "stderr_truncated": false,
                    "timed_out": false,
                    "duration_ms": 1
                }),
            ),
            (
                Action::Shell,
                json!({
                    "exit_code": 0,
                    "stdout": "",
                    "stderr": "",
                    "stdout_truncated": "false",
                    "stderr_truncated": false,
                    "timed_out": false,
                    "duration_ms": 1
                }),
            ),
            (Action::Time, json!({"unix_ms": -1})),
        ];

        for (action, result) in cases {
            let schema = result_schema(action);
            assert!(
                !jsonschema::is_valid(&schema, &result),
                "{action:?} accepted an over-limit result: {result}"
            );
        }
    }

    #[tokio::test]
    async fn workspace_request_and_result_size_checks_respect_exact_limit() {
        let root = tempfile::tempdir().unwrap();
        let tools = WorkspaceTools::open(ToolSet::Copilot, root.path(), ToolPermissions::default())
            .unwrap();

        let shell_tool = tools
            .specs
            .iter()
            .find(|spec| matches!(spec.action, Action::Shell))
            .unwrap()
            .name;
        let empty_request = json!({"command": ""});
        let request_overhead = serde_json::to_vec(&empty_request).unwrap().len();
        let exact_request = json!({
            "command": "é".repeat((RESULT_LIMIT - request_overhead) / 2)
        });
        assert_eq!(
            serde_json::to_vec(&exact_request).unwrap().len(),
            RESULT_LIMIT
        );
        assert_eq!(
            tools.invoke(shell_tool, exact_request).await,
            Err(ToolFault::PermissionDenied),
            "an exact-limit request should pass size and schema validation"
        );

        let oversized_request = json!({
            "command": "é".repeat((RESULT_LIMIT - request_overhead) / 2 + 1)
        });
        assert_eq!(
            serde_json::to_vec(&oversized_request).unwrap().len(),
            RESULT_LIMIT + 2
        );
        assert_eq!(
            tools.invoke(shell_tool, oversized_request).await,
            Err(ToolFault::LimitExceeded)
        );

        let read_tool = tools
            .specs
            .iter()
            .find(|spec| matches!(spec.action, Action::Read))
            .unwrap()
            .name;
        let empty_result = json!({"content": "", "start_line": 1, "total_lines": 1});
        let result_overhead = serde_json::to_vec(&empty_result).unwrap().len();
        let exact_content = "x".repeat(RESULT_LIMIT - result_overhead);
        std::fs::write(root.path().join("bounded.txt"), &exact_content).unwrap();
        let exact_result = tools
            .invoke(read_tool, json!({"path": "bounded.txt"}))
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_vec(&exact_result).unwrap().len(),
            RESULT_LIMIT
        );

        std::fs::write(root.path().join("bounded.txt"), format!("{exact_content}x")).unwrap();
        assert_eq!(
            tools
                .invoke(read_tool, json!({"path": "bounded.txt"}))
                .await,
            Err(ToolFault::LimitExceeded)
        );
    }

    #[tokio::test] //DeepSeek-V4-flash
    async fn workspace_search_reports_bounded_match_truncation() {
        //DeepSeek-V4-flash
        let root = tempfile::tempdir().unwrap();
        for index in 0..SEARCH_MATCH_LIMIT {
            std::fs::write(root.path().join(format!("file-{index:03}.txt")), "").unwrap();
        }
        std::fs::write(
            root.path().join("search.txt"),
            "a\n".repeat(SEARCH_MATCH_LIMIT),
        )
        .unwrap();
        let tool_sets = [
            (ToolSet::Claude, "Glob", "Grep"),
            (ToolSet::Codex, "search_files", "grep_search"),
            (ToolSet::Copilot, "file_search", "grep_search"),
            (ToolSet::Grok, "search_files", "grep_search"),
        ];

        for (kind, find_tool, search_tool) in tool_sets {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let find_descriptor = tools
                .descriptors
                .iter()
                .find(|descriptor| descriptor.tool_id == find_tool)
                .unwrap();
            let find_result = tools
                .invoke(find_tool, json!({"pattern": "file-*.txt"}))
                .await
                .expect("exactly the match limit remains a complete result");
            let search_result = tools
                .invoke(search_tool, json!({"query": "a"}))
                .await
                .expect("exactly the match limit remains a complete result");
            assert_eq!(
                find_result["matches"].as_array().unwrap().len(),
                SEARCH_MATCH_LIMIT
            );
            assert_eq!(
                search_result["matches"].as_array().unwrap().len(),
                SEARCH_MATCH_LIMIT
            );
            assert_eq!(find_result["truncated"], json!(false), "{kind:?}");
            assert_eq!(
                find_result["stopped_because"],
                json!("complete"),
                "{kind:?}"
            );
            assert!(
                jsonschema::is_valid(&find_descriptor.result_schema, &find_result),
                "{kind:?} complete Find result must match its contract"
            );
            assert_eq!(search_result["truncated"], json!(false), "{kind:?}");
            assert_eq!(
                search_result["stopped_because"],
                json!("complete"),
                "{kind:?}"
            );
            assert_eq!(search_result["matches"][0]["line"], json!(1));
            assert_eq!(
                search_result["matches"][SEARCH_MATCH_LIMIT - 1]["match_start"],
                json!(0)
            );
        }

        // Beyond the cap the call now returns bounded partial results and says so, //DeepSeek-V4-flash
        // instead of failing the whole search. //DeepSeek-V4-flash
        std::fs::write(
            root.path()
                .join(format!("file-{SEARCH_MATCH_LIMIT:03}.txt")),
            "",
        )
        .unwrap();
        std::fs::write(
            root.path().join("search.txt"),
            "a\n".repeat(SEARCH_MATCH_LIMIT + 1),
        )
        .unwrap();
        for (kind, find_tool, search_tool) in tool_sets {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let find_descriptor = tools
                .descriptors
                .iter()
                .find(|descriptor| descriptor.tool_id == find_tool)
                .unwrap();
            let find_result = tools
                .invoke(find_tool, json!({"pattern": "file-*.txt"}))
                .await
                .expect("{kind:?} must return bounded partial glob results");
            assert_eq!(find_result["truncated"], json!(true), "{kind:?}");
            assert_eq!(find_result["stopped_because"], json!("matches"), "{kind:?}");
            assert!(
                jsonschema::is_valid(&find_descriptor.result_schema, &find_result),
                "{kind:?} truncated Find result must match its contract"
            );
            assert_eq!(
                find_result["matches"].as_array().unwrap().len(),
                SEARCH_MATCH_LIMIT,
                "{kind:?}"
            );

            let search_result = tools
                .invoke(search_tool, json!({"query": "a"}))
                .await
                .expect("{kind:?} must return bounded partial text results");
            assert_eq!(search_result["truncated"], json!(true), "{kind:?}");
            assert_eq!(
                search_result["stopped_because"],
                json!("matches"),
                "{kind:?}"
            );
            assert_eq!(
                search_result["matches"].as_array().unwrap().len(),
                SEARCH_MATCH_LIMIT,
                "{kind:?}"
            );
        }
    }

    #[tokio::test] //DeepSeek-V4-flash
    async fn workspace_search_and_find_honor_a_scope_selector() {
        //DeepSeek-V4-flash
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("inside/nested")).unwrap();
        std::fs::create_dir_all(root.path().join("outside")).unwrap();
        std::fs::write(root.path().join("inside/nested/hit.txt"), "needle\n").unwrap();
        std::fs::write(root.path().join("outside/miss.txt"), "needle\n").unwrap();

        for kind in [
            ToolSet::Claude,
            ToolSet::Codex,
            ToolSet::Copilot,
            ToolSet::Grok,
        ] {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let search_tool = if kind == ToolSet::Claude {
                "Grep"
            } else {
                "grep_search"
            };
            let find_tool = match kind {
                ToolSet::Claude => "Glob",
                ToolSet::Copilot => "file_search",
                ToolSet::Codex | ToolSet::Grok => "search_files",
            };
            let scoped = tools
                .invoke(search_tool, json!({"query": "needle", "path": "inside"}))
                .await
                .expect("a scoped search succeeds");
            let paths = scoped["matches"]
                .as_array()
                .unwrap()
                .iter()
                .map(|matched| matched["path"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>();
            assert_eq!(paths, vec!["inside/nested/hit.txt".to_owned()], "{kind:?}");
            assert_eq!(scoped["truncated"], json!(false), "{kind:?}");

            let scoped_find = tools
                .invoke(find_tool, json!({"pattern": "*.txt", "path": "outside"}))
                .await
                .expect("a scoped find succeeds");
            assert_eq!(
                scoped_find["matches"].as_array().unwrap().len(),
                1,
                "{kind:?}"
            );

            // Scopes stay confined to the approved workspace.
            assert_eq!(
                tools
                    .invoke(
                        search_tool,
                        json!({"query": "needle", "path": "../outside"})
                    )
                    .await,
                Err(ToolFault::PermissionDenied),
                "{kind:?}"
            );
        }
    }

    #[cfg(unix)] // iws-agent reproduce a lossy filename collision on byte-oriented filesystems 2026-12-31-19-25
    #[tokio::test] // iws-agent verify model-facing path results preserve exact file identity 2027-01-01-19-00
    async fn workspace_list_search_and_find_skip_non_utf8_path_aliases() { // iws-agent preserve exact path identity across directory and search results 2027-01-01-19-00
        use std::os::unix::ffi::OsStrExt; // iws-agent construct a filename that cannot be represented as UTF-8 2026-12-31-19-25
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the path-collision regression fixture 2026-12-31-19-25
        let invalid_name = std::ffi::OsStr::from_bytes(b"alias-\xff.txt"); // iws-agent choose bytes whose lossy form collides with a valid name 2026-12-31-19-25
        std::fs::write(root.path().join(invalid_name), "needle from invalid path").unwrap(); // iws-agent create the non-UTF-8 file that must not be aliased 2026-12-31-19-25
        let visible_name = "alias-\u{fffd}.txt"; // iws-agent name the valid UTF-8 replacement-character path 2026-12-31-19-25
        std::fs::write(root.path().join(visible_name), "needle from visible path").unwrap(); // iws-agent provide a distinct file with the lossy alias 2026-12-31-19-25
        let tools = WorkspaceTools::open(ToolSet::Codex, root.path(), ToolPermissions::default()).unwrap(); // iws-agent use the real bounded Agent workspace provider 2026-12-31-19-25
        let listed = tools.invoke("list_directory", json!({"path": "."})).await.unwrap(); // iws-agent exercise model-facing directory results with colliding OS names 2027-01-01-19-00
        assert_eq!(listed["entries"], json!([visible_name])); // iws-agent omit the unaddressable name instead of returning an ambiguous alias 2027-01-01-19-00
        assert_eq!(listed["skipped_entry_count"], json!(1)); // iws-agent disclose the omitted non-UTF-8 directory entry 2027-01-01-19-00
        let result = tools.invoke("grep_search", json!({"query": "needle"})).await.unwrap(); // iws-agent exercise the same search path used by Agent tool calls 2026-12-31-19-25
        let matches = result["matches"].as_array().unwrap(); // iws-agent inspect the bounded text-search results 2026-12-31-19-25
        assert_eq!(matches.len(), 1); // iws-agent reject duplicate matches caused by a lossy path alias 2026-12-31-19-25
        assert_eq!(matches[0]["path"], json!(visible_name)); // iws-agent return only the addressable UTF-8 path 2026-12-31-19-25
        assert_eq!(matches[0]["text"], json!("needle from visible path")); // iws-agent ensure the result came from the named file 2026-12-31-19-25
        assert_eq!(result["skipped_file_count"], json!(1)); // iws-agent disclose the omitted non-UTF-8 file 2026-12-31-19-25
        let found = tools.invoke("search_files", json!({"pattern": "alias-*.txt"})).await.unwrap(); // iws-agent exercise the same path identity rule for glob results 2026-12-31-19-41
        assert_eq!(found["matches"].as_array().unwrap().len(), 1); // iws-agent omit the unaddressable path from Find results 2026-12-31-19-41
        assert_eq!(found["matches"][0]["path"], json!(visible_name)); // iws-agent keep the sole result directly addressable 2026-12-31-19-41
    } // iws-agent finish lossy path-alias regression 2026-12-31-19-25

    #[cfg(windows)] // iws-agent exercise invalid UTF-16 path rejection on Windows 2026-12-31-19-25
    #[tokio::test] // iws-agent verify model-facing path results preserve exact Windows path identity 2027-01-01-19-00
    async fn workspace_list_search_and_find_skip_invalid_utf16_path_aliases() { // iws-agent preserve exact path identity with an unpaired surrogate 2027-01-01-19-00
        use std::os::windows::ffi::OsStringExt; // iws-agent construct a real filesystem path with invalid UTF-16 2026-12-31-19-41
        let invalid_name = std::ffi::OsString::from_wide(&[ // iws-agent create the non-UTF-8 name without lossy conversion 2026-12-31-19-41
            b'a' as u16, b'l' as u16, b'i' as u16, b'a' as u16, b's' as u16, b'-' as u16, // iws-agent build the valid ASCII prefix 2026-12-31-19-41
            0xD800, b'.' as u16, b't' as u16, b'x' as u16, b't' as u16, // iws-agent add an unpaired surrogate before the extension 2026-12-31-19-41
        ]); // iws-agent finish the invalid UTF-16 filename 2026-12-31-19-41
        let invalid_relative = std::path::PathBuf::from(invalid_name); // iws-agent retain the raw path for filesystem creation 2026-12-31-19-41
        assert!(relative_path_selector(&invalid_relative).is_none()); // iws-agent verify it cannot be represented as an exact UTF-8 string 2026-12-31-19-41
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate the Windows path collision fixture 2026-12-31-19-41
        std::fs::write(root.path().join(&invalid_relative), "needle from invalid path").unwrap(); // iws-agent create the file that would otherwise be aliased 2026-12-31-19-41
        let visible_name = "alias-\u{fffd}.txt"; // iws-agent name the valid replacement-character alias 2026-12-31-19-41
        std::fs::write(root.path().join(visible_name), "needle from visible path").unwrap(); // iws-agent create a separate addressable file 2026-12-31-19-41
        let tools = WorkspaceTools::open(ToolSet::Codex, root.path(), ToolPermissions::default()).unwrap(); // iws-agent use the production Agent workspace provider 2026-12-31-19-41
        let listed = tools.invoke("list_directory", json!({"path": "."})).await.unwrap(); // iws-agent exercise model-facing directory results with colliding Windows names 2027-01-01-19-00
        assert_eq!(listed["entries"], json!([visible_name])); // iws-agent omit the unaddressable name instead of returning an ambiguous alias 2027-01-01-19-00
        assert_eq!(listed["skipped_entry_count"], json!(1)); // iws-agent disclose the omitted invalid UTF-16 directory entry 2027-01-01-19-00
        let result = tools.invoke("grep_search", json!({"query": "needle"})).await.unwrap(); // iws-agent exercise text search through the provider API 2026-12-31-19-41
        let matches = result["matches"].as_array().unwrap(); // iws-agent inspect model-facing search results 2026-12-31-19-41
        assert_eq!(matches.len(), 1); // iws-agent prevent a false duplicate match from the lossy alias 2026-12-31-19-41
        assert_eq!(matches[0]["path"], json!(visible_name)); // iws-agent return the addressable file path only 2026-12-31-19-41
        assert_eq!(matches[0]["text"], json!("needle from visible path")); // iws-agent bind returned content to its named file 2026-12-31-19-41
        assert_eq!(result["skipped_file_count"], json!(1)); // iws-agent report the skipped invalid UTF-16 path 2026-12-31-19-41
        let found = tools.invoke("search_files", json!({"pattern": "alias-*.txt"})).await.unwrap(); // iws-agent exercise path-safe glob results 2026-12-31-19-41
        assert_eq!(found["matches"].as_array().unwrap().len(), 1); // iws-agent omit the unaddressable path from Find results 2026-12-31-19-41
        assert_eq!(found["matches"][0]["path"], json!(visible_name)); // iws-agent keep the glob result addressable 2026-12-31-19-41
    } // iws-agent finish Windows path-alias regression 2026-12-31-19-41

    #[tokio::test] //DeepSeek-V4-flash
    async fn workspace_search_reports_total_content_byte_truncation() {
        //DeepSeek-V4-flash
        let root = tempfile::tempdir().unwrap();
        let file_content = "x".repeat(FILE_LIMIT);
        let exact_file_count = SEARCH_TOTAL_BYTES_LIMIT / FILE_LIMIT;
        for index in 0..exact_file_count {
            let path = root.path().join(format!("file-{index:02}.txt"));
            if index == 0 {
                std::fs::write(path, vec![0xff; FILE_LIMIT]).unwrap();
            } else {
                std::fs::write(path, &file_content).unwrap();
            }
        }

        let tools =
            WorkspaceTools::open(ToolSet::Claude, root.path(), ToolPermissions::default()).unwrap();
        let exact_limit = tools
            .invoke("Grep", json!({"query": "needle"}))
            .await
            .expect("an exact 16 MiB scan remains complete");
        assert!(exact_limit["matches"].as_array().unwrap().is_empty());
        assert_eq!(exact_limit["skipped_file_count"], 1);
        assert_eq!(exact_limit["truncated"], json!(false));

        std::fs::write(
            root.path().join(format!("file-{exact_file_count:02}.txt")),
            &file_content,
        )
        .unwrap();
        let bounded = tools
            .invoke("Grep", json!({"query": "needle"}))
            .await
            .expect("exceeding the byte budget returns bounded results, not an error");
        assert_eq!(bounded["truncated"], json!(true));
        assert_eq!(bounded["stopped_because"], json!("bytes"));
    }

    #[tokio::test]
    async fn workspace_search_bounds_json_escaped_match_results() {
        let root = tempfile::tempdir().unwrap();
        let line = format!("{}needle\n", "\u{0001}".repeat(512));
        std::fs::write(root.path().join("matches.txt"), line.repeat(40)).unwrap();
        let tools =
            WorkspaceTools::open(ToolSet::Claude, root.path(), ToolPermissions::default()).unwrap();

        let bounded = tools
            .invoke("Grep", json!({"query": "needle"}))
            .await
            .expect("escaped matches should stop at the result budget, not fail");
        let matches = bounded["matches"].as_array().unwrap();
        let encoded = serde_json::to_vec(&bounded).unwrap();

        assert!(matches.len() > 0);
        assert!(matches.len() < 40);
        assert_eq!(bounded["truncated"], json!(true));
        assert_eq!(bounded["stopped_because"], json!("bytes"));
        assert!(encoded.len() <= RESULT_LIMIT);
    }

    #[tokio::test]
    async fn workspace_find_reports_serialized_match_byte_truncation() {
        let root = tempfile::tempdir().unwrap();
        for index in 0..180 {
            let name = format!("{}-{index:03}.txt", "x".repeat(170));
            std::fs::write(root.path().join(name), "").unwrap();
        }
        let tool_sets = [
            (ToolSet::Claude, "Glob"),
            (ToolSet::Codex, "search_files"),
            (ToolSet::Copilot, "file_search"),
            (ToolSet::Grok, "search_files"),
        ];

        for (kind, find_tool) in tool_sets {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let descriptor = tools
                .descriptors
                .iter()
                .find(|descriptor| descriptor.tool_id == find_tool)
                .unwrap();
            let result = tools
                .invoke(find_tool, json!({"pattern": "*.txt"}))
                .await
                .unwrap();
            let matches = result["matches"].as_array().unwrap();
            let encoded = serde_json::to_vec(&result).unwrap();

            assert!(!matches.is_empty(), "{kind:?}");
            assert!(matches.len() < SEARCH_MATCH_LIMIT, "{kind:?}");
            assert_eq!(result["truncated"], json!(true), "{kind:?}");
            assert_eq!(result["stopped_because"], json!("bytes"), "{kind:?}");
            assert!(
                jsonschema::is_valid(&descriptor.result_schema, &result),
                "{kind:?} byte-truncated Find result must match its contract"
            );
            assert!(encoded.len() <= RESULT_LIMIT, "{kind:?}");
        }
    }

    #[test]
    fn match_array_budget_counts_json_escaping_and_framing() {
        let first = json!({"path": "\u{0001}".repeat(16)});
        let second = json!({"path": "\u{0002}".repeat(16)});
        let one_item = json!([first.clone()]);
        let one_item_size = serde_json::to_vec(&one_item).unwrap().len();
        assert_eq!(
            next_match_array_size(2, &first, true).unwrap(),
            Some(one_item_size)
        );

        let two_items = json!([first, second.clone()]);
        let two_item_size = serde_json::to_vec(&two_items).unwrap().len();
        assert_eq!(
            next_match_array_size(one_item_size, &second, false).unwrap(),
            Some(two_item_size)
        );

        let empty_array_match_size = serde_json::to_vec(&json!([{"path": ""}])).unwrap().len();
        let exact_match = json!({
            "path": "x".repeat(SEARCH_RESULT_BYTE_LIMIT - empty_array_match_size)
        });
        let exact_array = json!([exact_match.clone()]);
        assert_eq!(
            serde_json::to_vec(&exact_array).unwrap().len(),
            SEARCH_RESULT_BYTE_LIMIT
        );
        assert_eq!(
            next_match_array_size(2, &exact_match, true).unwrap(),
            Some(SEARCH_RESULT_BYTE_LIMIT)
        );

        let over_match = json!({
            "path": "x".repeat(SEARCH_RESULT_BYTE_LIMIT - empty_array_match_size + 1)
        });
        assert_eq!(next_match_array_size(2, &over_match, true).unwrap(), None);
    }

    #[tokio::test]
    async fn workspace_search_reports_files_skipped_by_bounded_utf8_read() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("matches.txt"), "needle\n").unwrap();
        std::fs::write(root.path().join("invalid.txt"), [0xff]).unwrap();
        std::fs::write(
            root.path().join("oversized.txt"),
            vec![b'x'; FILE_LIMIT + 1],
        )
        .unwrap();
        let tool_sets = [
            (ToolSet::Claude, "Grep"),
            (ToolSet::Codex, "grep_search"),
            (ToolSet::Copilot, "grep_search"),
            (ToolSet::Grok, "grep_search"),
        ];

        for (kind, search_tool) in tool_sets {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let result = tools
                .invoke(search_tool, json!({"query": "needle"}))
                .await
                .unwrap();

            assert_eq!(result["matches"].as_array().unwrap().len(), 1);
            assert_eq!(
                result["skipped_file_count"], 2,
                "{kind:?} must disclose files it could not search"
            );
        }
    }

    #[tokio::test] //DeepSeek-V4-flash
    async fn workspace_listing_counts_excluded_entries_toward_its_scan_limit() {
        //DeepSeek-V4-flash
        let root = tempfile::tempdir().unwrap();
        // List has its own per-directory scan budget, independent of the much
        // larger Find/Search traversal budget.
        for index in 0..LIST_SCAN_ENTRY_LIMIT {
            std::fs::write(root.path().join(format!(".env-{index:04}")), "").unwrap();
        }
        let tool_sets = [
            (ToolSet::Codex, "list_directory"),
            (ToolSet::Copilot, "list_directory"),
            (ToolSet::Grok, "list_directory"),
        ];

        for (kind, list_tool) in tool_sets {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            assert_eq!(
                tools.invoke(list_tool, json!({"path": "."})).await.unwrap()["entries"],
                json!([]),
                "{kind:?}"
            );
        }

        std::fs::write(root.path().join(".env-over-limit"), "").unwrap();
        for (kind, list_tool) in tool_sets {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            assert_eq!(
                tools.invoke(list_tool, json!({"path": "."})).await,
                Err(ToolFault::LimitExceeded),
                "{kind:?} must count excluded directory entries"
            );
        }
    }

    #[tokio::test]
    async fn workspace_search_keeps_pruning_blocked_directories() {
        let root = tempfile::tempdir().unwrap();
        let blocked_dir = root.path().join(".git");
        std::fs::create_dir(&blocked_dir).unwrap();
        std::fs::write(blocked_dir.join("secret.txt"), "needle\n").unwrap();
        let tool_sets = [
            (ToolSet::Claude, "Glob", "Grep"),
            (ToolSet::Codex, "search_files", "grep_search"),
            (ToolSet::Copilot, "file_search", "grep_search"),
            (ToolSet::Grok, "search_files", "grep_search"),
        ];

        for (kind, find_tool, search_tool) in tool_sets {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let find_result = tools
                .invoke(find_tool, json!({"pattern": "**/*"}))
                .await
                .unwrap();
            let search_result = tools
                .invoke(search_tool, json!({"query": "needle"}))
                .await
                .unwrap();

            assert!(find_result["matches"].as_array().unwrap().is_empty());
            assert!(search_result["matches"].as_array().unwrap().is_empty());
            assert_eq!(search_result["skipped_file_count"], 0);
        }
    }

    #[tokio::test]
    async fn four_basic_tool_sets_execute_confined_file_reads() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("notes.txt"), "first\nsecond\n").unwrap();
        for kind in [
            ToolSet::Claude,
            ToolSet::Codex,
            ToolSet::Copilot,
            ToolSet::Grok,
        ] {
            let tools =
                WorkspaceTools::open(kind, root.path(), ToolPermissions::default()).unwrap();
            let read = if kind == ToolSet::Claude {
                "Read"
            } else {
                "read_file"
            };
            assert_eq!(
                tools
                    .invoke_in(
                        "session-1",
                        read,
                        json!({"path": "notes.txt", "start_line": 2})
                    )
                    .await
                    .unwrap()["content"],
                "second"
            );
        }
    }

    #[tokio::test]
    async fn workspace_tools_reject_whitespace_only_scope_before_write() {
        let root = tempfile::tempdir().unwrap();
        let tools = WorkspaceTools::open(
            ToolSet::Copilot,
            root.path(),
            ToolPermissions {
                allow_write: true,
                allow_shell: false,
            },
        )
        .unwrap();

        assert_eq!(
            tools
                .invoke_in(
                    " \t\n",
                    "write_file",
                    json!({"path": "should-not-exist.txt", "content": "payload"}),
                )
                .await,
            Err(ToolFault::LimitExceeded)
        );
        assert!(!root.path().join("should-not-exist.txt").exists());
    }

    #[tokio::test]
    async fn cancelled_filesystem_worker_keeps_workspace_lock_until_exit() {
        let root = tempfile::tempdir().unwrap();
        let tools = WorkspaceTools::open(ToolSet::Copilot, root.path(), ToolPermissions::default())
            .unwrap();
        let gate = Arc::new(std::sync::Barrier::new(2));
        let worker_gate = Arc::clone(&gate);
        let worker_files = Arc::clone(&tools.files);
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (finished_tx, finished_rx) = tokio::sync::oneshot::channel();

        let worker = tokio::spawn(async move {
            run_locked_blocking(worker_files, move || {
                started_tx
                    .send(())
                    .map_err(|_| ToolFault::ExecutionFailed)?;
                worker_gate.wait();
                let _ = finished_tx.send(());
                Ok(())
            })
            .await
        });
        started_rx.await.expect("blocking filesystem work started");
        worker.abort();
        assert!(
            worker
                .await
                .expect_err("the awaiting invocation was cancelled")
                .is_cancelled()
        );

        let lock_was_held_while_worker_ran = tools.files.try_lock().is_err();
        gate.wait();
        tokio::time::timeout(Duration::from_secs(1), finished_rx)
            .await
            .expect("blocking filesystem work finished")
            .expect("worker sent completion");
        tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                if let Ok(files) = tools.files.try_lock() {
                    drop(files);
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the workspace lock was released after the worker exited");

        assert!(
            lock_was_held_while_worker_ran,
            "cancelling the invocation must not unlock an active filesystem worker"
        );
    }

    #[tokio::test]
    async fn read_tool_handles_extreme_end_line_without_overflow() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("notes.txt"), "first\nsecond\n").unwrap();
        let tools =
            WorkspaceTools::open(ToolSet::Codex, root.path(), ToolPermissions::default()).unwrap();

        let result = tools
            .invoke(
                "read_file",
                json!({"path": "notes.txt", "start_line": 1, "end_line": u64::MAX}),
            )
            .await
            .expect("an oversized end line remains a bounded read");

        assert_eq!(result["content"], "first\nsecond");

        let result = tools
            .invoke(
                "read_file",
                json!({"path": "notes.txt", "start_line": u64::MAX}),
            )
            .await
            .expect("an oversized start line remains a bounded read");

        assert_eq!(result["start_line"], u64::MAX);
        assert!(jsonschema::is_valid(
            &tools.descriptors[0].result_schema,
            &result
        ));
    }

    #[tokio::test] // iws-agent reject read line numbers outside the supported integer range 2026-12-05-19-44
    async fn read_tool_rejects_unrepresentable_line_numbers() { // iws-agent prevent oversized values from silently selecting defaults 2026-12-05-19-44
        let root = tempfile::tempdir().unwrap(); // iws-agent create a local bounded-read fixture 2026-12-05-19-44
        std::fs::write(root.path().join("notes.txt"), "first\nsecond\n").unwrap(); // iws-agent provide content that would expose a defaulted read 2026-12-05-19-44
        let tools = WorkspaceTools::open(ToolSet::Codex, root.path(), ToolPermissions::default()).unwrap(); // iws-agent exercise the public Codex read binding 2026-12-05-19-44

        for request in [ // iws-agent cover each optional line-number field 2026-12-05-19-44
            r#"{"path":"notes.txt","start_line":18446744073709551616}"#, // iws-agent exceed the u64 start-line range 2026-12-05-19-44
            r#"{"path":"notes.txt","end_line":18446744073709551616}"#, // iws-agent exceed the u64 end-line range 2026-12-05-19-44
        ] { // iws-agent check both bounded input paths 2026-12-05-19-44
            let request = serde_json::from_str::<Value>(request).expect("large JSON integer parses"); // iws-agent preserve the oversized numeric input exactly as JSON 2026-12-05-19-44
            assert_eq!(tools.invoke("read_file", request).await, Err(ToolFault::InvalidRequest)); // iws-agent require an explicit invalid-input result 2026-12-05-19-44
        } // iws-agent finish oversized line-number checks 2026-12-05-19-44
    } // iws-agent finish line-number boundary regression 2026-12-05-19-44

    #[tokio::test] // iws-agent reject reversed ranges before filesystem access 2026-12-05-20-48
    async fn read_tool_rejects_reversed_range_before_file_access() { // iws-agent verify cross-field range validation precedes reads 2026-12-05-20-48
        let root = tempfile::tempdir().unwrap(); // iws-agent create an empty local workspace fixture 2026-12-05-20-48
        let tools = WorkspaceTools::open(ToolSet::Codex, root.path(), ToolPermissions::default()) // iws-agent use the public read-tool binding 2026-12-05-20-48
            .unwrap(); // iws-agent complete local workspace initialization 2026-12-05-20-48
        let result = tools.invoke( // iws-agent exercise a schema-valid but reversed line range 2026-12-05-20-48
            "read_file", // iws-agent select the Codex read binding 2026-12-05-20-48
            json!({"path": "missing.txt", "start_line": 2, "end_line": 1}), // iws-agent use a missing target to expose validation order 2026-12-05-20-48
        ).await; // iws-agent finish the local read-tool invocation 2026-12-05-20-48

        assert_eq!(result, Err(ToolFault::InvalidRequest)); // iws-agent require invalid input to win over filesystem failure 2026-12-05-20-48
    } // iws-agent finish reversed-range validation regression 2026-12-05-20-48

    #[tokio::test] // iws-agent verify schema-valid integral decimal read bounds 2026-12-05-22-02
    async fn read_tool_accepts_integral_decimal_line_bounds() { // iws-agent keep read parsing aligned with JSON Schema integers 2026-12-05-22-02
        let root = tempfile::tempdir().unwrap(); // iws-agent create a local read fixture 2026-12-05-22-02
        std::fs::write(root.path().join("notes.txt"), "first\nsecond\n").unwrap(); // iws-agent provide two numbered lines 2026-12-05-22-02
        let tools = WorkspaceTools::open(ToolSet::Codex, root.path(), ToolPermissions::default()) // iws-agent exercise the public Codex read binding 2026-12-05-22-02
            .unwrap(); // iws-agent complete local workspace initialization 2026-12-05-22-02
        let request = json!({"path": "notes.txt", "start_line": 2.0, "end_line": 2.0}); // iws-agent use mathematically integral JSON numbers 2026-12-05-22-02
        let descriptor = tools.descriptors.iter().find(|item| item.tool_id == "read_file").unwrap(); // iws-agent locate the advertised request contract 2026-12-05-22-02
        assert!(jsonschema::is_valid(&descriptor.request_schema, &request)); // iws-agent confirm the schema accepts the request 2026-12-05-22-02
        assert_eq!(tools.invoke("read_file", request).await.unwrap()["content"], "second"); // iws-agent require runtime behavior to match schema acceptance 2026-12-05-22-02
    } // iws-agent finish integral-decimal read regression 2026-12-05-22-02

    #[test] // iws-agent verify shell timeout integer-schema parsing without process startup 2026-12-05-22-06
    fn shell_timeout_parser_preserves_integer_schema_semantics() { // iws-agent prevent silent defaulting of integral decimal timeouts 2026-12-05-22-06
        let descriptor = ToolSpec::new("run_in_terminal", Action::Shell).descriptor(); // iws-agent inspect the advertised shell request contract 2026-12-05-22-06
        let request = json!({"command": "not executed", "timeout_ms": 1000.0}); // iws-agent use a schema-valid integral decimal timeout 2026-12-05-22-06
        assert!(jsonschema::is_valid(&descriptor.request_schema, &request)); // iws-agent confirm schema acceptance without running a child 2026-12-05-22-06
        assert_eq!(shell_timeout_ms(&request), Ok(SHELL_TIMEOUT_MIN_MS)); // iws-agent preserve the explicitly selected timeout value 2026-12-05-22-06
        assert_eq!(shell_timeout_ms(&json!({"command": "not executed"})), Ok(SHELL_TIMEOUT_DEFAULT_MS)); // iws-agent retain default behavior only for omission 2026-12-05-22-06
        assert_eq!(shell_timeout_ms(&json!({"timeout_ms": 1000.5})), Err(ToolFault::InvalidRequest)); // iws-agent reject fractional values rather than defaulting 2026-12-05-22-06
        assert_eq!(unsigned_json_integer(&json!(u64::MAX)), Some(u64::MAX)); // iws-agent preserve the exact inclusive u64 boundary 2026-12-05-22-06
        assert_eq!(unsigned_json_integer(&json!(18_446_744_073_709_551_616.0)), None); // iws-agent reject the first unrepresentable u64 value 2026-12-05-22-06
    } // iws-agent finish shell timeout schema regression 2026-12-05-22-06

    #[test] // iws-agent verify the Time result's inclusive u64 boundary 2026-12-05-22-52
    fn time_ms_overflow_is_rejected() { // iws-agent reject Time overflow 2026-12-05-22-52
        let maximum = Duration::from_millis(u64::MAX); // iws-agent construct the exact largest representable result 2026-12-05-22-52
        assert_eq!(unix_ms(maximum), Ok(u64::MAX)); // iws-agent retain acceptance at the inclusive boundary 2026-12-05-22-52
        let overflow = maximum + Duration::from_millis(1); // iws-agent exceed u64::MAX by one millisecond 2026-12-05-22-52
        let actual = unix_ms(overflow); // iws-agent check the out-of-range conversion 2026-12-05-22-52
        assert_eq!(actual, Err(ToolFault::LimitExceeded)); // iws-agent verify explicit overflow rejection 2026-12-05-22-52
    } // iws-agent finish the Time result boundary regression 2026-12-05-22-52

    #[test] //DeepSeek-V4-flash
    fn shell_request_schema_bounds_cwd_and_timeout() {
        //DeepSeek-V4-flash
        let descriptor = ToolSpec::new("run_in_terminal", Action::Shell).descriptor(); //DeepSeek-V4-flash
        let accepts = |request: Value| jsonschema::is_valid(&descriptor.request_schema, &request); //DeepSeek-V4-flash

        assert!(accepts(json!({"command": "echo hi"}))); //DeepSeek-V4-flash
        assert!(accepts(
            //DeepSeek-V4-flash
            json!({"command": "echo hi", "cwd": "IWS_Agent", "timeout_ms": 1_000}) //DeepSeek-V4-flash
        )); //DeepSeek-V4-flash
        assert!(accepts(
            //DeepSeek-V4-flash
            json!({"command": "echo hi", "timeout_ms": SHELL_TIMEOUT_MAX_MS}) //DeepSeek-V4-flash
        )); //DeepSeek-V4-flash
        assert!(!accepts(json!({"command": ""}))); //DeepSeek-V4-flash
        assert!(!accepts(json!({"command": "echo hi", "cwd": ""}))); //DeepSeek-V4-flash
        assert!(!accepts(
            //DeepSeek-V4-flash
            json!({"command": "echo hi", "timeout_ms": SHELL_TIMEOUT_MIN_MS - 1}) //DeepSeek-V4-flash
        )); //DeepSeek-V4-flash
        assert!(!accepts(
            //DeepSeek-V4-flash
            json!({"command": "echo hi", "timeout_ms": SHELL_TIMEOUT_MAX_MS + 1}) //DeepSeek-V4-flash
        )); //DeepSeek-V4-flash
        assert!(!accepts(json!({"command": "echo hi", "unexpected": true}))); //DeepSeek-V4-flash
        assert_eq!(descriptor.version, "5"); //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    #[tokio::test] //DeepSeek-V4-flash
    async fn shell_rejects_unconfined_cwd_and_bad_timeout_before_spawning() {
        //DeepSeek-V4-flash
        let root = tempfile::tempdir().unwrap(); //DeepSeek-V4-flash
        let tools = WorkspaceTools::open(
            //DeepSeek-V4-flash
            ToolSet::Copilot, //DeepSeek-V4-flash
            root.path(),      //DeepSeek-V4-flash
            ToolPermissions {
                //DeepSeek-V4-flash
                allow_write: false, //DeepSeek-V4-flash
                allow_shell: true,  //DeepSeek-V4-flash
            }, //DeepSeek-V4-flash
        ) //DeepSeek-V4-flash
        .unwrap(); //DeepSeek-V4-flash

        for cwd in ["..", "../outside", ".env", "missing-directory"] {
            //DeepSeek-V4-flash
            let result = tools //DeepSeek-V4-flash
                .invoke(
                    //DeepSeek-V4-flash
                    "run_in_terminal", //DeepSeek-V4-flash
                    json!({"command": "echo ignored", "cwd": cwd}), //DeepSeek-V4-flash
                ) //DeepSeek-V4-flash
                .await; //DeepSeek-V4-flash
            assert!(
                //DeepSeek-V4-flash
                matches!(
                    //DeepSeek-V4-flash
                    result, //DeepSeek-V4-flash
                    Err(ToolFault::PermissionDenied) | Err(ToolFault::ReadFailed) //DeepSeek-V4-flash
                ), //DeepSeek-V4-flash
                "cwd {cwd} was not rejected before spawning: {result:?}" //DeepSeek-V4-flash
            ); //DeepSeek-V4-flash
        } //DeepSeek-V4-flash
        assert_eq!(
            //DeepSeek-V4-flash
            tools //DeepSeek-V4-flash
                .invoke(
                    //DeepSeek-V4-flash
                    "run_in_terminal", //DeepSeek-V4-flash
                    json!({"command": "echo ignored", "timeout_ms": 1})  //DeepSeek-V4-flash
                ) //DeepSeek-V4-flash
                .await, //DeepSeek-V4-flash
            Err(ToolFault::InvalidRequest) //DeepSeek-V4-flash
        ); //DeepSeek-V4-flash
    } //DeepSeek-V4-flash

    #[cfg(windows)] // iws-agent keep exact process queries within Windows regression tests 2027-01-01-12-46
    fn shell_test_process_is_running(pid: u32) -> Result<bool, String> { // iws-agent verify exact descendant process state in Windows regressions 2027-01-01-12-46
        let system_root = std::env::var_os("SystemRoot").ok_or_else(|| "SystemRoot is not set".to_owned())?; // iws-agent use the Windows system directory for tasklist 2027-01-01-12-46
        let tasklist = PathBuf::from(system_root).join("System32").join("tasklist.exe"); // iws-agent resolve tasklist without PATH lookup 2027-01-01-12-46
        let output = std::process::Command::new(tasklist) // iws-agent query only the expected descendant PID 2027-01-01-12-46
            .args(["/FO", "CSV", "/NH", "/FI"]) // iws-agent request a parseable PID-filtered process row 2027-01-01-12-46
            .arg(format!("PID eq {pid}")) // iws-agent keep the process query scoped to one PID 2027-01-01-12-46
            .output() // iws-agent capture tasklist output for the assertion 2027-01-01-12-46
            .map_err(|error| error.to_string())?; // iws-agent surface tasklist launch errors 2027-01-01-12-46
        if !output.status.success() { // iws-agent reject an unsuccessful process query 2027-01-01-12-46
            return Err(format!("tasklist exited with {}", output.status)); // iws-agent keep process-query failures explicit 2027-01-01-12-46
        } // iws-agent finish tasklist status validation 2027-01-01-12-46
        let expected_pid = pid.to_string(); // iws-agent compare the exact decimal process identity 2027-01-01-12-46
        Ok(String::from_utf8_lossy(&output.stdout) // iws-agent parse tasklist's ASCII PID field 2027-01-01-12-46
            .lines() // iws-agent inspect each process row 2027-01-01-12-46
            .any(|line| { // iws-agent match only the expected PowerShell child 2027-01-01-12-46
                let mut fields = line.split(','); // iws-agent read CSV fields without extra allocation 2027-01-01-12-46
                fields.next().is_some_and(|image| image.trim_matches('"').eq_ignore_ascii_case("powershell.exe")) // iws-agent guard against unrelated reused PIDs 2027-01-01-12-46
                    && fields.next().is_some_and(|field| field.trim_matches('"') == expected_pid) // iws-agent compare the exact requested PID 2027-01-01-12-46
            })) // iws-agent finish PID-filtered process detection 2027-01-01-12-46
    } // iws-agent finish Windows test process inspection 2027-01-01-12-46

    #[cfg(windows)] // iws-agent clean up a still-running fixture if a regression assertion fails 2027-01-01-12-46
    struct ShellTestProcessGuard(u32); // iws-agent retain only the exact child PID created by the test 2027-01-01-12-46

    #[cfg(windows)] // iws-agent bind test cleanup to the fixture process lifetime 2027-01-01-12-46
    impl Drop for ShellTestProcessGuard { // iws-agent prevent a failed regression from leaking its child 2027-01-01-12-46
        fn drop(&mut self) { // iws-agent clean up after every test exit path 2027-01-01-12-46
            match shell_test_process_is_running(self.0) { // iws-agent inspect the exact child before cleanup 2027-01-01-12-46
                Ok(false) => {}, // iws-agent leave an already-terminated fixture untouched 2027-01-01-12-46
                Err(error) => eprintln!("iws-agent could not inspect test child PID {}: {error}", self.0), // iws-agent report cleanup inspection failures 2027-01-01-12-46
                Ok(true) => { // iws-agent terminate only the test-owned PowerShell child 2027-01-01-12-46
                    let Some(system_root) = std::env::var_os("SystemRoot") else { // iws-agent require a known system directory for cleanup 2027-01-01-12-46
                        eprintln!("iws-agent cannot clean test child PID {} without SystemRoot", self.0); // iws-agent surface missing cleanup configuration 2027-01-01-12-46
                        return; // iws-agent avoid guessing a system executable path 2027-01-01-12-46
                    }; // iws-agent finish SystemRoot validation 2027-01-01-12-46
                    let taskkill = PathBuf::from(system_root).join("System32").join("taskkill.exe"); // iws-agent resolve the targeted process-tree cleanup tool 2027-01-01-12-46
                    match std::process::Command::new(taskkill) // iws-agent invoke cleanup only for the fixture PID 2027-01-01-12-46
                        .args(["/T", "/F", "/PID"]) // iws-agent terminate this child and its descendants 2027-01-01-12-46
                        .arg(self.0.to_string()) // iws-agent pass the exact captured child PID 2027-01-01-12-46
                        .status() // iws-agent wait for bounded test cleanup completion 2027-01-01-12-46
                    { // iws-agent inspect the cleanup result 2027-01-01-12-46
                        Ok(status) if status.success() => {}, // iws-agent accept successful fixture cleanup 2027-01-01-12-46
                        Ok(status) => eprintln!("iws-agent test child cleanup failed for PID {}: {status}", self.0), // iws-agent report unsuccessful cleanup status 2027-01-01-12-46
                        Err(error) => eprintln!("iws-agent could not start cleanup for test child PID {}: {error}", self.0), // iws-agent report cleanup launch failures 2027-01-01-12-46
                    } // iws-agent finish fixture cleanup 2027-01-01-12-46
                } // iws-agent finish live-fixture cleanup 2027-01-01-12-46
            } // iws-agent finish test-child cleanup guard 2027-01-01-12-46
        } // iws-agent finish test guard drop 2027-01-01-12-46
    } // iws-agent finish test-owned shell descendant cleanup 2027-01-01-12-46

    #[cfg(windows)] // iws-agent reproduce timeout cleanup with a long-lived descendant 2027-01-01-12-46
    #[tokio::test] // iws-agent keep timeout tree cleanup under the standard async test runner 2027-01-01-12-46
    async fn shell_timeout_terminates_descendant_processes() { // iws-agent assert timeout kills the captured descendant PID 2027-01-01-12-46
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate shell fixture files 2027-01-01-12-46
        let tools = WorkspaceTools::open( // iws-agent construct the confined shell provider 2027-01-01-12-46
            ToolSet::Copilot, // iws-agent select the existing Copilot tool catalog 2027-01-01-12-46
            root.path(), // iws-agent confine the fixture to its temporary workspace 2027-01-01-12-46
            ToolPermissions { // iws-agent grant shell permission only for this test 2027-01-01-12-46
                allow_write: false, // iws-agent keep workspace writes disabled 2027-01-01-12-46
                allow_shell: true, // iws-agent enable the shell fixture 2027-01-01-12-46
            }, // iws-agent finish fixture permissions 2027-01-01-12-46
        ) // iws-agent finish shell provider construction 2027-01-01-12-46
        .unwrap(); // iws-agent surface invalid test setup 2027-01-01-12-46
        let powershell = PathBuf::from(std::env::var_os("SystemRoot").unwrap()) // iws-agent use the installed Windows PowerShell for the child fixture 2027-01-01-12-46
            .join("System32") // iws-agent resolve the system binary directory 2027-01-01-12-46
            .join("WindowsPowerShell") // iws-agent resolve Windows PowerShell 2027-01-01-12-46
            .join("v1.0") // iws-agent select the installed Windows PowerShell version 2027-01-01-12-46
            .join("powershell.exe"); // iws-agent resolve the fixture executable 2027-01-01-12-46
        let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "''")); // iws-agent quote paths for the PowerShell command 2027-01-01-12-46
        let command = format!( // iws-agent launch a descendant that cannot finish before cleanup 2027-01-01-12-46
            " $descendant = Start-Process -FilePath {} -WorkingDirectory {} -ArgumentList @('-NoLogo', '-NoProfile', '-NonInteractive', '-Command', 'Set-Content shell-descendant.started started; Start-Sleep -Seconds 60; Set-Content shell-descendant.done done') -PassThru; Set-Content shell-descendant.pid $descendant.Id; $limit = [DateTime]::UtcNow.AddSeconds(4); while (!(Test-Path 'shell-descendant.started') -and [DateTime]::UtcNow -lt $limit) {{ Start-Sleep -Milliseconds 10 }}; if (!(Test-Path 'shell-descendant.started')) {{ throw 'descendant did not start' }}; Start-Sleep -Seconds 30", // iws-agent wait for a live child, then keep its parent running 2027-01-01-12-46
            quote(&powershell), // iws-agent use the absolute child executable 2027-01-01-12-46
            quote(root.path()) // iws-agent keep child files in the test workspace 2027-01-01-12-46
        ); // iws-agent finish timeout fixture command 2027-01-01-12-46
        let invocation = tokio::spawn(async move { // iws-agent observe the shell timeout while the test controls readiness 2027-01-01-12-46
            tools // iws-agent invoke the shell provider 2027-01-01-12-46
                .invoke( // iws-agent use the public tool interface 2027-01-01-12-46
                    "run_in_terminal", // iws-agent select the declared shell action 2027-01-01-12-46
                    json!({"command": command, "timeout_ms": 5_000}), // iws-agent allow fixture startup before the bounded timeout 2027-01-01-12-46
                ) // iws-agent finish shell invocation input 2027-01-01-12-46
                .await // iws-agent await timeout and tree cleanup 2027-01-01-12-46
        }); // iws-agent run the shell invocation concurrently with readiness checks 2027-01-01-12-46
        let pid_path = root.path().join("shell-descendant.pid"); // iws-agent observe the exact child PID written by Start-Process 2027-01-01-12-46
        let started_path = root.path().join("shell-descendant.started"); // iws-agent wait for the descendant to execute its marker 2027-01-01-12-46
        let deadline = Instant::now() + Duration::from_secs(4); // iws-agent keep readiness polling bounded before the 5-second shell timeout 2027-01-01-12-46
        while !pid_path.exists() || !started_path.exists() { // iws-agent require both process identity and active child execution 2027-01-01-12-46
            if Instant::now() >= deadline { // iws-agent abort if the fixture cannot establish its precondition 2027-01-01-12-46
                invocation.abort(); // iws-agent trigger the same cleanup path before failing the test 2027-01-01-12-46
                let _ = invocation.await; // iws-agent wait for cancellation cleanup scheduling 2027-01-01-12-46
                panic!("descendant did not start"); // iws-agent report fixture startup failure 2027-01-01-12-46
            } // iws-agent finish readiness deadline handling 2027-01-01-12-46
            tokio::time::sleep(Duration::from_millis(10)).await; // iws-agent yield while waiting for the child marker 2027-01-01-12-46
        } // iws-agent finish readiness polling 2027-01-01-12-46
        let descendant_pid = std::fs::read_to_string(&pid_path) // iws-agent read the PID captured from Start-Process 2027-01-01-12-46
            .unwrap() // iws-agent surface missing process identity 2027-01-01-12-46
            .trim() // iws-agent normalize the line ending written by Set-Content 2027-01-01-12-46
            .parse::<u32>() // iws-agent parse a Windows process ID 2027-01-01-12-46
            .unwrap(); // iws-agent reject malformed fixture identity 2027-01-01-12-46
        let _descendant_guard = ShellTestProcessGuard(descendant_pid); // iws-agent clean up a surviving fixture on any test exit 2027-01-01-12-46
        assert!(shell_test_process_is_running(descendant_pid).unwrap(), "descendant was not alive before timeout"); // iws-agent prove timeout cleanup begins with a live child 2027-01-01-12-46
        let result = invocation.await.unwrap().unwrap(); // iws-agent collect the timeout result after cleanup 2027-01-01-12-46
        assert!(result["timed_out"].as_bool().unwrap()); // iws-agent retain the timeout outcome contract 2027-01-01-12-46
        assert!(!root.path().join("shell-descendant.done").exists()); // iws-agent confirm the long-lived child did not reach its side effect 2027-01-01-12-46
        assert!(!shell_test_process_is_running(descendant_pid).unwrap(), "descendant PID {descendant_pid} survived timeout cleanup"); // iws-agent verify exact process-tree termination 2027-01-01-12-46
    } // iws-agent finish timeout process-tree regression 2027-01-01-12-46

    #[cfg(windows)] // iws-agent reproduce cancellation cleanup with a long-lived descendant 2027-01-01-12-46
    #[tokio::test] // iws-agent keep cancellation tree cleanup under the standard async test runner 2027-01-01-12-46
    async fn shell_cancellation_terminates_descendant_processes() { // iws-agent assert cancellation kills the captured descendant PID 2027-01-01-12-46
        let root = tempfile::tempdir().unwrap(); // iws-agent isolate shell fixture files 2027-01-01-12-46
        let tools = WorkspaceTools::open( // iws-agent construct the confined shell provider 2027-01-01-12-46
            ToolSet::Copilot, // iws-agent select the existing Copilot tool catalog 2027-01-01-12-46
            root.path(), // iws-agent confine the fixture to its temporary workspace 2027-01-01-12-46
            ToolPermissions { // iws-agent grant shell permission only for this test 2027-01-01-12-46
                allow_write: false, // iws-agent keep workspace writes disabled 2027-01-01-12-46
                allow_shell: true, // iws-agent enable the shell fixture 2027-01-01-12-46
            }, // iws-agent finish fixture permissions 2027-01-01-12-46
        ) // iws-agent finish shell provider construction 2027-01-01-12-46
        .unwrap(); // iws-agent surface invalid test setup 2027-01-01-12-46
        let powershell = PathBuf::from(std::env::var_os("SystemRoot").unwrap()) // iws-agent use the installed Windows PowerShell for the child fixture 2027-01-01-12-46
            .join("System32") // iws-agent resolve the system binary directory 2027-01-01-12-46
            .join("WindowsPowerShell") // iws-agent resolve Windows PowerShell 2027-01-01-12-46
            .join("v1.0") // iws-agent select the installed Windows PowerShell version 2027-01-01-12-46
            .join("powershell.exe"); // iws-agent resolve the fixture executable 2027-01-01-12-46
        let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "''")); // iws-agent quote paths for the PowerShell command 2027-01-01-12-46
        let command = format!( // iws-agent launch a descendant that cannot finish before cancellation 2027-01-01-12-46
            " $descendant = Start-Process -FilePath {} -WorkingDirectory {} -ArgumentList @('-NoLogo', '-NoProfile', '-NonInteractive', '-Command', 'Set-Content shell-descendant.started started; Start-Sleep -Seconds 60; Set-Content shell-descendant.done done') -PassThru; Set-Content shell-descendant.pid $descendant.Id; $limit = [DateTime]::UtcNow.AddSeconds(4); while (!(Test-Path 'shell-descendant.started') -and [DateTime]::UtcNow -lt $limit) {{ Start-Sleep -Milliseconds 10 }}; if (!(Test-Path 'shell-descendant.started')) {{ throw 'descendant did not start' }}; Start-Sleep -Seconds 30", // iws-agent wait for a live child, then keep its parent running 2027-01-01-12-46
            quote(&powershell), // iws-agent use the absolute child executable 2027-01-01-12-46
            quote(root.path()) // iws-agent keep child files in the test workspace 2027-01-01-12-46
        ); // iws-agent finish cancellation fixture command 2027-01-01-12-46
        let files = tools.files.clone(); // iws-agent verify lock retention during detached cleanup 2027-01-01-12-46
        let invocation = tokio::spawn(async move { // iws-agent retain a cancellable shell invocation handle 2027-01-01-12-46
            tools // iws-agent invoke the shell provider 2027-01-01-12-46
                .invoke( // iws-agent use the public tool interface 2027-01-01-12-46
                    "run_in_terminal", // iws-agent select the declared shell action 2027-01-01-12-46
                    json!({"command": command, "timeout_ms": 30_000}), // iws-agent keep the runtime timeout beyond explicit cancellation 2027-01-01-12-46
                ) // iws-agent finish shell invocation input 2027-01-01-12-46
                .await // iws-agent await the cancellable shell call 2027-01-01-12-46
        }); // iws-agent run the shell invocation independently 2027-01-01-12-46
        let pid_path = root.path().join("shell-descendant.pid"); // iws-agent observe the exact child PID written by Start-Process 2027-01-01-12-46
        let started_path = root.path().join("shell-descendant.started"); // iws-agent wait for the descendant to execute its marker 2027-01-01-12-46
        let deadline = Instant::now() + Duration::from_secs(5); // iws-agent bound test readiness polling 2027-01-01-12-46
        while !pid_path.exists() || !started_path.exists() { // iws-agent require both process identity and active child execution 2027-01-01-12-46
            if Instant::now() >= deadline { // iws-agent abort if the fixture cannot establish its precondition 2027-01-01-12-46
                invocation.abort(); // iws-agent trigger the same cleanup path before failing the test 2027-01-01-12-46
                let _ = invocation.await; // iws-agent wait for cancellation cleanup scheduling 2027-01-01-12-46
                panic!("descendant did not start"); // iws-agent report fixture startup failure 2027-01-01-12-46
            } // iws-agent finish readiness deadline handling 2027-01-01-12-46
            tokio::time::sleep(Duration::from_millis(10)).await; // iws-agent yield while waiting for the child marker 2027-01-01-12-46
        } // iws-agent finish readiness polling 2027-01-01-12-46
        let descendant_pid = std::fs::read_to_string(&pid_path) // iws-agent read the PID captured from Start-Process 2027-01-01-12-46
            .unwrap() // iws-agent surface missing process identity 2027-01-01-12-46
            .trim() // iws-agent normalize the line ending written by Set-Content 2027-01-01-12-46
            .parse::<u32>() // iws-agent parse a Windows process ID 2027-01-01-12-46
            .unwrap(); // iws-agent reject malformed fixture identity 2027-01-01-12-46
        let _descendant_guard = ShellTestProcessGuard(descendant_pid); // iws-agent clean up a surviving fixture on any test exit 2027-01-01-12-46
        assert!(shell_test_process_is_running(descendant_pid).unwrap(), "descendant was not alive before cancellation"); // iws-agent prove cancellation begins with a live child 2027-01-01-12-46
        invocation.abort(); // iws-agent trigger invocation cancellation 2027-01-01-12-46
        assert!(invocation.await.unwrap_err().is_cancelled()); // iws-agent confirm the caller observed cancellation 2027-01-01-12-46
        assert!(files.try_lock().is_err(), "workspace lock released before shell cleanup settled"); // iws-agent preserve serialization until cleanup completes 2027-01-01-12-46
        let cleanup_deadline = Instant::now() + Duration::from_secs(5); // iws-agent bound detached cleanup observation 2027-01-01-12-46
        while files.try_lock().is_err() && Instant::now() < cleanup_deadline { // iws-agent wait for the cleanup-owned lock to release 2027-01-01-12-46
            tokio::time::sleep(Duration::from_millis(10)).await; // iws-agent yield while process-tree cleanup settles 2027-01-01-12-46
        } // iws-agent finish cleanup lock polling 2027-01-01-12-46
        assert!(files.try_lock().is_ok(), "workspace lock remained held after cleanup deadline"); // iws-agent require bounded cleanup completion 2027-01-01-12-46
        assert!(!root.path().join("shell-descendant.done").exists()); // iws-agent confirm the child did not reach its deferred side effect 2027-01-01-12-46
        assert!(!shell_test_process_is_running(descendant_pid).unwrap(), "descendant PID {descendant_pid} survived cancellation cleanup"); // iws-agent verify exact process-tree termination 2027-01-01-12-46
    } // iws-agent finish cancellation process-tree regression 2027-01-01-12-46

    #[cfg(windows)]
    #[tokio::test]
    async fn shell_pipe_drain_timeout_terminates_descendants_and_reports_truncation() {
        let root = tempfile::tempdir().unwrap();
        let tools = WorkspaceTools::open(
            ToolSet::Copilot,
            root.path(),
            ToolPermissions {
                allow_write: false,
                allow_shell: true,
            },
        )
        .unwrap();
        let powershell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "''"));
        let command = format!(
            "$child = Start-Process -FilePath {} -WorkingDirectory {} -ArgumentList @('-NoLogo', '-NoProfile', '-NonInteractive', '-Command', 'Set-Content shell-descendant.started started; Start-Sleep -Seconds 5; Set-Content shell-descendant.done done') -NoNewWindow -PassThru; $limit = [DateTime]::UtcNow.AddSeconds(5); while (!(Test-Path 'shell-descendant.started') -and [DateTime]::UtcNow -lt $limit) {{ Start-Sleep -Milliseconds 10 }}; if (!(Test-Path 'shell-descendant.started')) {{ throw 'descendant did not start' }}; Write-Output 'parent-finished'",
            quote(&powershell),
            quote(root.path())
        );

        let result = tools
            .invoke(
                "run_in_terminal",
                json!({"command": command, "timeout_ms": SHELL_TIMEOUT_MIN_MS}),
            )
            .await
            .unwrap();

        assert_eq!(result["timed_out"], false);
        assert!(
            result["stdout"]
                .as_str()
                .unwrap()
                .contains("parent-finished")
        );
        assert_eq!(result["stdout_truncated"], true);
        assert!(root.path().join("shell-descendant.started").exists());
        tokio::time::sleep(Duration::from_secs(6)).await;
        assert!(
            !root.path().join("shell-descendant.done").exists(),
            "descendant continued after the shell returned"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn shell_drain_cleanup_failure_is_an_explicit_fault() {
        assert_eq!(
            terminate_exited_shell_descendants(u32::MAX).await,
            Err(ToolFault::ExecutionFailed)
        );
    }

    #[test] //DeepSeek-V4-flash
    fn shell_output_truncation_keeps_an_encodable_prefix() {
        //DeepSeek-V4-flash
        let (text, truncated) = bounded_shell_text(vec![1u8; SHELL_OUTPUT_BYTE_LIMIT], false);
        assert!(truncated, "escape-heavy output must be flagged");
        assert_eq!(text.len(), SHELL_OUTPUT_BYTE_LIMIT / 6);
        assert!(
            serde_json::to_string(&text).unwrap().len() <= SHELL_OUTPUT_BYTE_LIMIT,
            "truncated output must still satisfy the declared JSON bound"
        );

        let (text, truncated) = bounded_shell_text(b"hello".to_vec(), false);
        assert_eq!(text, "hello");
        assert!(!truncated);

        let (text, truncated) = bounded_shell_text(b"hello".to_vec(), true);
        assert_eq!(text, "hello");
        assert!(truncated, "a drained overflow stays reported as truncated");
    }

    #[tokio::test]
    async fn shell_capture_clean_eof_is_not_incomplete() {
        let (mut writer, reader) = tokio::io::duplex(16);
        tokio::io::AsyncWriteExt::write_all(&mut writer, b"captured")
            .await
            .unwrap();
        drop(writer);
        let sink = Arc::new(Mutex::new(Vec::new()));

        assert_eq!(
            capture_pipe(reader, sink.clone(), Arc::new(AtomicBool::new(false))).await,
            ShellCaptureOutcome::Complete
        );
        assert_eq!(&*sink.lock().await, b"captured");
    }

    #[tokio::test]
    async fn shell_capture_read_errors_are_reported_as_incomplete() {
        struct ReadFailure;

        impl tokio::io::AsyncRead for ReadFailure {
            fn poll_read(
                self: std::pin::Pin<&mut Self>,
                _context: &mut std::task::Context<'_>,
                _buffer: &mut tokio::io::ReadBuf<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::task::Poll::Ready(Err(std::io::Error::other("fixture read failure")))
            }
        }

        assert_eq!(
            capture_pipe(
                ReadFailure,
                Arc::new(Mutex::new(Vec::new())),
                Arc::new(AtomicBool::new(false)),
            )
            .await,
            ShellCaptureOutcome::ReadFailed
        );
    }

    #[tokio::test]
    async fn shell_capture_task_failures_return_execution_fault() {
        let mut task = tokio::spawn(std::future::pending::<ShellCaptureOutcome>());
        task.abort();

        assert!(matches!(
            finish_shell_capture(&mut task).await,
            Err(ToolFault::ExecutionFailed)
        ));
    }

    #[tokio::test]
    async fn shell_capture_tasks_abort_readers_when_owner_is_dropped() {
        let (stdout_dropped_tx, stdout_dropped_rx) = tokio::sync::oneshot::channel::<()>();
        let (stderr_dropped_tx, stderr_dropped_rx) = tokio::sync::oneshot::channel::<()>();
        let stdout = tokio::spawn(async move {
            let _drop_signal = stdout_dropped_tx;
            std::future::pending::<ShellCaptureOutcome>().await
        });
        let stderr = tokio::spawn(async move {
            let _drop_signal = stderr_dropped_tx;
            std::future::pending::<ShellCaptureOutcome>().await
        });

        drop(ShellCaptureTasks { stdout, stderr });

        assert!(
            tokio::time::timeout(Duration::from_secs(1), stdout_dropped_rx)
                .await
                .is_ok_and(|result| result.is_err())
        );
        assert!(
            tokio::time::timeout(Duration::from_secs(1), stderr_dropped_rx)
                .await
                .is_ok_and(|result| result.is_err())
        );
    }

    #[tokio::test]
    async fn tools_reject_escape_secret_reads_and_unapproved_mutation() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(".env"), "API_KEY=fixture").unwrap();
        let tools = crate::codex::open(root.path(), ToolPermissions::default()).unwrap();
        for path in ["../outside", ".env", ".env.local", "C:/Windows/win.ini"] {
            assert_eq!(
                tools.invoke("read_file", json!({"path": path})).await,
                Err(ToolFault::PermissionDenied)
            );
        }
        assert_eq!(
            tools
                .invoke("write_file", json!({"path": "new.txt", "content": "data"}))
                .await,
            Err(ToolFault::PermissionDenied)
        );
        assert_eq!(
            tools
                .invoke("shell_command", json!({"command": "echo ignored"}))
                .await,
            Err(ToolFault::PermissionDenied)
        );
        assert_eq!(
            tools
                .invoke(
                    "read_file",
                    json!({"path": "notes.txt", "unexpected": true})
                )
                .await,
            Err(ToolFault::InvalidRequest)
        );
    }

    #[cfg(any(unix, windows))]
    #[tokio::test]
    async fn workspace_write_rejects_dangling_symlink_targets() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let external_target = outside.path().join("created.txt");
        let existing_file = root.path().join("existing.txt");
        let dangling_link = root.path().join("dangling.txt");
        std::fs::write(&existing_file, "before").unwrap();

        let tools = crate::copilot::open(
            root.path(),
            ToolPermissions {
                allow_write: true,
                allow_shell: false,
            },
        )
        .unwrap();
        tools
            .invoke(
                "write_file",
                json!({"path": "existing.txt", "content": "after"}),
            )
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(existing_file).unwrap(), "after");

        #[cfg(unix)]
        std::os::unix::fs::symlink(&external_target, &dangling_link).unwrap();
        #[cfg(windows)]
        if let Err(error) = std::os::windows::fs::symlink_file(&external_target, &dangling_link) {
            if error.kind() == std::io::ErrorKind::PermissionDenied
                || error.raw_os_error() == Some(1314)
            {
                eprintln!("skipping symlink fixture: {error}");
                return;
            }
            panic!("could not create dangling symlink fixture: {error}");
        }

        assert_eq!(
            tools
                .invoke(
                    "write_file",
                    json!({"path": "dangling.txt", "content": "outside"})
                )
                .await,
            Err(ToolFault::PermissionDenied)
        );
        assert!(!external_target.exists());
    }

    #[tokio::test]
    async fn approved_file_edits_require_a_unique_match() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("notes.txt"), "hello\n").unwrap();
        let tools = crate::grok::open(
            root.path(),
            ToolPermissions {
                allow_write: true,
                allow_shell: false,
            },
        )
        .unwrap();
        tools
            .invoke(
                "edit_file",
                json!({"path": "notes.txt", "old_string": "hello", "new_string": "world"}),
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.path().join("notes.txt")).unwrap(),
            "world\n"
        );
    }
}
