# multi_agent_constract — native UI module

| Field | Value |
|---|---|
| Module id | `multi_agent_constract` (folder name kept as in `IWS_Aresenal`; title "Multi-Agent Construct") |
| Replaces | `_representations/index.html` + `app.js` ("IWS \| Multi-Agent Construct"), served by `cargo run -- serve` at `127.0.0.1:8844` (ARS §11) |
| PLAN | P6.5 |
| Backend patterns | **A** IWS capability · **B** Rust service on 8844 |
| Status | ⬜ not started |

## Views to reproduce

Agent roster, workflow graph editor (add/connect/delete nodes and edges, select, properties), run/inspect.
Inventory `index.html` (513 LOC) and `app.js` for every control before coding.

## Widgets

| Widget | Where |
|---|---|
| `AgentRosterPanel` | local |
| `GraphCanvas` **edit mode** (replaces the imnodes suggestion; no new dependency) | shared |

## Tests to port

Rust service tests that cover the UI API; headless tests for graph editing actions.
