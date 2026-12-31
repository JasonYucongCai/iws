# humanoit_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `humanoit_arsenal` (`iws_arsenal_humanoit_arsenal`, standalone `iws_arsenal_humanoit_arsenal_app`) |
| Replaces | no arsenal UI yet — upstream Humanoit web editor under `_source/humanoit/` |
| PLAN | — (no UI today; ARS §14) |
| Backend patterns | — (no backend yet) |
| Status | ⬜ scaffold — generic module only |

## Scope today

No arsenal UI yet; the template's `_representations/ui` and `ui_core` are in place. `_source/humanoit/` is the upstream MIT "Humanoit" 3D character editor (Node.js 22.12+, Vite, Three.js).

The module registered here is a `GenericArsenalModule` placeholder: it shows the arsenal descriptor and
the backend note in the shell's Arsenal view, so the arsenal has its own slot in
`IWS_UI/arsenal_ui/`. It never fails when a backend is missing.

## Views to reproduce

No backend yet: `_source/humanoit/` is an upstream Node.js/Vite editor. No arsenal UI yet (not in ARS).

## Widgets

Use official ImGui widgets first, then the shared IWS widgets (`ui_core/include/iws_ui/widgets`,
TECH §10.4). Arsenal-local widgets go in `src/widgets/` only when one arsenal needs them.

## Tests to port

None yet (no UI today). When views are added, add headless tests under `tests/` and wire `TESTS`
in `CMakeLists.txt`.
