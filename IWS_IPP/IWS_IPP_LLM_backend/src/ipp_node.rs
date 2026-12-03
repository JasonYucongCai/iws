use std::{collections::BTreeMap, sync::Arc, time::Duration}; // iws-llm construct both declared model channels 2026-12-03-14-59

use async_trait::async_trait;
use iws_ipp_runtime::executor::ExecuteFault; // iws-llm map guarded service failures to model faults 2026-12-03-08-50
use iws_ipp_runtime::ports::{AuditStore, ObjectFault, PolicyFault, PolicyGuard, ProcessingObject}; // iws-llm enforce the bound Agent caller at the LLM Object 2026-12-03-08-50
use iws_ipp_runtime::records::{InputOrigin, InvocationContext, ObjectRequest}; // iws-llm validate trusted source qualifiers for model service calls 2026-12-03-08-50
use iws_ipp_runtime::routing::{ChannelBinding, ConstructionError, RoutingLimits, RuntimeNode, ServiceCaller}; // iws-llm continue buffered and native Agent turns through IPP 2026-12-03-14-59
use serde::{Deserialize, Serialize}; // iws-llm define the versioned buffered result contract 2026-12-03-08-50
use serde_json::Value;

use crate::{BackendCapabilities, ModelBackend, ModelBackendIdentity, ModelFault, ModelRequest, ModelResponse}; // iws-llm retain backend identity and typed buffered results 2026-12-03-08-50
use crate::turns::{ModelTurn, ToolCall, TurnResponse}; // iws-llm preserve native tool calls and provider continuation 2026-12-03-14-59

pub const DECLARATION: &str = include_str!("../ipp.node.json");
pub const BUFFERED_MODEL_RESULT_VERSION: u16 = 2; // iws-llm version buffered success and typed-fault outcomes 2026-12-03-08-50
pub const MODEL_TURN_RESULT_VERSION: u16 = 1; // iws-llm version the native tool-turn result contract 2026-12-03-14-59

struct ModelObject {
    backend: Arc<dyn ModelBackend>,
    model_id: String,
}

fn fault(code: &str) -> ObjectFault {
    ObjectFault {
        code: code.to_owned(),
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)] // iws-llm expose safe typed provider faults on the IPP boundary 2026-12-03-08-50
#[serde(tag = "code", rename_all = "snake_case")] // iws-llm keep fault variants explicit in buffered contract v2 2026-12-03-08-50
pub enum BufferedModelFaultV2 { // iws-llm define the versioned buffered fault vocabulary 2026-12-03-08-50
    InvalidRequest, // iws-llm avoid forwarding arbitrary request diagnostics 2026-12-03-08-50
    RequestTooLarge { bytes: usize, limit: usize }, // iws-llm preserve bounded request-size evidence 2026-12-03-08-50
    Unavailable, // iws-llm preserve provider availability faults 2026-12-03-08-50
    RateLimited, // iws-llm preserve provider quota faults 2026-12-03-08-50
    Timeout, // iws-llm preserve provider timeout faults 2026-12-03-08-50
    AuthenticationFailed, // iws-llm preserve provider authentication faults 2026-12-03-08-50
    AccessDenied, // iws-llm preserve provider access faults 2026-12-03-08-50
    Rejected, // iws-llm preserve provider request rejection 2026-12-03-08-50
    InvalidResponse, // iws-llm preserve provider decoding faults 2026-12-03-08-50
    ResponseTooLarge, // iws-llm preserve provider response bounds 2026-12-03-08-50
    OutputSchemaMismatch, // iws-llm preserve structured-output validation faults 2026-12-03-08-50
} // iws-llm finish the typed buffered fault vocabulary 2026-12-03-08-50

impl From<ModelFault> for BufferedModelFaultV2 { // iws-llm translate typed backend faults to the versioned wire form 2026-12-03-08-50
    fn from(fault: ModelFault) -> Self { // iws-llm convert only stable fault categories 2026-12-03-08-50
        match fault { // iws-llm retain request-size details without provider payloads 2026-12-03-08-50
            ModelFault::InvalidRequest(_) => Self::InvalidRequest, // iws-llm omit arbitrary diagnostic text from the wire 2026-12-03-08-50
            ModelFault::RequestTooLarge { bytes, limit } => Self::RequestTooLarge { bytes, limit }, // iws-llm preserve bounded request-size details 2026-12-03-08-50
            ModelFault::Unavailable => Self::Unavailable, // iws-llm preserve availability classification 2026-12-03-08-50
            ModelFault::RateLimited => Self::RateLimited, // iws-llm preserve rate-limit classification 2026-12-03-08-50
            ModelFault::Timeout => Self::Timeout, // iws-llm preserve timeout classification 2026-12-03-08-50
            ModelFault::AuthenticationFailed => Self::AuthenticationFailed, // iws-llm preserve authentication classification 2026-12-03-08-50
            ModelFault::AccessDenied => Self::AccessDenied, // iws-llm preserve access-denial classification 2026-12-03-08-50
            ModelFault::Rejected => Self::Rejected, // iws-llm preserve request-rejection classification 2026-12-03-08-50
            ModelFault::InvalidResponse => Self::InvalidResponse, // iws-llm preserve response-validation classification 2026-12-03-08-50
            ModelFault::ResponseTooLarge => Self::ResponseTooLarge, // iws-llm preserve response-size classification 2026-12-03-08-50
            ModelFault::OutputSchemaMismatch => Self::OutputSchemaMismatch, // iws-llm preserve schema-validation classification 2026-12-03-08-50
        } // iws-llm finish typed backend fault mapping 2026-12-03-08-50
    } // iws-llm finish buffered fault conversion 2026-12-03-08-50
} // iws-llm finish conversion to buffered fault v2 2026-12-03-08-50

impl From<BufferedModelFaultV2> for ModelFault { // iws-llm restore typed faults after Executor validation 2026-12-03-08-50
    fn from(fault: BufferedModelFaultV2) -> Self { // iws-llm reconstruct stable model fault variants 2026-12-03-08-50
        match fault { // iws-llm retain only bounded fault data 2026-12-03-08-50
            BufferedModelFaultV2::InvalidRequest => Self::InvalidRequest("buffered IPP request was rejected".to_owned()), // iws-llm use a fixed safe request-fault message 2026-12-03-08-50
            BufferedModelFaultV2::RequestTooLarge { bytes, limit } => Self::RequestTooLarge { bytes, limit }, // iws-llm restore request-size details 2026-12-03-08-50
            BufferedModelFaultV2::Unavailable => Self::Unavailable, // iws-llm restore availability classification 2026-12-03-08-50
            BufferedModelFaultV2::RateLimited => Self::RateLimited, // iws-llm restore rate-limit classification 2026-12-03-08-50
            BufferedModelFaultV2::Timeout => Self::Timeout, // iws-llm restore timeout classification 2026-12-03-08-50
            BufferedModelFaultV2::AuthenticationFailed => Self::AuthenticationFailed, // iws-llm restore authentication classification 2026-12-03-08-50
            BufferedModelFaultV2::AccessDenied => Self::AccessDenied, // iws-llm restore access-denial classification 2026-12-03-08-50
            BufferedModelFaultV2::Rejected => Self::Rejected, // iws-llm restore request-rejection classification 2026-12-03-08-50
            BufferedModelFaultV2::InvalidResponse => Self::InvalidResponse, // iws-llm restore response-validation classification 2026-12-03-08-50
            BufferedModelFaultV2::ResponseTooLarge => Self::ResponseTooLarge, // iws-llm restore response-size classification 2026-12-03-08-50
            BufferedModelFaultV2::OutputSchemaMismatch => Self::OutputSchemaMismatch, // iws-llm restore schema-validation classification 2026-12-03-08-50
        } // iws-llm finish buffered fault restoration 2026-12-03-08-50
    } // iws-llm finish conversion from buffered fault v2 2026-12-03-08-50
} // iws-llm finish restoration to the ModelFault API 2026-12-03-08-50

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)] // iws-llm define buffered model success and failure outcomes 2026-12-03-08-50
#[serde(tag = "status", rename_all = "snake_case")] // iws-llm discriminate the versioned buffered result variants 2026-12-03-08-50
pub enum BufferedModelOutcomeV2 { // iws-llm publish request-correlated LLM Object outcomes 2026-12-03-08-50
    Completed { contract_version: u16, response: ModelResponse }, // iws-llm keep response identity and usage in the success branch 2026-12-03-08-50
    Failed { contract_version: u16, request_id: String, fault: BufferedModelFaultV2 }, // iws-llm bind typed failure to its original request 2026-12-03-08-50
} // iws-llm finish buffered model outcome v2 2026-12-03-08-50

impl BufferedModelOutcomeV2 { // iws-llm centralize request-correlated outcome construction and validation 2026-12-03-08-50
    fn failed(request_id: String, fault: ModelFault) -> Self { // iws-llm bind typed failures to their model request 2026-12-03-08-50
        Self::Failed { contract_version: BUFFERED_MODEL_RESULT_VERSION, request_id, fault: fault.into() } // iws-llm emit the current versioned fault envelope 2026-12-03-08-50
    } // iws-llm finish typed failure construction 2026-12-03-08-50

    fn into_response(self, expected_request_id: &str) -> Result<ModelResponse, ModelFault> { // iws-llm reject stale or mismatched buffered results 2026-12-03-08-50
        match self { // iws-llm validate version and request ownership before returning output 2026-12-03-08-50
            Self::Completed { contract_version, response } if contract_version == BUFFERED_MODEL_RESULT_VERSION && response.request_id == expected_request_id => Ok(response), // iws-llm preserve only matching successful responses 2026-12-03-08-50
            Self::Failed { contract_version, request_id, fault } if contract_version == BUFFERED_MODEL_RESULT_VERSION && request_id == expected_request_id => Err(fault.into()), // iws-llm restore only the matching typed provider fault 2026-12-03-08-50
            _ => Err(ModelFault::InvalidResponse), // iws-llm reject unsupported versions and foreign model results 2026-12-03-08-50
        } // iws-llm finish buffered result identity validation 2026-12-03-08-50
    } // iws-llm finish buffered response extraction 2026-12-03-08-50
} // iws-llm finish buffered model outcome helpers 2026-12-03-08-50

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)] // iws-llm version native tool calls and opaque continuation 2026-12-03-14-59
#[serde(tag = "status", rename_all = "snake_case")] // iws-llm distinguish completed and failed model turns 2026-12-03-14-59
pub enum ModelTurnOutcomeV1 { // iws-llm carry full provider turn results through the LLM Executor 2026-12-03-14-59
    Completed { // iws-llm preserve successful native model-turn data 2026-12-03-14-59
        contract_version: u16, // iws-llm pin the turn-result contract version 2026-12-03-14-59
        response: ModelResponse, // iws-llm preserve request identity and token usage 2026-12-03-14-59
        tool_calls: Vec<ToolCall>, // iws-llm preserve provider-native action proposals 2026-12-03-14-59
        continuation: Value, // iws-llm preserve opaque provider continuation exactly 2026-12-03-14-59
    }, // iws-llm finish successful model-turn fields 2026-12-03-14-59
    Failed { // iws-llm preserve typed provider faults for a model turn 2026-12-03-14-59
        contract_version: u16, // iws-llm pin the turn-result contract version 2026-12-03-14-59
        request_id: String, // iws-llm bind the failure to its original request 2026-12-03-14-59
        fault: BufferedModelFaultV2, // iws-llm reuse stable bounded provider fault categories 2026-12-03-14-59
    }, // iws-llm finish failed model-turn fields 2026-12-03-14-59
} // iws-llm finish native model-turn result contract 2026-12-03-14-59

impl ModelTurnOutcomeV1 { // iws-llm validate native turn identity before returning provider data 2026-12-03-14-59
    fn failed(request_id: String, fault: ModelFault) -> Self { // iws-llm bind a typed failure to its request 2026-12-03-14-59
        Self::Failed { contract_version: MODEL_TURN_RESULT_VERSION, request_id, fault: fault.into() } // iws-llm emit a versioned redacted failure 2026-12-03-14-59
    } // iws-llm finish native failure construction 2026-12-03-14-59

    fn into_turn_response(self, expected_request_id: &str) -> Result<TurnResponse, ModelFault> { // iws-llm reject stale or foreign native turn results 2026-12-03-14-59
        match self { // iws-llm verify version and request ownership before exposing a turn 2026-12-03-14-59
            Self::Completed { contract_version, response, tool_calls, continuation } if contract_version == MODEL_TURN_RESULT_VERSION && response.request_id == expected_request_id => Ok(TurnResponse { response, tool_calls, continuation }), // iws-llm return every validated native turn field 2026-12-03-14-59
            Self::Failed { contract_version, request_id, fault } if contract_version == MODEL_TURN_RESULT_VERSION && request_id == expected_request_id => Err(fault.into()), // iws-llm restore only the matching typed provider fault 2026-12-03-14-59
            _ => Err(ModelFault::InvalidResponse), // iws-llm reject unsupported versions and mismatched identities 2026-12-03-14-59
        } // iws-llm finish native turn result validation 2026-12-03-14-59
    } // iws-llm finish native result extraction 2026-12-03-14-59
} // iws-llm finish native model-turn outcome helpers 2026-12-03-14-59

#[async_trait]
impl ProcessingObject for ModelObject {
    async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> {
        match request.context.channel_id.as_str() { // iws-llm select the schema-bound model operation 2026-12-03-14-59
            "complete_turn" => return self.process_turn(request.payload).await, // iws-llm preserve complete native-turn payloads 2026-12-03-14-59
            "complete" => {} // iws-llm retain the existing buffered operation 2026-12-03-14-59
            _ => return Err(fault("LLM_IPP_CHANNEL_UNSUPPORTED")), // iws-llm reject undeclared model operations 2026-12-03-14-59
        } // iws-llm finish operation selection 2026-12-03-14-59
        let input: ModelRequest = serde_json::from_value(request.payload)
            .map_err(|_| fault("LLM_IPP_INVALID_REQUEST"))?;
        let capabilities = self.backend.capabilities(); // iws-llm snapshot buffered capabilities for this admitted request 2026-12-03-08-50
        if input.model_id != self.model_id || !capabilities.buffered_output { // iws-llm retain exact model binding and buffered-mode checks 2026-12-03-08-50
            return Err(fault("LLM_IPP_MODEL_NOT_BOUND"));
        }
        let request_id = input.request_id.clone();
        let rejected = if input.response_schema.is_some() && !capabilities.structured_output { // iws-llm preserve structured-output capability as a typed buffered outcome 2026-12-03-08-50
            Some(ModelFault::InvalidRequest("structured output is unavailable".to_owned())) // iws-llm withhold unsupported structured requests before backend dispatch 2026-12-03-08-50
        } else if self.backend.max_output_tokens().is_some_and(|max| input.max_output_tokens > max) { // iws-llm preserve the bound output-token ceiling 2026-12-03-08-50
            Some(ModelFault::InvalidRequest("output-token limit exceeds the bound model".to_owned())) // iws-llm reject over-budget requests before backend dispatch 2026-12-03-08-50
        } else { // iws-llm allow only requests passing local capability and budget checks 2026-12-03-08-50
            None // iws-llm continue with an eligible buffered model request 2026-12-03-08-50
        }; // iws-llm finish buffered request preflight 2026-12-03-08-50
        let outcome = if let Some(fault) = rejected { // iws-llm return typed preflight failures without invoking the provider 2026-12-03-08-50
            BufferedModelOutcomeV2::failed(request_id.clone(), fault) // iws-llm correlate preflight failure to the original request 2026-12-03-08-50
        } else { // iws-llm invoke only a validated buffered request 2026-12-03-08-50
            match self.backend.complete(input).await { // iws-llm preserve provider results and typed faults across IPP 2026-12-03-08-50
                Ok(response) if response.request_id == request_id => BufferedModelOutcomeV2::Completed { contract_version: BUFFERED_MODEL_RESULT_VERSION, response }, // iws-llm retain matching response identity and usage 2026-12-03-08-50
                Ok(_) => BufferedModelOutcomeV2::failed(request_id.clone(), ModelFault::InvalidResponse), // iws-llm mark a foreign provider response as a typed invalid response 2026-12-03-08-50
                Err(fault) => BufferedModelOutcomeV2::failed(request_id.clone(), fault), // iws-llm preserve the provider fault category without raw diagnostics 2026-12-03-08-50
            } // iws-llm finish buffered provider execution 2026-12-03-08-50
        }; // iws-llm finish request-bound buffered result selection 2026-12-03-08-50
        serde_json::to_value(outcome).map_err(|_| fault("LLM_IPP_INVALID_RESPONSE")) // iws-llm serialize the versioned buffered contract 2026-12-03-08-50
    }
}

impl ModelObject { // iws-llm handle the separately versioned native model-turn contract 2026-12-03-14-59
    async fn process_turn(&self, payload: Value) -> Result<Value, ObjectFault> { // iws-llm process tool calls and provider continuation without flattening 2026-12-03-14-59
        let input: ModelTurn = serde_json::from_value(payload).map_err(|_| fault("LLM_IPP_INVALID_REQUEST"))?; // iws-llm decode the declared native turn request 2026-12-03-14-59
        let capabilities = self.backend.capabilities(); // iws-llm snapshot native backend capabilities for this turn 2026-12-03-14-59
        if input.request.model_id != self.model_id { // iws-llm enforce the bound model identity before backend use 2026-12-03-14-59
            return Err(fault("LLM_IPP_MODEL_NOT_BOUND")); // iws-llm reject foreign model requests before dispatch 2026-12-03-14-59
        } // iws-llm finish native model identity validation 2026-12-03-14-59
        let request_id = input.request.request_id.clone(); // iws-llm retain the expected provider request identity 2026-12-03-14-59
        let rejected = if !capabilities.buffered_output { // iws-llm require buffered native turn results at this IPP boundary 2026-12-03-14-59
            Some(ModelFault::InvalidRequest("buffered turn output is unavailable".to_owned())) // iws-llm reject unsupported output mode before backend use 2026-12-03-14-59
        } else if input.request.response_schema.is_some() && !capabilities.structured_output { // iws-llm preserve structured-output capability checks 2026-12-03-14-59
            Some(ModelFault::InvalidRequest("structured output is unavailable".to_owned())) // iws-llm reject unsupported structured turns before dispatch 2026-12-03-14-59
        } else if self.backend.max_output_tokens().is_some_and(|max| input.request.max_output_tokens > max) { // iws-llm enforce the bound output-token ceiling 2026-12-03-14-59
            Some(ModelFault::InvalidRequest("output-token limit exceeds the bound model".to_owned())) // iws-llm reject over-budget turns before backend use 2026-12-03-14-59
        } else if !capabilities.tool_calls && (!input.tools.is_empty() || !input.conversation.is_empty()) { // iws-llm prevent unsupported native continuation requests 2026-12-03-14-59
            Some(ModelFault::InvalidRequest("native tool continuation is unavailable".to_owned())) // iws-llm report unsupported continuation without invoking the backend 2026-12-03-14-59
        } else { // iws-llm admit only capability-conforming native turns 2026-12-03-14-59
            None // iws-llm continue with an eligible native turn 2026-12-03-14-59
        }; // iws-llm finish native turn preflight 2026-12-03-14-59
        let outcome = if let Some(fault) = rejected { // iws-llm return typed preflight failures without backend dispatch 2026-12-03-14-59
            ModelTurnOutcomeV1::failed(request_id.clone(), fault) // iws-llm bind the failure to the original turn 2026-12-03-14-59
        } else { // iws-llm invoke only a validated native model turn 2026-12-03-14-59
            match self.backend.complete_turn(input).await { // iws-llm preserve provider-native tool calls and continuation 2026-12-03-14-59
                Ok(turn) if turn.response.request_id == request_id => ModelTurnOutcomeV1::Completed { contract_version: MODEL_TURN_RESULT_VERSION, response: turn.response, tool_calls: turn.tool_calls, continuation: turn.continuation }, // iws-llm retain matching response, usage, calls and opaque continuation 2026-12-03-14-59
                Ok(_) => ModelTurnOutcomeV1::failed(request_id.clone(), ModelFault::InvalidResponse), // iws-llm classify foreign provider responses as invalid 2026-12-03-14-59
                Err(fault) => ModelTurnOutcomeV1::failed(request_id.clone(), fault), // iws-llm preserve typed provider failures without raw diagnostics 2026-12-03-14-59
            } // iws-llm finish native provider execution 2026-12-03-14-59
        }; // iws-llm finish request-bound native result selection 2026-12-03-14-59
        serde_json::to_value(outcome).map_err(|_| fault("LLM_IPP_INVALID_RESPONSE")) // iws-llm serialize the versioned native result contract 2026-12-03-14-59
    } // iws-llm finish native model-turn processing 2026-12-03-14-59
} // iws-llm finish ModelObject native-turn operation 2026-12-03-14-59

struct AgentModelPolicy { // iws-llm restrict the private LLM Object to its bound Agent caller 2026-12-03-08-50
    agent_node_id: String, // iws-llm retain the trusted parent node identity 2026-12-03-08-50
    agent_channel_id: String, // iws-llm retain the trusted parent channel identity 2026-12-03-08-50
    target_channel_id: String, // iws-llm bind policy to the selected model operation 2026-12-03-14-59
} // iws-llm finish bound Agent policy state 2026-12-03-08-50

#[async_trait] // iws-llm apply the PolicyGuard async service authorization contract 2026-12-03-10-16
impl PolicyGuard for AgentModelPolicy { // iws-llm enforce the bound Agent-to-model service edge 2026-12-03-08-50
    async fn authorize(&self, context: &InvocationContext) -> Result<(), PolicyFault> { // iws-llm validate trusted service source and model request identity 2026-12-03-08-50
        let identity_matches = context.source == InputOrigin::External // iws-llm require a bound in-process service continuation 2026-12-03-08-50
            && context.node_id == "iws-llm-backend" // iws-llm bind authorization to this model node 2026-12-03-08-50
            && context.channel_id == self.target_channel_id // iws-llm allow only the specifically bound model operation 2026-12-03-14-59
            && context.source_node_id.as_deref() == Some(self.agent_node_id.as_str()) // iws-llm restrict the source to the constructed Agent node 2026-12-03-08-50
            && context.source_channel_id.as_deref() == Some(self.agent_channel_id.as_str()) // iws-llm restrict the source to the constructed Agent channel 2026-12-03-08-50
            && context.edge_id.is_none() // iws-llm reject undeclared edge claims on the service call 2026-12-03-08-50
            && context.correlation_id.as_deref().is_some_and(|id| { // iws-llm require a bounded model request correlation 2026-12-03-08-50
                !id.trim().is_empty() && id.len() <= 1_024 && id == context.invocation_id // iws-llm bind correlation to the exact model request ID 2026-12-03-08-50
            }); // iws-llm finish source and identity validation 2026-12-03-08-50
        if identity_matches { // iws-llm allow only the trusted bound Agent call 2026-12-03-08-50
            Ok(()) // iws-llm admit the scoped model service request 2026-12-03-08-50
        } else { // iws-llm fail closed for unbound or malformed callers 2026-12-03-08-50
            Err(PolicyFault::Denied) // iws-llm reject without invoking the model backend 2026-12-03-08-50
        } // iws-llm finish model service authorization 2026-12-03-08-50
    } // iws-llm finish bound Agent model policy 2026-12-03-08-50
} // iws-llm finish trusted Agent source policy 2026-12-03-08-50

#[derive(Debug, thiserror::Error)] // iws-llm report unsupported binding capabilities explicitly 2026-12-03-08-50
pub enum BufferedAgentBindingError { // iws-llm describe buffered Agent binding failures 2026-12-03-08-50
    #[error("buffered Agent binding requires a no-tool backend with buffered output")] // iws-llm prevent silent loss of native provider continuation 2026-12-03-08-50
    UnsupportedCapabilities, // iws-llm reject native tool-call backends until their contract is versioned 2026-12-03-08-50
    #[error("Agent caller identity is required for a bound model service")] // iws-llm require a trusted Agent source for model calls 2026-12-03-08-50
    MissingAgentIdentity, // iws-llm fail closed on missing source binding 2026-12-03-08-50
    #[error(transparent)] // iws-llm preserve local RuntimeNode construction errors 2026-12-03-08-50
    Construction(#[from] ConstructionError), // iws-llm retain the typed IPP construction failure 2026-12-03-08-50
} // iws-llm finish buffered Agent binding errors 2026-12-03-08-50

#[derive(Debug, thiserror::Error)] // iws-llm report native-turn binding failures explicitly 2026-12-03-14-59
pub enum AgentTurnBindingError { // iws-llm describe model-turn binding preconditions 2026-12-03-14-59
    #[error("Agent model-turn binding requires buffered model output")] // iws-llm reject streaming-only backends without a chunk contract 2026-12-03-14-59
    UnsupportedCapabilities, // iws-llm fail closed when native turn output cannot be buffered 2026-12-03-14-59
    #[error("Agent caller identity is required for a bound model service")] // iws-llm require a trusted Agent source for model calls 2026-12-03-14-59
    MissingAgentIdentity, // iws-llm reject an incomplete source binding 2026-12-03-14-59
    #[error(transparent)] // iws-llm preserve local RuntimeNode construction errors 2026-12-03-14-59
    Construction(#[from] ConstructionError), // iws-llm retain the typed IPP construction failure 2026-12-03-14-59
} // iws-llm finish native-turn binding errors 2026-12-03-14-59

struct BoundBufferedModelBackend { // iws-llm adapt Agent model calls through a private bound LLM Executor 2026-12-03-08-50
    backend: Arc<dyn ModelBackend>, // iws-llm retain provider identity and declared capabilities 2026-12-03-08-50
    node: RuntimeNode, // iws-llm own the constructed buffered model Object and Executor 2026-12-03-08-50
    caller: ServiceCaller, // iws-llm continue the currently admitted Agent incidence 2026-12-03-08-50
} // iws-llm finish the Agent model adapter state 2026-12-03-08-50

pub fn bind_buffered_agent_backend( // iws-llm construct a buffered-only Agent-to-LLM service adapter 2026-12-03-08-50
    backend: Arc<dyn ModelBackend>, // iws-llm bind the already selected deployment backend 2026-12-03-08-50
    model_id: String, // iws-llm pin the model accepted by the LLM Object 2026-12-03-08-50
    agent_node_id: String, // iws-llm bind the trusted parent Agent node 2026-12-03-08-50
    agent_channel_id: String, // iws-llm bind the trusted parent Agent channel 2026-12-03-08-50
    audit: Arc<dyn AuditStore>, // iws-llm share append-only evidence across the bound service 2026-12-03-08-50
    timeout: Duration, // iws-llm bound the service Executor wait 2026-12-03-08-50
) -> Result<Arc<dyn ModelBackend>, BufferedAgentBindingError> { // iws-llm expose the Agent-facing ModelBackend contract 2026-12-03-08-50
    let capabilities = backend.capabilities(); // iws-llm inspect the selected backend before binding 2026-12-03-08-50
    if !capabilities.buffered_output || capabilities.tool_calls { // iws-llm reject unsupported streaming or native tool contracts 2026-12-03-08-50
        return Err(BufferedAgentBindingError::UnsupportedCapabilities); // iws-llm avoid dropping native continuation semantics 2026-12-03-08-50
    } // iws-llm finish buffered capability gate 2026-12-03-08-50
    if agent_node_id.trim().is_empty() || agent_channel_id.trim().is_empty() { // iws-llm require a concrete trusted caller binding 2026-12-03-08-50
        return Err(BufferedAgentBindingError::MissingAgentIdentity); // iws-llm fail closed on incomplete caller identity 2026-12-03-08-50
    } // iws-llm finish caller identity validation 2026-12-03-08-50
    let node = bind_agent_model_node(backend.clone(), model_id, agent_node_id.clone(), agent_channel_id.clone(), audit, timeout)?; // iws-llm bind both buffered and versioned native-turn channels 2026-12-03-14-59
    Ok(Arc::new(BoundBufferedModelBackend { // iws-llm return the Agent-facing service-backed backend 2026-12-03-08-50
        backend, // iws-llm delegate stable provider metadata to the selected backend 2026-12-03-08-50
        node, // iws-llm retain the LLM IPP runtime privately 2026-12-03-08-50
        caller: ServiceCaller::new(agent_node_id, agent_channel_id), // iws-llm bind continuations to the active Agent Object 2026-12-03-08-50
    })) // iws-llm finish trusted buffered Agent backend construction 2026-12-03-08-50
} // iws-llm finish buffered Agent service binding 2026-12-03-08-50

pub fn bind_agent_model_backend( // iws-llm bind a native-turn-capable backend through the LLM IPP node 2026-12-03-14-59
    backend: Arc<dyn ModelBackend>, // iws-llm retain the deployment-selected backend 2026-12-03-14-59
    model_id: String, // iws-llm pin the model accepted by the LLM Object 2026-12-03-14-59
    agent_node_id: String, // iws-llm authenticate the parent Agent node 2026-12-03-14-59
    agent_channel_id: String, // iws-llm authenticate the parent Agent channel 2026-12-03-14-59
    audit: Arc<dyn AuditStore>, // iws-llm share append-only evidence across the bound service 2026-12-03-14-59
    timeout: Duration, // iws-llm bound the service Executor wait 2026-12-03-14-59
) -> Result<Arc<dyn ModelBackend>, AgentTurnBindingError> { // iws-llm expose complete-turn and buffered methods to Agent 2026-12-03-15-02
    if !backend.capabilities().buffered_output { // iws-llm require a complete result for this turn contract 2026-12-03-14-59
        return Err(AgentTurnBindingError::UnsupportedCapabilities); // iws-llm reject unversioned streaming at construction 2026-12-03-14-59
    } // iws-llm finish native-turn output capability check 2026-12-03-14-59
    if agent_node_id.trim().is_empty() || agent_channel_id.trim().is_empty() { // iws-llm require a concrete trusted caller binding 2026-12-03-14-59
        return Err(AgentTurnBindingError::MissingAgentIdentity); // iws-llm fail closed on incomplete caller identity 2026-12-03-14-59
    } // iws-llm finish native-turn caller identity validation 2026-12-03-14-59
    let node = bind_agent_model_node(backend.clone(), model_id, agent_node_id.clone(), agent_channel_id.clone(), audit, timeout)?; // iws-llm install both versioned model operations 2026-12-03-14-59
    Ok(Arc::new(BoundBufferedModelBackend { // iws-llm preserve one Agent-facing backend interface 2026-12-03-14-59
        backend, // iws-llm delegate stable backend metadata to the selected provider 2026-12-03-14-59
        node, // iws-llm retain the dual-channel LLM IPP runtime privately 2026-12-03-14-59
        caller: ServiceCaller::new(agent_node_id, agent_channel_id), // iws-llm bind continuations to the active Agent Object 2026-12-03-14-59
    })) // iws-llm finish trusted native-turn Agent backend construction 2026-12-03-14-59
} // iws-llm finish native-turn Agent model binding 2026-12-03-14-59

#[async_trait] // iws-llm apply the ModelBackend async adapter contract 2026-12-03-10-16
impl ModelBackend for BoundBufferedModelBackend { // iws-llm preserve ModelBackend compatibility through IPP 2026-12-03-08-50
    fn backend_id(&self) -> &str { self.backend.backend_id() } // iws-llm retain the provider binding identity 2026-12-03-08-50
    fn identity(&self) -> ModelBackendIdentity { self.backend.identity() } // iws-llm retain provider and API metadata for audit 2026-12-03-08-50
    fn capabilities(&self) -> BackendCapabilities { self.backend.capabilities() } // iws-llm retain buffered and structured-output capabilities 2026-12-03-08-50
    fn max_output_tokens(&self) -> Option<u32> { self.backend.max_output_tokens() } // iws-llm retain the selected model output ceiling 2026-12-03-08-50

    async fn complete(&self, request: ModelRequest) -> Result<ModelResponse, ModelFault> { // iws-llm route buffered requests through the admitted Agent context 2026-12-03-08-50
        let request_id = request.request_id.clone(); // iws-llm retain the exact model request identity for the return check 2026-12-03-08-50
        let payload = serde_json::to_value(request).map_err(|_| ModelFault::InvalidRequest("buffered request could not be encoded".to_owned()))?; // iws-llm serialize only declared model business input 2026-12-03-08-50
        let execution = self.caller.invoke(&self.node, "complete", request_id.clone(), Some(request_id.clone()), payload).await.map_err(model_fault_from_execute)?; // iws-llm preserve admitted incidence, branch, and deadline 2026-12-03-08-50
        let outcome: BufferedModelOutcomeV2 = serde_json::from_value(execution.output).map_err(|_| ModelFault::InvalidResponse)?; // iws-llm validate the versioned LLM Object result 2026-12-03-09-34
        outcome.into_response(&request_id) // iws-llm reject mismatched or unsupported model outcomes 2026-12-03-08-50
    } // iws-llm finish bound buffered completion 2026-12-03-08-50

    async fn complete_turn(&self, turn: ModelTurn) -> Result<TurnResponse, ModelFault> { // iws-llm route native provider turns through their own IPP contract 2026-12-03-14-59
        let request_id = turn.request.request_id.clone(); // iws-llm retain exact turn identity for the return check 2026-12-03-14-59
        let payload = serde_json::to_value(turn).map_err(|_| ModelFault::InvalidRequest("native model turn could not be encoded".to_owned()))?; // iws-llm serialize the declared turn request without IPP metadata 2026-12-03-14-59
        let execution = self.caller.invoke(&self.node, "complete_turn", request_id.clone(), Some(request_id.clone()), payload).await.map_err(model_fault_from_execute)?; // iws-llm continue the admitted incidence through the native turn Executor 2026-12-03-14-59
        let outcome: ModelTurnOutcomeV1 = serde_json::from_value(execution.output).map_err(|_| ModelFault::InvalidResponse)?; // iws-llm validate the versioned native result contract 2026-12-03-14-59
        outcome.into_turn_response(&request_id) // iws-llm return only the matching tool calls and continuation 2026-12-03-14-59
    } // iws-llm finish bound native model-turn completion 2026-12-03-14-59
} // iws-llm finish the Agent-facing buffered ModelBackend adapter 2026-12-03-08-50

fn model_fault_from_execute(fault: ExecuteFault) -> ModelFault { // iws-llm map local Executor failures without hiding provider fault envelopes 2026-12-03-08-50
    match fault { // iws-llm preserve typed policy, timeout, schema, and Object categories 2026-12-03-08-50
        ExecuteFault::Policy(PolicyFault::Denied | PolicyFault::GrantDenied(_)) => ModelFault::AccessDenied, // iws-llm preserve trusted caller denial 2026-12-03-08-50
        ExecuteFault::Policy(PolicyFault::Unavailable) => ModelFault::Unavailable, // iws-llm preserve policy-service outage 2026-12-03-08-50
        ExecuteFault::Timeout => ModelFault::Timeout, // iws-llm preserve local deadline settlement 2026-12-03-08-50
        ExecuteFault::Object(object) => match object.code.as_str() { // iws-llm map the LLM Object's fixed typed faults 2026-12-03-08-50
            "LLM_IPP_INVALID_REQUEST" | "LLM_IPP_MODEL_NOT_BOUND" | "LLM_IPP_OUTPUT_SCHEMA_UNSUPPORTED" | "LLM_IPP_OUTPUT_BUDGET" => ModelFault::InvalidRequest("buffered IPP request was rejected".to_owned()), // iws-llm expose a bounded request failure 2026-12-03-08-50
            "LLM_IPP_RESPONSE_MISMATCH" | "LLM_IPP_INVALID_RESPONSE" => ModelFault::InvalidResponse, // iws-llm preserve response identity and decoding failures 2026-12-03-08-50
            _ => ModelFault::Unavailable, // iws-llm avoid forwarding unrecognized Object diagnostics 2026-12-03-08-50
        }, // iws-llm finish fixed Object fault mapping 2026-12-03-08-50
        ExecuteFault::InvalidContext(_) | ExecuteFault::InputDigestMismatch | ExecuteFault::InputSchema(_) => ModelFault::InvalidRequest("buffered IPP request was rejected".to_owned()), // iws-llm keep rejected model input typed and bounded 2026-12-03-08-50
        ExecuteFault::OutputSchema(_) | ExecuteFault::IntegrityEncoding => ModelFault::InvalidResponse, // iws-llm preserve invalid result evidence 2026-12-03-08-50
        ExecuteFault::Audit(_) => ModelFault::Unavailable, // iws-llm fail closed on missing mandatory IPP audit 2026-12-03-08-50
        _ => ModelFault::Unavailable, // iws-llm keep unsupported Executor failures explicit 2026-12-03-08-50
    } // iws-llm finish Executor fault mapping 2026-12-03-08-50
} // iws-llm finish local fault translation 2026-12-03-08-50

pub fn bind_buffered(
    backend: Arc<dyn ModelBackend>,
    model_id: String,
    policy: Arc<dyn PolicyGuard>,
    audit: Arc<dyn AuditStore>,
    timeout: Duration,
) -> Result<RuntimeNode, ConstructionError> {
    bind_model_node(backend, model_id, |_| policy.clone(), audit, timeout) // iws-llm bind buffered and native operations with the supplied local policy 2026-12-03-14-59
}

fn bind_agent_model_node( // iws-llm bind both model operations to the authenticated Agent source 2026-12-03-14-59
    backend: Arc<dyn ModelBackend>, // iws-llm retain the deployment-selected backend 2026-12-03-14-59
    model_id: String, // iws-llm install the exact model identity accepted by the node 2026-12-03-14-59
    agent_node_id: String, // iws-llm bind the trusted caller node 2026-12-03-14-59
    agent_channel_id: String, // iws-llm bind the trusted caller channel 2026-12-03-14-59
    audit: Arc<dyn AuditStore>, // iws-llm preserve audit ownership at both operations 2026-12-03-14-59
    timeout: Duration, // iws-llm use the configured service deadline 2026-12-03-14-59
) -> Result<RuntimeNode, ConstructionError> { // iws-llm return one runtime with both declared channels 2026-12-03-15-02
    bind_model_node( // iws-llm build both versioned model operations 2026-12-03-14-59
        backend, // iws-llm bind the same backend across model methods 2026-12-03-14-59
        model_id, // iws-llm preserve the selected model identity 2026-12-03-14-59
        move |target_channel_id| -> Arc<dyn PolicyGuard> { // iws-llm scope authorization to the exact operation 2026-12-03-14-59
            Arc::new(AgentModelPolicy { agent_node_id: agent_node_id.clone(), agent_channel_id: agent_channel_id.clone(), target_channel_id: target_channel_id.to_owned() }) // iws-llm authorize only this Agent and target channel 2026-12-03-14-59
        }, // iws-llm finish per-channel policy construction 2026-12-03-14-59
        audit, // iws-llm retain the shared append-only audit boundary 2026-12-03-14-59
        timeout, // iws-llm enforce the bounded local wait 2026-12-03-14-59
    ) // iws-llm finish dual-channel model node construction 2026-12-03-14-59
} // iws-llm finish Agent-bound model node construction 2026-12-03-14-59

fn bind_model_node( // iws-llm construct all channels in the shared model declaration 2026-12-03-14-59
    backend: Arc<dyn ModelBackend>, // iws-llm bind the selected provider implementation 2026-12-03-14-59
    model_id: String, // iws-llm bind the selected model identity 2026-12-03-14-59
    policy_for_channel: impl Fn(&str) -> Arc<dyn PolicyGuard>, // iws-llm enforce per-channel caller policy 2026-12-03-14-59
    audit: Arc<dyn AuditStore>, // iws-llm share required audit persistence across model channels 2026-12-03-14-59
    timeout: Duration, // iws-llm set the runtime request deadline 2026-12-03-14-59
) -> Result<RuntimeNode, ConstructionError> { // iws-llm return a fully bound model runtime 2026-12-03-15-02
    if model_id.trim().is_empty() { // iws-llm reject a missing model binding before construction 2026-12-03-14-59
        return Err(ConstructionError::MissingBinding); // iws-llm surface the existing explicit construction fault 2026-12-03-14-59
    } // iws-llm finish model binding validation 2026-12-03-14-59
    let definition = iws_ipp::validation::validate_json(DECLARATION.as_bytes()).map_err(|_| ConstructionError::InvalidDeclaration)?.definition; // iws-llm validate the complete two-channel IPP declaration 2026-12-03-14-59
    let bindings = definition.channels.iter().map(|channel| { // iws-llm bind every declared model operation 2026-12-03-14-59
        let channel_id = channel.channel_id.clone(); // iws-llm retain the exact declared channel identity 2026-12-03-14-59
        let binding = ChannelBinding { // iws-llm construct one isolated Object and policy binding 2026-12-03-14-59
            object: Arc::new(ModelObject { backend: backend.clone(), model_id: model_id.clone() }), // iws-llm share only the stateless backend adapter 2026-12-03-14-59
            policy: policy_for_channel(&channel_id), // iws-llm bind authorization to this model channel 2026-12-03-14-59
        }; // iws-llm finish one model channel binding 2026-12-03-14-59
        (channel_id, binding) // iws-llm populate the runtime's declared channel map 2026-12-03-14-59
    }).collect::<BTreeMap<_, _>>(); // iws-llm provide exact bindings for the full declaration 2026-12-03-14-59
    RuntimeNode::build(&definition, bindings, audit, RoutingLimits { max_pending: 1, timeout }) // iws-llm construct the guarded buffered and native-turn Executors 2026-12-03-14-59
} // iws-llm finish shared model node construction 2026-12-03-14-59

#[cfg(test)]
mod tests {
    use super::*;
    use iws_ipp_runtime::executor::ExecuteFault;
    use iws_ipp_runtime::ports::{AuditEvent, AuditFault, AuditReceipt, PolicyFault};
    use iws_ipp_runtime::records::InvocationContext;
    use crate::turns::{ModelTool, TurnMessage}; // iws-llm construct provider-native continuation fixtures 2026-12-03-15-02
    use serde_json::json;
    use std::collections::VecDeque; // iws-llm script deterministic native-turn results 2026-12-03-15-02
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering}; // iws-llm observe cancellation and deterministic backend dispatches 2026-12-03-10-34
    use std::sync::Mutex; // iws-llm retain local test observations 2026-12-03-09-34

    struct Local;

    #[async_trait]
    impl PolicyGuard for Local {
        async fn authorize(&self, _: &InvocationContext) -> Result<(), PolicyFault> {
            Ok(())
        }
    }

    #[async_trait]
    impl AuditStore for Local {
        async fn append(&self, _: AuditEvent) -> Result<AuditReceipt, AuditFault> {
            Ok(AuditReceipt {
                sequence: 0,
                event_digest: "fixture".into(),
                previous_digest: None,
            })
        }
    }

    #[tokio::test]
    async fn buffered_node_checks_bound_model_and_returns_typed_output() {
        let node = bind_buffered(
            Arc::new(crate::DeterministicBackend::new("answer")),
            "offline".into(),
            Arc::new(Local),
            Arc::new(Local),
            Duration::from_secs(2),
        )
        .unwrap();
        let mut payload = serde_json::to_value(ModelRequest {
            request_id: "model-request".into(),
            model_id: "offline".into(),
            messages: vec![iws_agentic::prompt::PromptSegment::untrusted_user("hello")],
            max_output_tokens: 32,
            reasoning_effort: None,
            response_schema: None,
        })
        .unwrap();
        let output = node
            .invoke("complete", "invocation".into(), None, payload.clone())
            .await
            .unwrap()
            .output;
        assert_eq!(output["status"], "completed"); // iws-llm verify the versioned success envelope 2026-12-03-09-34
        assert_eq!(output["contract_version"], BUFFERED_MODEL_RESULT_VERSION); // iws-llm pin the buffered result contract 2026-12-03-09-34
        assert_eq!(output["response"]["request_id"], "model-request"); // iws-llm retain response correlation inside the envelope 2026-12-03-09-34
        assert_eq!(output["response"]["content"], "answer"); // iws-llm preserve buffered model content 2026-12-03-09-34
        payload["model_id"] = json!("foreign");
        assert!(
            matches!(node.invoke("complete", "foreign".into(), None, payload).await,
            Err(ExecuteFault::Object(fault)) if fault.code == "LLM_IPP_MODEL_NOT_BOUND")
        );
    }

    #[tokio::test] // iws-llm reject wrong-model native turns before backend dispatch 2026-12-03-15-02
    async fn native_turn_rejects_wrong_model_before_backend_dispatch() { // iws-llm pin the native-turn model identity gate 2026-12-03-15-02
        let response = ModelResponse { request_id: "foreign-turn".into(), content: "unused".into(), finish_reason: crate::FinishReason::Stop, usage: None }; // iws-llm prepare an outcome that must not be used 2026-12-03-15-02
        let (raw_backend, backend) = fixed_backend(Ok(response), BackendCapabilities { buffered_output: true, structured_output: true, tool_calls: true, cancellation: false }, Some(8)); // iws-llm bind a local native-capable fake provider 2026-12-03-15-02
        let node = bind_buffered(backend, "offline".into(), Arc::new(Local), Arc::new(Local), Duration::from_secs(2)).unwrap(); // iws-llm construct both declared model channels 2026-12-03-15-02
        let turn = ModelTurn { request: model_request("foreign-turn", "foreign"), tools: Vec::new(), conversation: Vec::new() }; // iws-llm submit a request for a model outside the bound profile 2026-12-03-15-02
        let result = node.invoke("complete_turn", "foreign-turn".into(), Some("foreign-turn".into()), serde_json::to_value(turn).unwrap()).await; // iws-llm exercise the native IPP model boundary 2026-12-03-15-02
        assert!(matches!(result, Err(ExecuteFault::Object(object)) if object.code == "LLM_IPP_MODEL_NOT_BOUND")); // iws-llm return a typed binding error before provider use 2026-12-03-15-02
        assert_eq!(raw_backend.calls.load(Ordering::SeqCst), 0); // iws-llm prove the rejected request never reached the backend 2026-12-03-15-02
    } // iws-llm finish wrong-model native turn regression 2026-12-03-15-02

    #[tokio::test] // iws-llm verify native-turn provider faults survive the IPP result schema 2026-12-03-15-06
    async fn native_turn_preserves_typed_provider_faults() { // iws-llm retain the provider's stable rate-limit category 2026-12-03-15-06
        let backend = Arc::new(NativeTurnBackend { // iws-llm prepare one local typed provider failure 2026-12-03-15-06
            turns: Mutex::new(Vec::new()), // iws-llm record any attempted native turn 2026-12-03-15-06
            responses: Mutex::new(VecDeque::from([Err(ModelFault::RateLimited)])), // iws-llm script a rate-limited provider response 2026-12-03-15-06
            calls: AtomicUsize::new(0), // iws-llm count the native provider attempt 2026-12-03-15-06
        }); // iws-llm finish typed fault backend fixture 2026-12-03-15-06
        let node = bind_buffered(backend.clone(), "offline".into(), Arc::new(Local), Arc::new(Local), Duration::from_secs(2)).unwrap(); // iws-llm construct both validated model operations 2026-12-03-15-06
        let turn = ModelTurn { request: model_request("rate-limited-turn", "offline"), tools: Vec::new(), conversation: Vec::new() }; // iws-llm create a valid first-turn request 2026-12-03-15-06
        let output = node.invoke("complete_turn", "rate-limited-turn".into(), Some("rate-limited-turn".into()), serde_json::to_value(turn).unwrap()).await.unwrap().output; // iws-llm route the typed fault through the native IPP channel 2026-12-03-15-06
        assert_eq!(output["status"], "failed"); // iws-llm preserve the failure outcome discriminator 2026-12-03-15-06
        assert_eq!(output["contract_version"], MODEL_TURN_RESULT_VERSION); // iws-llm pin the native result version 2026-12-03-15-06
        assert_eq!(output["request_id"], "rate-limited-turn"); // iws-llm correlate failure to the original request 2026-12-03-15-06
        assert_eq!(output["fault"]["code"], "rate_limited"); // iws-llm preserve the stable typed provider fault 2026-12-03-15-06
        let decoded: ModelTurnOutcomeV1 = serde_json::from_value(output).expect("native fault envelope decodes"); // iws-llm decode the versioned native outcome 2026-12-03-15-06
        assert_eq!(decoded.into_turn_response("rate-limited-turn"), Err(ModelFault::RateLimited)); // iws-llm restore the public provider fault 2026-12-03-15-06
        assert_eq!(backend.calls.load(Ordering::SeqCst), 1); // iws-llm prove the failure came from one backend call 2026-12-03-15-06
    } // iws-llm finish native typed fault regression 2026-12-03-15-06

    struct FixedBackend { // iws-llm provide a deterministic backend for the bound-service regression 2026-12-03-09-34
        result: Result<ModelResponse, ModelFault>, // iws-llm script a successful response or typed provider fault 2026-12-03-09-34
        calls: Arc<AtomicUsize>, // iws-llm observe whether the provider boundary was invoked 2026-12-03-09-34
        requests: Mutex<Vec<ModelRequest>>, // iws-llm retain model-facing requests without IPP metadata 2026-12-03-09-34
        capabilities: BackendCapabilities, // iws-llm select structured-output and native-tool behavior 2026-12-03-09-34
        max_output_tokens: Option<u32>, // iws-llm enforce the bound model output ceiling 2026-12-03-09-34
    } // iws-llm finish deterministic model backend fixture 2026-12-03-09-34

    #[async_trait] // iws-llm implement the buffered provider contract for offline tests 2026-12-03-09-34
    impl ModelBackend for FixedBackend { // iws-llm exercise the real LLM IPP Object adapter 2026-12-03-09-34
        fn backend_id(&self) -> &str { "fixture.backend" } // iws-llm provide stable non-secret backend identity 2026-12-03-09-34
        fn identity(&self) -> ModelBackendIdentity { ModelBackendIdentity::default() } // iws-llm leave unknown provider revision explicitly absent 2026-12-03-09-34
        fn capabilities(&self) -> BackendCapabilities { self.capabilities } // iws-llm expose only scripted capabilities 2026-12-03-09-34
        fn max_output_tokens(&self) -> Option<u32> { self.max_output_tokens } // iws-llm expose the test output ceiling 2026-12-03-09-34

        async fn complete(&self, request: ModelRequest) -> Result<ModelResponse, ModelFault> { // iws-llm record the request before returning a fixed outcome 2026-12-03-09-34
            self.calls.fetch_add(1, Ordering::SeqCst); // iws-llm count only actual backend dispatches 2026-12-03-09-34
            self.requests.lock().expect("model request lock").push(request); // iws-llm retain the exact model-facing request 2026-12-03-09-34
            self.result.clone() // iws-llm return the scripted typed result 2026-12-03-09-34
        } // iws-llm finish deterministic backend completion 2026-12-03-09-34
    } // iws-llm finish fixed backend implementation 2026-12-03-09-34

    #[derive(Default)] // iws-llm collect local IPP audit evidence for the service test 2026-12-03-09-34
    struct RecordingAudit { // iws-llm observe source and target incidence qualifiers 2026-12-03-09-34
        events: Mutex<Vec<AuditEvent>>, // iws-llm store only in-memory test events 2026-12-03-09-34
    } // iws-llm finish recording audit fixture 2026-12-03-09-34

    #[async_trait] // iws-llm implement a deterministic local audit port 2026-12-03-09-34
    impl AuditStore for RecordingAudit { // iws-llm share one test chain across both Executors 2026-12-03-09-34
        async fn append(&self, event: AuditEvent) -> Result<AuditReceipt, AuditFault> { // iws-llm record guarded source and service events 2026-12-03-09-34
            let mut events = self.events.lock().expect("recording audit lock"); // iws-llm serialize in-memory event recording 2026-12-03-09-34
            let sequence = events.len() as u64; // iws-llm assign deterministic fixture sequence numbers 2026-12-03-09-34
            events.push(event); // iws-llm retain the bounded audit event for assertions 2026-12-03-09-34
            Ok(AuditReceipt { sequence, event_digest: format!("fixture-{sequence}"), previous_digest: None }) // iws-llm return a local append receipt 2026-12-03-09-34
        } // iws-llm finish in-memory audit append 2026-12-03-09-34
    } // iws-llm finish recording audit implementation 2026-12-03-09-34

    struct CallerObject { // iws-llm invoke the bound model adapter only inside an active Agent Object call 2026-12-03-09-34
        backend: Arc<dyn ModelBackend>, // iws-llm hold the System-facing ModelBackend adapter 2026-12-03-09-34
        observed: Arc<Mutex<Option<Result<ModelResponse, ModelFault>>>>, // iws-llm retain the returned typed model outcome 2026-12-03-09-34
    } // iws-llm finish parent Object fixture 2026-12-03-09-34

    #[async_trait] // iws-llm model an Agent Object invoking a buffered backend 2026-12-03-09-34
    impl ProcessingObject for CallerObject { // iws-llm exercise trusted ServiceCaller task-local binding 2026-12-03-09-34
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> { // iws-llm call the model adapter from a guarded parent Object 2026-12-03-09-34
            let model_request = serde_json::from_value(request.payload).map_err(|_| fault("TEST_MODEL_REQUEST_INVALID"))?; // iws-llm decode only the declared ModelRequest business input 2026-12-03-09-34
            let result = self.backend.complete(model_request).await; // iws-llm run the bound model service inside the parent Executor context 2026-12-03-09-34
            *self.observed.lock().expect("model result lock") = Some(result.clone()); // iws-llm retain the typed result for deterministic assertions 2026-12-03-09-34
            match result { // iws-llm return a schema-valid local test result 2026-12-03-09-34
                Ok(response) => Ok(json!({"response": response})), // iws-llm retain the ModelResponse envelope 2026-12-03-09-34
                Err(error) => Ok(json!({"fault": error.to_string()})), // iws-llm keep the test parent output structurally valid 2026-12-03-09-34
            } // iws-llm finish test parent result mapping 2026-12-03-09-34
        } // iws-llm finish parent Object invocation 2026-12-03-09-34
    } // iws-llm finish Agent-call fixture Object 2026-12-03-09-34

    struct NativeTurnBackend { // iws-llm script exact native responses for two-round integration 2026-12-03-15-02
        turns: Mutex<Vec<ModelTurn>>, // iws-llm retain exact provider-bound turn inputs 2026-12-03-15-02
        responses: Mutex<VecDeque<Result<TurnResponse, ModelFault>>>, // iws-llm return typed local turn fixtures 2026-12-03-15-02
        calls: AtomicUsize, // iws-llm count provider turn dispatches 2026-12-03-15-02
    } // iws-llm finish native-turn backend fixture 2026-12-03-15-02

    #[async_trait] // iws-llm implement only the native turn path for deterministic tests 2026-12-03-15-02
    impl ModelBackend for NativeTurnBackend { // iws-llm exercise the versioned complete_turn channel 2026-12-03-15-02
        fn backend_id(&self) -> &str { "native.fixture" } // iws-llm provide a stable local backend identity 2026-12-03-15-02
        fn capabilities(&self) -> BackendCapabilities { BackendCapabilities { buffered_output: true, structured_output: true, tool_calls: true, cancellation: false } } // iws-llm advertise the locally tested native-turn capabilities 2026-12-03-15-02

        async fn complete(&self, _: ModelRequest) -> Result<ModelResponse, ModelFault> { // iws-llm make accidental buffered dispatch observable 2026-12-03-15-02
            Err(ModelFault::InvalidRequest("native turn fixture only".to_owned())) // iws-llm require callers to preserve the complete turn 2026-12-03-15-02
        } // iws-llm finish unused buffered fixture path 2026-12-03-15-02

        async fn complete_turn(&self, turn: ModelTurn) -> Result<TurnResponse, ModelFault> { // iws-llm record each exact provider-native round 2026-12-03-15-02
            self.calls.fetch_add(1, Ordering::SeqCst); // iws-llm count native round dispatches 2026-12-03-15-02
            self.turns.lock().expect("native turn lock").push(turn); // iws-llm retain tool results and opaque continuation for assertions 2026-12-03-15-02
            self.responses.lock().expect("native response lock").pop_front().unwrap_or(Err(ModelFault::Unavailable)) // iws-llm return the next fixed provider outcome 2026-12-03-15-02
        } // iws-llm finish native provider turn 2026-12-03-15-02
    } // iws-llm finish native-turn backend implementation 2026-12-03-15-02

    struct TurnCallerObject { // iws-llm execute consecutive native turns inside one Agent invocation 2026-12-03-15-02
        backend: Arc<dyn ModelBackend>, // iws-llm retain the bound Agent-facing model adapter 2026-12-03-15-02
        tools: Vec<ModelTool>, // iws-llm submit only declared test tool definitions 2026-12-03-15-02
        observed: Arc<Mutex<Option<Vec<TurnResponse>>>>, // iws-llm retain exact typed rounds for assertions 2026-12-03-15-02
    } // iws-llm finish native-turn parent fixture 2026-12-03-15-02

    #[async_trait] // iws-llm execute native model rounds through the active parent Object 2026-12-03-15-02
    impl ProcessingObject for TurnCallerObject { // iws-llm exercise trusted ServiceCaller incidence inheritance 2026-12-03-15-02
        async fn process(&self, request: ObjectRequest) -> Result<Value, ObjectFault> { // iws-llm run one or two correlated native model turns 2026-12-03-15-02
            let request: ModelRequest = serde_json::from_value(request.payload).map_err(|_| fault("TEST_MODEL_REQUEST_INVALID"))?; // iws-llm decode only the declared test model request 2026-12-03-15-02
            let first = self.backend.complete_turn(ModelTurn { request: request.clone(), tools: self.tools.clone(), conversation: Vec::new() }).await.map_err(|_| fault("TEST_MODEL_TURN_FAILED"))?; // iws-llm preserve the first complete turn across IPP 2026-12-03-15-02
            let mut turns = vec![first.clone()]; // iws-llm retain the first provider response for assertions 2026-12-03-15-02
            let mut responses = vec![first.response.clone()]; // iws-llm keep response usage visible in the test result 2026-12-03-15-02
            if let Some(call) = first.tool_calls.first() { // iws-llm continue only when the provider proposed a native call 2026-12-03-15-02
                let mut next_request = request; // iws-llm preserve sampling and context for the next round 2026-12-03-15-02
                next_request.request_id = format!("{}-followup", first.response.request_id); // iws-llm assign a distinct model-round identity 2026-12-03-15-02
                let conversation = vec![ // iws-llm reconstruct provider history without dropping opaque state 2026-12-03-15-02
                    TurnMessage::Assistant { content: first.response.content.clone(), tool_calls: first.tool_calls.clone(), continuation: first.continuation.clone() }, // iws-llm retain the original native call and provider continuation 2026-12-03-15-02
                    TurnMessage::ToolResult { call_id: call.call_id.clone(), content: json!({"error":"AGENT_TOOL_NOT_AUTHORIZED"}).to_string(), is_error: true }, // iws-llm return an explicit denied result to the original call ID 2026-12-03-15-02
                ]; // iws-llm finish provider-native continuation history 2026-12-03-15-02
                let second = self.backend.complete_turn(ModelTurn { request: next_request, tools: self.tools.clone(), conversation }).await.map_err(|_| fault("TEST_MODEL_TURN_FAILED"))?; // iws-llm route denial and continuation through the next IPP round 2026-12-03-15-02
                responses.push(second.response.clone()); // iws-llm retain the second response and usage 2026-12-03-15-02
                turns.push(second); // iws-llm retain the final typed provider turn 2026-12-03-15-02
            } // iws-llm finish optional provider continuation 2026-12-03-15-02
            *self.observed.lock().expect("observed turn lock") = Some(turns); // iws-llm expose only local typed observations to the fixture 2026-12-03-15-02
            Ok(json!({"rounds": responses})) // iws-llm return a schema-valid test envelope 2026-12-03-15-02
        } // iws-llm finish consecutive native Agent turns 2026-12-03-15-02
    } // iws-llm finish native-turn parent Object 2026-12-03-15-02

    fn fixed_backend( // iws-llm construct a local model backend with observable calls 2026-12-03-09-34
        result: Result<ModelResponse, ModelFault>, // iws-llm select the typed result under test 2026-12-03-09-34
        capabilities: BackendCapabilities, // iws-llm configure supported model features 2026-12-03-09-34
        max_output_tokens: Option<u32>, // iws-llm configure the output-token ceiling 2026-12-03-09-34
    ) -> (Arc<FixedBackend>, Arc<dyn ModelBackend>) { // iws-llm expose concrete and trait-object handles 2026-12-03-09-34
        let backend = Arc::new(FixedBackend { // iws-llm create one shared deterministic backend 2026-12-03-09-34
            result, // iws-llm install the scripted provider outcome 2026-12-03-09-34
            calls: Arc::new(AtomicUsize::new(0)), // iws-llm start with no provider dispatches 2026-12-03-09-34
            requests: Mutex::new(Vec::new()), // iws-llm start with no recorded model requests 2026-12-03-09-34
            capabilities, // iws-llm retain the chosen capability evidence 2026-12-03-09-34
            max_output_tokens, // iws-llm retain the chosen output ceiling 2026-12-03-09-34
        }); // iws-llm finish deterministic backend fixture construction 2026-12-03-09-34
        (backend.clone(), backend) // iws-llm provide both call recorder and trait object 2026-12-03-09-34
    } // iws-llm finish test backend factory 2026-12-03-09-34

    fn native_turn_backend(responses: Vec<TurnResponse>) -> (Arc<NativeTurnBackend>, Arc<dyn ModelBackend>) { // iws-llm bind a deterministic tool-capable native backend 2026-12-03-15-02
        let backend = Arc::new(NativeTurnBackend { // iws-llm create one isolated fake provider 2026-12-03-15-02
            turns: Mutex::new(Vec::new()), // iws-llm start with no provider-bound turn data 2026-12-03-15-02
            responses: Mutex::new(responses.into_iter().map(Ok).collect()), // iws-llm queue exact typed turn results 2026-12-03-15-02
            calls: AtomicUsize::new(0), // iws-llm start with zero native dispatches 2026-12-03-15-02
        }); // iws-llm finish fake native provider construction 2026-12-03-15-02
        (backend.clone(), backend) // iws-llm provide concrete assertions and a trait object 2026-12-03-15-02
    } // iws-llm finish native backend factory 2026-12-03-15-02

    fn model_request(request_id: &str, model_id: &str) -> ModelRequest { // iws-llm create a bounded user-content test request 2026-12-03-09-34
        ModelRequest { // iws-llm use the published buffered request contract 2026-12-03-09-34
            request_id: request_id.to_owned(), // iws-llm bind the model round to its request identity 2026-12-03-09-34
            model_id: model_id.to_owned(), // iws-llm select the deployment-bound model 2026-12-03-09-34
            messages: vec![iws_agentic::prompt::PromptSegment::untrusted_user("hello")], // iws-llm keep test content explicitly untrusted 2026-12-03-09-34
            max_output_tokens: 8, // iws-llm use the exact fixture output ceiling 2026-12-03-09-34
            reasoning_effort: None, // iws-llm omit optional sampling metadata in the fixture 2026-12-03-09-34
            response_schema: None, // iws-llm default to buffered text for the fixture 2026-12-03-09-34
        } // iws-llm finish buffered request fixture 2026-12-03-09-34
    } // iws-llm finish ModelRequest factory 2026-12-03-09-34

    fn test_agent_declaration() -> String { // iws-llm construct a local Agent parent with the matching request port 2026-12-03-09-34
        let mut declaration: Value = serde_json::from_str(DECLARATION).expect("LLM declaration parses"); // iws-llm reuse the validated local IPP port shape 2026-12-03-09-34
        declaration["node_id"] = json!("test-agent"); // iws-llm give the parent its own trusted node identity 2026-12-03-09-34
        declaration["channels"][0]["channel_id"] = json!("assistant"); // iws-llm give the parent its own trusted channel identity 2026-12-03-09-34
        declaration["channels"][0]["ipp_object"]["output"]["logical_type"] = json!("iws.test.model-result"); // iws-llm identify the test-only parent result type 2026-12-03-09-34
        declaration["channels"][0]["ipp_object"]["output"]["template"]["schema"] = json!({"type": "object"}); // iws-llm allow the test parent's small observation envelope 2026-12-03-09-34
        declaration["channels"].as_array_mut().expect("LLM channels are declared").truncate(1); // iws-llm bind a single-channel parent fixture 2026-12-03-15-02
        serde_json::to_string(&declaration).expect("test Agent declaration serializes") // iws-llm emit a local in-memory parent declaration 2026-12-03-09-34
    } // iws-llm finish test Agent declaration construction 2026-12-03-09-34

    async fn invoke_through_agent( // iws-llm execute a model request through its active parent Object 2026-12-03-09-34
        backend: Arc<dyn ModelBackend>, // iws-llm supply the bound model backend implementation 2026-12-03-09-34
        request: ModelRequest, // iws-llm supply only declared model business input 2026-12-03-09-34
        audit: Arc<RecordingAudit>, // iws-llm record parent and nested model Executor evidence 2026-12-03-09-34
    ) -> (Value, Option<Result<ModelResponse, ModelFault>>) { // iws-llm return the root result and observed typed backend result 2026-12-03-09-34
        let backend = bind_buffered_agent_backend(backend, "offline".into(), "test-agent".into(), "assistant".into(), audit.clone(), Duration::from_secs(5)).expect("buffered model backend binds"); // iws-llm bind the LLM service to its exact Agent caller 2026-12-03-09-34
        let observed = Arc::new(Mutex::new(None)); // iws-llm collect the typed backend outcome 2026-12-03-09-34
        let parent = RuntimeNode::bind_local( // iws-llm admit the parent through the real IPP Executor path 2026-12-03-09-34
            &test_agent_declaration(), // iws-llm use a local one-channel Agent declaration 2026-12-03-09-34
            "test-agent", // iws-llm bind the trusted caller node ID 2026-12-03-09-34
            "assistant", // iws-llm bind the trusted caller channel ID 2026-12-03-09-34
            ChannelBinding { object: Arc::new(CallerObject { backend, observed: observed.clone() }), policy: Arc::new(Local) }, // iws-llm install the caller Object and local root policy 2026-12-03-09-34
            audit.clone(), // iws-llm use the same test audit store at the parent boundary 2026-12-03-09-34
            Duration::from_secs(5), // iws-llm bound the parent invocation 2026-12-03-09-34
        ).expect("parent Agent Executor binds"); // iws-llm require valid local construction 2026-12-03-09-34
        let output = parent.invoke("assistant", "root-invocation".into(), Some("session".into()), serde_json::to_value(request).expect("request serializes")).await.expect("parent model call completes").output; // iws-llm invoke the Agent with a separate application correlation 2026-12-03-09-34
        let observed = observed.lock().expect("model result lock").take(); // iws-llm retrieve the exact typed backend outcome 2026-12-03-09-34
        (output, observed) // iws-llm return local evidence for assertions 2026-12-03-09-34
    } // iws-llm finish trusted Agent-to-LLM fixture 2026-12-03-09-34

    fn native_turn_parent( // iws-llm compose the two-channel LLM service under one Agent root 2026-12-03-15-02
        backend: Arc<dyn ModelBackend>, // iws-llm supply the deterministic native-turn backend 2026-12-03-15-02
        tools: Vec<ModelTool>, // iws-llm bind the turn's model-visible tool definitions 2026-12-03-15-02
        observed: Arc<Mutex<Option<Vec<TurnResponse>>>>, // iws-llm collect native results for local assertions 2026-12-03-15-02
        audit: Arc<RecordingAudit>, // iws-llm audit the root and both nested model turns 2026-12-03-15-02
    ) -> RuntimeNode { // iws-llm return the test Agent's guarded runtime 2026-12-03-15-05
        let backend = bind_agent_model_backend(backend, "offline".into(), "test-agent".into(), "assistant".into(), audit.clone(), Duration::from_secs(5)).expect("native-turn model backend binds"); // iws-llm use only the trusted Agent caller identity 2026-12-03-15-02
        RuntimeNode::bind_local( // iws-llm admit native model turns from an active parent Object 2026-12-03-15-02
            &test_agent_declaration(), // iws-llm use a one-channel local Agent declaration 2026-12-03-15-02
            "test-agent", // iws-llm bind the test Agent node identity 2026-12-03-15-02
            "assistant", // iws-llm bind the test Agent channel identity 2026-12-03-15-02
            ChannelBinding { object: Arc::new(TurnCallerObject { backend, tools, observed }), policy: Arc::new(Local) }, // iws-llm install the active caller Object and local root policy 2026-12-03-15-02
            audit, // iws-llm preserve shared audit evidence across model rounds 2026-12-03-15-02
            Duration::from_secs(5), // iws-llm bound the parent invocation 2026-12-03-15-02
        ).expect("native-turn Agent Executor binds") // iws-llm require valid local construction 2026-12-03-15-02
    } // iws-llm finish native-turn Agent composition 2026-12-03-15-02

    #[tokio::test] // iws-llm verify native turns preserve provider state across Agent rounds 2026-12-03-15-02
    async fn native_agent_turns_preserve_tool_results_continuation_usage_and_incidence() { // iws-llm exercise two full ServiceCaller round trips 2026-12-03-15-02
        let tool_call = ToolCall { call_id: "native-call-1".to_owned(), tool_id: "memory_read".to_owned(), arguments: json!({"key": "item"}) }; // iws-llm prepare a provider-native proposal with a stable call ID 2026-12-03-15-02
        let continuation = json!({"provider_handle":"opaque-123","blocks":[{"kind":"private","value":"keep-exact"}]}); // iws-llm represent opaque provider continuation without interpreting it 2026-12-03-15-02
        let first = TurnResponse { response: ModelResponse { request_id: "native-round-1".to_owned(), content: "lookup".to_owned(), finish_reason: crate::FinishReason::Stop, usage: Some(crate::TokenUsage { input_tokens: 17, output_tokens: 4 }) }, tool_calls: vec![tool_call.clone()], continuation: continuation.clone() }; // iws-llm return a tool call, usage, and opaque continuation 2026-12-03-15-02
        let second = TurnResponse { response: ModelResponse { request_id: "native-round-1-followup".to_owned(), content: "done".to_owned(), finish_reason: crate::FinishReason::Stop, usage: Some(crate::TokenUsage { input_tokens: 9, output_tokens: 2 }) }, tool_calls: Vec::new(), continuation: json!({"provider_handle":"opaque-next"}) }; // iws-llm return the correlated follow-up response 2026-12-03-15-02
        let (raw_backend, backend) = native_turn_backend(vec![first.clone(), second.clone()]); // iws-llm retain exact backend calls while exercising the adapter 2026-12-03-15-02
        let audit = Arc::new(RecordingAudit::default()); // iws-llm observe both Executor boundaries 2026-12-03-15-02
        let observed = Arc::new(Mutex::new(None)); // iws-llm collect typed native results 2026-12-03-15-02
        let tool = ModelTool { name: "memory_read".to_owned(), description: "Read a local item".to_owned(), parameters: json!({"type":"object","properties":{"key":{"type":"string"}}}) }; // iws-llm declare one bounded test tool 2026-12-03-15-02
        let parent = native_turn_parent(backend, vec![tool.clone()], observed.clone(), audit.clone()); // iws-llm bind the native service to the test Agent 2026-12-03-15-02
        let output = parent.invoke("assistant", "root-invocation".into(), Some("session".into()), serde_json::to_value(model_request("native-round-1", "offline")).expect("turn request serializes")).await.expect("native Agent turns complete").output; // iws-llm admit both provider rounds under one incidence 2026-12-03-15-02
        assert_eq!(output["rounds"][0]["request_id"], "native-round-1"); // iws-llm preserve the first request identity 2026-12-03-15-02
        assert_eq!(output["rounds"][0]["usage"]["input_tokens"], 17); // iws-llm preserve first-round input usage 2026-12-03-15-02
        assert_eq!(output["rounds"][1]["request_id"], "native-round-1-followup"); // iws-llm preserve the follow-up request identity 2026-12-03-15-02
        assert_eq!(output["rounds"][1]["usage"]["output_tokens"], 2); // iws-llm preserve follow-up output usage 2026-12-03-15-02
        assert_eq!(raw_backend.calls.load(Ordering::SeqCst), 2); // iws-llm prove exactly two native calls crossed IPP 2026-12-03-15-02
        let provider_turns = raw_backend.turns.lock().expect("native turn lock"); // iws-llm inspect provider inputs without IPP metadata 2026-12-03-15-02
        assert_eq!(provider_turns[0].tools, vec![tool.clone()]); // iws-llm preserve offered tool definitions 2026-12-03-15-02
        assert_eq!(provider_turns[0].request.request_id, "native-round-1"); // iws-llm bind the first turn to its request ID 2026-12-03-15-02
        assert_eq!(provider_turns[1].request.request_id, "native-round-1-followup"); // iws-llm bind the follow-up to a distinct request ID 2026-12-03-15-02
        assert_eq!(provider_turns[1].tools, vec![tool]); // iws-llm retain the tool contract on the next provider round 2026-12-03-15-02
        assert_eq!(provider_turns[1].conversation, vec![TurnMessage::Assistant { content: "lookup".to_owned(), tool_calls: vec![tool_call.clone()], continuation: continuation.clone() }, TurnMessage::ToolResult { call_id: "native-call-1".to_owned(), content: json!({"error":"AGENT_TOOL_NOT_AUTHORIZED"}).to_string(), is_error: true }]); // iws-llm preserve the exact proposal, opaque continuation, and denied result 2026-12-03-15-02
        drop(provider_turns); // iws-llm release the provider observation lock before audit checks 2026-12-03-15-02
        assert_eq!(*observed.lock().expect("observed turn lock"), Some(vec![first, second])); // iws-llm recover both complete typed provider results 2026-12-03-15-02
        let events = audit.events.lock().expect("recording audit lock"); // iws-llm compare root and nested turn audit identities 2026-12-03-15-02
        let root_incidence = events.iter().find(|event| event.node_id == "test-agent" && event.channel_id == "assistant").and_then(|event| event.incidence_number).expect("Agent admission has an incidence"); // iws-llm read the Executor-assigned root incidence 2026-12-03-15-02
        let turn_events: Vec<_> = events.iter().filter(|event| event.node_id == "iws-llm-backend" && event.channel_id == "complete_turn").collect(); // iws-llm select both native-turn Executor records 2026-12-03-15-02
        assert!(turn_events.iter().all(|event| event.incidence_number == Some(root_incidence))); // iws-llm prove both rounds continued the admitted incidence 2026-12-03-15-02
        let turn_ids = turn_events.iter().map(|event| event.invocation_id.as_str()).collect::<std::collections::BTreeSet<_>>(); // iws-llm compare distinct turn identities across stage audit records 2026-12-03-15-05
        assert_eq!(turn_ids, std::collections::BTreeSet::from(["native-round-1", "native-round-1-followup"])); // iws-llm prove both model rounds were audited under their own request IDs 2026-12-03-15-05
    } // iws-llm finish native turn continuation regression 2026-12-03-15-02

    #[tokio::test] // iws-llm verify buffered Agent model requests preserve IPP binding and usage 2026-12-03-09-34
    async fn buffered_agent_model_service_preserves_response_and_admitted_incidence() { // iws-llm exercise the real Agent-to-LLM ServiceCaller path 2026-12-03-09-34
        let response = ModelResponse { request_id: "model-request".into(), content: "\"answer\"".into(), finish_reason: crate::FinishReason::Stop, usage: Some(crate::TokenUsage { input_tokens: 7, output_tokens: 3 }) }; // iws-llm prepare a response with explicit usage and correlation 2026-12-03-09-34
        let (raw_backend, backend) = fixed_backend(Ok(response.clone()), BackendCapabilities { buffered_output: true, structured_output: true, tool_calls: false, cancellation: false }, Some(8)); // iws-llm bind a no-tool buffered fixture with structured output 2026-12-03-09-34
        let audit = Arc::new(RecordingAudit::default()); // iws-llm observe both Executor boundaries 2026-12-03-09-34
        let mut request = model_request("model-request", "offline"); // iws-llm use one exact model request identity 2026-12-03-09-34
        request.response_schema = Some(json!({"type": "string"})); // iws-llm exercise the structured-output pass-through 2026-12-03-09-34
        let (output, observed) = invoke_through_agent(backend, request, audit.clone()).await; // iws-llm route the request through the IPP LLM Object 2026-12-03-09-34
        assert_eq!(output["response"]["request_id"], "model-request"); // iws-llm preserve response/request identity through both Executors 2026-12-03-09-34
        assert_eq!(output["response"]["usage"]["input_tokens"], 7); // iws-llm preserve provider input usage 2026-12-03-09-34
        assert_eq!(output["response"]["usage"]["output_tokens"], 3); // iws-llm preserve provider output usage 2026-12-03-09-34
        assert_eq!(observed, Some(Ok(response))); // iws-llm retain the exact typed buffered response 2026-12-03-09-34
        assert_eq!(raw_backend.calls.load(Ordering::SeqCst), 1); // iws-llm verify exactly one backend dispatch 2026-12-03-09-34
        let requests = raw_backend.requests.lock().expect("model request lock"); // iws-llm inspect only the business request sent to the backend 2026-12-03-09-34
        assert_eq!(requests[0].response_schema, Some(json!({"type": "string"}))); // iws-llm preserve structured-output request metadata 2026-12-03-09-34
        assert!(serde_json::to_value(&requests[0]).expect("request serializes").get("IPP_incidence").is_none()); // iws-llm keep trusted flow identity out of the model request 2026-12-03-09-34
        drop(requests); // iws-llm release the fixture observation lock before audit inspection 2026-12-03-09-34
        let events = audit.events.lock().expect("recording audit lock"); // iws-llm compare root and model service audit identities 2026-12-03-09-34
        let root_incidence = events.iter().find(|event| event.node_id == "test-agent" && event.channel_id == "assistant").and_then(|event| event.incidence_number).expect("root admission has an incidence"); // iws-llm read the Executor-assigned parent incidence 2026-12-03-09-34
        let model_events: Vec<_> = events.iter().filter(|event| event.node_id == "iws-llm-backend" && event.channel_id == "complete").collect(); // iws-llm select the nested model Executor evidence 2026-12-03-09-34
        assert!(!model_events.is_empty()); // iws-llm prove the LLM Object was invoked 2026-12-03-09-34
        assert!(model_events.iter().all(|event| event.incidence_number == Some(root_incidence))); // iws-llm prove the model call continued the admitted incidence 2026-12-03-09-34
        assert!(model_events.iter().all(|event| event.invocation_id == "model-request" && event.correlation_id.as_deref() == Some("model-request"))); // iws-llm bind the returned event to the exact model request 2026-12-03-09-34
    } // iws-llm finish bound-service incidence regression 2026-12-03-09-34

    #[tokio::test] // iws-llm verify typed provider faults survive the real LLM Object and Executor 2026-12-03-10-34
    async fn buffered_agent_model_service_returns_typed_provider_faults() { // iws-llm preserve rate-limit classification across the bound service 2026-12-03-10-34
        let (raw_backend, backend) = fixed_backend(Err(ModelFault::RateLimited), BackendCapabilities { buffered_output: true, structured_output: false, tool_calls: false, cancellation: false }, Some(8)); // iws-llm script a local rate-limit response 2026-12-03-10-34
        let audit = Arc::new(RecordingAudit::default()); // iws-llm retain source and model service audit events 2026-12-03-10-34
        let (output, observed) = invoke_through_agent(backend, model_request("rate-limited-request", "offline"), audit).await; // iws-llm route the provider fault through the LLM Object 2026-12-03-10-34
        assert!(output["fault"].as_str().is_some()); // iws-llm keep the test parent result schema valid 2026-12-03-10-34
        assert_eq!(observed, Some(Err(ModelFault::RateLimited))); // iws-llm restore the precise public provider fault 2026-12-03-10-34
        assert_eq!(raw_backend.calls.load(Ordering::SeqCst), 1); // iws-llm confirm one local provider attempt 2026-12-03-10-34
    } // iws-llm finish typed provider fault service regression 2026-12-03-10-34

    #[test] // iws-llm verify all ModelFault categories survive the buffered wire contract 2026-12-03-09-34
    fn buffered_fault_v2_round_trips_typed_provider_faults_without_diagnostics() { // iws-llm preserve stable fault classes and request-size details 2026-12-03-09-34
        let cases = vec![ // iws-llm enumerate every public ModelFault variant 2026-12-03-09-34
            (ModelFault::InvalidRequest("private diagnostic".into()), ModelFault::InvalidRequest("buffered IPP request was rejected".into())), // iws-llm redact arbitrary invalid-request details 2026-12-03-09-34
            (ModelFault::RequestTooLarge { bytes: 42, limit: 32 }, ModelFault::RequestTooLarge { bytes: 42, limit: 32 }), // iws-llm preserve bounded size evidence 2026-12-03-09-34
            (ModelFault::Unavailable, ModelFault::Unavailable), // iws-llm preserve provider availability 2026-12-03-09-34
            (ModelFault::RateLimited, ModelFault::RateLimited), // iws-llm preserve rate limiting 2026-12-03-09-34
            (ModelFault::Timeout, ModelFault::Timeout), // iws-llm preserve provider timeout 2026-12-03-09-34
            (ModelFault::AuthenticationFailed, ModelFault::AuthenticationFailed), // iws-llm preserve authentication failure 2026-12-03-09-34
            (ModelFault::AccessDenied, ModelFault::AccessDenied), // iws-llm preserve provider access denial 2026-12-03-09-34
            (ModelFault::Rejected, ModelFault::Rejected), // iws-llm preserve provider rejection 2026-12-03-09-34
            (ModelFault::InvalidResponse, ModelFault::InvalidResponse), // iws-llm preserve response decoding failure 2026-12-03-09-34
            (ModelFault::ResponseTooLarge, ModelFault::ResponseTooLarge), // iws-llm preserve response-size failure 2026-12-03-09-34
            (ModelFault::OutputSchemaMismatch, ModelFault::OutputSchemaMismatch), // iws-llm preserve structured-output failure 2026-12-03-09-34
        ]; // iws-llm finish typed fault cases 2026-12-03-09-34
        let definition = iws_ipp::validation::validate_json(DECLARATION.as_bytes()).expect("LLM declaration validates").definition; // iws-llm obtain the output schema enforced by the real Executor 2026-12-03-10-34
        let schema = &definition.channels[0].ipp_object.output.template.schema; // iws-llm validate every typed fault against buffered contract v2 2026-12-03-10-34
        for (fault, expected) in cases { // iws-llm exercise every fault through serialization 2026-12-03-09-34
            let outcome = BufferedModelOutcomeV2::failed("request-1".into(), fault); // iws-llm attach the fault to its originating request 2026-12-03-09-34
            let encoded = serde_json::to_value(outcome).expect("buffered fault serializes"); // iws-llm encode the versioned IPP response value 2026-12-03-09-34
            assert_eq!(encoded["contract_version"], BUFFERED_MODEL_RESULT_VERSION); // iws-llm pin the fault envelope version 2026-12-03-09-34
            iws_ipp::validation::validate_payload(schema, &encoded).expect("typed fault matches the IPP output schema"); // iws-llm require every provider fault to satisfy the declared result contract 2026-12-03-10-34
            assert!(!encoded.to_string().contains("private diagnostic")); // iws-llm exclude arbitrary fault diagnostics from the wire 2026-12-03-09-34
            let decoded: BufferedModelOutcomeV2 = serde_json::from_value(encoded).expect("buffered fault validates"); // iws-llm decode the typed result contract 2026-12-03-09-34
            assert_eq!(decoded.into_response("request-1"), Err(expected)); // iws-llm restore the expected public ModelFault 2026-12-03-09-34
        } // iws-llm finish typed fault round trips 2026-12-03-09-34
    } // iws-llm finish typed fault contract regression 2026-12-03-09-34

    #[tokio::test] // iws-llm verify unbound callers cannot invoke the buffered model service 2026-12-03-09-34
    async fn buffered_agent_model_service_rejects_calls_outside_the_parent_object() { // iws-llm deny model invocation without the bound Agent task-local 2026-12-03-09-34
        let response = ModelResponse { request_id: "model-request".into(), content: "answer".into(), finish_reason: crate::FinishReason::Stop, usage: None }; // iws-llm prepare a response that must remain unused 2026-12-03-09-34
        let (raw_backend, backend) = fixed_backend(Ok(response), BackendCapabilities { buffered_output: true, structured_output: false, tool_calls: false, cancellation: false }, Some(8)); // iws-llm bind a no-tool offline backend 2026-12-03-09-34
        let bound = bind_buffered_agent_backend(backend, "offline".into(), "test-agent".into(), "assistant".into(), Arc::new(RecordingAudit::default()), Duration::from_secs(5)).expect("buffered model backend binds"); // iws-llm bind only the declared Agent caller 2026-12-03-09-34
        let result = bound.complete(model_request("model-request", "offline")).await; // iws-llm attempt a call without an active Agent Object 2026-12-03-09-34
        assert_eq!(result, Err(ModelFault::AccessDenied)); // iws-llm return typed denial before provider dispatch 2026-12-03-09-34
        assert_eq!(raw_backend.calls.load(Ordering::SeqCst), 0); // iws-llm prove no backend call occurred 2026-12-03-09-34
    } // iws-llm finish caller-binding denial regression 2026-12-03-09-34

    #[test] // iws-llm ensure native provider tools are not silently dropped by buffered binding 2026-12-03-10-34
    fn buffered_agent_binding_rejects_native_tool_backends() { // iws-llm require a separate versioned contract for provider tool turns 2026-12-03-10-34
        let response = ModelResponse { request_id: "model-request".into(), content: "answer".into(), finish_reason: crate::FinishReason::Stop, usage: None }; // iws-llm prepare a response that should never be dispatched 2026-12-03-10-34
        let (raw_backend, backend) = fixed_backend(Ok(response), BackendCapabilities { buffered_output: true, structured_output: false, tool_calls: true, cancellation: false }, Some(8)); // iws-llm advertise native tool calling on the test backend 2026-12-03-10-34
        let result = bind_buffered_agent_backend(backend, "offline".into(), "test-agent".into(), "assistant".into(), Arc::new(RecordingAudit::default()), Duration::from_secs(5)); // iws-llm attempt to bind an unsupported native-tool contract 2026-12-03-10-34
        assert!(matches!(result, Err(BufferedAgentBindingError::UnsupportedCapabilities))); // iws-llm reject instead of losing tool calls or continuation 2026-12-03-10-34
        assert_eq!(raw_backend.calls.load(Ordering::SeqCst), 0); // iws-llm prove construction made no model call 2026-12-03-10-34
    } // iws-llm finish native-tool capability gate regression 2026-12-03-10-34

    struct DropSignal(Arc<AtomicBool>); // iws-llm observe local cancellation of a pending model future 2026-12-03-10-34

    impl Drop for DropSignal { // iws-llm expose only local future disposal in the fixture 2026-12-03-10-34
        fn drop(&mut self) { self.0.store(true, Ordering::SeqCst); } // iws-llm record local cancellation without inferring remote termination 2026-12-03-10-34
    } // iws-llm finish pending future drop signal 2026-12-03-10-34

    struct PendingBackend { // iws-llm hold the buffered model call pending for cancellation coverage 2026-12-03-10-34
        entered: tokio::sync::mpsc::UnboundedSender<()>, // iws-llm notify the test when the provider call starts 2026-12-03-10-34
        dropped: Arc<AtomicBool>, // iws-llm retain the local future-drop observation 2026-12-03-10-34
    } // iws-llm finish pending backend state 2026-12-03-10-34

    #[async_trait] // iws-llm use the existing buffered ModelBackend boundary 2026-12-03-10-34
    impl ModelBackend for PendingBackend { // iws-llm implement a deterministic pending provider 2026-12-03-10-34
        fn backend_id(&self) -> &str { "pending.fixture" } // iws-llm use a fixed local backend identity 2026-12-03-10-34
        fn capabilities(&self) -> BackendCapabilities { BackendCapabilities { buffered_output: true, structured_output: false, tool_calls: false, cancellation: false } } // iws-llm advertise only the tested buffered mode 2026-12-03-10-34

        async fn complete(&self, _: ModelRequest) -> Result<ModelResponse, ModelFault> { // iws-llm remain pending after trusted service admission 2026-12-03-10-34
            self.entered.send(()).map_err(|_| ModelFault::Unavailable)?; // iws-llm signal that the model service was reached 2026-12-03-10-34
            let _drop_signal = DropSignal(self.dropped.clone()); // iws-llm observe destruction of the local provider future 2026-12-03-10-34
            std::future::pending::<Result<ModelResponse, ModelFault>>().await // iws-llm wait until the parent request is cancelled 2026-12-03-10-34
        } // iws-llm finish pending model completion 2026-12-03-10-34
    } // iws-llm finish pending backend implementation 2026-12-03-10-34

    #[tokio::test] // iws-llm verify parent cancellation drops the local LLM service wait 2026-12-03-10-34
    async fn cancelling_parent_drops_pending_buffered_model_wait() { // iws-llm prove local cancellation propagates through ServiceCaller 2026-12-03-10-34
        let (entered, mut entered_rx) = tokio::sync::mpsc::unbounded_channel(); // iws-llm observe when the nested model call starts 2026-12-03-10-34
        let dropped = Arc::new(AtomicBool::new(false)); // iws-llm initialize the local future-drop signal 2026-12-03-10-34
        let backend: Arc<dyn ModelBackend> = Arc::new(PendingBackend { entered, dropped: dropped.clone() }); // iws-llm bind the pending no-tool backend 2026-12-03-10-34
        let audit = Arc::new(RecordingAudit::default()); // iws-llm share a local audit store across both Executors 2026-12-03-10-34
        let bound = bind_buffered_agent_backend(backend, "offline".into(), "test-agent".into(), "assistant".into(), audit.clone(), Duration::from_secs(5)).expect("buffered model backend binds"); // iws-llm bind the model service to the trusted caller 2026-12-03-10-34
        let parent = RuntimeNode::bind_local( // iws-llm admit the parent model request through IPP 2026-12-03-10-34
            &test_agent_declaration(), // iws-llm use the local bounded parent declaration 2026-12-03-10-34
            "test-agent", // iws-llm bind the parent node identity 2026-12-03-10-34
            "assistant", // iws-llm bind the parent channel identity 2026-12-03-10-34
            ChannelBinding { object: Arc::new(CallerObject { backend: bound, observed: Arc::new(Mutex::new(None)) }), policy: Arc::new(Local) }, // iws-llm install the active Agent caller Object 2026-12-03-10-34
            audit, // iws-llm retain local source and target audit writes 2026-12-03-10-34
            Duration::from_secs(5), // iws-llm bound the parent request deadline 2026-12-03-10-34
        ).expect("parent Agent Executor binds"); // iws-llm require successful local construction 2026-12-03-10-34
        let task = tokio::spawn(async move { // iws-llm expose a cancellable outer request future 2026-12-03-10-34
            parent.invoke("assistant", "root-invocation".into(), Some("session".into()), serde_json::to_value(model_request("pending-request", "offline")).unwrap()).await // iws-llm wait through the bound Agent-to-LLM call 2026-12-03-10-34
        }); // iws-llm finish test task launch 2026-12-03-10-34
        tokio::time::timeout(Duration::from_secs(2), entered_rx.recv()).await.expect("model call enters").expect("provider signal is sent"); // iws-llm await proof of local provider admission 2026-12-03-10-34
        task.abort(); // iws-llm cancel only the local parent wait 2026-12-03-10-34
        assert!(task.await.expect_err("cancelled parent task").is_cancelled()); // iws-llm assert local task cancellation 2026-12-03-10-34
        assert!(dropped.load(Ordering::SeqCst)); // iws-llm prove the nested local provider future was dropped 2026-12-03-10-34
    } // iws-llm finish local cancellation propagation regression 2026-12-03-10-34

    #[tokio::test] // iws-llm verify parent cancellation drops a pending native-turn wait 2026-12-03-15-02
    async fn cancelling_parent_drops_pending_native_model_turn_wait() { // iws-llm prove local cancellation propagates through complete_turn 2026-12-03-15-02
        let (entered, mut entered_rx) = tokio::sync::mpsc::unbounded_channel(); // iws-llm observe native backend admission 2026-12-03-15-02
        let dropped = Arc::new(AtomicBool::new(false)); // iws-llm initialize the local future-drop signal 2026-12-03-15-02
        let backend: Arc<dyn ModelBackend> = Arc::new(PendingBackend { entered, dropped: dropped.clone() }); // iws-llm use a no-tool buffered backend with a pending completion 2026-12-03-15-02
        let audit = Arc::new(RecordingAudit::default()); // iws-llm share a local audit store across both Executors 2026-12-03-15-02
        let observed = Arc::new(Mutex::new(None)); // iws-llm retain no result until the pending turn settles 2026-12-03-15-02
        let parent = native_turn_parent(backend, Vec::new(), observed, audit); // iws-llm bind the complete_turn channel to this Agent 2026-12-03-15-02
        let task = tokio::spawn(async move { // iws-llm expose a cancellable outer Agent request 2026-12-03-15-02
            parent.invoke("assistant", "root-invocation".into(), Some("session".into()), serde_json::to_value(model_request("pending-native-turn", "offline")).unwrap()).await // iws-llm wait through the native-turn ServiceCaller path 2026-12-03-15-02
        }); // iws-llm finish pending native Agent request setup 2026-12-03-15-02
        tokio::time::timeout(Duration::from_secs(2), entered_rx.recv()).await.expect("native model call enters").expect("provider signal is sent"); // iws-llm require proof of local provider admission 2026-12-03-15-02
        task.abort(); // iws-llm cancel only the local parent wait 2026-12-03-15-02
        assert!(task.await.expect_err("cancelled parent task").is_cancelled()); // iws-llm assert local task cancellation 2026-12-03-15-02
        assert!(dropped.load(Ordering::SeqCst)); // iws-llm prove the nested native provider future was dropped 2026-12-03-15-02
    } // iws-llm finish native-turn cancellation regression 2026-12-03-15-02

    #[tokio::test] // iws-llm verify structured-output and output-token gates precede backend dispatch 2026-12-03-09-34
    async fn buffered_node_rejects_unsupported_schema_and_output_budget_before_backend_call() { // iws-llm preserve buffered request guardrails 2026-12-03-09-34
        let response = ModelResponse { request_id: "model-request".into(), content: "answer".into(), finish_reason: crate::FinishReason::Stop, usage: None }; // iws-llm prepare a response that must not be used 2026-12-03-09-34
        let (raw_backend, backend) = fixed_backend(Ok(response), BackendCapabilities { buffered_output: true, structured_output: false, tool_calls: false, cancellation: false }, Some(8)); // iws-llm bind a backend with strict structured and output limits 2026-12-03-09-34
        let node = bind_buffered(backend, "offline".into(), Arc::new(Local), Arc::new(Local), Duration::from_secs(2)).unwrap(); // iws-llm build the production buffered Object boundary 2026-12-03-09-34
        let mut structured = model_request("schema-request", "offline"); // iws-llm create a request asking for unsupported structured output 2026-12-03-09-34
        structured.response_schema = Some(json!({"type": "string"})); // iws-llm exercise the declared schema capability guard 2026-12-03-09-34
        let structured_result = node.invoke("complete", "schema-call".into(), Some("schema-scope".into()), serde_json::to_value(structured).unwrap()).await.unwrap().output; // iws-llm submit a bounded local service request 2026-12-03-09-34
        assert_eq!(structured_result["fault"]["code"], "invalid_request"); // iws-llm return a typed unsupported-capability outcome 2026-12-03-09-34
        let mut over_budget = model_request("budget-request", "offline"); // iws-llm create a request above the bound model ceiling 2026-12-03-09-34
        over_budget.max_output_tokens = 9; // iws-llm exceed the configured eight-token limit by one 2026-12-03-09-34
        let budget_result = node.invoke("complete", "budget-call".into(), Some("budget-scope".into()), serde_json::to_value(over_budget).unwrap()).await.unwrap().output; // iws-llm submit the over-budget local request 2026-12-03-09-34
        assert_eq!(budget_result["fault"]["code"], "invalid_request"); // iws-llm return a typed pre-dispatch budget outcome 2026-12-03-09-34
        let wrong_model = model_request("wrong-model-request", "foreign"); // iws-llm propose a model outside the bound profile 2026-12-03-10-34
        assert!(matches!(node.invoke("complete", "wrong-model-call".into(), Some("wrong-model-scope".into()), serde_json::to_value(wrong_model).unwrap()).await, Err(ExecuteFault::Object(object)) if object.code == "LLM_IPP_MODEL_NOT_BOUND")); // iws-llm deny wrong-model requests at the LLM Object boundary 2026-12-03-10-34
        assert_eq!(raw_backend.calls.load(Ordering::SeqCst), 0); // iws-llm prove neither invalid request reached the provider 2026-12-03-09-34
    } // iws-llm finish buffered request guard regressions 2026-12-03-09-34
}
