# `ui_core` — essential, program-independent UI functionality

Everything in this folder is the reusable IWS UI core. Any program that wants the IWS look and
behaviour links it; IWS itself (the shell, `iws_ui_core`, `arsenal_ui` modules) is built on top of
it and lives one level up in [`../iws_ui`](../iws_ui) and [`../arsenal_ui`](../arsenal_ui).

## What lives here

| Part | Path | Target | Used by |
|---|---|---|---|
| Public headers | `include/iws_ui/**` | — | shell and every arsenal module |
| Core (no ImGui): result, json, log, strings, uuid, time, settings, jobs/timers | `src/core/` | `iws_ui_core_lib` | everything |
| Networking: HTTP/1.1 loopback client, URL, cookie jar | `src/net/` | `iws_ui_core_lib` | api, arsenal pattern B |
| IWS API client and validators (INV §3) | `src/api/` | `iws_ui_core_lib` | shell, arsenal pattern A |
| Platform: window (SDL3 + GL + ImGui backends), clipboard | `src/platform/` | `iws_ui_widgets_lib` | everything with a window |
| Theme: tokens, fonts, icons | `src/theme/` | `iws_ui_widgets_lib` | everything |
| Shared widgets (TECH §10.4) | `src/widgets/` | `iws_ui_widgets_lib` | shell + ≥ 2 arsenals |
| Markdown parser and view (TECH §10.5) | `src/markdown/` | `iws_ui_widgets_lib` | shell, SI, several arsenals |
| Arsenal module API: `ArsenalModule`, `ArsenalContext`, generic module, registry contract (TECH §11) | `include/iws_ui/arsenal/`, `src/arsenal/` | `iws_ui_arsenal_api` | arsenal modules |
| Generic standalone arsenal app entry point (TECH §11.6) | `src/app/standalone_main.cpp` | compiled into each `iws_arsenal_<id>_app` | standalone apps |
| Design assets (fonts) | `assets/` | copied next to executables | all apps |
| Compute process supervision, protocol v1, routing | `ui_management/` → [README](./ui_management/README.md) | `iws_ui_management_lib` | `iws_ui_core`, other UI programs |
| Compute host framework + generic workers (`markdown`) | `ui_compute/` → [README](./ui_compute/README.md) | `iws_ui_compute_host_lib` | `iws_ui_compute` |

Automatic scaling comes from [`../ui_size`](../ui_size) (`iws_ui_size_lib`, linked by
`iws_ui_core_lib`); compute process supervision and the host framework are `ui_management` and
`ui_compute` right here. Design documents: [`../ui_documents/UI_PROCESS_ARCHITECTURE.md`](../ui_documents/UI_PROCESS_ARCHITECTURE.md)
and [`../ui_size/UI_SIZE_SCALING.md`](../ui_size/UI_SIZE_SCALING.md).

The IWS customization is **not** here:

| Part | Folder |
|---|---|
| Shell views, state, actions, API transport to the compute process | [`../iws_ui/src/shell`](../iws_ui/src/shell) |
| `iws_ui_core` UI process executable (entry point, CLI, resources) | [`../iws_ui/src/app`](../iws_ui/src/app) |
| `iws_api` compute worker (local service HTTP client + cookie) | [`../iws_ui/src/compute`](../iws_ui/src/compute) |
| Per-arsenal UI modules | [`../arsenal_ui`](../arsenal_ui) |
| Tests | [`../ui_tests`](../ui_tests) |
| Documents | [`../ui_documents`](../ui_documents) |
| Top-level build, presets, scripts | [`../CMakeLists.txt`](../CMakeLists.txt), [`../build.ps1`](../build.ps1) |

Link order and visibility: TECH §5.7. Namespaces: `iws::core`, `iws::net`, `iws::api`,
`iws::platform`, `iws::theme`, `iws::ui::widgets`, `iws::ui` (arsenal API), `iws::ui::management`,
`iws::ui::compute`.

## Using `ui_core` from another program

```cmake
# From a CMake project that includes this folder (add_subdirectory) or links the built libraries:
target_link_libraries(my_app PRIVATE iws_ui_widgets_lib iws_imgui_sdl3_gl3)
target_link_libraries(my_app PRIVATE iws_ui_management_lib)   # optional: compute processes
```

- Configure the window with `platform::Window` + `iws::size::compute_scale` (scaling) and
  `theme::apply(layout_scale)`.
- Draw with `iws::theme` / `iws::ui::widgets` and the theme token set (TECH §9.1).
- Register arsenal-style modules with `iws_add_arsenal_ui()` (cmake/IwsArsenal.cmake) and compute
  workers with `iws_add_compute_worker()` (cmake/IwsCompute.cmake).
- See `../iws_ui` for a complete program built this way (shell + UI process + worker).

## Widget placement rule (TECH §10.1–§10.2)

1. Use an **official Dear ImGui widget** whenever it can express the behaviour (buttons, combos, tables, tabs,
   trees, popups, inputs, `Image`, `DockSpace` …), styled only through the theme.
2. If a custom widget is needed and it is used by the shell **or by two or more arsenals** → `src/widgets/` here,
   with headless tests.
3. If it is used by exactly one arsenal → `arsenal_ui/<arsenal>/src/widgets/`.
4. When a second arsenal needs an arsenal-local widget, **promote** it here (move + generalise + tests); never copy.

## Public API rules

- Anything under `include/iws_ui/` is a public API for arsenal modules and other programs; a change updates all
  callers in the same commit.
- No ImGui/SDL/GL calls from worker threads; use `JobQueue` and complete on the UI thread (TECH §6.3).
- No secrets (tokens, cookies) in logs, settings or screenshots (TECH §16).
- `iws_ui/src/shell/` is never included from `arsenal_ui` or from `ui_core`.

## Status

| Area | PLAN task | Status |
|---|---|---|
| Build skeleton | P1.1–P1.4 | ✅ |
| Foundation | P2.1–P2.11 | 🟨 core, JSON, jobs, settings, HTTP, theme, icons, base widgets, markdown, `UiDriver`/`MockHttpServer` (in `../ui_tests`) done; process/library/dialogs/image loader open |
| Shared heavy widgets | P5.1–P5.7 | 🟨 `LogConsole` done; `Plot2D`, `GraphCanvas`, `MeshViewer3D`, `ImageView`, `ProcessPanel`, `BridgeClient` open |
| Auto scaling | P10.1 | ✅ `../ui_size` + `platform::Window` + `theme::apply` |
| Compute processes | P10.2 | ✅ `ui_management` + `ui_compute` + `cmake/IwsCompute.cmake` |
