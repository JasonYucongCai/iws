# IWS_Agent_Advanced_Tools — native UI module

| Field | Value |
|---|---|
| Module id | `iws_agent_advanced_tools` (`iws_arsenal_iws_agent_advanced_tools`, standalone `iws_arsenal_iws_agent_advanced_tools_app`) |
| Replaces | no UI today (ARS §14) — Rust agent tool crate, no UI |
| PLAN | — (no UI today; ARS §14) |
| Backend patterns | — (library crate, no service) |
| Status | ⬜ scaffold — generic module only |

## Scope today

No UI. Rust workspace crate `iws-agent-advanced-tools` 0.1.0 (MIT) with the four family tool catalogs; composed into the System by `IWS_System_core`.

The module registered here is a `GenericArsenalModule` placeholder: it shows the arsenal descriptor and
the backend note in the shell's Arsenal view, so the arsenal has its own slot in
`IWS_UI/arsenal_ui/`. It never fails when a backend is missing.

## Views to reproduce

Not an end-user UI: Rust crate `iws-agent-advanced-tools` composed into the System. The module is a placeholder entry so every arsenal folder has a module slot.

## Widgets

Use official ImGui widgets first, then the shared IWS widgets (`ui_core/include/iws_ui/widgets`,
TECH §10.4). Arsenal-local widgets go in `src/widgets/` only when one arsenal needs them.

## Tests to port

None yet (no UI today). When views are added, add headless tests under `tests/` and wire `TESTS`
in `CMakeLists.txt`.
