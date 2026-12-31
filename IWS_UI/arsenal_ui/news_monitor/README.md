# news_monitor — native UI module

| Field | Value |
|---|---|
| Module id | `news_monitor` |
| Replaces | Rust server-rendered dashboard (`cargo run -- serve`, `IWS_NEWS_BIND`, default `127.0.0.1:8765`), itself a port of a Tk dashboard (ARS §10) |
| PLAN | P6.2 |
| Backend patterns | **A** IWS capability (dashboard/status/sources/fetch, INV §2.3) · **B** Rust service: `/api/v1/articles/{id}/body`, `/api/v1/articles/deep-dive`, `/api/v1/export/csv`, chart data |
| Status | ⬜ not started |

## Views to reproduce

Article table (sortable, filter), article body view, deep-dive, CSV export (save dialog), worker/fetch status,
charts **sentiment, topics, hourly, keywords** drawn natively with `Plot2D`. The service currently returns SVG
charts; native charts need JSON chart-data endpoints. Until they exist (arsenal change, approval-gated), show the
underlying numbers as tables — there is no SVG rasterizer (TECH §3.3).

## Widgets

| Widget | Where |
|---|---|
| `ArticleTable`, `ArticleBodyView`, `WorkerStatusPanel` | local |
| `Plot2D` (bars/lines), `MarkdownView`, `SearchField` | shared |

## Tests to port

INV §5 #6 (News Monitor calls `"dashboard"` on open) and #7 ("Fetch once" sends `"fetch"`); renderer crate
`cargo test` cases that describe dashboard content; HTTP fixtures with `MockHttpServer`.

## Open items

Chart JSON endpoints (currently SVG only) — arsenal change, approval-gated.
