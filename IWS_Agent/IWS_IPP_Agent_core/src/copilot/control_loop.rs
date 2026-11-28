use crate::{
    control_loop::{AgentMode, AgentRuntime, FamilyLoopPolicy},
    families::AgentKind,
};
use iws_agent_tools::ToolProvider;
use std::sync::Arc;

pub(crate) const POLICY: FamilyLoopPolicy = FamilyLoopPolicy {
    instructions: AgentKind::Copilot.instructions(),
    repetition_limit: AgentKind::Copilot.repetition_limit(),
    require_completion_after_tool_use: false,
    max_stop_blocks: 2,
};

pub(crate) fn runtime(mode: AgentMode, tools: Arc<dyn ToolProvider>) -> AgentRuntime {
    AgentRuntime::new_with_policy(AgentKind::Copilot, mode, tools, POLICY)
}
