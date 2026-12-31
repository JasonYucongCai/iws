# IWS arsenal UI inventory (parity reference for the C++ rewrite)

> Generated 2026-12-30 from a read-only survey of the PySide6 and web arsenal UIs.
> This is the **behavioural contract** for the arsenal modules in `arsenal_ui`.
> Sections are cited from `IWS_UI_TECHNICAL_SPECIFICATION.md` and `IWS_UI_RESTRUCTURE_PLAN.md` as `ARS §n`.
> Proposed widget names in the "ImGui port" lines are suggestions; the binding widget catalog is TECH §10.
> Third-party libraries named here (ImPlot, imnodes, md4c, nanosvg, ImGuiColorTextEdit) are **not approved**; see TECH §3.3.


Repo root: `D:\20261016 Information Welfare System`. This is a read-only survey. LOC counts are approximate and exclude blank lines. Paths are relative to the root. `AR\` means `IWS_Aresenal\`.
The target layout is `IWS_UI\arsenal_ui\<arsenal>\`. Both `IWS_UI\arsenal_ui\` and `IWS_UI\iws_ui\` exist and are currently empty. `IWS_UI\ui_documents\` contains `20261229 dear_imgui_windows11_guide.md` and `20261230 react_front_feature_inventory.md`.

**Excluded archives (listed only):** `AR\cyber_security\_data\assets\20261227 legacy pre-rewrite\` (old PySide6 system_ui, attack_ui, kali_ui, and graph_ui, about 4.7k LOC) and `AR\cyber_security\_data\assets\20261226 artex_system_subsystem\` (`ui\window.py`, 570 LOC).

**Coverage gaps (automatic permission denials):**
- I could not inspect `OCR_module_arsenal`, `earth_visual\_representations`, the `knowledge_graph\_representations` source files, `AR\chip_manufacture_arsenal\_representations\FreeCAD_ui\panel.py` (lines 17+), or `AR\research_arsenal\_representations\knowledge_graph_ui\window.py`. Their entries below come from docstrings, READMEs, and a first-pass import scan.
- `code_graph\_representations` and `code_graph\_tools` are empty, and so is `earth_visual\_tools`.

Common Qt patterns:
- Every desktop app uses the Fusion style with dark or custom stylesheets.
- Tests run offscreen with `QT_QPA_PLATFORM=offscreen`.
- Many apps also have a `--screenshot` or `--smoke-test` mode for CI.

---

## 1. chip_design (XL)

### Entry points
- `AR\chip_design\_representations\EDA_ui\eda2_studio.py` (56 LOC). Run `python EDA_ui\eda2_studio.py <design.py|.eda> [--run] [--screenshot PNG] [--tab design|ntqc]`.
- `AR\chip_design\_tools\GDS_layout\ui\pyside6_Qt\main.py` (521 LOC). This is a standalone GDSII viewer and editor; run `python ui\pyside6_Qt\main.py refined.gds`.
- Launcher: `AR\chip_design\_subsystem\system_start\start.py` defines `STUDIO`/`VIEWER` (lines 34–35) and the `viewer` subcommand (line 241). It builds `iws_gds_qt.dll` through `GDS_layout\build.ps1 -Target desktop` (line 42), and `cmd_doctor` checks PySide6 and fonts (lines 163–192).

### EDA Core 2 Studio (`eda2_ui\`, about 1.1k LOC)
`main_window.py:63` defines `MainWindow(QMainWindow)`:
- **Tabs:** "Design" (a splitter holding `CodeEditor` and `LayoutView`) and "NTQC".
- **Docks:** Layers (`QListWidget` with color swatches and check boxes), Hierarchy (`QTreeWidget` of cells and counts; double-click opens a cell), Report, DRC (`QTreeWidget` of rule → violation; clicking one zooms to it), and Console.
- **Menus:** File (New, Open, Save, Export GDS, Export `.eda` netlist), Examples (generated from the `_data\Examples` folders), Run (F5 run, F6 DRC), View, and Help.
- **Toolbar:** backend combo box (Python kernel or C++ kernel).
- **Status bar:** cursor coordinates in µm.
- Window geometry is saved with QSettings.

Custom widgets:
- `editor.py:30` `Highlighter(QSyntaxHighlighter)`, `:91` `_Gutter(QWidget)`, and `:103` `CodeEditor(QPlainTextEdit)` form a Python/`.eda` code editor with line numbers, an error-line marker, and a dark theme (`#1e1e1e`).
- `layout_view.py:21` `LayoutView(QWidget)` is a hierarchical, window-culled layout canvas painted with QPainter:
  - It has a polygon budget of 120,000 (line 17). Instances smaller than 2 px are drawn as proxy boxes.
  - It shows labels, rulers, and highlight boxes.
  - Interaction: wheel zoom, drag pan, double-click fit, and `zoom_to(box)`.
  - Signals: `cursorMoved` and `viewChanged`.
  - Geometry comes from `eda2.render.flatten` for the visible window only, so it handles huge arrays and lattices.
- `ntqc_panel.py:35` `NtqcPanel(QWidget)` contains a tree of NTQC tech scripts and variants plus a `QTextBrowser`. Its buttons build, build all, open, and view. It imports `ntqc_eda` from `_data\NTQC`.

Backend:
- In-process Python. `runner.py` imports `eda2` (`run_script`, `read_gds`, `CppKernel`, `layer_styles`).
- The "C++ kernel" backend exports a netlist and compiles it with `eda.exe` as a subprocess inside `eda2.cpp`.
- File formats: `.py`, `.eda`, `.gds`, and `.layers`.

Threading: one `QThread` plus a `_Worker(QObject)` moved onto it (`main_window.py:48`, `:292`). Only one job runs at a time.

Fonts: `eda2_ui\fonts.py` loads the shared `GDS_layout\ui\pyside6_Qt\qt_fonts.py`, which calls `QFontDatabase.addApplicationFont` (line 58) to fix empty glyph boxes offscreen.

### GDS Layout desktop (`GDS_layout\ui\pyside6_Qt\`)
- `main.py:27` `Canvas(QWidget)` paints rectangles and polygons with QPainter from decoded render frames.
  - Wheel zooms around the cursor (lines 136–140).
  - Left or middle drag pans (143–155).
  - A click selects, and a double-click descends into a cell.
- `main.py:169` `Window(QMainWindow)` has a cell dock, a layer list with color picking, visibility toggles, and a "New layer" action.
  - Editing actions: draw shape, move, delete, and save or save as.
  - It accepts drag-and-drop of `.gds` files.
- **Backend: native DLL via ctypes.** `session.py` loads `GDS_layout\build\iws_gds_qt.dll` (`libiws_gds_qt.so` on Linux), whose C ABI is defined in `native_session.cpp`.
  - Exports: `gds_session_new(char* layers)`, `gds_session_free(void*)`, and `gds_session_call(h, method, op, query, body, size_t* n, int* status)`.
  - `gds_session_call` returns JSON, or a binary **GDSR** render frame for the `render` and `download` operations (`session.py:28-71`).
  - GDSR layout: header `<4sIIIddIIII`, sections `<IIII`, and labels `<ffIHH` (`decode_render`, `session.py:74`).
  - The operations mirror `src/server/api.cpp`.
- Legacy web client: `ui\web\src\*.ts` (about 2.6k LOC). It draws to a Canvas2D context in `renderer.ts:172` and uses `fetch` through `api.ts`; `iws_gds.exe serve` serves it. The README (lines 73–74) marks this client as legacy.
- Tests: `ui\pyside6_Qt\test_desktop.py` and `_subsystem\system_test\system_test.py`.

### ImGui port
- `CodeEditor` (ImGuiColorTextEdit-style, with Python and `.eda` languages, a gutter, and error markers).
- `GdsLayoutCanvas`, shared by Studio and the GDS viewer. It should call `iws_gds_qt` or GDS core functions directly in C++, with no ctypes layer. It needs culling, proxy boxes, rulers, highlights, and pan/zoom.
- `LayerListPanel`, `CellHierarchyTree`, `DrcViolationTree`, `NtqcPanel`, and `LogConsole`.
- The Python design language still needs a host: either an embedded CPython or a `run_source` subprocess bridge.

---

## 2. chip_manufacture_arsenal (M)

### Entry points
- `AR\chip_manufacture_arsenal\_representations\lithography_ui\workbench.py` (327 LOC; `main()` at line 349). The docstring describes it as an "X-ray lithography research workbench"; it does not operate physical equipment.
- Launcher: `_subsystem\system_start\start.py` ("Build, check and start the independent lithography research workbench").

### Windows and widgets
- `workbench.py:233` `Workbench(QMainWindow)` has a stylesheet (line 308). It contains:
  - `:134` `ResearchPanel(QWidget)` with `QDoubleSpinBox`/`QFormLayout` inputs, which calls `lithography.study.evaluate` in-process.
  - `:97` `Profile(QWidget)`, a QPainter plot of the exposure/resist profile (`paintEvent` at line 107).
  - A `FreeCADPanel`.
- `FreeCAD_ui\panel.py:76` `FreeCADPanel(QWidget)`, the "PySide6 view of FreeCAD-generated FEL schematics":
  - `:52` `ImageView(QWidget)` paints a pixmap.
  - It uses `QSvgWidget` for SVG drawings.
  - It runs FreeCAD as a `QProcess` with `QProcessEnvironment` inside a `QTemporaryDir`, and loads the demo catalog with `runpy`.
- `FreeCAD_ui\viewer3d.py:53` `MeshViewer(QWidget)` is a software orbit viewer with no OpenGL.
  - It paints with QPainter and draws triangles sorted by depth.
  - Interaction: left-drag orbits, right/middle-drag pans, the wheel zooms, and a double-click resets (lines 171–193).
  - Data: `MeshModel.load` reads a JSON file with `components[{label, color, vertices, triangles}]` (lines 30–50), typically thousands of triangles.

Backend: in-process `lithography` package, QProcess for FreeCAD (`.FCStd`/`.svg`/mesh JSON), and files.

Tests: `_subsystem\system_test\system_test.py` (500 LOC).

### ImGui port
`MeshOrbitViewer` (shared with FFR/x301, rendered on the SDL3 GPU), `SvgDrawingView` (rasterize with nanosvg or lunasvg), `LithoProfilePlot` (ImPlot), `FreeCadProcessRunner`.

---

## 3. FFR_arsenal (fission-fragment rocket) (M–L)

### Entry points
- `AR\FFR_arsenal\_representations\FreeCAD_ui\workbench.py` (87 LOC; `main` at line 80). Run `.\.venv\Scripts\python.exe _subsystem\system_start\start.py ui`.
- `tour.py` (133 LOC) is a scripted screenshot tour.
- `native_capture.py` captures window screenshots on Win32 through ctypes `BitmapHeader`.

### Windows and widgets
- `workbench.py:55` `Workbench(QMainWindow)` holds `panel.py:102` `FFRPanel(QWidget)`.
- `FFRPanel` contains:
  - `ExampleList(QListWidget)` (line 84) and `ImageView(QWidget)` (line 60), which paints reference images.
  - Mode buttons: Interactive 3D, Line drawing (SVG), FreeCAD render (PNG), and Reference.
  - A parts tree and a status line.
- `viewer3d.py:261` `MeshViewer(QWidget)` (615 LOC):
  - It uses the NumPy z-buffer rasterizer in `rasterizer.py` (Gouraud shading, no OpenGL) and supports downsampling.
  - It draws a callout and leader-label layer from `_methodologies\Free_CAD_Design\callouts.py`, with occlusion checks, part visibility and highlighting, and colors per group (uranium, neutron, control).
  - Interaction (lines 672–692): orbit, pan, zoom, reset, and keyboard input.
  - The README says it runs a background refinement thread.

Backend:
- Two `QProcess`es (`panel.py:112`, `:116`) run FreeCAD's `bin\python.exe ffr_demo.py` (producing `.FCStd`, `-view.svg`, and `-mesh.json`) and `freecad.exe ffr_render.py` (configured with `FFR_*` environment variables; producing a shaded PNG and `render-status.txt`).
- FreeCAD is located through `FREECAD_BIN` or `C:\Program Files\FreeCAD*\bin`.
- The README (lines 1–32) forbids importing FreeCAD in the UI process.

Tests: `_subsystem\system_test\system_test.py` (1,521 LOC; classes `TestViewer`, `TestPanel`, `TestWorkbench`).

### ImGui port
`MeshOrbitViewer` (GPU, replacing the NumPy rasterizer) plus a `CalloutOverlay` (ImDrawList leaders and labels with occlusion), `ImageViewer`, `SvgDrawingView`, `PartTree`, and `FreeCadProcessRunner`.

---

## 4. x301_arsenal (aircraft concept) (L)

### Entry points
`AR\x301_arsenal\_subsystem\system_start\start.py` with `command ∈ {ui, sim, foam, build, test}` (line 39). Each command imports `viewer.run` from one of:

| Viewer | LOC | Window | Purpose |
|---|---|---|---|
| `_representations\FreeCAD_ui\viewer.py` | 162 | `Viewer(QMainWindow)` (line 60), titled "X301 \| FreeCAD concept viewer" | Drawing sheet and source images |
| `_representations\Simulation_ui\viewer.py` | 1,372 | `SimulationWindow` (line 719) | 2-D aerodynamic simulation |
| `_representations\FreeFOAM_ui\viewer.py` | 963 | `FoamWindow` (line 594) | 3-D OpenFOAM drag and lift sweep |

Window details:
- **FreeCAD_ui:** `Drawing(QGraphicsView)` (line 19) shows the sheet pixmap with wheel zoom (line 50).
  - It regenerates the drawing through a `QProcess` (`build_command`, line 142).
  - It opens `freecad.exe` with `subprocess.Popen` (line 165).
- **Simulation_ui:**
  - Tabs: "2D Simulation", "Aircraft Integration", "50 Slice Breakdown", and "Method & Data" (lines 732–735).
  - `DataStore` (line 94) reads `results.json`, `integrated_results.json`, `geometry.json`, and `slices_index.json`.
  - `QProcess` runs `RUN_SCRIPT all|integrate` (lines 1461 and 1470).
- **FreeFOAM_ui:**
  - Tabs: Flow & Forces, Angle of Attack Sweep, Speed Sweep, Convergence, Geometry & Reference, and Method (lines 612–617).
  - `DataStore` (line 86) reads `results.json`, `histories.json`, `geometry_views.json`, `geometry.json`, and `source.json`.
  - `QProcess` runs the solver script (line 1024).

Custom painted widgets:
- Simulation_ui: `PlotWidget` (line 198; line plots), `HeatmapWidget` (line 390; pressure and velocity field), and `GeometryPreview` (line 571; airfoil and slices).
- FreeFOAM_ui: `PlotWidget` (185), `FlowDiagram` (307; force-vector explainer), `GeometryView` (441), and `HeatmapWidget` (503; clickable cells for picking a case).
- Both use "KPI card" QFrames and a dark blue theme (`#102638`/`#1a3a54`).

Threading: none; long jobs run as `QProcess`.

Tests: `_subsystem\system_test\system_test.py` (417 LOC) runs offscreen (line 23) and exercises the viewers (lines 110–265).

### ImGui port
`XyPlot` (ImPlot), `ScalarHeatmap` (ImPlot heatmap with pick), `AirfoilGeometryView`, `FlowForceDiagram`, `KpiCard`, `PannableImageView`, `ProcessRunner`.

---

## 5. cyber_security (L)

### Entry points
`AR\cyber_security\_subsystem\system_start\system_start.py [--ui system|attack|kali] [--build] [-- --smoke-test]` (lines 7–13, `UI_MODULES` at line 39). It builds the native cores with CMake (`_subsystem\system_start\CMakeLists.txt`, `build.ps1`).

### Windows
- `_representations\ui\system_ui.py:32` `SystemWindow` ("Cyber Security System") has the tabs Overview, Pentest workspace, and Technical panel (lines 89–130). Its view model is in `ui\viewmodel.py` (299 LOC).
- `agent_ui\attack_ui.py:128` `AttackAgentPanel` (798 LOC):
  - Tabs: Exploration graph, Asset graph, Agents, Events, and Report (lines 207–246).
  - `AttackAgentWindow` (line 689) wraps it, and `main` is at line 853.
- `kali_ui\kali_ui.py:17` `KaliPanel` has the tabs Kali tools, OWASP resources, and Agent modes. `KaliWindow` is at line 149.
- `kali_ui\agent_panel.py:74` `KaliAgentPanel` shows a dry-run plan and a live LLM run. `KaliAgentWindow` is at line 271.

Custom widgets:
- `graph_ui\canvas.py`:
  - `NodeItem(QGraphicsItem)` (line 19) paints its own node.
  - `GraphScene` (line 81) draws edges in `drawBackground`.
  - `GraphCanvas(QGraphicsView)` (line 117) supports ScrollHandDrag, selection, a placeholder message, and `render_dual_state` (line 240).
  - Layout is a layered layout from `graph_ui\layout.py` or native `uc_layout`. Graphs have tens to hundreds of nodes.
- `markdown_ui\view.py`: `MarkdownView` and `MarkdownLogView(QTextBrowser)` (a bounded event log).
- `agent_ui\widgets.py:11` `AgentStatusBar` (token and status line).

Backend:
- **Native DLL via ctypes:** `_representations\native_ui.py`.
  - Component `ui_core` (`ui_core.dll`, overridable with the `CYBER_ARSENAL_UI_CORE` environment variable). `CYBER_ARSENAL_FORCE_PYTHON=1` forces the Python fallback, `native_ui_fallback.py` (872 LOC).
  - Exports (lines 36–66): `uc_abi_version`, `uc_version`, `uc_last_error`, `uc_free`, `uc_markdown_to_html`, `uc_markdown_document`, `uc_event_header`, `uc_event_markdown`, `uc_human_tokens`, `uc_agent_status`, and `uc_layout`.
  - This C++ library can be reused directly by the ImGui port.
- `platform_core_python_bridge` (projects, `PlatformError`) comes from `_subsystem\system_core`.
- In-process engines: `cyber_agent.attack_agent.engine.run_attack_agent` and `cyber_agent.kali_agent.run_mode`.

Threading: `EngineThread(QThread)` (`attack_ui.py:63`) and `ModeRunThread(QThread)` (`agent_panel.py:30`).

Tests: `_subsystem\system_test\test_ui_views.py` (1,513 LOC; offscreen tests for the attack panel, kali panel, kali agent panel, and system window at lines 500, 757, 791, and 932).

### ImGui port
`LayeredGraphCanvas` (pan/zoom/select, using `uc_layout`), `MarkdownView` (imgui_md or md4c, replacing HTML rendering), `EventLogView`, `AgentStatusBar`, `ToolCatalogTable`.

---

## 6. medical_arsenal (L)

### Entry points
- `AR\medical_arsenal\_representations\ui\run_ui.py [--core-url http://127.0.0.1:8765]`. It also runs as `python -m medical_arsenal_ui`.
- One-click launcher: `_subsystem\system_start\launch.py`. It builds with CMake (lines 266–351), then starts `medical-arsenal-core.exe --serve` on port 8765 and `medical-arsenal-agent.exe --serve` on port 8770 (lines 17–18 and 247–252), then the UI. `--no-ui` skips the UI (line 642).

### Windows
`app.py:65` `MainWindow` ("Medical Arsenal", 724 LOC) has the tabs Analysis workspace, Results, MedGemma agent, Agent handoff, and Evidence contract (lines 185–299).

Widgets in `widgets.py` (1,080 LOC):
- Layout and summary panels: `Sidebar` (95), `TopBar` (161), `SummaryCard` (188), `ModelPanel` (221), and `KeyFindingsPanel` (508).
- `_ProbabilityCell` (571) is a painted probability bar.
- `FindingsTablePanel` (593) is a findings table.
- **`GraphCanvas(QWidget)` (735)** paints a fixed-logical-size (1000×858) evidence/finding graph of cards (`paintEvent` at 792) with click-to-select (`mousePressEvent` at 913, signal `node_selected`). Validation comes from `graph_validation.py`.
- `GraphPanel` (923), `HandoffPanel` (959), and `DetailsPanel` (1063).

`agent_panel.py:31` `AgentPanel` handles MedGemma chat and image upload; it base64-encodes images.

Theme: `theme.py` builds a QSS stylesheet using Segoe UI and IBM Plex Sans at 12 px, with risk colors.

Backend:
- **HTTP over loopback.** `backend.py` targets the core at `127.0.0.1:8765` (`/api/health`, `/api/models`, `/api/load-model`, `/api/analyze`) and the agent at `127.0.0.1:8770` (`/api/agent/health`, `/api/agent/status`, …).
- The HTTP requests are executed by a **native DLL** through ctypes: `native.py` loads `medical_arsenal_async.dll` and binds:
  - lifecycle: `ma_async_start`, `ma_async_stop`, `ma_async_worker_count`, `ma_async_active_jobs`, `ma_async_version`
  - jobs: `ma_async_submit_http`, `ma_async_cancel`, `ma_async_job_state`, `ma_async_wait`, `ma_async_forget`
  - results: `ma_async_job_http_status`, `ma_async_job_body_size`, `ma_async_job_body_copy`, `ma_async_job_error_size`, `ma_async_job_error_copy`
  - Bindings are at lines 92–137.

Threading: `workers.py:28` `NativeDispatcher(QObject)` polls the C++ job engine. It deliberately avoids QThread to stay off the GIL (docstring lines 1–8).

Tests: `ui\tests\smoke_ui.py`, `test_native_async.py`, and `test_graph_validation.py`.

### ImGui port
`EvidenceGraphCanvas`, `ProbabilityBar`, `FindingsTable` (ImGui tables), `SummaryCard`, `ImageDropPanel`, `AgentChatPanel`. The C++ port can link `medical_arsenal_async` directly.

---

## 7. financial_futures_arsenal (L; web-heavy)

### Entry points
- `AR\financial_futures_arsenal\_subsystem\system_start\start.py ui` starts the FastAPI/uvicorn API on 127.0.0.1:8765 (lines 1–49), then the desktop UI.
- `_representations\desktop_ui\app.py` (`python -m _representations.desktop_ui.app [--db] [--api-url]`).

### Desktop (PySide6)
- `portal.py:11` `PortalWindow` ("Meridian Research Terminal"). When an API URL is set, it embeds the React workbench in **`QWebEngineView`** (lines 25–55). Otherwise it shows the native `StockDatabaseWidget`.
- `main_window.py:188` `StockDatabaseWidget` (596 LOC):
  - Tabs: Overview, Category, Financials, Prices, Benchmarks, Files, and System (lines 269–275).
  - `StockTableModel(QAbstractTableModel)` (line 63).
  - `PriceChart(QWidget)` (line 108) is a QPainter line chart.
  - `HealthThread(threading.Thread)` (line 145) polls API health over urllib.
- `repository.py`: read-only SQLite (`SI_financial\Stock_info\hk_stocks.sqlite3`, opened with `?mode=ro`).

### Web (React 19 + Vite + TypeScript, about 3.5k LOC in `_representations\src\*.tsx`)
- Libraries: recharts, @xyflow/react with dagre (graphs), react-markdown, and lucide (`package.json`).
- Screens:
  - Market and trading: MarketStudio, HKStocks, Futures, QuoteTape, Services (portfolio, Excel).
  - Option calculators: Butterfly, IronCondor, RatioSpread, Straddle, Vertical spread, plus their scenario variants.
  - Research: ResearchNotebook, NewsResearch.
  - Target views: TargetAgent, TargetGraph, TargetResearch, TargetFinancials, TargetDocuments, TargetSetup, TargetTrading.
  - Toolbox, Workspaces.
- Charts: SVG charts in `charts.tsx` and `ExpiryPayoffChart.tsx`.
- API routes used: `/api/notebook/*`, `/api/terminal/*`, and `/api/targets/*`. The Python API lives in `_subsystem\api.py`, `terminal_api.py`, `notebook_api.py`, `toolbox_api.py`, and `target_research\api.py`.

Tests:
- `_representations\tests\browser\financial-workflows.spec.ts` (Playwright, 1,277 LOC).
- `_subsystem\test_system_start.py` and `_subsystem\system_test\`.

### ImGui port
`StockTable`, `PriceChart`/`PayoffChart`/`BarChart` (ImPlot), `OptionCalculatorPanels`, `TargetGraphView` (node graph, e.g. imnodes), `MarkdownView`. An HTTP client to the FastAPI service would replace the QWebEngine embed.

---

## 8. research_arsenal (XL)

### Entry points
- `_subsystem\system_start\start.py` and `start.bat` launch `_representations\_ui\research_ui.py` (line 25). `build_cores.ps1` builds the native cores.
- Standalone: `_representations\arxiv_ui\app.py` and `_representations\knowledge_graph_ui\app.py`. The latter uses `_tools.knowledge_graph.service.KnowledgeGraphService` (line 129).
- `_portable_exe\launcher.py`.

### Windows
- **`_ui\research_ui.py:402` `ResearchWindow`** (1,290 LOC) is the "Research Workspace". It shows the exploration graph and the asset graph, has steering and goal inputs, and lists agent runs from SQLite `research_log.db` (lines 887–1362).
  - Custom widgets: `GraphView(QGraphicsView)` (line 246, wheel zoom), `NodeItem(QGraphicsRectItem)` (216), and `ElidedLabel` (150).
  - Engine: in-process `research_agent.engine.ResearchEngine` running on `EngineThread(QThread)` (line 386).
  - Data under `_data\<project>\`: `exploration_graph.json`, `asset_graph.json`, `research_log.db`, `sources\`, and `report.md`.
- **`arxiv_ui\window.py:85` `ArxivRecommenderWindow`** (1,227 LOC) has the tabs Recommend (TF-IDF), Online API (export.arxiv.org), and Corpus (JSONL build). Work runs in `workers.py:16` `FunctionWorker(QThread)` with progress and cancel.
- **`knowledge_graph_ui\window.py:603` `KnowledgeGraphWindow`** (2,345 LOC; contents not readable due to a permission denial) is the "Graph Knowledge Network — Control Center".
  - Classes: `SummaryCard`, `LegendBar`, `ProcessTraceView` (393), `NodeDrawer` (549), and `FallbackMarkdownView`.
  - Workers in `workers.py`: `FunctionWorker`, `StreamWorker`, and `GeneratorWorker` (all `QThread`).
- `knowledge_graph_ui\graph_canvas.py:55` `GraphCanvas(QWidget)` (610 LOC) has two modes:
  - "SVG mode": a Fruchterman–Reingold layout with node dragging, background pan, wheel zoom around the cursor, double-click zoom, and edge labels.
  - "Interactive mode": a live physics simulation with hover tooltips and click-to-open-drawer.
  - It uses a dark theme (`#0b1016`) and numpy plus Qt only (docstring lines 1–17).
- `agent_status_ui\panel.py:82` `AgentStatusPanel` and `NodeCountsBadge` (237).
- `markdown_ui\`:
  - `view.py`: `MarkdownView` and `MarkdownLogView` (`QTextBrowser`).
  - `math_render.py` (539 LOC) is a custom LaTeX→QImage box-layout typesetter (`FractionBox`, `SqrtBox`, `ScriptBox`, `LimitsBox`, …).
  - `graph_render.py` (421 LOC) renders Mermaid and DOT graphs to QImage.

Tests:
- `arxiv_ui\test_arxiv_ui.py` (412 LOC) and `knowledge_graph_ui\test_knowledge_graph_ui.py` (674 LOC).
- `_subsystem\system_test\test_agent_status_ui.py`, `test_markdown_ui.py`, and `test_ui_workspace.py`.

### ImGui port
`ForceGraphCanvas` (FR and physics modes), `ResearchGraphView` (exploration and asset graphs), `MarkdownView` with `LatexMathRenderer` and `MermaidDotRenderer`, `AgentStatusPanel`, `NodeDrawer`, `ProcessTraceView`, `ArxivResultTable`.

---

## 9. knowledge_graph (M; web)

- The Rust CLI `cargo run --release -- serve --database <corpus.sqlite>` serves `http://127.0.0.1:8765/` (`AR\knowledge_graph\SETUP_AND_OPERATION.md`).
- `_representations\index.html` (180 LOC), `app.js`, and `style.css` are embedded in the server.
- Features:
  - Native SVG force layout with drag, pan, zoom, fit, and hover.
  - Global/Local scope, depth 1–3, direction, and map-kind filters.
  - SI record inspector.
  - SVG and `.mmd` export.
- Data: read-only SQLite (SI `corpus.sqlite`, schema v4, FTS5).
- The source files were not inspected (permission denied).
- The IWS front end reaches this folder through `IWS_UI\IWS_UI_system_front\vite.config.ts`, which whitelists it in `server.fs.allow` (line 22).

**ImGui port:** `ForceGraphCanvas` (shared with research), `SiRecordInspector`, and a `GraphFilterBar`, driven by the Rust crate over HTTP or FFI.

## 10. news_monitor (M; web)

- Rust `cargo run -- serve` binds `IWS_NEWS_BIND` (default 127.0.0.1:8765) and serves a server-rendered dashboard.
- It is a port of a Tk dashboard (`SETUP_AND_OPERATION.md:129`). The renderer crate lives in `_representations\` and has its own `cargo test`.
- API: `/api/v1/articles/{id}/body`, `/api/v1/articles/deep-dive`, `/api/v1/export/csv`, and `/api/v1/charts/{sentiment,topics,hourly,keywords}.svg`.
- Data: SQLite (`IWS_NEWS_DB`).

**ImGui port:** `ArticleTable`, `SentimentTopicCharts` (ImPlot, replacing the SVG charts), `WorkerStatusPanel`, `ArticleBodyView`.

## 11. multi_agent_constract (S–M; web)

- `_representations\index.html` (513 LOC, title "IWS | Multi-Agent Construct") plus `app.js`.
- Served by `cargo run -- serve` at `127.0.0.1:8844` (`SETUP_AND_OPERATION.md:26-34`).

**ImGui port:** `WorkflowGraphEditor` (imnodes) and `AgentRosterPanel`.

## 12. recursive_improvement (S–M; web)

- `_representations\index.html` (403 LOC, title "IWS | Recursive Agent Workbench") plus `app.js`.
- Served by `cargo run --offline -- serve` at `127.0.0.1:8765` (`SETUP_AND_OPERATION.md:33-36`).

**ImGui port:** `RunTimeline` and `DiffView`.

## 13. ZDR_arsenal (S; web)

`_representations\index.html` (37 LOC, title "ZDR Arsenal | Research status") is a static status page. **ImGui port:** `StatusPage`.

## 14. Arsenals with no UI

No Qt, web, or other UI code was found outside `_source` or `_data` in:
- `audio_to_text_arsenal`, `Sherpa_TTS_STT`, `IWS_Agent_Advanced_Tools`, `IWS_Arsenal_IPP_coordination` (Rust)
- `kali_arsenal`, `skill_arsenal`, `templet_arsenal`
- `SecondGen_AI_arsenal`: only archived website HTML under `_data`
- `code_graph`: empty `_representations` and `_tools`
- `earth_visual`: empty `_tools`; `_representations` not readable

Two arsenals could not be checked fully:
- **`OCR_module_arsenal`** was not inspected (permission denied). Vite whitelists `OCR_module_representations`, so a web UI likely exists there.
- **`medical_image`** is whitelisted in vite (`vite.config.ts:21`), but no such folder exists under `IWS_Aresenal`.

## 15. IWS_SI\si_viewer (M)

- `IWS_SI\si_viewer\si_viewer.py` (530 LOC). Run `python IWS_SI\si_viewer\si_viewer.py [corpus key|path] [SI_ID]` (README lines 16–18).
- `ViewerWindow` (line 89, "IWS SI Viewer (read-only, SI v4.0.0)") contains:
  - A corpus tree and a document list with tabs Documents and Search results (lines 153–154).
  - Right-hand tabs: Reader, Facsimiles (5.2), Record, and Corpus (lines 223–226).
  - Custom widgets: `LinkBrowser(QTextBrowser)` (line 60) for clickable SI links, and `FacsimileBrowser` (line 71) for page images.
- Backend: `si_store.py` (254 LOC) opens SQLite read-only (`mode=ro`, line 50) and supports FTS search (line 175) and `section_history`. Edits belong to `iws_si.exe`.
- No threads.

**ImGui port:** `SiCorpusTree`, `SiDocumentList`, `MarkdownLinkView`, `FacsimilePageViewer`, `RecordTable`.

## 16. Core modules (UI hosting and launching)

- **IWS_System:** `IWS_System\IWS_System_core\src\composition.rs:305-352` binds a loopback `TcpListener` and builds the API through `iws_ui_connection::router_with_sign_in_token`.
  - It honours the `IWS_UI_BROWSER_ORIGIN` and `IWS_UI_ALLOWED_ORIGINS` environment variables.
  - `main.rs:123` prints `IWS local interface: {launch_url}`, which has the form `<origin>/#token=<bootstrap>`.
  - It writes `IWS_UI\runtime\connection.json`, which has API authority 127.0.0.1:8787 and browser origin 127.0.0.1:5173.
- **IWS_UI:**
  - `IWS_UI\IWS_UI_IPP_backend_connection\src\lib.rs:419-535` is an axum router exposing `/api/v1/health`, `/api/v1/auth/bootstrap`, `/api/v1/runtime`, and protected routes. It is API-only, with **no static file serving**.
  - The front end is React and Vite: `IWS_UI\IWS_UI_system_front\src\*.tsx` (about 3.6k LOC; App, SIWorkbench, WorkspacePanels, AutomationsPanel, HistoryViews).
  - Vite builds to `IWS_UI\runtime\browser`, dev-serves on 5173, and proxies `/api` to 8787 (`vite.config.ts`).
- **IWS_Kernel, IWS_Agent, IWS_Spear:** no UI code and no PySide6/imgui/SDL/static-serving references were found.

---

## Summary table

| Arsenal | UI toolkit | Entry point | Custom widgets needed | Backend link | Size |
|---|---|---|---|---|---|
| chip_design | PySide6 (+ legacy TS Canvas2D) | `_representations\EDA_ui\eda2_studio.py`; `_tools\GDS_layout\ui\pyside6_Qt\main.py` | CodeEditor, GdsLayoutCanvas, LayerList, CellTree, DrcTree, NtqcPanel | in-proc `eda2`; ctypes `iws_gds_qt.dll` (`gds_session_*`, GDSR); `eda.exe` subprocess | XL |
| chip_manufacture_arsenal | PySide6 (QPainter, QSvgWidget) | `_representations\lithography_ui\workbench.py` | MeshOrbitViewer, SvgDrawingView, LithoProfilePlot | in-proc `lithography`; QProcess FreeCAD; JSON/SVG | M |
| FFR_arsenal | PySide6 + NumPy rasterizer | `_representations\FreeCAD_ui\workbench.py` | MeshOrbitViewer + CalloutOverlay, ImageViewer, SvgDrawingView | QProcess FreeCAD (`.FCStd`, mesh JSON, SVG, PNG) | M–L |
| x301_arsenal | PySide6 (QPainter, QGraphicsView) | `_subsystem\system_start\start.py ui\|sim\|foam` | XyPlot, ScalarHeatmap, GeometryView, FlowDiagram, KpiCard | JSON files; QProcess solver scripts; Popen freecad.exe | L |
| cyber_security | PySide6 (QGraphicsView, QTextBrowser) | `_subsystem\system_start\system_start.py` | LayeredGraphCanvas, MarkdownView, EventLog, AgentStatusBar | ctypes `ui_core.dll` (`uc_*`); in-proc agents; QThread | L |
| medical_arsenal | PySide6 (QSS theme) | `_representations\ui\run_ui.py`; `_subsystem\system_start\launch.py` | EvidenceGraphCanvas, ProbabilityBar, FindingsTable, AgentChat | HTTP 8765/8770 through ctypes `medical_arsenal_async.dll` (`ma_async_*`) | L |
| financial_futures_arsenal | PySide6 + QWebEngine + React/Vite | `_subsystem\system_start\start.py ui` | StockTable, Price/Payoff charts, option calculators, TargetGraph | FastAPI HTTP 8765; SQLite ro | L |
| research_arsenal | PySide6 (QGraphicsView, painted canvas, LaTeX/Mermaid render) | `_representations\_ui\research_ui.py` (+ arxiv_ui, knowledge_graph_ui) | ForceGraphCanvas, ResearchGraphView, Markdown+Math+Mermaid, AgentStatus | in-proc `research_agent`; SQLite; JSON; QThread workers; arXiv HTTP | XL |
| knowledge_graph | Web (Rust-served HTML/JS SVG) | `cargo run -- serve --database` | ForceGraphCanvas, SiRecordInspector | HTTP (Rust); SQLite | M |
| news_monitor | Web (Rust server-rendered) | `cargo run -- serve` | ArticleTable, charts, worker status | HTTP (Rust); SQLite | M |
| multi_agent_constract | Web (HTML/JS) | `cargo run -- serve` (8844) | WorkflowGraphEditor | HTTP (Rust) | S–M |
| recursive_improvement | Web (HTML/JS) | `cargo run --offline -- serve` | RunTimeline, DiffView | HTTP (Rust) | S–M |
| ZDR_arsenal | Static HTML | `_representations\index.html` | StatusPage | none | S |
| OCR_module_arsenal | likely web (not inspected) | — | — | — | ? |
| code_graph, earth_visual, audio_to_text, Sherpa_TTS_STT, IWS_Agent_Advanced_Tools, IPP_coordination, kali_arsenal, skill_arsenal, templet_arsenal, SecondGen_AI | no UI | — | — | — | — |
| IWS_SI\si_viewer | PySide6 | `IWS_SI\si_viewer\si_viewer.py` | SiCorpusTree, MarkdownLinkView, FacsimileViewer | SQLite ro | M |
| IWS core (System/UI) | React/Vite + axum API | `IWS_System_core` main → `launch_url` | (system front end, out of arsenal scope) | HTTP 8787 + token | L |

**Widgets shared across arsenals** (place in `iws_ui`; keep only arsenal-specific widgets in `arsenal_ui\<arsenal>`):
- `MarkdownView`: cyber, research, medical, financial, si_viewer
- `ForceGraphCanvas`/`LayeredGraphCanvas`: research, knowledge_graph, cyber, medical, financial
- `MeshOrbitViewer`: FFR, chip_manufacture
- ImPlot wrappers: x301, financial, litho, news
- `ProcessRunner` (QProcess replacement), `HttpJobClient`, `ReadOnlySqlite`

