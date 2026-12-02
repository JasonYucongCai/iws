use std::num::NonZeroU64;
use std::sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}};

use serde::{Deserialize, Deserializer, Serialize}; // iws-ipp validate decoded flow identifiers 2026-12-02-04-57

const MAX_EVENTS: usize = 32;
const MAX_LABEL_CHARS: usize = 64;
const MAX_INCIDENCE_NUMBER: u64 = 9_007_199_254_740_991; // iws-ipp cap wire identifiers at the safe JSON integer limit 2026-12-02-04-57

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct IncidenceId(NonZeroU64);

impl<'de> Deserialize<'de> for IncidenceId { // iws-ipp validate positive safe JSON incidence integers 2026-12-02-04-57
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error> // iws-ipp decode incidence metadata as an integer 2026-12-02-04-57
    where // iws-ipp constrain wire decoding to Serde's deserializer contract 2026-12-02-04-57
        D: Deserializer<'de>, // iws-ipp constrain wire decoding to Serde's deserializer contract 2026-12-02-04-57
    { // iws-ipp begin validated incidence decoding 2026-12-02-04-57
        let number = u64::deserialize(deserializer)?; // iws-ipp reject non-integer and negative wire values 2026-12-02-04-57
        let number = NonZeroU64::new(number) // iws-ipp reject zero and preserve the validated integer 2026-12-02-04-57
            .filter(|number| number.get() <= MAX_INCIDENCE_NUMBER) // iws-ipp reject values outside the safe JSON range 2026-12-02-04-57
            .ok_or_else(|| <D::Error as serde::de::Error>::custom("IPP_incidence must be a positive safe JSON integer"))?; // iws-ipp report invalid wire incidence values 2026-12-02-04-57
        Ok(Self(number)) // iws-ipp return only a validated wire identifier 2026-12-02-04-57
    } // iws-ipp finish validated incidence decoding 2026-12-02-04-57
} // iws-ipp finish validated incidence deserialization 2026-12-02-04-57

impl IncidenceId { // iws-incidence audit identity 2026-12-01-22-16
    pub fn number(self) -> u64 { self.0.get() } // iws-incidence audit identity 2026-12-01-22-16
} // iws-incidence audit identity 2026-12-01-22-16

#[derive(Clone, Debug)]
pub struct Incidence {
    id: IncidenceId,
    trace: Arc<Mutex<Trace>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    #[serde(rename = "IPP_incidence")]
    pub id: IncidenceId,
    pub events: Vec<Event>,
    pub truncated: bool,
    pub graph: Option<Arc<InstalledGraph>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct InstalledGraph {
    pub node: String,
    pub channels: Vec<String>,
    pub routes: Vec<InstalledRoute>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct InstalledRoute {
    pub from: String,
    pub to: String,
    pub edge: String,
    pub mode: &'static str,
}

impl InstalledGraph {
    pub fn bounded(node: &str, channels: &[&str], routes: &[(&str, &str, &str, &'static str)]) -> Self {
        Self {
            node: bounded(node),
            channels: channels.iter().take(MAX_EVENTS).map(|name| bounded(name)).collect(),
            routes: routes.iter().take(MAX_EVENTS).map(|(from, to, edge, mode)| InstalledRoute {
                from: bounded(from), to: bounded(to), edge: bounded(edge), mode,
            }).collect(),
            truncated: channels.len() > MAX_EVENTS || routes.len() > MAX_EVENTS,
        }
    }
}

fn bounded(value: &str) -> String {
    value.chars().take(MAX_LABEL_CHARS).collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub node: String,
    pub channel: String,
    pub stage: Stage,
    pub from_channel: Option<String>,
    pub edge: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Received,
    Authorized,
    PolicyDenied,
    Dispatched,
    Completed,
    Failed,
}

#[derive(Debug, Default)]
struct Trace {
    events: Vec<Event>,
    truncated: bool,
}

impl Incidence {
    pub fn from_reserved_number(number: u64) -> Option<Self> { // iws-incidence durable allocation 2026-12-01-22-14
        if number > MAX_INCIDENCE_NUMBER { return None; } // iws-ipp align reserved IDs with the wire integer bound 2026-12-02-04-57
        Some(Self { id: IncidenceId(NonZeroU64::new(number)?), trace: Arc::default() }) // iws-incidence durable allocation 2026-12-01-22-14
    } // iws-incidence durable allocation 2026-12-01-22-14

    pub fn allocate() -> Option<Self> {
        const MAX_JSON_INTEGER: u64 = MAX_INCIDENCE_NUMBER; // iws-ipp share the bound used by wire decoding and reserved IDs 2026-12-02-04-57
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut next = NEXT.load(Ordering::Relaxed);
        while next <= MAX_JSON_INTEGER {
            match NEXT.compare_exchange_weak(next, next + 1, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(value) => return Some(Self {
                    id: IncidenceId(NonZeroU64::new(value)?),
                    trace: Arc::default(),
                }),
                Err(current) => next = current,
            }
        }
        None
    }

    pub fn id(&self) -> IncidenceId { self.id }

    pub fn record(&self, node: &str, channel: &str, stage: Stage, from: Option<&str>, edge: Option<&str>) {
        let mut trace = self.trace.lock().unwrap_or_else(|error| error.into_inner());
        if trace.events.len() >= MAX_EVENTS {
            trace.truncated = true;
            return;
        }
        trace.events.push(Event { node: bounded(node), channel: bounded(channel), stage, from_channel: from.map(bounded), edge: edge.map(bounded) });
    }

    pub fn snapshot(&self) -> Snapshot {
        let trace = self.trace.lock().unwrap_or_else(|error| error.into_inner());
        Snapshot { id: self.id, events: trace.events.clone(), truncated: trace.truncated, graph: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_is_shared_by_continuations_but_bounded_and_isolated() {
        let trace = Incidence::allocate().unwrap();
        let other = Incidence::allocate().unwrap();
        let child = trace.clone();
        for _ in 0..=MAX_EVENTS { child.record("node", "target", Stage::Received, Some("source"), Some("edge")); }
        assert_ne!(trace.id(), other.id());
        assert_eq!(trace.snapshot().events.len(), MAX_EVENTS);
        assert!(trace.snapshot().truncated);
        assert!(other.snapshot().events.is_empty());
    }
}