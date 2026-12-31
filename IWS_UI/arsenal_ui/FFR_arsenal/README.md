# FFR_arsenal (fission-fragment rocket) — native UI module

| Field | Value |
|---|---|
| Module id | `ffr_arsenal` (folder keeps the arsenal's case: `FFR_arsenal`) |
| Replaces | `IWS_Aresenal/FFR_arsenal/_representations/FreeCAD_ui/workbench.py`, `panel.py`, `viewer3d.py`, `tour.py` (ARS §3) |
| PLAN | P6.8 |
| Backend patterns | **E** files (`.FCStd`, `-view.svg`, `-mesh.json`, PNG, `render-status.txt`) · processes (FreeCAD) · **D** bridge (G-3, optional) for example catalog/callouts |
| Status | ⬜ not started |

## Views to reproduce

- Example list, mode buttons **Interactive 3D / Line drawing (SVG) / FreeCAD render (PNG) / Reference**, parts tree,
  status line.
- Interactive 3-D: mesh with per-group colours (uranium, neutron, control), part visibility and highlight,
  **callout/leader labels with occlusion** (from `_methodologies/Free_CAD_Design/callouts.py` data), orbit / pan /
  zoom / reset and keyboard controls.
- Generation: FreeCAD `bin/python.exe ffr_demo.py` and `freecad.exe ffr_render.py` (env `FFR_*`), run as child
  processes. The UI process never imports FreeCAD.
- `tour.py` equivalent: standalone app `--screenshot` per mode (TECH §12.4).

## Widgets

| Widget | Where |
|---|---|
| `CalloutOverlay` (leader lines + labels, occlusion via depth read-back or CPU ray test), `PartTree` | local |
| `MeshViewer3D` (GPU, replaces the NumPy z-buffer rasterizer), `ImageView`, `ProcessPanel` | shared |

## Tests to port

`_subsystem/system_test/system_test.py` classes `TestViewer`, `TestPanel`, `TestWorkbench` (UI parts); callout
placement tests with fixture meshes.

## Open items

- Callout data: read from a JSON export (pattern E) if the FreeCAD scripts can write it; otherwise bridge G-3.
