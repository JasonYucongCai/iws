# recursive_improvement — native UI module

| Field | Value |
|---|---|
| Module id | `recursive_improvement` |
| Replaces | `_representations/index.html` + `app.js` ("IWS \| Recursive Agent Workbench"), served by `cargo run --offline -- serve` at `127.0.0.1:8765` (ARS §12) |
| PLAN | P6.4 |
| Backend patterns | **A** IWS capability · **B** Rust service |
| Status | ⬜ not started |

## Views to reproduce

Run timeline (iterations, status, scores), per-iteration diff view, start/stop run. Inventory `index.html`
(403 LOC) and `app.js` before coding.

## Widgets

| Widget | Where |
|---|---|
| `RunTimeline`, `DiffView` (unified/side-by-side text diff, in-house LCS) | local |
| `LogConsole`, `CodeView`, `MarkdownView` | shared |

## Tests to port

Rust service tests; diff algorithm unit tests; headless timeline selection tests.

## Open items

Port 8765 is shared with other arsenals — identity check before use (TECH §8.5).
