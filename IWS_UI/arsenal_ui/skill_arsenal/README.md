# skill_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `skill_arsenal` (`iws_arsenal_skill_arsenal`, standalone `iws_arsenal_skill_arsenal_app`) |
| Replaces | no UI today (ARS §14) — skill documents exposed through the `arsenal_skill` capability |
| PLAN | — (no UI today; ARS §14) |
| Backend patterns | — (documentation data) |
| Status | ⬜ scaffold — generic module only |

## Scope today

No UI today; documents only (`skill_arsenal.md`, `_methodologies/README.md`, `_tools/README.md`), exposed through the `arsenal_skill` capability (INV §2.3).

The module registered here is a `GenericArsenalModule` placeholder: it shows the arsenal descriptor and
the backend note in the shell's Arsenal view, so the arsenal has its own slot in
`IWS_UI/arsenal_ui/`. It never fails when a backend is missing.

## Views to reproduce

Capability `arsenal_skill` (INV §2.3) serves the documents; no UI today (ARS §14). The module is the placeholder entry.

## Widgets

Use official ImGui widgets first, then the shared IWS widgets (`ui_core/include/iws_ui/widgets`,
TECH §10.4). Arsenal-local widgets go in `src/widgets/` only when one arsenal needs them.

## Tests to port

None yet (no UI today). When views are added, add headless tests under `tests/` and wire `TESTS`
in `CMakeLists.txt`.
