use crate::workspace::{Action, ToolSpec};

pub(crate) const TOOLS: &[ToolSpec] = &[
    ToolSpec::new("read_file", Action::Read),
    ToolSpec::new("write_file", Action::Write),
    ToolSpec::new("list_directory", Action::List),
    ToolSpec::new("search_files", Action::Find),
    ToolSpec::new("grep_search", Action::Search),
    ToolSpec::new("apply_patch", Action::Patch),
    ToolSpec::new("shell_command", Action::Shell),
    ToolSpec::new("current_time", Action::Time),
];

pub type CodexTools = crate::workspace::WorkspaceTools;

pub fn open(
    root: impl AsRef<std::path::Path>,
    permissions: crate::workspace::ToolPermissions,
) -> Result<CodexTools, crate::ToolConfigurationError> {
    CodexTools::open(crate::workspace::ToolSet::Codex, root, permissions)
}
