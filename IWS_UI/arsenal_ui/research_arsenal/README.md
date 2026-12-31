# research_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `research_arsenal` |
| Replaces | Research Workspace `_representations/_ui/research_ui.py`, `arxiv_ui/app.py`, `knowledge_graph_ui/app.py` (Control Center), `agent_status_ui`, `markdown_ui` (ARS §8) |
| PLAN | P6.11 (XL — split: a) Research Workspace, b) arXiv recommender, c) Knowledge Graph Control Center, d) Markdown fence renderers) |
| Backend patterns | **D** bridge (G-6): `ResearchEngine`, arXiv recommender/online API/corpus build, `KnowledgeGraphService` · **E** project files · read-only SQLite `research_log.db` (TECH §7.9) |
| Status | ⬜ not started |

## Views to reproduce

1. **Research Workspace**: exploration graph and asset graph, steering and goal inputs, agent runs list (from
   `_data/<project>/research_log.db`), report (`report.md`), sources; run/stop engine with live updates.
2. **arXiv recommender**: tabs Recommend (TF-IDF), Online API (export.arxiv.org), Corpus (JSONL build) with progress
   and cancel.
3. **Graph Knowledge Network — Control Center**: summary cards, legend, process trace, node drawer, graph canvas
   (FR "SVG mode" with drag/pan/zoom/edge labels; "Interactive mode" live physics with hover tooltips and
   click-to-open drawer; dark `#0b1016`). `window.py` was not readable in the survey — inventory it first.
4. Agent status panel and node-count badge.

## Widgets

| Widget | Where |
|---|---|
| `NodeDrawer`, `ProcessTraceView` | local |
| `LatexMathRenderer` (box-layout typesetter: fraction, sqrt, scripts, limits — port of `math_render.py`), `MermaidDotRenderer` (port of `graph_render.py`) | local, plugged in through `MarkdownView::set_fence_renderer` |
| `GraphCanvas` (FR, live force, layered), `MarkdownView`, `LogConsole`, `MetricCard` | shared |

## Bridge (G-6) methods

`project.list/open`, `engine.start {goal, steering}`, `engine.steer`, `engine.stop` (events: `graph_delta`,
`log`, `run`), `arxiv.recommend`, `arxiv.search_online`, `arxiv.build_corpus` (progress), `kg.overview`,
`kg.search`, `kg.node`, `kg.stream` (process trace).

## Tests to port

`arxiv_ui/test_arxiv_ui.py`, `knowledge_graph_ui/test_knowledge_graph_ui.py`,
`_subsystem/system_test/test_agent_status_ui.py`, `test_markdown_ui.py`, `test_ui_workspace.py`; math/mermaid
renderer golden tests.
