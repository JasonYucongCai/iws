use crate::workspace::{Action, ToolSpec};

pub(crate) const TOOLS: &[ToolSpec] = &[
    ToolSpec::new("read_file", Action::Read),
    ToolSpec::new("create_file", Action::Create),
    ToolSpec::new("write_file", Action::Write),
    ToolSpec::new("replace_string", Action::Edit),
    ToolSpec::new("list_directory", Action::List),
    ToolSpec::new("create_directory", Action::Directory),
    ToolSpec::new("file_search", Action::Find),
    ToolSpec::new("grep_search", Action::Search),
    ToolSpec::new("run_in_terminal", Action::Shell),
];

pub type CopilotTools = crate::workspace::WorkspaceTools;

pub fn open(
    root: impl AsRef<std::path::Path>,
    permissions: crate::workspace::ToolPermissions,
) -> Result<CopilotTools, crate::ToolConfigurationError> {
    CopilotTools::open(crate::workspace::ToolSet::Copilot, root, permissions)
}
