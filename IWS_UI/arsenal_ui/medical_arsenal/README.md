# medical_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `medical_arsenal` |
| Replaces | `IWS_Aresenal/medical_arsenal/_representations/ui/run_ui.py` (`app.py`, `widgets.py`, `agent_panel.py`) (ARS §6) |
| PLAN | P6.10 |
| Backend patterns | **B** loopback HTTP: core `127.0.0.1:8765`, agent `127.0.0.1:8770` · optional **C** `medical_arsenal_async` |
| Status | ⬜ not started |

Research/decision-support tool: keep all disclaimers and the evidence contract text of the source UI verbatim.

## Views to reproduce

Main window "Medical Arsenal": Sidebar, TopBar, tabs **Analysis workspace, Results, MedGemma agent, Agent handoff,
Evidence contract**; panels SummaryCard, ModelPanel, KeyFindingsPanel, FindingsTable (probability bars),
evidence **graph of cards** (fixed logical 1000×858, click to select, validation rules of `graph_validation.py`),
GraphPanel, HandoffPanel, DetailsPanel; agent chat with image upload (base64).

## Widgets

| Widget | Where |
|---|---|
| `EvidenceGraphCanvas`, `ProbabilityBar`, `FindingsTable`, `ImageDropPanel` | local |
| `MetricCard` (SummaryCard), `MarkdownView`, `ImageView`, `Banner` | shared |

## Backend

- Core: `/api/health`, `/api/models`, `/api/load-model`, `/api/analyze`; agent: `/api/agent/health`,
  `/api/agent/status`, … (enumerate fully from `backend.py` before coding).
- Use `iws::net::HttpClient` on `JobQueue` (pattern B). The `ma_async_*` DLL is optional; the Qt UI needed it only
  to avoid the GIL.
- Service start: `_subsystem/system_start/launch.py --no-ui` (or `medical-arsenal-core.exe --serve`,
  `medical-arsenal-agent.exe --serve`) via `ProcessRunner`; port 8765 conflicts with other arsenals →
  health-check identity before use (TECH §8.5).

## Tests to port

`ui/tests/smoke_ui.py`, `test_graph_validation.py` (port validation rules to C++ tests), HTTP tests with
`MockHttpServer`.
