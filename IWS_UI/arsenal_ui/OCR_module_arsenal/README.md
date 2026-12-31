# OCR_module_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `ocr_module_arsenal` (folder keeps the arsenal's case: `OCR_module_arsenal`) |
| Replaces | the OCR capability workbench of the React shell (INV §2.3–§2.4, INV §5 #15 OCR attach + result) and any web UI under `OCR_module_representations` (whitelisted by vite; **not inspected** in the survey) |
| PLAN | P6.1 (first module: proves the arsenal host end to end) |
| Backend patterns | **A** IWS capability API (`run_capability`) |
| Status | ⬜ not started |

## First step (inventory)

The arsenal folder could not be read during the survey. Before coding, list its entry points, any
`OCR_module_representations` UI, inputs/outputs of the capability, and update this README and ARS.

## Views to reproduce (minimum, from INV)

- Input: choose image/PDF (file dialog + drag-and-drop), options as the capability defines.
- Run → recognised text (Markdown/plain), copy, **Attach to chat** (`ctx.attach_to_chat`), **Ask agent**.
- Preview of the source image (`ImageView`).

## Widgets

Shared only: `ImageView`, `MarkdownView`, `Button`, `Banner`, `ProcessPanel` (if a local CLI is used).

## Tests to port

INV §5 #15 (OCR attach + result); capability request/response with `MockHttpServer`.
