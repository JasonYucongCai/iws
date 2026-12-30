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

    #[test] // iws-agent constrain declared responses to successful terminal outputs 2026-12-24-19-00
    // iws-agent align the IPP boundary with runtime faults 2026-12-24-19-00
    fn agent_output_schema_rejects_non_success_terminal_shapes() {
        let declaration: serde_json::Value = // iws-agent load the exact compiled Agent declaration 2026-12-24-19-00
            serde_json::from_str(super::IPP_NODE_DECLARATION) // iws-agent use the checked-in schema input 2026-12-24-19-00
                .expect("Agent IPP declaration must be valid JSON"); // iws-agent fail clearly on invalid declaration JSON 2026-12-24-19-00
        // iws-agent resolve the Agent output template schema 2026-12-24-19-00
        let output_schema =
            &declaration["channels"][0]["ipp_object"]["output"]["template"]["schema"]; // iws-agent bind the declared output port contract 2026-12-24-19-00
        let mut response = serde_json::json!({ // iws-agent prepare a valid successful Agent response 2026-12-24-19-00
            "message": "Verified", // iws-agent provide the required output text 2026-12-24-19-00
            "finish_reason": "stop", // iws-agent use the only successful model finish reason 2026-12-24-19-00
            "usage": {"input_tokens": 20, "output_tokens": 10}, // iws-agent reflect runtime-filled usage metadata 2026-12-24-19-00
            "outcome": {"version": 1, "status": "completed"} // iws-agent include the terminal Agent outcome 2026-12-24-19-00
        }); // iws-agent finish the valid response fixture 2026-12-24-19-00

        assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_ok()); // iws-agent retain valid completed responses 2026-12-24-19-00
        // iws-agent check model outcomes that runtime returns as faults 2026-12-24-19-00
        for finish_reason in ["length", "refusal"] {
            response["finish_reason"] = serde_json::json!(finish_reason); // iws-agent substitute a non-success finish reason 2026-12-24-19-00
            assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_err()); // iws-agent reject terminal faults as successful payloads 2026-12-24-19-00
        } // iws-agent finish non-success finish-reason checks 2026-12-24-19-00
        response["finish_reason"] = serde_json::json!("stop"); // iws-agent restore the successful finish reason 2026-12-24-19-00
        for message in ["", " \n\t", "\u{00a0}"] {
            // iws-agent blank values 2026-12-25-09-01
            response["message"] = serde_json::json!(message); // iws-agent exercise one blank terminal message 2026-12-25-09-01
            assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_err()); // iws-agent keep blank responses outside the success contract 2026-12-25-09-01
        } // iws-agent finish blank-message checks 2026-12-25-09-01
        response["message"] = serde_json::json!("Verified"); // iws-agent restore a valid message before the usage case 2026-12-25-09-01
        response["usage"] = serde_json::Value::Null; // iws-agent simulate missing provider usage without fallback 2026-12-24-19-00
        assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_err()); // iws-agent reject success payloads that omit guaranteed usage 2026-12-24-19-00
    } // iws-agent finish successful output contract regression 2026-12-24-19-00

    #[test] // iws-agent reject output outcome shapes that conflict with runtime validation 2026-12-25-19-04
    // iws-agent align output reason codes with runtime validation 2026-12-25-19-06
    fn outcome_schema_reason_codes() {
        let declaration: serde_json::Value = // iws-agent parse the exact checked-in Agent declaration 2026-12-25-19-04
            serde_json::from_str(super::IPP_NODE_DECLARATION) // iws-agent use the schema compiled into Agent core 2026-12-25-19-04
                .expect("Agent IPP declaration must be valid JSON"); // iws-agent fail clearly if declaration JSON is invalid 2026-12-25-19-04
        let output_schema = // iws-agent select the public Agent output schema 2026-12-25-19-04
            &declaration["channels"][0]["ipp_object"]["output"]["template"]["schema"]; // iws-agent exercise the same schema used for output validation 2026-12-25-19-04
        let mut response = serde_json::json!({ // iws-agent define a valid escalated Agent output 2026-12-25-19-04
            "message": "Human input is required", // iws-agent provide nonblank terminal output text 2026-12-25-19-04
            "finish_reason": "stop", // iws-agent retain the successful model finish reason 2026-12-25-19-04
            "usage": {"input_tokens": 1, "output_tokens": 1}, // iws-agent include runtime-populated usage 2026-12-25-19-04
            "outcome": {"version": 1, "status": "escalated", "reason_code": "AGENT_HUMAN_INPUT_REQUIRED"} // iws-agent require the runtime's escalation reason 2026-12-25-19-04
        }); // iws-agent finish the valid escalated output fixture 2026-12-25-19-04
        assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_ok()); // iws-agent preserve valid escalation output 2026-12-25-19-04
        response["outcome"] = serde_json::json!({"version": 1, "status": "escalated"}); // iws-agent remove the required escalation reason 2026-12-25-19-04
        assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_err()); // iws-agent reject escalation without its required reason 2026-12-25-19-04
        response["outcome"] = serde_json::json!({"version": 1, "status": "completed", "reason_code": "AGENT_COMPLETE"}); // iws-agent add a forbidden completion reason 2026-12-25-19-04
        assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_err()); // iws-agent reject completion with a reason code 2026-12-25-19-04
        response["outcome"] = serde_json::json!({"version": 1, "status": "completed"}); // iws-agent restore the valid completion outcome 2026-12-25-19-04
        assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_ok()); // iws-agent preserve completed output without a reason 2026-12-25-19-04
    } // iws-agent finish outcome reason-code schema parity regression 2026-12-25-19-04

    #[test] // iws-agent bound declared chat-message lengths at the Agent boundary 2026-12-26-12-34
    fn message_schema_limits() { // iws-agent bound IPP message length 2026-12-26-12-34
        let declaration: serde_json::Value = // iws-agent load the exact compiled Agent declaration 2026-12-26-12-34
            serde_json::from_str(super::IPP_NODE_DECLARATION) // iws-agent use the checked-in IPP schemas 2026-12-26-12-34
                .expect("Agent IPP declaration must be valid JSON"); // iws-agent fail clearly if declaration JSON is invalid 2026-12-26-12-34
        let ipp_object = &declaration["channels"][0]["ipp_object"]; // iws-agent select the shared chat channel contract 2026-12-26-12-34
        let input_schema = &ipp_object["input"]["template"]["schema"]; // iws-agent exercise the declared request bound 2026-12-26-12-34
        let output_schema = &ipp_object["output"]["template"]["schema"]; // iws-agent exercise the declared response bound 2026-12-26-12-34
        let mut request = serde_json::json!({ // iws-agent build a request at the runtime's byte limit 2026-12-26-12-34
            "message": "x".repeat(crate::MAX_PROMPT_MESSAGE_BYTES), // iws-agent use ASCII for the exact character boundary 2026-12-26-12-34
            "history": [] // iws-agent supply the other required request field 2026-12-26-12-34
        }); // iws-agent finish the request fixture 2026-12-26-12-34
        assert!(iws_ipp::validation::validate_payload(input_schema, &request).is_ok()); // iws-agent accept the inclusive request boundary 2026-12-26-12-34
        request["message"] = serde_json::json!("x".repeat(crate::MAX_PROMPT_MESSAGE_BYTES + 1)); // iws-agent exceed the request boundary by one character 2026-12-26-12-34
        assert!(iws_ipp::validation::validate_payload(input_schema, &request).is_err()); // iws-agent reject an oversized request message 2026-12-26-12-34
        let mut response = serde_json::json!({ // iws-agent build a valid successful response fixture 2026-12-26-12-34
            "message": "Agent response", // iws-agent provide nonblank response content 2026-12-26-12-34
            "finish_reason": "stop", // iws-agent use the successful finish reason 2026-12-26-12-34
            "usage": {"input_tokens": 1, "output_tokens": 1}, // iws-agent include bounded token metadata 2026-12-26-12-34
            "outcome": {"version": 1, "status": "completed"} // iws-agent include a valid terminal outcome 2026-12-26-12-34
        }); // iws-agent finish the response fixture 2026-12-26-12-34
        response["message"] = serde_json::json!("x".repeat(crate::MAX_MODEL_RESPONSE_BYTES)); // iws-agent test the inclusive response boundary 2026-12-26-12-34
        assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_ok()); // iws-agent accept the inclusive response boundary 2026-12-26-12-34
        response["message"] = serde_json::json!("x".repeat(crate::MAX_MODEL_RESPONSE_BYTES + 1)); // iws-agent exceed the response boundary by one character 2026-12-26-12-34
        assert!(iws_ipp::validation::validate_payload(output_schema, &response).is_err()); // iws-agent reject an oversized response message 2026-12-26-12-34
    } // iws-agent finish request and response length contract regression 2026-12-26-12-34

    #[test] // iws-agent-core align optional reasoning schema with null behavior 2026-12-27-05-58
    // iws-agent-core test nullable reasoning-effort contract 2026-12-27-05-58
    fn reasoning_effort_schema_matches_runtime_null_handling() {
        let declaration: serde_json::Value = // iws-agent-core use the compiled Agent declaration 2026-12-27-05-58
            serde_json::from_str(super::IPP_NODE_DECLARATION) // iws-agent-core parse the compiled declaration 2026-12-27-05-58
                .expect("Agent IPP declaration must be valid JSON"); // iws-agent-core fail clearly on invalid declaration JSON 2026-12-27-05-58
        let input_schema = &declaration["channels"][0]["ipp_object"]["input"]["template"]["schema"]; // iws-agent-core exercise the public Agent input contract 2026-12-27-05-58
        let mut request = // iws-agent-core prepare a valid request with explicit null 2026-12-27-05-58
            serde_json::json!({"message": "hello", "history": [], "reasoning_effort": null}); // iws-agent-core include required fields and the nullable option 2026-12-27-05-58
        assert!(iws_ipp::validation::validate_payload(input_schema, &request).is_ok()); // iws-agent-core accept null handled as optional by AgentObject 2026-12-27-05-58
        request["reasoning_effort"] = serde_json::json!("high"); // iws-agent-core retain a supported string option 2026-12-27-05-58
        assert!(iws_ipp::validation::validate_payload(input_schema, &request).is_ok()); // iws-agent-core accept a supported reasoning effort 2026-12-27-05-58
        request["reasoning_effort"] = serde_json::json!("xhigh"); // iws-agent-core probe an unsupported reasoning effort 2026-12-27-05-58
        assert!(iws_ipp::validation::validate_payload(input_schema, &request).is_err()); // iws-agent-core reject values the runtime parser rejects 2026-12-27-05-58
    } // iws-agent-core finish nullable reasoning-effort contract regression 2026-12-27-05-58

    #[test] // iws-agent-core guard the checked-in runtime profile against canonical schema drift 2026-12-28-21-42
    fn checked_in_runtime_profile_schemas_match_canonical_agent_declaration() { // iws-agent-core keep deployed channel contracts aligned with AgentObject 2026-12-28-21-42
        let canonical = serde_json::from_str::<serde_json::Value>( // iws-agent-core parse the canonical Agent template 2026-12-28-21-42
            super::IPP_NODE_DECLARATION, // iws-agent-core read the declaration compiled into Agent core 2026-12-28-21-42
        ) // iws-agent-core finish canonical declaration parsing 2026-12-28-21-42
        .expect("Agent IPP declaration must be valid JSON"); // iws-agent-core fail clearly for an invalid canonical declaration 2026-12-28-21-42
        let profile = serde_json::from_str::<serde_json::Value>( // iws-agent-core parse the checked-in four-family runtime profile 2026-12-28-21-42
            include_str!("../../../IWS_System/runtime/profiles/ipp.agents.json"), // iws-agent-core inspect the profile consumed by System deployments 2026-12-28-21-42
        ) // iws-agent-core finish runtime profile parsing 2026-12-28-21-42
        .expect("checked-in Agent runtime profile must be valid JSON"); // iws-agent-core fail clearly for an invalid runtime profile 2026-12-28-21-42
        let template = &canonical["channels"][0]["ipp_object"]; // iws-agent-core select the source Agent port contracts 2026-12-28-21-42
        let mut completion_schema = serde_json::from_str::<serde_json::Value>( // iws-agent-core load the separately resolved Agent completion contract 2026-12-29-19-01
            include_str!("../../../IWS_System/runtime/profiles/resources/schemas/chat-response-v2.json"), // iws-agent-core inspect the completion schema used by deployments 2026-12-29-19-01
        ) // iws-agent-core finish completion schema parsing 2026-12-29-19-01
        .expect("checked-in Agent completion schema must be valid JSON"); // iws-agent-core fail clearly for invalid completion schema JSON 2026-12-29-19-01
        completion_schema.as_object_mut().expect("Agent completion schema must be an object").remove("$schema"); // iws-agent-core ignore the dialect marker during parity comparison 2026-12-29-19-01
        completion_schema.as_object_mut().expect("Agent completion schema must be an object").remove("title"); // iws-agent-core ignore the descriptive title during parity comparison 2026-12-29-19-01
        assert_eq!(completion_schema, template["output"]["template"]["schema"], "completion resource must match canonical Agent output"); // iws-agent-core prevent deployment completion-schema drift 2026-12-29-19-01
        let channels = profile["channels"].as_array().expect("Agent channels must be an array"); // iws-agent-core require all generated family channels 2026-12-28-21-42
        assert_eq!(channels.len(), AgentKind::ALL.len(), "runtime profile must contain each Agent family"); // iws-agent-core detect missing or extra family channels 2026-12-28-21-42
        for channel in channels { // iws-agent-core validate every checked-in family contract 2026-12-28-21-42
            let channel_id = channel["channel_id"].as_str().expect("Agent channel ID must be a string"); // iws-agent-core identify the mismatched family in test failures 2026-12-28-21-42
            for port in ["input", "output"] { // iws-agent-core check both Agent boundary schemas 2026-12-28-21-42
                assert_eq!( // iws-agent-core reject stale checked-in Agent schemas 2026-12-28-21-42
                    &channel["ipp_object"][port]["template"]["schema"], // iws-agent-core read the deployed channel schema 2026-12-28-21-42
                    &template[port]["template"]["schema"], // iws-agent-core compare against the canonical Agent schema 2026-12-28-21-42
                    "checked-in {channel_id} {port} schema must match the canonical Agent declaration" // iws-agent-core identify the stale port and family 2026-12-28-21-42
                ); // iws-agent-core finish deployed-schema parity assertion 2026-12-28-21-42
            } // iws-agent-core finish family input/output schema checks 2026-12-28-21-42
        } // iws-agent-core finish runtime Agent family schema validation 2026-12-28-21-42
    } // iws-agent-core finish checked-in runtime profile drift regression 2026-12-28-21-42

    #[test] // iws-agent verify the embedded Agentic profile reference 2026-12-04-03-31
    fn agentic_reference_is_current() { // iws-agent verify IPP profile 2026-12-04-03-43
        let declaration: serde_json::Value = // iws-agent parse the embedded declaration for the profile test 2026-12-04-03-31
            serde_json::from_str(super::IPP_NODE_DECLARATION) // iws-agent use the exact compiled declaration 2026-12-04-03-31
                .expect("Agent IPP declaration must be valid JSON"); // iws-agent fail clearly on invalid declaration JSON 2026-12-04-03-31
        iws_ipp::validation::validate_json(super::IPP_NODE_DECLARATION.as_bytes()) // iws-agent require the current declaration to satisfy its IPP schema 2026-12-29-19-01
            .expect("Agent IPP declaration must satisfy IPP v0.3.1"); // iws-agent catch supplement-version schema drift 2026-12-29-19-01
        let selections = declaration["system_engineering"]["supplements"] // iws-agent read declared supplement selections 2026-12-04-03-31
            .as_array() // iws-agent require the selection list shape 2026-12-04-03-31
            .expect("Agent IPP supplements must be declared"); // iws-agent require the Agent supplement registry 2026-12-04-03-31
        let selection = selections // iws-agent locate the Agentic supplement by identity 2026-12-04-03-31
            .iter() // iws-agent allow additional selected profiles 2026-12-04-03-31
            .find(|entry| entry["supplement_id"].as_str() == Some("ipp.supplement.agentic")) // iws-agent select the Agentic profile 2026-12-04-03-31
            .expect("Agentic supplement must be selected"); // iws-agent reject a missing Agentic selection 2026-12-04-03-31
        assert_eq!(selection["version"].as_str(), Some("0.0.3")); // iws-agent pin the current Agentic supplement version 2026-12-04-03-31
        let declaration_directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")) // iws-agent locate the declaring Agent package 2026-12-04-03-31
            .join("../IWS_IPP_and_Agent_instructions"); // iws-agent resolve relative to the declaring file 2026-12-04-03-31
        let relative_path = selection["path"] // iws-agent read the declared supplement path 2026-12-04-03-31
            .as_str() // iws-agent require a string path 2026-12-04-03-31
            .expect("Agentic supplement path must be a string"); // iws-agent reject invalid path metadata 2026-12-04-03-31
        let supplement = std::fs::read_to_string(declaration_directory.join(relative_path)) // iws-agent resolve the path from the declaration directory 2026-12-04-03-31
            .expect("selected Agentic supplement must exist"); // iws-agent ensure the selected resource is present 2026-12-04-03-31
        assert!(supplement.contains("**Supplement ID:** `ipp.supplement.agentic`")); // iws-agent confirm the referenced profile identity 2026-12-04-03-31
        assert!(supplement.contains("**Version:** 0.0.3")); // iws-agent confirm the referenced profile version 2026-12-04-03-31
    } // iws-agent finish the Agentic reference regression test 2026-12-04-03-31
}
