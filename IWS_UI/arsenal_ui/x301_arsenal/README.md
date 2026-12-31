# x301_arsenal (aircraft concept) — native UI module

| Field | Value |
|---|---|
| Module id | `x301_arsenal` |
| Replaces | `IWS_Aresenal/x301_arsenal/_representations/{FreeCAD_ui,Simulation_ui,FreeFOAM_ui}/viewer.py` launched by `_subsystem/system_start/start.py ui|sim|foam` (ARS §4) |
| PLAN | P6.6 |
| Backend patterns | **E** JSON result files · processes (`RUN_SCRIPT all|integrate`, OpenFOAM solver script, FreeCAD) · **D** only if needed (G-4) |
| Status | ⬜ not started |

## Views to reproduce (three top-level tabs, or `--view freecad|sim|foam` in the standalone app)

1. **FreeCAD concept viewer** ("X301 | FreeCAD concept viewer"): drawing sheet with wheel zoom; regenerate via
   process; open `freecad.exe`.
2. **2-D simulation**: tabs "2D Simulation", "Aircraft Integration", "50 Slice Breakdown", "Method & Data";
   data `results.json`, `integrated_results.json`, `geometry.json`, `slices_index.json`; line plots, pressure/velocity
   heatmap, airfoil + slice geometry preview; run `all` / `integrate`.
3. **3-D OpenFOAM**: tabs Flow & Forces, Angle of Attack Sweep, Speed Sweep, Convergence, Geometry & Reference,
   Method; data `results.json`, `histories.json`, `geometry_views.json`, `geometry.json`, `source.json`; heatmap
   with **clickable cells to pick a case**; force-vector explainer; run solver.
4. KPI cards; dark blue theme accents `#102638` / `#1a3a54` (as module-local colours on top of IWS tokens).

## Widgets

| Widget | Where |
|---|---|
| `FlowForceDiagram`, `AirfoilGeometryView` | local |
| `Plot2D` (lines + heatmap with pick), `MetricCard` (KPI), `ImageView`, `ProcessPanel` | shared |

## Tests to port

`_subsystem/system_test/system_test.py` viewer cases (lines 110–265): load fixture JSON, switch tabs, pick heatmap
cell, run-process wiring (with a fake script). Keep `start.py test` passing.

## Notes

OpenFOAM on Windows needs MS-MPI (`msmpi.dll`) even for serial runs — show that hint when the solver fails to start.
