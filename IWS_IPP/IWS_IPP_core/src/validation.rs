use std::collections::HashSet;
use std::sync::LazyLock;

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use crate::definition::{NodeDefinition, SupplementId};
use crate::obligation::{ConstructionObligation, ObligationStatus};

const CORE_SCHEMA_SOURCE: &str = include_str!("../schemas/ipp_v0_3_0.schema.json");
pub const SCHEMA_URI: &str = "https://github.com/JasonYucongCai/iws/blob/main/IWS_Kernel/IPP_specification/IPP_v0.3.1_Specification.md";
pub const IPP_VERSION: &str = "0.3.1";

pub fn current_schema() -> Result<Value, serde_json::Error> {
    let mut schema: Value = serde_json::from_str(CORE_SCHEMA_SOURCE)?;
    schema["$id"] = Value::from(SCHEMA_URI);
    schema["title"] = Value::from("IPP v0.3.1");
    schema["properties"]["$schema"]["const"] = Value::from(SCHEMA_URI);
    schema["properties"]["ipp_version"]["const"] = Value::from(IPP_VERSION);
    // Keep v0.3.1 supplement releases independent of the legacy v0.3.0 schema pin.
    schema["$defs"]["supplement_ref"]["properties"]["version"] =
        serde_json::json!({"type": "string", "minLength": 1});
    Ok(schema)
}

fn compile_schema(schema: Result<Value, serde_json::Error>) -> Result<jsonschema::Validator, String> {
    let schema = schema
        .map_err(|error| format!("bundled IPP schema is invalid JSON: {error}"))?;
    jsonschema::validator_for(&schema)
        .map_err(|error| format!("bundled IPP schema cannot be compiled: {error}"))
}

static CORE_VALIDATOR: LazyLock<Result<jsonschema::Validator, String>> =
    LazyLock::new(|| compile_schema(current_schema()));
static LEGACY_VALIDATOR: LazyLock<Result<jsonschema::Validator, String>> = LazyLock::new(|| {
    compile_schema(serde_json::from_str(CORE_SCHEMA_SOURCE))
});

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidationIssue {
    pub path: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeclarationValidation {
    pub definition: NodeDefinition,
    pub obligations: Vec<ConstructionObligation>,
}

#[derive(Debug)]
struct StrictValue(Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictValueVisitor)
    }
}

struct StrictValueVisitor;

impl<'de> Visitor<'de> for StrictValueVisitor {
    type Value = StrictValue;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::Bool(value)))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
        if value.unsigned_abs() > MAX_SAFE_INTEGER as u64 {
            return Err(E::custom(
                "integer exceeds the interoperable JSON safe range",
            ));
        }
        Ok(StrictValue(Value::from(value)))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
        if value > MAX_SAFE_INTEGER {
            return Err(E::custom(
                "integer exceeds the interoperable JSON safe range",
            ));
        }
        Ok(StrictValue(Value::from(value)))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        let number = serde_json::Number::from_f64(value)
            .ok_or_else(|| E::custom("non-finite JSON numbers are not supported"))?;
        Ok(StrictValue(Value::Number(number)))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Ok(StrictValue(Value::String(value.to_owned())))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::String(value)))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::Null))
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(StrictValue(Value::Null))
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element::<StrictValue>()? {
            values.push(value.0);
        }
        Ok(StrictValue(Value::Array(values)))
    }

    fn visit_map<A>(self, mut object: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut values = Map::new();
        while let Some((key, value)) = object.next_entry::<String, StrictValue>()? {
            if values.contains_key(&key) {
                return Err(de::Error::custom(format!(
                    "duplicate JSON object key {key:?}"
                )));
            }
            values.insert(key, value.0);
        }
        Ok(StrictValue(Value::Object(values)))
    }
}

pub fn parse_json_strict(bytes: &[u8]) -> Result<Value, serde_json::Error> {
    serde_json::from_slice::<StrictValue>(bytes).map(|value| value.0)
}

pub fn validate_json(bytes: &[u8]) -> Result<DeclarationValidation, Vec<ValidationIssue>> {
    let value = parse_json_strict(bytes).map_err(|error| {
        vec![ValidationIssue {
            path: "$".to_owned(),
            message: error.to_string(),
        }]
    })?;
    validate_value(&value)
}

pub fn validate_value(value: &Value) -> Result<DeclarationValidation, Vec<ValidationIssue>> {
    let selected = if value.get("ipp_version").and_then(Value::as_str) == Some("0.3.0") {
        &LEGACY_VALIDATOR
    } else {
        &CORE_VALIDATOR
    };
    let validator = selected.as_ref().map_err(|error| {
        vec![ValidationIssue {
            path: "$schema".to_owned(),
            message: error.clone(),
        }]
    })?;

    let schema_issues: Vec<_> = validator
        .iter_errors(value)
        .map(|error| ValidationIssue {
            path: error.instance_path().to_string(),
            message: error.to_string(),
        })
        .collect();
    if !schema_issues.is_empty() {
        return Err(schema_issues);
    }

    let definition: NodeDefinition = serde_json::from_value(value.clone()).map_err(|error| {
        vec![ValidationIssue {
            path: "$".to_owned(),
            message: error.to_string(),
        }]
    })?;

    let embedded_schema_issues = validate_embedded_schemas(&definition);
    if !embedded_schema_issues.is_empty() {
        return Err(embedded_schema_issues);
    }

    let semantic_issues = validate_semantics(&definition);
    if !semantic_issues.is_empty() {
        return Err(semantic_issues);
    }

    let obligations = schema_compatibility_obligations(&definition);
    Ok(DeclarationValidation {
        definition,
        obligations,
    })
}

fn validate_semantics(definition: &NodeDefinition) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let channel_ids: HashSet<_> = definition
        .channels
        .iter()
        .map(|channel| channel.channel_id.as_str())
        .collect();

    if channel_ids.len() != definition.channels.len() {
        issues.push(ValidationIssue {
            path: "channels".to_owned(),
            message: "channel_id values must be unique within the node".to_owned(),
        });
    }

    if let Some(topology) = &definition.internal_topology {
        let mut edge_ids = HashSet::new();
        for (index, edge) in topology.edges.iter().enumerate() {
            let edge_path = format!("internal_topology.edges[{index}]");
            if !edge_ids.insert(edge.edge_id.as_str()) {
                issues.push(ValidationIssue {
                    path: format!("{edge_path}.edge_id"),
                    message: "edge_id values must be unique within the node".to_owned(),
                });
            }
            if !channel_ids.contains(edge.from.channel_id.as_str()) {
                issues.push(ValidationIssue {
                    path: format!("{edge_path}.from.channel_id"),
                    message: "source endpoint references an undeclared channel".to_owned(),
                });
            }
            if !channel_ids.contains(edge.to.channel_id.as_str()) {
                issues.push(ValidationIssue {
                    path: format!("{edge_path}.to.channel_id"),
                    message: "target endpoint references an undeclared channel".to_owned(),
                });
            }
            if edge.from.channel_id == edge.to.channel_id {
                issues.push(ValidationIssue {
                    path: edge_path.clone(),
                    message: "internal edges must connect distinct channels".to_owned(),
                });
            }
            if edge.from.port != crate::topology::PortDirection::Output {
                issues.push(ValidationIssue {
                    path: format!("{edge_path}.from.port"),
                    message: "internal edge source must be an output port".to_owned(),
                });
            }
            if edge.to.port != crate::topology::PortDirection::Input {
                issues.push(ValidationIssue {
                    path: format!("{edge_path}.to.port"),
                    message: "internal edge target must be an input port".to_owned(),
                });
            }

            match (&edge.mode, &edge.return_to) {
                (crate::flow::FlowMode::Callback, Some(return_to)) => {
                    if return_to.channel_id != edge.from.channel_id
                        || return_to.port != crate::topology::PortDirection::Input
                    {
                        issues.push(ValidationIssue {
                            path: format!("{edge_path}.return_to"),
                            message: "callback return_to must be the source channel input"
                                .to_owned(),
                        });
                    }
                }
                (crate::flow::FlowMode::Callback, None) => issues.push(ValidationIssue {
                    path: format!("{edge_path}.return_to"),
                    message: "callback edges require a return_to endpoint".to_owned(),
                }),
                (_, Some(_)) => issues.push(ValidationIssue {
                    path: format!("{edge_path}.return_to"),
                    message: "return_to is only permitted for callback edges".to_owned(),
                }),
                (_, None) => {}
            }
        }
    }

    validate_supplements(definition, &channel_ids, &mut issues);
    issues
}

fn validate_supplements(
    definition: &NodeDefinition,
    channel_ids: &HashSet<&str>,
    issues: &mut Vec<ValidationIssue>,
) {
    let Some(engineering) = &definition.system_engineering else {
        return;
    };

    let mut selected = HashSet::new();
    for (index, supplement) in engineering.supplements.iter().enumerate() {
        for channel_id in &supplement.channel_ids {
            if !channel_ids.contains(channel_id.as_str()) {
                issues.push(ValidationIssue {
                    path: format!("system_engineering.supplements[{index}].channel_ids"),
                    message: format!("supplement references undeclared channel {channel_id:?}"),
                });
            }
            if !selected.insert((&supplement.supplement_id, channel_id.as_str())) {
                issues.push(ValidationIssue {
                    path: format!("system_engineering.supplements[{index}]"),
                    message: format!(
                        "supplement {} is selected more than once for channel {channel_id:?}",
                        supplement.supplement_id.as_protocol_name()
                    ),
                });
            }
        }
    }
}

fn schema_compatibility_obligations(definition: &NodeDefinition) -> Vec<ConstructionObligation> {
    let channels: std::collections::HashMap<_, _> = definition
        .channels
        .iter()
        .map(|channel| (channel.channel_id.as_str(), channel))
        .collect();
    let Some(topology) = &definition.internal_topology else {
        return Vec::new();
    };

    topology
        .edges
        .iter()
        .filter_map(|edge| {
            let source = channels.get(edge.from.channel_id.as_str())?;
            let target = channels.get(edge.to.channel_id.as_str())?;
            let source_schema = &source.ipp_object.output.template.schema;
            let target_schema = &target.ipp_object.input.template.schema;
            let (status, evidence_refs, undischarged_assumption, activation_restriction) =
                if source_schema == target_schema {
                    (
                        ObligationStatus::Satisfied,
                        vec![
                            format!("channel:{}:output.template.schema", source.channel_id),
                            format!("channel:{}:input.template.schema", target.channel_id),
                        ],
                        None,
                        None,
                    )
                } else {
                    (
                        ObligationStatus::Conditional,
                        Vec::new(),
                        Some("A validated adapter or schema-compatibility proof is not bound.".to_owned()),
                        Some("Do not activate this topology until destination compatibility is evidenced.".to_owned()),
                    )
                };
            Some(ConstructionObligation {
                obligation_id: format!("ipp.internal_edge.{}.schema_compatibility", edge.edge_id),
                source_ref: "IPP v0.3.0 R8".to_owned(),
                applies_to: vec![
                    format!("channel:{}", source.channel_id),
                    format!("channel:{}", target.channel_id),
                ],
                owner: "constructor".to_owned(),
                requirement: "The source output must be accepted by the target input.".to_owned(),
                verification_method: "Compare port schemas or bind and test an explicit converter.".to_owned(),
                acceptance_criterion: "The exact destination payload validates before dispatch.".to_owned(),
                status,
                evidence_refs,
                mandatory: true,
                undischarged_assumption,
                activation_restriction,
            })
        })
        .collect()
}

pub fn supported_supplement(id: &SupplementId) -> &'static str {
    id.as_protocol_name()
}

pub fn validate_payload(schema: &Value, payload: &Value) -> Result<(), ValidationIssue> {
    let validator = jsonschema::validator_for(schema).map_err(|error| ValidationIssue {
        path: "$schema".to_owned(),
        message: format!("payload schema cannot be compiled: {error}"),
    })?;

    validator
        .iter_errors(payload)
        .next()
        .map_or(Ok(()), |error| {
            Err(ValidationIssue {
                path: error.instance_path().to_string(),
                message: error.to_string(),
            })
        })
}

fn validate_embedded_schemas(definition: &NodeDefinition) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    for channel in &definition.channels {
        for (direction, port) in [
            ("input", &channel.ipp_object.input),
            ("output", &channel.ipp_object.output),
        ] {
            if let Err(error) = jsonschema::validator_for(&port.template.schema) {
                issues.push(ValidationIssue {
                    path: format!(
                        "channels[{}].ipp_object.{direction}.template.schema",
                        channel.channel_id
                    ),
                    message: format!("payload schema cannot be compiled: {error}"),
                });
            }
        }

        if let Some(schema) = channel
            .ipp_executor
            .integrity
            .payload_validation_schema
            .as_ref()
            && !schema.is_null()
            && let Err(error) = jsonschema::validator_for(schema)
        {
            issues.push(ValidationIssue {
                path: format!(
                    "channels[{}].ipp_executor.integrity.payload_validation_schema",
                    channel.channel_id
                ),
                message: format!("payload validation schema cannot be compiled: {error}"),
            });
        }
    }
    issues
}
