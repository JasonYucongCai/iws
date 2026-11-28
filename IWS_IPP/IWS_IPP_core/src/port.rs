use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Port {
    pub logical_type: String,
    pub description: String,
    pub core_flow: CoreFlow,
    pub accommodation: Accommodation,
    pub template: Template,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CoreFlow {
    pub payload: Map<String, Value>,
    pub metadata: Map<String, Value>,
    pub control_status: Map<String, Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Accommodation {
    pub routing: Map<String, Value>,
    pub policies_qos: Map<String, Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub schema: Value,
}
