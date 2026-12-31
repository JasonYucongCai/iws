# chip_design — native UI module

| Field | Value |
|---|---|
| Module id | `chip_design` (`iws_arsenal_chip_design`, standalone `iws_arsenal_chip_design_app`) |
| Replaces | EDA Core 2 Studio `IWS_Aresenal/chip_design/_representations/EDA_ui/eda2_studio.py` and the GDS Layout desktop `_tools/GDS_layout/ui/pyside6_Qt/main.py` (ARS §1) |
| PLAN | P6.12 (XL — split into P6.12.a GDS viewer, P6.12.b Studio design tab, P6.12.c NTQC/DRC) |
| Backend patterns | **C** `iws_gds_qt` DLL · **D** bridge `ui_bridge` (G-1) for `eda2` · processes (`eda.exe`) |
| Status | ⬜ not started |

## Views to reproduce (ARS §1)

1. **GDS viewer/editor** (`main.py`): cell dock (double-click descends), layer list (colour pick, visibility, New
   layer), canvas (wheel zoom at cursor, left/middle drag pan, click select), draw shape / move / delete, Save /
   Save As, drag-and-drop of `.gds` (`on_file_drop`).
2. **Studio** (`eda2_ui/main_window.py`): tabs Design (code editor | layout splitter) and NTQC; docks Layers,
   Hierarchy (cells + counts; double-click opens), Report, DRC (rule → violation; click zooms), Console; menus
   File (New/Open/Save/Export GDS/Export `.eda`), Examples (from `_data/Examples`), Run (F5 run, F6 DRC), View, Help;
   toolbar backend combo (Python kernel / C++ kernel); status bar cursor µm. One job at a time.
3. CLI parity for the standalone app: `<design.py|.eda|.gds> [--run] [--screenshot PNG] [--tab design|ntqc]`.

Uses the docking branch layout when available (`uses_docking = true`), else fixed splitters.

## Widgets

| Widget | Where | Notes |
|---|---|---|
| `CodeEditor` | local `src/widgets/` | gap buffer, Python/`.eda` highlighter, gutter with line numbers, error-line marker, undo/redo, dark theme `#1e1e1e` |
| `GdsLayoutCanvas` | local | shared by viewer and Studio; window culling, 120 000-polygon budget, < 2 px instances as proxy boxes, labels, rulers, highlight boxes, `zoom_to(box)`, cursor-moved/view-changed callbacks |
| `LayerListPanel`, `CellHierarchyTree`, `DrcViolationTree`, `NtqcPanel` | local | ImGui tables/trees + `ColorEdit3` |
| `LogConsole`, `CodeView`, `ProcessPanel` | shared (`iws_ui`) | console dock, report view, `eda.exe` runs |

## Backend

- **C — `iws_gds_qt`** (`_tools/GDS_layout/build/iws_gds_qt.dll`, `libiws_gds_qt.so`): `gds_session_new(layers)`,
  `gds_session_free`, `gds_session_call(h, method, op, query, body, size_t* n, int* status)` → JSON or binary
  **GDSR** frame for `render`/`download`. Decode GDSR in C++ (header `<4sIIIddIIII`, sections `<IIII`, labels
  `<ffIHH`; reference `session.py:28-74`). Build the DLL with `_tools/GDS_layout/build.ps1 -Target desktop`; if
  missing, show that command.
- **D — bridge (G-1)** `IWS_Aresenal/chip_design/_subsystem/ui_bridge/` running in chip_design's `.venv`: methods
  `run_script {source|path, backend}`, `read_gds {path}`, `flatten {cell, window, budget}`, `drc {…}`,
  `ntqc.list`, `ntqc.build {script, variant}`, `examples.list`, `export {gds|eda, path}`. Until approved, Studio
  shows the GDS viewer only and a Banner for design execution.

## Tests to port

`_tools/GDS_layout/ui/pyside6_Qt/test_desktop.py`; the UI checks in `_subsystem/system_test/system_test.py`.
Add GDSR decoder tests with a recorded frame fixture. Per repository rule, chip_design system changes also need a
test in `IWS_Aresenal/chip_design/_subsystem/system_test/system_test.py` (bridge adapter, G-1).

## Open items

- Embedded Python design language is not allowed in the C++ UI (TECH §11.5) — execution goes through the bridge.
