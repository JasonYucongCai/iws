use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const INSTRUCTION_DIRECTORY: &str = "IWS_Agent/IWS_IPP_and_Agent_instructions";
pub const IPP_NODE_DECLARATION: &str = include_str!("../../IWS_IPP_and_Agent_instructions/ipp.node.json");

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Claude,
    Codex,
    #[default]
    Copilot,
    Grok,
}

impl AgentKind {
    pub const ALL: [Self; 4] = [Self::Claude, Self::Codex, Self::Copilot, Self::Grok];

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Copilot => "copilot",
            Self::Grok => "grok",
        }
    }

    pub const fn instructions(self) -> &'static str {
        match self {
            Self::Claude => include_str!("../../IWS_IPP_and_Agent_instructions/claude_prompt.md"),
            Self::Codex => include_str!("../../IWS_IPP_and_Agent_instructions/codex_prompt.md"),
            Self::Copilot => include_str!("../../IWS_IPP_and_Agent_instructions/copilot_prompt.md"),
            Self::Grok => include_str!("../../IWS_IPP_and_Agent_instructions/grok_prompt.md"),
        }
    }

    pub fn instruction_path(self, workspace: &Path) -> PathBuf {
        workspace
            .join(INSTRUCTION_DIRECTORY)
            .join(format!("{}_prompt.md", self.id()))
    }

    pub fn load_instructions(self, workspace: &Path) -> io::Result<String> {
        let canonical_workspace = workspace.canonicalize()?;
        let path = self.instruction_path(&canonical_workspace);
        let canonical_path = path.canonicalize()?;
        ensure_instruction_path_within_workspace(&canonical_workspace, &canonical_path)?;
        if !std::fs::metadata(&canonical_path)?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "instruction file not found",
            ));
        }
        let mut prompt = String::new();
        std::fs::File::open(canonical_path)?
            .take(crate::MAX_PROMPT_MESSAGE_BYTES as u64 + 1)
            .read_to_string(&mut prompt)?;
        if prompt.len() > crate::MAX_PROMPT_MESSAGE_BYTES || prompt.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "instructions must be nonempty and fit the prompt byte limit",
            ));
        }
        Ok(prompt)
    }

    pub const fn repetition_limit(self) -> usize {
        match self {
            Self::Grok => 2,
            _ => 3,
        }
    }
}

fn ensure_instruction_path_within_workspace(
    canonical_workspace: &Path,
    canonical_instruction: &Path,
) -> io::Result<()> {
    if canonical_instruction.starts_with(canonical_workspace) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "instruction file resolves outside the workspace",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentKind, ensure_instruction_path_within_workspace};

    #[test]
    fn four_reference_families_have_distinct_stable_identities() {
        let ids: Vec<_> = AgentKind::ALL.into_iter().map(AgentKind::id).collect();
        assert_eq!(ids, ["claude", "codex", "copilot", "grok"]);
        for family in AgentKind::ALL {
            assert_eq!(serde_json::to_value(family).unwrap(), family.id());
            assert!(!family.instructions().is_empty());
        }
    }

    #[test]
    fn resolved_instruction_paths_must_remain_within_the_workspace() {
        let workspace = tempfile::tempdir().unwrap();
        let inside = workspace.path().join("inside.md");
        std::fs::write(&inside, "trusted").unwrap();
        let canonical_workspace = workspace.path().canonicalize().unwrap();
        let canonical_inside = inside.canonicalize().unwrap();
        assert!(
            ensure_instruction_path_within_workspace(&canonical_workspace, &canonical_inside)
                .is_ok()
        );

        let outside = tempfile::tempdir().unwrap();
        let external_instruction = outside.path().join("external.md");
        std::fs::write(&external_instruction, "outside").unwrap();
        let error = ensure_instruction_path_within_workspace(
            &canonical_workspace,
            &external_instruction.canonicalize().unwrap(),
        )
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn embedded_and_checkout_instructions_agree() {
        let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for family in AgentKind::ALL {
            assert_eq!(family.load_instructions(&workspace).unwrap(), family.instructions());
        }
    }

    #[test]
    fn disk_instruction_file_respects_prompt_byte_limit() {
        let workspace = tempfile::tempdir().unwrap();
        let kind = AgentKind::Copilot;
        let path = kind.instruction_path(workspace.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();

        let limit = crate::MAX_PROMPT_MESSAGE_BYTES;
        let exact_prompt = "é".repeat(limit / 2);
        assert_eq!(exact_prompt.len(), limit);
        assert!(exact_prompt.chars().count() < exact_prompt.len());

        std::fs::write(&path, &exact_prompt).unwrap();
        assert_eq!(
            kind.load_instructions(workspace.path()).unwrap(),
            exact_prompt
        );

        std::fs::write(&path, format!("{exact_prompt}x")).unwrap();
        assert_eq!(
            kind.load_instructions(workspace.path()).unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
    }
}
