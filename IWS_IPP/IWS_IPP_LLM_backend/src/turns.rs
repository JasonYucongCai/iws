use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{ModelRequest, ModelResponse};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModelTool {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCall {
    pub call_id: String,
    pub tool_id: String,
    pub arguments: Value,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TurnMessage {
    Assistant {
        content: String,
        tool_calls: Vec<ToolCall>,
        continuation: Value,
    },
    ToolResult {
        call_id: String,
        content: String,
        is_error: bool,
    },
    User {
        content: String,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)] // iws-llm serialize native model turns at the IPP boundary 2026-12-03-14-59
#[serde(deny_unknown_fields)] // iws-llm reject undeclared turn request fields 2026-12-03-14-59
pub struct ModelTurn {
    pub request: ModelRequest,
    pub tools: Vec<ModelTool>,
    pub conversation: Vec<TurnMessage>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)] // iws-llm serialize native model turn results at the IPP boundary 2026-12-03-14-59
#[serde(deny_unknown_fields)] // iws-llm reject undeclared turn result fields 2026-12-03-14-59
pub struct TurnResponse {
    pub response: ModelResponse,
    pub tool_calls: Vec<ToolCall>,
    pub continuation: Value,
}
