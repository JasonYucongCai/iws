# ZDR_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `zdr_arsenal` (folder keeps the arsenal's case: `ZDR_arsenal`) |
| Replaces | static status page `_representations/index.html` ("ZDR Arsenal \| Research status", 37 LOC) (ARS §13) |
| PLAN | P6.14 |
| Backend patterns | **E** — read the status content from a file in the arsenal (Markdown/JSON); no service |
| Status | ⬜ not started |

## Views to reproduce

One status page: title, research-status text and items as in `index.html`. Prefer moving the text into a
Markdown/JSON file in the arsenal (approval-gated) and render it with `MarkdownView`; until then embed the strings
verbatim in the module.

## Widgets

Shared only: `MarkdownView`, `Card`, `Heading`. No local widgets.

## Tests

Headless test: page renders the title and status items.
