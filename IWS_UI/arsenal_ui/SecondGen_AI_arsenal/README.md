# SecondGen_AI_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `secondgen_ai_arsenal` (`iws_arsenal_secondgen_ai_arsenal`, standalone `iws_arsenal_secondgen_ai_arsenal_app`) |
| Replaces | no current UI (ARS §14) — archived website HTML under `_data/`, local Python experiments under `_tools/`/`_methodologies/` |
| PLAN | — (no UI today; ARS §14) |
| Backend patterns | — (local scripts under `_tools/` and `_methodologies/`) |
| Status | ⬜ scaffold — generic module only |

## Scope today

No current UI; `_data/` keeps an archived website HTML. `_source/` holds upstream tooling (llama.cpp, nnsight, SAELens, TransformerLens); `_methodologies/` and `_tools/` hold the arsenal's own Python.

The module registered here is a `GenericArsenalModule` placeholder: it shows the arsenal descriptor and
the backend note in the shell's Arsenal view, so the arsenal has its own slot in
`IWS_UI/arsenal_ui/`. It never fails when a backend is missing.

## Views to reproduce

No backend yet: local Python scripts under `_tools/` and `_methodologies/`; `_data/` keeps an archived website. No current UI (ARS §14).

## Widgets

Use official ImGui widgets first, then the shared IWS widgets (`ui_core/include/iws_ui/widgets`,
TECH §10.4). Arsenal-local widgets go in `src/widgets/` only when one arsenal needs them.

## Tests to port

None yet (no UI today). When views are added, add headless tests under `tests/` and wire `TESTS`
in `CMakeLists.txt`.
