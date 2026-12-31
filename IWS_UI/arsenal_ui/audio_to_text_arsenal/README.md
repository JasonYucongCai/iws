# audio_to_text_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `audio_to_text_arsenal` (`iws_arsenal_audio_to_text_arsenal`, standalone `iws_arsenal_audio_to_text_arsenal_app`) |
| Replaces | no UI today (ARS §14) — only the Whisper checkpoint index under `_source/20261005 model weights/` exists |
| PLAN | — (no UI today; ARS §14) |
| Backend patterns | — (no backend yet) |
| Status | ⬜ scaffold — generic module only |

## Scope today

No code and no UI yet: `_source/20261005 model weights/` only stores the Whisper checkpoint index and the downloaded weights (see its `README_whisper_model_download.md`).

The module registered here is a `GenericArsenalModule` placeholder: it shows the arsenal descriptor and
the backend note in the shell's Arsenal view, so the arsenal has its own slot in
`IWS_UI/arsenal_ui/`. It never fails when a backend is missing.

## Views to reproduce

No backend yet: the arsenal only stores Whisper checkpoints under `_source/`. No UI today (ARS §14); the module is the placeholder for the future transcription view.

## Widgets

Use official ImGui widgets first, then the shared IWS widgets (`ui_core/include/iws_ui/widgets`,
TECH §10.4). Arsenal-local widgets go in `src/widgets/` only when one arsenal needs them.

## Tests to port

None yet (no UI today). When views are added, add headless tests under `tests/` and wire `TESTS`
in `CMakeLists.txt`.
