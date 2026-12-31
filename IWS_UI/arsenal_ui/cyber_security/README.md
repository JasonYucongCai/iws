# cyber_security — native UI module

| Field | Value |
|---|---|
| Module id | `cyber_security` |
| Replaces | `IWS_Aresenal/cyber_security/_representations/ui/system_ui.py`, `agent_ui/attack_ui.py`, `kali_ui/kali_ui.py`, `kali_ui/agent_panel.py` launched by `system_start.py --ui system|attack|kali` (ARS §5) |
| PLAN | P6.9 |
| Backend patterns | **C** `ui_core` DLL (`uc_*`) · **D** bridge (G-5) for attack/kali agents and the project store |
| Status | ⬜ not started |

Defensive/authorised testing tooling: keep every scope/authorisation notice of the source UI.

## Views to reproduce

1. **System window** "Cyber Security System": Overview, Pentest workspace, Technical panel (view model `ui/viewmodel.py`).
2. **Attack agent**: tabs Exploration graph, Asset graph, Agents, Events, Report; run/stop engine.
3. **Kali**: tabs Kali tools, OWASP resources, Agent modes.
4. **Kali agent**: dry-run plan and live LLM run.
Standalone app flag `--ui system|attack|kali` maps to the initial window.

## Widgets

| Widget | Where |
|---|---|
| `AgentStatusBar` (token/status line), `EventLogView` (bounded Markdown event log), `ToolCatalogTable` | local |
| `GraphCanvas` (layered layout; positions from `uc_layout` when available), `MarkdownView`, `LogConsole` | shared |

## Backend

- **C — `ui_core`** (`ui_core.dll`, override with `CYBER_ARSENAL_UI_CORE`): `uc_abi_version`, `uc_version`,
  `uc_last_error`, `uc_free`, `uc_markdown_document`, `uc_event_header`, `uc_event_markdown`, `uc_human_tokens`,
  `uc_agent_status`, `uc_layout`. Check `uc_abi_version` on load. `uc_markdown_to_html` is **not** used (no HTML
  rendering); Markdown goes to `MarkdownView`. Without the DLL, fall back to in-house layout/markdown (no Python).
- **D — bridge (G-5)**: `attack.run {project, goal}` with `progress`/`partial` events, `attack.stop`,
  `kali.run_mode {mode, dry_run}`, `projects.list/open/create`, `tools.catalog`.

## Tests to port

`_subsystem/system_test/test_ui_views.py` (attack panel, kali panel, kali agent panel, system window).
