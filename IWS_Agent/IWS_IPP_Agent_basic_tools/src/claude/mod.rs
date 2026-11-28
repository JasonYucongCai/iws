use crate::workspace::{Action, ToolSpec};

pub(crate) const TOOLS: &[ToolSpec] = &[
    ToolSpec::new("Read", Action::Read),
    ToolSpec::new("Write", Action::Write),
    ToolSpec::new("Edit", Action::Edit),
    ToolSpec::new("Glob", Action::Find),
    ToolSpec::new("Grep", Action::Search),
    ToolSpec::new("Bash", Action::Shell),
];

pub type ClaudeTools = crate::workspace::WorkspaceTools;

pub fn open(
    root: impl AsRef<std::path::Path>,
    permissions: crate::workspace::ToolPermissions,
) -> Result<ClaudeTools, crate::ToolConfigurationError> {
    ClaudeTools::open(crate::workspace::ToolSet::Claude, root, permissions)
}
