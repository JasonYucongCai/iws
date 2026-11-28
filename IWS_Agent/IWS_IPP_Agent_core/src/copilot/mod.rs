pub(crate) mod control_loop;

use crate::{AgentConfigurationError, AgentObject, control_loop::AgentMode};
use iws_agent_tools::ToolProvider;
use iws_agentic::manifest::AgentManifest;
use iws_llm::ModelBackend;
use std::sync::Arc;

pub struct CopilotAgent;

impl CopilotAgent {
    pub fn bind(
        manifest: AgentManifest,
        model: impl Into<String>,
        backend: Arc<dyn ModelBackend>,
        tools: Arc<dyn ToolProvider>,
        mode: AgentMode,
    ) -> Result<AgentObject, AgentConfigurationError> {
        AgentObject::new(manifest, model, backend)?.with_runtime(control_loop::runtime(mode, tools))
    }
}
