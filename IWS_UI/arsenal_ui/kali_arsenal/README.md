# kali_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `kali_arsenal` (`iws_arsenal_kali_arsenal`, standalone `iws_arsenal_kali_arsenal_app`) |
| Replaces | no UI here — the Kali UI lives in `cyber_security` (ARS §14); this folder holds .tex/.txt notes |
| PLAN | — (no UI today; ARS §14) |
| Backend patterns | — (no backend) |
| Status | ⬜ scaffold — generic module only |

## Scope today

No UI of its own: the Kali UI lives in `cyber_security` (`_representations/kali_ui`). This folder holds notes (`ARTEX integration consideration.tex`, `.txt`) only.

The module registered here is a `GenericArsenalModule` placeholder: it shows the arsenal descriptor and
the backend note in the shell's Arsenal view, so the arsenal has its own slot in
`IWS_UI/arsenal_ui/`. It never fails when a backend is missing.

## Views to reproduce

The Kali UI lives in `IWS_UI/arsenal_ui/cyber_security`; this arsenal holds notes only (ARS §14). The module is a placeholder entry.

## Widgets

Use official ImGui widgets first, then the shared IWS widgets (`ui_core/include/iws_ui/widgets`,
TECH §10.4). Arsenal-local widgets go in `src/widgets/` only when one arsenal needs them.

## Tests to port

None yet (no UI today). When views are added, add headless tests under `tests/` and wire `TESTS`
in `CMakeLists.txt`.
