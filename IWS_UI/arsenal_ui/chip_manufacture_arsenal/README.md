# chip_manufacture_arsenal — native UI module

| Field | Value |
|---|---|
| Module id | `chip_manufacture_arsenal` |
| Replaces | X-ray lithography research workbench `IWS_Aresenal/chip_manufacture_arsenal/_representations/lithography_ui/workbench.py` and `FreeCAD_ui/panel.py`, `viewer3d.py` (ARS §2) |
| PLAN | P6.7 |
| Backend patterns | **D** bridge (G-2) for `lithography.study.evaluate` and the demo catalog · **E** files (mesh JSON, PNG) · processes (FreeCAD) |
| Status | ⬜ not started |

Research workbench only — it does not operate physical equipment (keep this notice visible as in the source).

## Views to reproduce

1. **Research panel**: parameter form (double spin boxes in a form layout) → evaluate → exposure/resist **profile plot**.
2. **FreeCAD panel**: FEL schematic image view, SVG drawing (show the PNG export until an SVG rasterizer is
   approved, TECH §3.3), regenerate via FreeCAD process in a temporary directory, demo catalog.
3. **3-D mesh viewer**: mesh JSON `components[{label, color, vertices, triangles}]`; left-drag orbit,
   right/middle-drag pan, wheel zoom, double-click reset.

## Widgets

| Widget | Where |
|---|---|
| `LithoProfilePlot` (thin wrapper on `Plot2D`), `ResearchParamsForm` | local |
| `Plot2D`, `ImageView`, `MeshViewer3D`, `ProcessPanel` | shared |

## Backend

- FreeCAD runs with FreeCAD's bundled `bin/python.exe` / `freecad.exe` as child processes (TECH §7.5); located via
  `FREECAD_BIN` or `C:\Program Files\FreeCAD*\bin`.
- Bridge (G-2) methods: `study.evaluate {params}` → profile arrays; `catalog.list`; `catalog.generate {id, out_dir}`.

## Tests to port

UI-related cases of `_subsystem/system_test/system_test.py` (36-test regression); mesh JSON parser tests with a
fixture; plot pick/hover tests.
