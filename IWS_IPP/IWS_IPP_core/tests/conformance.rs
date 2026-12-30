use serde_json::{Value, json};
use std::path::PathBuf;

use iws_ipp::flow::FlowMode;
use iws_ipp::obligation::{ConstructionDisposition, disposition_for};
use iws_ipp::validation::{parse_json_strict, validate_json, validate_payload};

fn port(schema: Value) -> Value {
    json!({
        "logical_type": "json",
        "description": "JSON value",
        "core_flow": {
            "payload": {},
            "metadata": {},
            "control_status": {}
        },
        "accommodation": {
            "routing": {},
            "policies_qos": {}
        },
        "template": {"schema": schema}
    })
}

fn channel(channel_id: &str, input_schema: Value, output_schema: Value) -> Value {
    json!({
        "channel_id": channel_id,
        "ipp_object": {
            "input": port(input_schema),
            "process": {"description": "Conformance fixture"},
            "output": port(output_schema),
            "activation": {"mode": "manual"}
        },
        "ipp_executor": {
            "integrity": {
                "checksum_algorithm": "sha256",
                "signature_required": false,
                "verification_endpoint": null,
                "payload_validation_schema": null
            },
            "policy": {
                "max_cost_per_call_usd": 0,
                "max_latency_ms": 1000,
                "rate_limit_rps": 0,
                "security_clearance": "local",
                "retry_policy": {"max_retries": 0, "backoff_strategy": "constant"}
            },
            "provenance": {
                "audit_level": "full",
                "log_endpoint": "local://audit",
                "chain_of_custody": true
            },
            "error_handling": {
                "fallback_nodes": [],
                "circuit_breaker": {"failure_threshold": 3, "recovery_timeout_ms": 1000},
                "escalation_policy": {"max_escalation_depth": 1, "escalation_delay_ms": 0}
            },
            "edge_capabilities": {
                "upstream_compatible": [],
                "downstream_compatible": [],
                "routing_modes": ["unicast"],
                "constraint_envelope": {
                    "max_parallel_edges": 1,
                    "acknowledgment": "optional",
                    "backpressure_modes": ["buffer"],
                    "resolution_policy": "open"
                }
            }
        }
    })
}

fn definition(channels: Vec<Value>, edges: Vec<Value>) -> Value {
    json!({
        "$schema": "https://ipp-spec.org/v0.3.0/schema.json",
        "ipp_version": "0.3.0",
        "node_id": "conformance-node",
        "channels": channels,
        "internal_topology": {"edges": edges},
        "system_engineering": {"supplements": []}
    })
}

#[test]
fn accepts_a_complete_disconnected_source_channel() {
    let value = definition(
        vec![channel(
            "source",
            json!({"type": "null"}),
            json!({"type": "string"}),
        )],
        Vec::new(),
    );
    let validated = validate_json(value.to_string().as_bytes()).expect("valid source-only node");
    assert!(validated.obligations.is_empty());
}

#[test]
fn rejects_duplicate_json_object_keys_before_schema_validation() {
    let error = parse_json_strict(br#"{"node_id":"first","node_id":"second"}"#)
        .expect_err("duplicate keys are ambiguous");
    assert!(error.to_string().contains("duplicate JSON object key"));
}

#[test]
fn rejects_nonzero_external_edge_minima() {
    let mut value = definition(
        vec![channel(
            "source",
            json!({"type": "null"}),
            json!({"type": "string"}),
        )],
        Vec::new(),
    );
    value["channels"][0]["ipp_executor"]["edge_capabilities"]["downstream_compatible"] = json!([{
        "node_class": "consumer",
        "input_logical_type": "text",
        "compatibility": "exact",
        "edge_count_range": {"min": 1, "max": 1}
    }]);

    assert!(validate_json(value.to_string().as_bytes()).is_err());
}

#[test]
fn rejects_duplicate_channel_ids_and_bad_callback_return_routes() {
    let duplicate_channels = definition(
        vec![
            channel("same", json!({"type": "string"}), json!({"type": "string"})),
            channel("same", json!({"type": "string"}), json!({"type": "string"})),
        ],
        Vec::new(),
    );
    let duplicate_issues = validate_json(duplicate_channels.to_string().as_bytes())
        .expect_err("duplicate channel identifiers are invalid");
    assert!(
        duplicate_issues
            .iter()
            .any(|issue| issue.message.contains("unique"))
    );

    let bad_callback = definition(
        vec![
            channel(
                "source",
                json!({"type": "string"}),
                json!({"type": "string"}),
            ),
            channel(
                "target",
                json!({"type": "string"}),
                json!({"type": "string"}),
            ),
        ],
        vec![json!({
            "edge_id": "callback",
            "from": {"channel_id": "source", "port": "output"},
            "to": {"channel_id": "target", "port": "input"},
            "mode": "callback",
            "return_to": {"channel_id": "target", "port": "input"}
        })],
    );
    let callback_issues = validate_json(bad_callback.to_string().as_bytes())
        .expect_err("callback must return to the source input");
    assert!(
        callback_issues
            .iter()
            .any(|issue| issue.message.contains("source channel"))
    );
}

#[test]
fn mismatched_edge_schemas_remain_conditional_until_conversion_is_bound() {
    let value = definition(
        vec![
            channel("source", json!({"type": "null"}), json!({"type": "string"})),
            channel(
                "target",
                json!({"type": "integer"}),
                json!({"type": "null"}),
            ),
        ],
        vec![json!({
            "edge_id": "source-to-target",
            "from": {"channel_id": "source", "port": "output"},
            "to": {"channel_id": "target", "port": "input"},
            "mode": "request_scoped"
        })],
    );
    let validated = validate_json(value.to_string().as_bytes()).expect("structure is valid");
    assert_eq!(validated.obligations.len(), 1);
    assert_eq!(
        disposition_for(&validated.obligations),
        ConstructionDisposition::Conditional
    );
}

#[test]
fn callback_mode_has_the_protocol_wire_name() {
    assert_eq!(
        serde_json::to_string(&FlowMode::Callback).expect("mode serializes"),
        "\"callback\""
    );
}

#[test]
fn payload_validation_uses_the_declared_schema() {
    let schema = json!({"type": "string", "minLength": 2});
    assert!(validate_payload(&schema, &json!("ok")).is_ok());
    assert!(validate_payload(&schema, &json!(1)).is_err());
}

#[test]
fn bundled_schema_matches_the_normative_specification_block() {
    let crate_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let specification_path = crate_directory
        .join("../..")
        .join("IWS_Kernel/IPP_specification/IPP_v0.3.1_Specification.md");
    let specification = std::fs::read_to_string(specification_path)
        .expect("normative IPP specification is present")
        .replace("\r\n", "\n");
    let schema_section = specification
        .split("### 9.1 Core Structural Schema")
        .nth(1)
        .expect("schema section exists")
        .split("### 9.2 Complete Source-Only Example")
        .next()
        .expect("schema section has a following example");
    let normative_schema = schema_section
        .split("```json\n")
        .nth(1)
        .and_then(|block| block.split("\n```").next())
        .expect("normative schema JSON block exists");
    let bundled_schema = iws_ipp::validation::current_schema().expect("bundled schema is valid JSON");
    let normative_schema: Value =
        serde_json::from_str(normative_schema).expect("normative schema is valid JSON");

    assert_eq!(bundled_schema, normative_schema);
}

#[test]
fn schema_uri_and_protocol_version_must_match() {
    use iws_ipp::validation::{IPP_VERSION, SCHEMA_URI, validate_value};
    let mut declaration: Value = serde_json::from_str(include_str!("../../../examples/ipp.offline.json")).unwrap();
    declaration["ipp_version"] = json!(IPP_VERSION);
    assert!(validate_value(&declaration).is_err());
    declaration["$schema"] = json!(SCHEMA_URI);
    assert!(validate_value(&declaration).is_ok());
    declaration["ipp_version"] = json!("0.3.0");
    assert!(validate_value(&declaration).is_err());
}

#[test]
fn current_schema_accepts_versioned_supplement_releases_without_widening_legacy() {
    use iws_ipp::validation::{IPP_VERSION, SCHEMA_URI};
    let mut declaration = definition(
        vec![channel(
            "source",
            json!({"type": "null"}),
            json!({"type": "string"}),
        )],
        Vec::new(),
    );
    declaration["$schema"] = json!(SCHEMA_URI);
    declaration["ipp_version"] = json!(IPP_VERSION);
    declaration["system_engineering"]["supplements"] = json!([{
        "supplement_id": "ipp.supplement.agentic",
        "version": "0.0.3",
        "path": "Agentic_System_Supplement_v0.0.3.md",
        "channel_ids": ["source"]
    }]);

    assert!(validate_json(declaration.to_string().as_bytes()).is_ok());

    let mut legacy = declaration.clone();
    legacy["$schema"] = json!("https://ipp-spec.org/v0.3.0/schema.json");
    legacy["ipp_version"] = json!("0.3.0");
    assert!(validate_json(legacy.to_string().as_bytes()).is_err());
    legacy["system_engineering"]["supplements"][0]["version"] = json!("0.01");
    assert!(validate_json(legacy.to_string().as_bytes()).is_ok());
}
