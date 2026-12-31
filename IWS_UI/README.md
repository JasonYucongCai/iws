# IWS UI — native C++ UI platform (Dear ImGui + SDL3)

This folder holds the **pure C++, cross-platform** rewrite of the IWS user interface. It replaces:

- the React/TypeScript shell `IWS_UI/IWS_UI_system_front` (served next to the Rust API), and
- the PySide6/Qt and small web UIs of the arsenals (`IWS_Aresenal/*/_representations`).

The Rust API (`IWS_UI/IWS_UI_IPP_backend_connection`) and all arsenal backends stay as they are.
Old and new UIs run side by side until each area passes its parity gate (PLAN Phase 9).

> **2026-12-29 — legacy folders relocated.** `IWS_UI/IWS_UI_IPP_backend_connection`, `IWS_UI/IWS_UI_system_front`
> and `IWS_UI/runtime` were moved to `assets/20261229 pyside6 IWS_UI/` before the C++ rewrite started. See
> `assets/20261229 pyside6 IWS_UI/RELOCATION.md`. The root `Cargo.toml` member path was updated; the C++ shell
> still resolves `IWS_UI/runtime/connection.json` (and the relocated copy) as a fallback API discovery path.
> `IWS_UI/screenshots/` stayed in place as the visual reference set.
>
> **2026-12-30 — responsibility split.** `ui_core/` now holds only the **essential, reusable** UI
> functionality; everything specific to IWS — the shell views, the UI process executable, the IWS compute
> worker, the per-arsenal modules, the tests and the documents — lives at this level, built around `ui_core`.
> The CMake project root is this folder (`IWS_UI/CMakeLists.txt`, `IWS_UI/build/`).

## Start here

All reference documents live in [ui_documents/](./ui_documents):

| Document | Purpose |
|---|---|
| [ui_documents/IWS_UI_TECHNICAL_SPECIFICATION.md](./ui_documents/IWS_UI_TECHNICAL_SPECIFICATION.md) | **TECH** — binding technical rules: stack, layout, compilation and linkage, runtime, networking, theme, widget catalog, arsenal module API, tests |
| [ui_documents/IWS_UI_RESTRUCTURE_PLAN.md](./ui_documents/IWS_UI_RESTRUCTURE_PLAN.md) | **PLAN** — phased task list for implementation agents, acceptance criteria, progress tracker |
| [ui_documents/UI_PROCESS_ARCHITECTURE.md](./ui_documents/UI_PROCESS_ARCHITECTURE.md) | UI process (`iws_ui_core`) + compute processes (`iws_ui_compute`): protocol v1, `ComputePool`, workers |
| [ui_size/UI_SIZE_SCALING.md](./ui_size/UI_SIZE_SCALING.md) | automatic UI scaling from display resolution, DPI, window size and user zoom |
| [ui_documents/20261230 react_front_feature_inventory.md](./ui_documents/20261230%20react_front_feature_inventory.md) | **INV** — behaviour contract of the React shell to reproduce |
| [ui_documents/20261230 arsenal_ui_inventory.md](./ui_documents/20261230%20arsenal_ui_inventory.md) | **ARS** — inventory of every arsenal UI to reproduce |
| [ui_documents/20261229 dear_imgui_windows11_guide.md](./ui_documents/20261229%20dear_imgui_windows11_guide.md) | background guide (Dear ImGui on Windows 11) |
| [ui_core/README.md](./ui_core/README.md) | **ui_core** — essential UI functionality: shared library, `ui_management`, `ui_compute` |
| [iws_ui/README.md](./iws_ui/README.md) | **iws_ui** — the IWS shell, `iws_ui_core` UI process executable and `iws_api` worker |
| [arsenal_ui/README.md](./arsenal_ui/README.md) | per-arsenal UI modules: contract, template, index |
| [ui_tests/README.md](./ui_tests/README.md) | test suite: targets, how to run, what is covered |
| [ui_size/README.md](./ui_size/README.md) | scaling policy library (`iws_ui_size_lib`) |
| [_source/README.md](./_source/README.md) | read-only upstream sources (imgui, sdl, glfw) and how the build consumes them |

Agents: read PLAN §0 first, then only the task you were given and the sections it cites.

## Layout

```text
IWS_UI/
├── CMakeLists.txt                      top-level CMake project "iws_ui" (PLAN P1.1)
├── CMakePresets.json                   build presets (win-msvc-*, linux-gcc-*, macos-clang-*)
├── build.ps1, build.sh                 configure / build / test wrappers (TECH §5.6)
├── cmake/                              IwsThirdParty / IwsCompileOptions / IwsArsenal / IwsCompute / IwsAssets
├── _source/                            READ-ONLY upstream clones (imgui, sdl, glfw)
├── ui_core/                            ESSENTIAL UI functionality, reusable by any program:
│   ├── include/iws_ui/                 public headers (core, net, api, platform, theme, widgets, markdown, arsenal)
│   ├── src/                            core, net, api, platform, theme, widgets, markdown, arsenal (+ app/standalone_main.cpp)
│   ├── assets/                         design assets (fonts/) copied next to every executable
│   ├── ui_management/                  compute process supervision + IPC (`iws_ui_management_lib`)
│   └── ui_compute/                     compute host framework + generic workers (`markdown`)
├── ui_size/                            automatic scaling policy (`iws_ui_size_lib`)
├── iws_ui/                             IWS customization built on ui_core:
│   ├── src/shell/                      INV §1–§2 shell views, actions, state (private)
│   ├── src/app/                        `iws_ui_core` UI process executable (main.cpp, rc, manifest)
│   └── src/compute/                    `iws_api` compute worker (HTTP + session cookie)
├── arsenal_ui/<arsenal>/               one native UI module per arsenal, built on ui_core
├── ui_tests/                           all tests: core, compute, ui, shell + support harness
├── ui_documents/                       TECH, PLAN and dated reference documents (INV, ARS, guide, process architecture)
├── screenshots/                        visual reference set
├── runtime/                            generated connection.json (written by IWS_System_core)
└── build/                              generated, never committed: build/<preset>/...
```

Build outputs (`build/<preset>/bin/`): `iws_ui_core` (UI process), `iws_ui_compute` (compute host),
`iws_arsenal_<id>_app` (standalone arsenal apps), `iws_ui_core_tests`, `iws_ui_compute_tests`,
`iws_ui_tests`, `iws_ui_shell_tests`, plus `assets/fonts/` and `THIRD_PARTY_NOTICES.md`.

## Quick start

One-button start of the backend and this UI (Rust `iws-system serve` + `iws_ui_core`, signed in from the
printed launch link):

```powershell
cd "IWS_UI\.."
python IWS_System\system_start\start.py     # or double-click IWS_System\system_start\start.cmd
```

Build and test the UI on its own:

```powershell
cd "IWS_UI"
.\build.ps1 -Preset win-msvc-debug -Test            # configure, build, run all tests
.\build.ps1 -Preset win-msvc-debug -Run -- --demo   # run the shell with the ImGui demo window
.\build\win-msvc-debug\bin\iws_ui_core.exe --launch-url "http://127.0.0.1:8787/#token=..."   # sign in with an `iws serve` link
.\build\win-msvc-debug\bin\iws_ui_core.exe --scale 1.25 --screenshot out.png                 # pin the layout scale
.\build\win-msvc-debug\bin\iws_ui_compute.exe --list                                        # workers of the compute host
```

The UI process starts `iws_ui_compute` (built next to it) and runs IWS API / heavy work there; `--no-compute`
keeps everything in-process. Scaling follows the display automatically (`ui_size/UI_SIZE_SCALING.md`).

- System-level tests (CLI, deployment artefacts, HTTP API, launcher, `iws_ui_core` binary):
  `python IWS_System\system_tests\run_tests.py`.
- `build.ps1` finds the Visual Studio C++ toolchain, CMake and Ninja through `vswhere` even when they
  are not on `PATH` (TECH §5.6). Linux/macOS use `./build.sh --preset <name> [--test]`.
- Sign-in options (`TECH §8.2`): `--launch-url`, `IWS_UI_LAUNCH_URL`, `--token-stdin`,
  `IWS_UI_API`, or the auth screen; the API address falls back to `IWS_UI/runtime/connection.json`.

## Stack in one paragraph

C++20, Dear ImGui (vendored source, compiled as static libraries), SDL3 (static, via `add_subdirectory`) for
windows/input/clipboard/dialogs/processes, OpenGL 3.3 core rendering through ImGui's official
`imgui_impl_sdl3` + `imgui_impl_opengl3` backends; CMake ≥ 3.25 + Ninja; no other third-party code unless the
operator approves it (TECH §3.3). GLFW is vendored for reference only and is **not linked** (TECH §3.2).

## Git

`build/` must never be committed. The nested clones in `_source/` need an operator decision on how they are tracked
(`_source/README.md` §3 rule 6, PLAN §2.3 item G-8). Root `.gitignore` ignores:

```gitignore
IWS_UI/build/
```
