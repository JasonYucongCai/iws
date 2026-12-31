# financial_futures_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `financial_futures_arsenal` |
| Replaces | PySide6 portal "Meridian Research Terminal" (`_representations/desktop_ui`) **and** the React/Vite workbench embedded in it through QWebEngine (`_representations/src/*.tsx`) (ARS §7) |
| PLAN | P6.13 (XL — split by screen group: a) stock database, b) market/trading + quote tape, c) option calculators, d) research/notebook, e) target views, f) toolbox/workspaces) |
| Backend patterns | **B** FastAPI on `127.0.0.1:8765` (`/api/notebook/*`, `/api/terminal/*`, `/api/targets/*`, …) · read-only SQLite `SI_financial/Stock_info/hk_stocks.sqlite3` (TECH §7.9) |
| Status | ⬜ not started |

Research tool: no order execution unless the existing API offers it; keep the source UI's risk notices verbatim.

## Views to reproduce

- **Stock database**: tabs Overview, Category, Financials, Prices, Benchmarks, Files, System; stock table; price
  chart; API health polling.
- **Web screens**: MarketStudio, HKStocks, Futures, QuoteTape, Services (portfolio, Excel); option calculators
  Butterfly, IronCondor, RatioSpread, Straddle, Vertical (+ scenario variants) with expiry payoff charts;
  ResearchNotebook, NewsResearch; TargetAgent, TargetGraph, TargetResearch, TargetFinancials, TargetDocuments,
  TargetSetup, TargetTrading; Toolbox; Workspaces.
- Inventory every screen's controls from the `.tsx` sources and the Playwright spec before each sub-task.

## Widgets

| Widget | Where |
|---|---|
| `StockTable`, `PayoffChart`, `OptionCalculatorPanel`, `QuoteTape` | local |
| `Plot2D` (lines/bars/area), `GraphCanvas` (layered, replaces @xyflow + dagre), `MarkdownView`, `KeyValueTable` | shared |

## Tests to port

`_representations/tests/browser/financial-workflows.spec.ts` (scenarios → headless UI tests with `MockHttpServer`
fixtures), `_subsystem/test_system_start.py` (start-up), option payoff maths unit tests.

## Open items

Port 8765 is shared with other arsenals — identity check before use (TECH §8.5).
