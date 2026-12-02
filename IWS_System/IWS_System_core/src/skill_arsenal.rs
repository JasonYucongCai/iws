use std::{path::{Path, PathBuf}, time::Duration};

use iws_agent_tools::ToolFault;
use serde::Deserialize;
use serde_json::{Value, json};

const MAX_MARKDOWN_BYTES: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    name: String,
    source: Option<String>,
    markdown: Option<String>,
}

pub(crate) fn workspace_arsenal_root(workspace: &Path) -> Option<PathBuf> {
    let workspace = workspace.canonicalize().ok()?;
    let root = workspace.join("IWS_Aresenal");
    let canonical = root.canonicalize().ok()?;
    (canonical == root && root.join("skill_arsenal/skill_arsenal.md").is_file()).then_some(root)
}

fn pinned_source(source: &str) -> Result<String, ToolFault> {
    let path = source.strip_prefix("https://raw.githubusercontent.com/").ok_or(ToolFault::InvalidRequest)?;
    let parts: Vec<_> = path.split('/').collect();
    if source.len() > 512 || !(4..=12).contains(&parts.len()) || parts.last() != Some(&"SKILL.md")
        || parts[2].len() != 40 || !parts[2].bytes().all(|byte| byte.is_ascii_hexdigit())
        || parts.iter().any(|part| part.is_empty() || part.starts_with('.') || !part.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))) {
        return Err(ToolFault::InvalidRequest);
    }
    Ok(source.to_owned())
}

async fn download(source: &str) -> Result<String, ToolFault> {
    let mut response = reqwest::Client::builder()
        .no_proxy().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(8))
        .build().map_err(|_| ToolFault::ExecutionFailed)?
        .get(source).send().await.map_err(|_| ToolFault::ReadFailed)?;
    if response.status() != reqwest::StatusCode::OK { return Err(ToolFault::ReadFailed); }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ToolFault::ReadFailed)? {
        if bytes.len().saturating_add(chunk.len()) > MAX_MARKDOWN_BYTES { return Err(ToolFault::LimitExceeded); }
        bytes.extend(chunk);
    }
    String::from_utf8(bytes).map_err(|_| ToolFault::InvalidRequest)
}

pub(crate) async fn prepare(root: &Path, input: &str) -> Result<Value, ToolFault> {
    let request: Import = serde_json::from_str(input).map_err(|_| ToolFault::InvalidRequest)?;
    if !(1..=48).contains(&request.name.len()) || !request.name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-') {
        return Err(ToolFault::InvalidRequest);
    }
    let folder = format!("skill-{}", request.name);
    let target = root.join(&folder);
    if target.exists() { return Err(ToolFault::PermissionDenied); }
    let (markdown, origin) = match (request.markdown, request.source) {
        (Some(text), None) => (text, "Local operator import".to_owned()),
        (None, Some(source)) => {
            let source = pinned_source(&source)?;
            (download(&source).await?, source)
        }
        _ => return Err(ToolFault::InvalidRequest),
    };
    if markdown.trim().is_empty() || markdown.contains('\0') { return Err(ToolFault::InvalidRequest); }
    if markdown.len() > MAX_MARKDOWN_BYTES { return Err(ToolFault::LimitExceeded); }
    std::fs::create_dir(&target).map_err(|_| ToolFault::WriteFailed)?;
    let written = (|| {
        use std::{fs::OpenOptions, io::Write};
        std::fs::create_dir(target.join("_methodologies"))?;
        std::fs::create_dir(target.join("_tools"))?;
        for (relative, text) in [
            ("_methodologies/SKILL.md", markdown),
            ("_tools/README.md", "No tools bound. This is a draft.\n".to_owned()),
            ("arsenal.md", format!("# {folder}\n\nSource: {origin}\n\nDraft methodology. Not enabled or loaded by an agent.\n")),
        ] {
            OpenOptions::new().create_new(true).write(true).open(target.join(relative))?.write_all(text.as_bytes())?;
        }
        Ok::<(), std::io::Error>(())
    })();
    if written.is_err() { return Err(ToolFault::WriteFailed); }
    Ok(json!({"text": format!("Prepared {folder}/_methodologies/SKILL.md. Draft only.")}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_import_creates_only_a_methodology_and_never_overwrites() {
        let root = tempfile::tempdir().unwrap();
        let request = json!({"name":"sample","markdown":"# Sample"}).to_string();
        assert!(prepare(root.path(), &request).await.is_ok());
        assert_eq!(std::fs::read_to_string(root.path().join("skill-sample/_methodologies/SKILL.md")).unwrap(), "# Sample");
        assert!(!root.path().join("skill-sample/_shared_system_and_IPP/ipp.node.json").exists());
        assert_eq!(prepare(root.path(), &request).await, Err(ToolFault::PermissionDenied));
        assert!(pinned_source("https://raw.githubusercontent.com/user/repo/main/SKILL.md").is_err());
        assert!(pinned_source("https://localhost/user/repo/0000000000000000000000000000000000000000/SKILL.md").is_err());
        assert!(pinned_source("https://raw.githubusercontent.com/user/repo/0000000000000000000000000000000000000000/SKILL.md").is_ok());
    }
}