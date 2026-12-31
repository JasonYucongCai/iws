# knowledge_graph — native UI module

| Field | Value |
|---|---|
| Module id | `knowledge_graph` (capability `arsenal_knowledge_graph`, INV §2.3) |
| Replaces | Rust-served web UI `_representations/index.html`, `app.js`, `style.css` (`cargo run --release -- serve --database <corpus.sqlite>`, port 8765) **and** the shell's iframe relay to it (ARS §9, INV §2.3) |
| PLAN | P6.3 |
| Backend patterns | **A** IWS capability (`overview`, `search:<q>`, `graph:<json>`, `read:<id>` — the former iframe messages become direct calls) · **B** optional direct Rust service |
| Status | ⬜ not started |

## Views to reproduce

- Force-layout graph with drag, pan, zoom, fit, hover.
- Filters: Global/Local scope, depth 1–3, direction, map kind.
- SI record inspector (Markdown body, metadata).
- Export `.svg` and `.mmd` (write files via `SDL_ShowSaveFileDialog`; SVG written by an in-house serializer).

The web sources were not readable in the survey — inventory `app.js` before coding.

## Widgets

| Widget | Where |
|---|---|
| `SiRecordInspector`, `GraphFilterBar` | local |
| `GraphCanvas`, `MarkdownView`, `KeyValueTable` | shared |

## Tests to port

INV §5 #6 and #7 (Knowledge Graph opens with its title; search sends `"search:growth"`), now as direct capability
calls instead of iframe messages; graph filter unit tests.
