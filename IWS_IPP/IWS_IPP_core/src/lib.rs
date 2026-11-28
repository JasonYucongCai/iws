#![forbid(unsafe_code)]

pub mod canonical;
pub mod definition;
pub mod flow;
pub mod obligation;
pub mod port;
pub mod topology;
pub mod validation;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::flow::FlowMode;
    use crate::port::{Accommodation, CoreFlow, Port, Template};
    use crate::topology::{Endpoint, InternalEdge, PortDirection};

    #[test]
    fn port_uses_the_canonical_three_factor_wire_shape() {
        let port = Port {
            logical_type: "text".to_owned(),
            description: "UTF-8 text".to_owned(),
            core_flow: CoreFlow {
                payload: serde_json::Map::new(),
                metadata: serde_json::Map::new(),
                control_status: serde_json::Map::new(),
            },
            accommodation: Accommodation {
                routing: serde_json::Map::new(),
                policies_qos: serde_json::Map::new(),
            },
            template: Template {
                schema: json!({ "type": "string" }),
            },
        };

        let value = serde_json::to_value(port).expect("port serializes");
        assert!(value.get("core_flow").is_some());
        assert!(value.get("accommodation").is_some());
        assert_eq!(value["template"]["schema"]["type"], "string");
        assert!(value.get("schema").is_none());
    }

    #[test]
    fn flow_modes_and_edge_endpoints_keep_specification_names() {
        assert_eq!(
            serde_json::to_string(&FlowMode::RequestScoped).expect("mode serializes"),
            "\"request_scoped\""
        );

        let edge = InternalEdge {
            edge_id: "worker-call".to_owned(),
            from: Endpoint {
                channel_id: "planner".to_owned(),
                port: PortDirection::Output,
            },
            to: Endpoint {
                channel_id: "worker".to_owned(),
                port: PortDirection::Input,
            },
            mode: FlowMode::RequestScoped,
            timeout_ms: Some(30_000),
            return_to: None,
        };

        let value = serde_json::to_value(edge).expect("edge serializes");
        assert_eq!(value["edge_id"], "worker-call");
        assert_eq!(value["from"]["port"], "output");
        assert_eq!(value["to"]["port"], "input");
        assert_eq!(value["mode"], "request_scoped");
    }
}
