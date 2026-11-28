use crate::workspace::{Action, ToolSpec};

pub(crate) const TOOLS: &[ToolSpec] = &[
    ToolSpec::new("read_file", Action::Read),
    ToolSpec::new("write_file", Action::Write),
    ToolSpec::new("edit_file", Action::Edit),
    ToolSpec::new("list_directory", Action::List),
    ToolSpec::new("search_files", Action::Find),
    ToolSpec::new("grep_search", Action::Search),
    ToolSpec::new("shell_command", Action::Shell),
];

pub type GrokTools = crate::workspace::WorkspaceTools;

pub fn open(
    root: impl AsRef<std::path::Path>,
    permissions: crate::workspace::ToolPermissions,
) -> Result<GrokTools, crate::ToolConfigurationError> {
    GrokTools::open(crate::workspace::ToolSet::Grok, root, permissions)
}
