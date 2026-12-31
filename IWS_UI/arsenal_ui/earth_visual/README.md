# earth_visual — native UI module

| Field | Value |
|---|---|
| Module id | `earth_visual` (`iws_arsenal_earth_visual`, standalone `iws_arsenal_earth_visual_app`) |
| Replaces | no UI today (ARS §14) — upstream Vite/JavaScript project under `_source/` |
| PLAN | — (no UI today; ARS §14) |
| Backend patterns | — (no backend yet) |
| Status | ⬜ scaffold — generic module only |

## Scope today

No UI. `_source/` holds the upstream Vite/JavaScript project (`gods-eye-view`); `_tools/` is empty and `_representations/` could not be read in the survey (ARS §14).

The module registered here is a `GenericArsenalModule` placeholder: it shows the arsenal descriptor and
the backend note in the shell's Arsenal view, so the arsenal has its own slot in
`IWS_UI/arsenal_ui/`. It never fails when a backend is missing.

## Views to reproduce

No backend yet: the upstream Vite/JavaScript visualisation is under `_source/`. No UI today (ARS §14).

## Widgets

Use official ImGui widgets first, then the shared IWS widgets (`ui_core/include/iws_ui/widgets`,
TECH §10.4). Arsenal-local widgets go in `src/widgets/` only when one arsenal needs them.

## Tests to port

None yet (no UI today). When views are added, add headless tests under `tests/` and wire `TESTS`
in `CMakeLists.txt`.
