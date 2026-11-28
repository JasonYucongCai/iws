use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowMode {
    Blocking,
    NonBlocking,
    Callback,
    RequestScoped,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingMode {
    Unicast,
    Multicast,
    Broadcast,
    Anycast,
    Reduce,
}
