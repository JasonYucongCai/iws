# IWS UI — Technical Specification (C++20 · Dear ImGui · SDL3 · OpenGL 3)

| Field | Value |
|---|---|
| Document | `IWS_UI/ui_documents/IWS_UI_TECHNICAL_SPECIFICATION.md` (cited as **TECH §n**) |
| Companion | [IWS_UI_RESTRUCTURE_PLAN.md](./IWS_UI_RESTRUCTURE_PLAN.md) (cited as **PLAN §n**) |
| Behavioural contracts | [React shell inventory](./20261230%20react_front_feature_inventory.md) (**INV §n**) · [Arsenal UI inventory](./20261230%20arsenal_ui_inventory.md) (**ARS §n**) |
| Background | [Dear ImGui on Windows 11 guide](./20261229%20dear_imgui_windows11_guide.md) |
| Vendored sources | [_source/README.md](../_source/README.md) (read-only rules) |
| Status | Normative. Version 1.1, 2026-12-30 |

The words **MUST**, **MUST NOT**, **SHOULD** and **MAY** are used in the RFC 2119 sense.
When this document and an inventory disagree about *behaviour*, the inventory wins.
When they disagree about *implementation* (libraries, layout, build, threading), this document wins.
Any change to a MUST rule is recorded in §19 (decision log) in the same commit.

---

## 1. Goals and non-goals

### 1.1 Goals

1. Replace **both** current UI stacks with one native C++ code base:
   - the IWS shell, today React 19 + TypeScript in `IWS_UI/IWS_UI_system_front` (INV), and
   - the per-arsenal desktop UIs, today PySide6/Qt (plus a few Rust-served HTML pages) (ARS).
2. Cross-platform from day one: Windows 10/11 x64 (primary), Linux x64 (X11 and Wayland), macOS arm64.
3. No Python, Node.js, Qt, browser engine or web server in the UI process.
4. Behavioural parity with INV §1–§6 and ARS §1–§15, verified by automated tests (§12).
5. One shared widget library (`iws_ui`) and one module per arsenal (`arsenal_ui/<arsenal>`), so arsenal UIs reuse
   the same look, services and widgets.
6. Idle CPU close to 0 % (event-driven redraw, §6.2), smooth interaction at 60 fps on integrated GPUs.

### 1.2 Non-goals

- Changing the backend API. The Rust router in `IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs` is the contract (§8).
- Rewriting arsenal *backends* (Python packages, Rust servers, C++ kernels). The UI calls them through the
  integration patterns of §11.4. Small adapter programs inside an arsenal are allowed (§11.5) but are tracked as
  separate, approval-gated work items (PLAN §2.3).
- Mobile/touch layouts below 720 px (INV §4 breakpoints ≤720/≤370). The native window has a minimum size (§9.5).
- A web build (Emscripten). Not excluded by the design, but not planned.

---

## 2. Current system (as-is) — what is being replaced

| Layer | Today | Location | Replaced by |
|---|---|---|---|
| Shell UI | React 19 + Vite + TypeScript, ~3.6 k LOC | `IWS_UI/IWS_UI_system_front/src` | `iws_ui` shell (`iws_ui_core` + `iws_ui_compute` executables) |
| Shell API | axum router (Rust), cookie auth, loopback only | `IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs` | **unchanged** — the C++ shell is a new client |
| Launcher | `iws serve` prints `http://127.0.0.1:8787/#token=<one-time>` and writes `IWS_UI/runtime/connection.json` | `IWS_System/IWS_System_core/src/{main,composition}.rs` | unchanged; the C++ shell accepts the launch URL (§8.2) |
| Arsenal UIs | PySide6 windows, QPainter canvases, QThread workers, ctypes DLLs, QProcess | `IWS_Aresenal/<arsenal>/_representations/**` | `arsenal_ui/<arsenal>` modules (§11) |
| Arsenal web UIs | HTML/JS served by arsenal Rust servers, shown in React iframes | `knowledge_graph`, `news_monitor`, `recursive_improvement`, `multi_agent_constract`, `ZDR_arsenal` | native modules (§11) |
| SI viewer | PySide6, read-only SQLite | `IWS_SI/si_viewer` | optional native module (PLAN Phase 7); the Python viewer stays until the user retires it |

The old stacks keep working until PLAN Phase 9 (decommission, PLAN §11) — the rewrite is **side-by-side**, never in-place.

---

## 3. Technology stack

### 3.1 Chosen stack

| Concern | Choice | Notes |
|---|---|---|
| Language | **C++20** | Same standard as the SI kernel (`IWS_Kernel/SI_protocol/si_core/build.ps1`). No C++23-only features. |
| GUI | **Dear ImGui** (`_source/imgui`) | 1.93.x. Docking branch recommended (§3.4). |
| Platform layer | **SDL3** (`_source/sdl`) | Window, GL context, input, IME, clipboard, DPI, file dialogs, processes, shared objects, PNG/JPG loading, threads/atomics, timers. |
| Renderer | **OpenGL 3.3 core** (macOS: 3.2 core forward-compatible, GLSL 150) via `imgui_impl_opengl3` | Driver-provided. No GLAD/GLEW: ImGui's backend has its own loader; IWS's own GL calls use §7.7. |
| ImGui backends | `imgui_impl_sdl3.cpp` + `imgui_impl_opengl3.cpp`; `imgui_impl_null.cpp` for headless tests | Unmodified upstream files. |
| GLFW | **Not linked** | Kept in `_source/glfw` for reference only. |
| Build | **CMake ≥ 3.25** + **Ninja**, `CMakePresets.json`, `build.ps1` (Windows) / `build.sh` (Linux, macOS) | On this machine: VS 18 Build Tools, MSVC 14.52.37025, bundled CMake 4.3.1-msvc1 and Ninja 1.13.2 (not on PATH — `build.ps1` finds them, §5.6). |
| Compilers | MSVC 14.4x+ (VS 2022/18), Clang ≥ 17, GCC ≥ 13, AppleClang ≥ 15 | |
| SQLite (only where §7.9 allows) | System library: `winsqlite3.lib` on Windows (as the SI kernel does), `SQLite::SQLite3` elsewhere | Never vendored. |
| JSON, HTTP/1.1 client, Markdown, icons, plots, graph layout | **In-house** in `iws_ui` (§10) | Keeps `_source` to the three approved clones. |

### 3.2 Why SDL3 + OpenGL 3 (and not GLFW, Win32/DX11 or SDL_GPU)

- **SDL3 over GLFW** (user decision): actively maintained; besides windowing it gives us, cross-platform and
  already vendored, the services the arsenal UIs need: `SDL_CreateProcess` (replaces `QProcess`),
  `SDL_LoadObject` (replaces `ctypes`), `SDL_ShowOpenFileDialog`/`SDL_ShowSaveFileDialog`/`SDL_ShowOpenFolderDialog`,
  `SDL_LoadPNG`/`SDL_LoadJPG`/`SDL_SavePNG`, `SDL_OpenURL`, `SDL_GetPrefPath`, IME text input, clipboard,
  per-display content scale, threads, atomics and condition variables. GLFW would need extra libraries for each.
- **Win32 + DX11** is Windows-only — rejected by the cross-platform goal.
- **OpenGL 3.3** over `imgui_impl_sdlgpu3`: SDL_GPU needs pre-compiled shaders per backend (SPIR-V/DXIL/MSL) and a
  shader cross-compiler that is not vendored. Our custom 3-D views (§10.4 `MeshViewer3D`) are simple and
  GL 3.3 is universally available. The renderer is isolated behind `iws::ui::render` (§7.7) so a later switch to
  `imgui_impl_sdlgpu3` (e.g. for macOS/Metal when Apple removes GL) only touches that folder.

### 3.3 Third-party policy

1. The **only** third-party code is in `_source/{imgui,sdl}` (and `glfw`, unused). Rules: `_source/README.md`.
2. Agents **MUST NOT** add, vendor, download, `FetchContent`, `vcpkg install` or copy-paste third-party code.
3. Deferred requests (operator decision; until approved, use the in-house fallback named in §10):

   | Library | License | Would replace | In-house fallback (MUST be used until approved) |
   |---|---|---|---|
   | ImPlot | MIT | `Plot2D` | `iws::ui::widgets::Plot2D` (§10.4) |
   | imnodes | MIT | node editor for `multi_agent_constract`, financial target graph | `GraphCanvas` editing mode (§10.4) |
   | md4c | MIT | Markdown parser | `iws::ui::markdown` parser (§10.5) |
   | nanosvg / lunasvg | zlib / MIT | SVG drawings (FreeCAD sheets, x301 drawing) | show the PNG export of the same drawing; "Open externally" via `SDL_OpenURL` |
   | ImGuiColorTextEdit | MIT | chip_design code editor | `arsenal_ui/chip_design` `CodeEditor` (§10.6) |
   | FreeType | FTL / GPLv2 | stb_truetype rasterizer | stb_truetype (inside ImGui) |

4. Assets are not code, but are still third-party: fonts (§9.2) are copied into `ui_core/assets/fonts/` **by the
   operator only**, each with its license file next to it.

### 3.4 Dear ImGui branch

- The code **MUST** compile against both `master` and `docking`. Docking-only code is wrapped in
  `#ifdef IMGUI_HAS_DOCK` (defined by `imgui.h` on the docking branch).
- With docking: the shell uses one `DockSpaceOverViewport` *only inside arsenal pages* (workbench-style panels, as the
  Qt docks in ARS §1). The shell's own three-column layout (INV §1) is **fixed** and does not use docking.
- Multi-viewport (`ImGuiConfigFlags_ViewportsEnable`) is **off**. It complicates GL context sharing and tests.
- Recommended operator pin: `v1.93.1-docking`; SDL `release-3.4.22` (`_source/README.md` §4). Both tags exist
  in the local clones.

---

## 4. Repository layout and ownership

The CMake project root is `IWS_UI/`. `ui_core/` holds only the **essential, program-independent**
functionality; the IWS shell, its executables, the arsenal modules, the tests and the documents are
built around it at the `IWS_UI/` level.

```text
IWS_UI/
├── README.md                              index of the UI platform (start here)
├── CMakeLists.txt                         top-level project "iws_ui": sub-dirs, registries, exe links [Phase 1]
├── CMakePresets.json                      presets of §5.2                                        [Phase 1]
├── build.ps1 / build.sh                   wrappers of §5.6                                       [Phase 1]
├── cmake/
│   ├── IwsCompileOptions.cmake            iws_apply_compile_options(<target>)                    [Phase 1]
│   ├── IwsThirdParty.cmake                iws_imgui_* targets, SDL add_subdirectory             [Phase 1]
│   ├── IwsArsenal.cmake                   iws_add_arsenal_ui(...) (§11.3)                        [Phase 1]
│   ├── IwsCompute.cmake                   iws_add_compute_worker / host / registry               [Phase 10]
│   └── IwsAssets.cmake                    copy assets next to executables                        [Phase 1]
├── _source/                               READ-ONLY upstream clones (imgui, sdl, glfw) + README.md
├── ui_documents/                          all reference documents:
│   ├── IWS_UI_TECHNICAL_SPECIFICATION.md  this document (TECH)
│   ├── IWS_UI_RESTRUCTURE_PLAN.md         phased work plan (PLAN)
│   ├── UI_PROCESS_ARCHITECTURE.md         UI process + compute processes (Phase 10)
│   ├── 20261229 dear_imgui_windows11_guide.md
│   ├── 20261230 react_front_feature_inventory.md   (INV)
│   └── 20261230 arsenal_ui_inventory.md            (ARS)
├── ui_size/                               automatic scaling policy (iws_ui_size_lib)            [Phase 10]
├── ui_core/                               ESSENTIAL, program-independent UI functionality
│   ├── README.md
│   ├── CMakeLists.txt                     iws_ui_core_lib / widgets / arsenal_api + ui_management + ui_compute
│   ├── include/iws_ui/                    PUBLIC headers (used by iws_ui, arsenal_ui and other programs)
│   │   ├── iws_imconfig.h                 IMGUI_USER_CONFIG (§5.4)
│   │   ├── core/        result.h, json.h, log.h, strings.h, uuid.h, time.h, settings.h, job_queue.h
│   │   ├── net/         http_client.h, url.h, cookie_jar.h
│   │   ├── api/         iws_api.h, api_types.h, api_validate.h          (INV §3)
│   │   ├── platform/    app.h, window.h, process.h, shared_library.h, file_dialog.h, clipboard.h, image_loader.h
│   │   ├── render/      texture.h, gl_api.h, offscreen_target.h
│   │   ├── theme/       tokens.h, theme.h, fonts.h, icons.h
│   │   ├── widgets/     *.h  (catalog §10)
│   │   ├── markdown/    markdown.h, markdown_view.h
│   │   ├── data/        sqlite_readonly.h                                (§7.9)
│   │   └── arsenal/     arsenal_module.h, arsenal_context.h, bridge_client.h (§11)
│   ├── src/                               implementation, same sub-folders as include/, plus:
│   │   └── app/         standalone_main.cpp (generic standalone arsenal app entry point, §11.6)
│   ├── assets/
│   │   ├── fonts/       IBMPlexSans-*.ttf, IBMPlexMono-*.ttf, OFL.txt (operator-provided, §9.2)
│   │   └── README.md    asset provenance table
│   ├── ui_management/                     compute supervision + IPC (library)                   [Phase 10]
│   └── ui_compute/                        compute host framework + generic workers              [Phase 10]
├── iws_ui/                                IWS customization built on ui_core
│   ├── README.md
│   ├── CMakeLists.txt
│   └── src/
│       ├── shell/       shell_state.*, shell_actions.*, shell_views_*.cpp (INV §1–§2) — PRIVATE
│       ├── app/         main.cpp, iws_ui.rc + manifest → iws_ui_core (UI process)
│       └── compute/     iws_api_worker.cpp → worker "iws_api"
├── arsenal_ui/                            per-arsenal modules built on ui_core
│   ├── README.md                          module contract summary + index of arsenals
│   ├── ARSENAL_UI_SETUP_NOTE.md           how arsenal wedges are organised (does not follow the spec tree)
│   ├── CMakeLists.txt                     add_subdirectory for each enabled arsenal
│   └── <arsenal>/                         one folder per arsenal that has a UI (§11.2)
│       ├── README.md                      scope, sources (ARS §n), widgets, backend pattern, tests
│       ├── CMakeLists.txt                 iws_add_arsenal_ui(...)                              [when started]
│       ├── src/                           module.cpp + views + arsenal-specific widgets
│       └── tests/
├── ui_tests/                              ALL tests (§12): iws_ui_core_tests, iws_ui_compute_tests, iws_ui_tests, iws_ui_shell_tests
│   ├── README.md                          how to run and what each target covers
│   ├── CMakeLists.txt
│   ├── support/                           iws_test.h, test_main.cpp, ui_driver.*, mock_http_server.*
│   ├── core/                              test_core.cpp, test_api.cpp, test_ui_size.cpp, test_compute.cpp
│   ├── ui/                                test_theme.cpp, test_widgets.cpp, test_markdown.cpp
│   └── shell/                             test_shell.cpp (INV §1–§2 with the mock backend)
└── build/                                 generated (git-ignored): build/<preset>/...
```

Outside `IWS_UI` (not part of the CMake project):

- `IWS_System/system_start/start.py` + `start.cmd`: one-button operator launcher — runs
  `iws-system serve`, reads the printed launch link and starts
  `iws_ui_core --api <origin> --launch-url <link> --compute <iws_ui_compute>`.
- `IWS_System/system_tests/`: Python `unittest` system-level tests (CLI, deployment artefacts, isolated
  `serve` HTTP contract, launcher, `iws_ui_core` binary, `iws_ui_compute` host).

Ownership rules:

| Path | Who changes it | Rule |
|---|---|---|
| `_source/**` | operator only | read-only (`_source/README.md`) |
| `ui_documents/**` | operator / agent | PLAN and TECH live here since 2026-12-30 |
| `ui_tests/**` | any task | all tests; targets `iws_ui_core_tests`, `iws_ui_compute_tests`, `iws_ui_tests`, `iws_ui_shell_tests` |
| `ui_core/include/iws_ui/**` | any task, but it is a **public API** | changes need updated callers in the same commit |
| `ui_core/**` | any task | essential UI functionality only — no IWS shell, arsenal or test code |
| `iws_ui/src/shell/**` | shell tasks | never included by `arsenal_ui` or `ui_core` |
| `iws_ui/**`, `arsenal_ui/**` | their tasks | build on `ui_core`; no `ui_core` changes without updating callers |
| `arsenal_ui/<a>/**` | that arsenal's tasks | MUST NOT include another arsenal's `src/` |
| `ui_core/assets/fonts/**` | operator | binaries with licenses |
| `build/**` | generated | never committed |
| anything outside `IWS_UI` | **approval-gated** (PLAN §2.3) | e.g. arsenal bridge adapters, `IWS_System_core` launch flag |

---

## 5. Build, compilation and linkage

### 5.1 CMake project

- Top-level `IWS_UI/CMakeLists.txt`: `cmake_minimum_required(VERSION 3.25)` (3.25 is needed for
  `add_subdirectory(... SYSTEM)`), `project(iws_ui LANGUAGES C CXX VERSION 0.1.0)` (`C` is required by
  SDL). It adds `ui_size`, `ui_core`, `iws_ui`, `arsenal_ui` (optional) and `ui_tests`, generates the
  arsenal and compute registries, and builds the two aggregating executables (`iws_ui_core` links the
  shell, the arsenal modules and the registry; `iws_ui_compute` links every registered worker).
- `set(CMAKE_CXX_STANDARD 20)`, `CMAKE_CXX_STANDARD_REQUIRED ON`, `CMAKE_CXX_EXTENSIONS OFF`.
- `set(CMAKE_EXPORT_COMPILE_COMMANDS ON)` (clangd/IntelliSense).
- In-source builds are rejected: `if(CMAKE_SOURCE_DIR STREQUAL CMAKE_BINARY_DIR) message(FATAL_ERROR ...)`.
- `CMAKE_RUNTIME_OUTPUT_DIRECTORY = ${CMAKE_BINARY_DIR}/bin`, `CMAKE_LIBRARY_OUTPUT_DIRECTORY` and
  `CMAKE_ARCHIVE_OUTPUT_DIRECTORY = ${CMAKE_BINARY_DIR}/lib`.
- Options:

  | Option | Default | Effect |
  |---|---|---|
  | `IWS_UI_BUILD_TESTS` | `ON` | build test executables, `enable_testing()` |
  | `IWS_UI_BUILD_ARSENALS` | `ON` | `add_subdirectory(arsenal_ui)` |
  | `IWS_UI_ARSENAL_<ID>` | `ON` for modules that exist | per-arsenal switch, `<ID>` upper-case (e.g. `IWS_UI_ARSENAL_X301_ARSENAL`) |
  | `IWS_UI_WARNINGS_AS_ERRORS` | `ON` | `/WX` / `-Werror` on IWS targets only |
  | `IWS_UI_SANITIZE` | `OFF` | ASan (`/fsanitize=address` or `-fsanitize=address,undefined`) |
  | `IWS_UI_IMGUI_DEMO` | `ON` in Debug | compiles `imgui_demo.cpp`; `--demo` CLI flag opens it |

### 5.2 Presets (`CMakePresets.json`, schema version 6)

| Configure preset | Generator | Toolchain | Build type | Binary dir |
|---|---|---|---|---|
| `win-msvc-debug` | Ninja | `cl` (from `vcvars64.bat`) | Debug | `build/win-msvc-debug` |
| `win-msvc-release` | Ninja | `cl` | Release (with PDBs, §5.5) | `build/win-msvc-release` |
| `linux-gcc-debug` / `linux-gcc-release` | Ninja | `gcc`/`g++` | Debug / Release | `build/linux-gcc-*` |
| `linux-clang-debug` | Ninja | `clang`/`clang++` | Debug | `build/linux-clang-debug` |
| `macos-clang-debug` / `macos-clang-release` | Ninja | AppleClang | Debug / Release | `build/macos-*`; `CMAKE_OSX_ARCHITECTURES=arm64`, `CMAKE_OSX_DEPLOYMENT_TARGET=12.0` |

Matching build and test presets (`ctest --preset <name>`) exist for every configure preset.

### 5.3 Third-party targets (`cmake/IwsThirdParty.cmake`)

`set(IWS_UI_SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/_source)`.

**SDL3** — built from source, statically:

```cmake
set(SDL_STATIC ON  CACHE BOOL "" FORCE)
set(SDL_SHARED OFF CACHE BOOL "" FORCE)
set(SDL_TEST_LIBRARY OFF CACHE BOOL "" FORCE)
set(SDL_TESTS OFF CACHE BOOL "" FORCE)
set(SDL_EXAMPLES OFF CACHE BOOL "" FORCE)
set(SDL_INSTALL OFF CACHE BOOL "" FORCE)
add_subdirectory(${IWS_UI_SOURCE_DIR}/sdl ${CMAKE_BINARY_DIR}/_deps/sdl EXCLUDE_FROM_ALL SYSTEM)
# provides SDL3::SDL3-static (and SDL3::Headers)
```

SDL is compiled with SDL's own flags; `iws_apply_compile_options` (§5.5) is **never** applied to SDL or ImGui.
SDL's CMake target carries its system link dependencies (Windows: `setupapi winmm imm32 version ole32 oleaut32
gdi32 user32 shell32 advapi32 cfgmgr32 uuid` …; Linux: `dl pthread m`, X11/Wayland are loaded dynamically).

**Dear ImGui** — three static libraries, sources listed explicitly (never `file(GLOB)` inside `_source`):

| Target | Sources (relative to `_source/imgui`) | Public include dirs | Links |
|---|---|---|---|
| `iws_imgui_core` | `imgui.cpp imgui_draw.cpp imgui_tables.cpp imgui_widgets.cpp misc/cpp/imgui_stdlib.cpp` (+ `imgui_demo.cpp` if `IWS_UI_IMGUI_DEMO`) | `.` , `misc/cpp`, `ui_core/include` (for the user config) | – |
| `iws_imgui_sdl3_gl3` | `backends/imgui_impl_sdl3.cpp backends/imgui_impl_opengl3.cpp` | `backends` | `iws_imgui_core`, `SDL3::SDL3-static`, `OpenGL::GL` (Windows: `opengl32`) |
| `iws_imgui_null` | `backends/imgui_impl_null.cpp` | `backends` | `iws_imgui_core` |

- Public compile definition on `iws_imgui_core`: `IMGUI_USER_CONFIG="iws_ui/iws_imconfig.h"` (quoted form via
  `target_compile_definitions(iws_imgui_core PUBLIC "IMGUI_USER_CONFIG=\"iws_ui/iws_imconfig.h\"")`).
- Mark the include dirs `SYSTEM` so `/W4 /WX` on IWS code does not fail on upstream headers.
- **One-definition rule:** an executable links `iws_imgui_core` exactly once, plus exactly one of
  `iws_imgui_sdl3_gl3` (applications) or `iws_imgui_null` (headless tests). No IWS target lists ImGui `.cpp` files.
- `find_package(OpenGL REQUIRED)` provides `OpenGL::GL`. On macOS add `-DGL_SILENCE_DEPRECATION`.

### 5.4 `ui_core/include/iws_ui/iws_imconfig.h`

```cpp
#pragma once
// Injected through IMGUI_USER_CONFIG. Never edit _source/imgui/imconfig.h.
#define IMGUI_DISABLE_OBSOLETE_FUNCTIONS   // fail fast on deprecated API
#define IMGUI_USE_WCHAR32                  // full Unicode (CJK, emoji, math symbols) in fonts and input
#define IMGUI_DEFINE_MATH_OPERATORS        // ImVec2 arithmetic in IWS widgets
namespace iws::ui::detail { [[noreturn]] void imgui_assert_failed(const char* expr, const char* file, int line); }
#define IM_ASSERT(_EXPR) ((_EXPR) ? (void)0 : ::iws::ui::detail::imgui_assert_failed(#_EXPR, __FILE__, __LINE__))
```

`imgui_assert_failed` is defined in `ui_core/src/core/log.cpp`; it logs, flushes the log file and calls `std::abort()`.
It must be linkable from `iws_imgui_core`; therefore `iws_imgui_core` links a tiny `iws_ui_assert` object library
(`ui_core/src/core/imgui_assert.cpp`) that has no other dependencies.

### 5.5 IWS compile options (`iws_apply_compile_options(<target>)`)

| Toolchain | Flags |
|---|---|
| MSVC | `/W4 /permissive- /utf-8 /Zc:__cplusplus /Zc:preprocessor /EHsc /bigobj` (+`/WX`); defines `NOMINMAX WIN32_LEAN_AND_MEAN UNICODE _UNICODE _CRT_SECURE_NO_WARNINGS` |
| GCC/Clang | `-Wall -Wextra -Wpedantic -Wshadow -Wconversion -Wno-sign-conversion -fvisibility=hidden` (+`-Werror`) |
| All | `IWS_UI_VERSION="${PROJECT_VERSION}"`, `$<$<CONFIG:Debug>:IWS_UI_DEBUG=1>` |

- MSVC runtime: `CMAKE_MSVC_RUNTIME_LIBRARY = MultiThreaded$<$<CONFIG:Debug>:Debug>DLL` (`/MD`, `/MDd`) for **all**
  targets including SDL and ImGui — mixing runtimes is a link error. Matches the SI kernel (`/MD`).
- Release: `/O2 /Zi` + linker `/DEBUG /OPT:REF /OPT:ICF` (PDB kept next to the exe); GCC/Clang `-O2 -g`.
- Exceptions are enabled. They **MUST NOT** cross a C ABI boundary (§11.4 C) or escape a worker job (§6.3).
- RTTI stays enabled (compiler default); IWS code should not depend on `dynamic_cast`.

### 5.6 `build.ps1` / `build.sh`

Interface (both scripts, same flags):

```text
.\build.ps1 [-Preset win-msvc-debug] [-Target <cmake target>|all] [-Test] [-Clean] [-Run] [-- <args for iws_ui>]
./build.sh  [--preset linux-gcc-debug] [--target ...] [--test] [--clean] [--run] [-- <args>]
```

`build.ps1` MUST, like `IWS_Kernel/SI_protocol/si_core/build.ps1` and `chip_design/_tools/GDS_layout/build.ps1`:

1. Find `vcvars64.bat` with `vswhere.exe -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64`.
2. Find `cmake.exe` and `ninja.exe`: first on `PATH`, else in
   `<VS install>\Common7\IDE\CommonExtensions\Microsoft\CMake\{CMake\bin,Ninja}`.
3. Run configure, build and (with `-Test`) `ctest --preset <preset> --output-on-failure` **in one `cmd.exe /c` call**
   after `call vcvars64.bat`, because the MSVC environment does not persist between processes.
4. `-Clean` deletes `build/<preset>` only.
5. After building, verify `_source` is clean (`git -C _source/<d> status --porcelain` prints nothing); warn otherwise.
6. Exit non-zero on any failure.

### 5.7 Linkage graph (all IWS libraries are STATIC)

```text
iws_ui_size_lib      automatic scaling policy (ui_size/)            ── no ImGui, no SDL
iws_ui_core_lib      ui_core/ src/{core,net,api}      ── links: SDL3::SDL3-static (threads, process, loadso,
                                                               iostream only), ws2_32 (Win), iws_ui_size_lib
iws_ui_widgets_lib   ui_core/ src/{theme,widgets,markdown,platform} ── links: iws_ui_core_lib, iws_imgui_core
iws_ui_arsenal_api   ui_core/ src/arsenal (module interface, generic module) ── links: iws_ui_widgets_lib
iws_ui_management_lib ui_core/ui_management (pool, protocol, client) ── links: iws_ui_core_lib
iws_ui_compute_host_lib ui_core/ui_compute (worker_host.cpp) ── links: iws_ui_core_lib
iws_ui_shell_lib     iws_ui/ src/shell (PRIVATE)      ── links: iws_ui_arsenal_api, iws_ui_management_lib
iws_arsenal_<id>     arsenal_ui/<id>/src               ── links: iws_ui_arsenal_api (+ its native backend, §11.4)
iws_ui_core (exe)    iws_ui/ src/app/main.cpp          ── links: iws_ui_shell_lib, all enabled iws_arsenal_<id>,
                                                               iws_imgui_sdl3_gl3, generated arsenal_registry.cpp
iws_compute_worker_<id> one worker (STATIC)  ── links: iws_ui_core_lib (+ worker libraries); markdown lives in
                                                 ui_core/ui_compute/workers, iws_api in iws_ui/src/compute
iws_ui_compute (exe) ui_core/ui_compute/src/host_main.cpp + generated compute_registry.cpp + every worker
                                                 ── links: iws_ui_compute_host_lib
iws_arsenal_<id>_app (exe, optional standalone) ── links: iws_arsenal_<id>, iws_ui_widgets_lib, iws_imgui_sdl3_gl3,
                                                               ui_core/src/app/standalone_main.cpp
iws_ui_core_tests    (exe)  ── iws_ui_core_lib + ui_tests/core
iws_ui_compute_tests (exe)  ── iws_ui_management_lib + iws_ui_compute_host_lib + ui_tests/core/test_compute.cpp
iws_ui_tests         (exe)  ── iws_ui_widgets_lib + iws_imgui_null + ui_tests/ui
iws_ui_shell_tests   (exe)  ── iws_ui_shell_lib + iws_imgui_null (+ GL backend for Window symbols) + ui_tests/shell
iws_arsenal_<id>_tests (exe) ── iws_arsenal_<id> + iws_imgui_null + arsenal tests
```

Static linking avoids sharing the ImGui context and allocator across DLL boundaries. Arsenal modules are **never**
built as DLL plugins. Native arsenal *backends* (C ABI) are loaded at run time with `SDL_LoadObject` (§11.4 C), so
the UI builds and starts even when an arsenal backend has not been built.

### 5.8 Executables, entry point and output layout

- `main.cpp` includes `<SDL3/SDL_main.h>` and defines `int main(int argc, char** argv)`; SDL maps it to
  `WinMain`/`wWinMain` on Windows (argv converted to UTF-8).
- `set_target_properties(iws_ui_core PROPERTIES WIN32_EXECUTABLE $<CONFIG:Release> MACOSX_BUNDLE ON)`: no console window
  in Release on Windows; Debug keeps the console for logs. `--console` in Release calls `AttachConsole(ATTACH_PARENT_PROCESS)`.
- `iws_ui_compute` is built as a console-subsystem program because its stdin/stdout carry the compute
  protocol; it never creates a window, and its standard streams are pipes created by the UI process.
- Windows resources: `iws_ui/src/app/iws_ui.rc` (version info, `InternalName`/`OriginalFilename`
  `iws_ui_core`) and an application manifest declaring `PerMonitorV2` DPI awareness and UTF-8 active
  code page (`<activeCodePage>UTF-8</activeCodePage>`).
- Linux/macOS: `BUILD_RPATH`/`INSTALL_RPATH` `$ORIGIN` / `@executable_path` (needed only for run-time-loaded
  arsenal backends placed next to the executable).
- Output after build (`cmake/IwsAssets.cmake` copies with `add_custom_command(POST_BUILD ... copy_directory_if_different)`),
  with the build directory under the project root `IWS_UI/build/<preset>/`:

  ```text
  build/<preset>/bin/
  ├── iws_ui_core(.exe)   iws_ui_compute(.exe)   iws_arsenal_<id>_app(.exe)   *_tests(.exe)
  ├── assets/fonts/*.ttf          (from ui_core/assets/fonts; fallback _source/imgui/misc/fonts/{Roboto-Medium,Cousine-Regular}.ttf)
  └── THIRD_PARTY_NOTICES.md      (generated: imgui/LICENSE.txt, sdl/LICENSE.txt, font licenses)
  ```

- Asset lookup at run time: `SDL_GetBasePath()` + `assets/`; override with `IWS_UI_ASSETS`.

### 5.9 Packaging (later, PLAN Phase 8)

`cmake --install` into `dist/iws_ui/` with the layout above; Windows zip, Linux tarball, macOS `.app`. No installer.

---

## 6. Runtime architecture

### 6.1 Process model

Two kinds of process (details: [UI_PROCESS_ARCHITECTURE.md](./UI_PROCESS_ARCHITECTURE.md)):

- **UI process** `iws_ui_core` (other programs: `iws_ui_core_<program>`): one SDL window, one GL context,
one ImGui context, **one UI thread** (the main thread). It does only what must happen on the UI thread —
window, input, layout, ImGui state, drawing — and never blocks on HTTP, parsing or files.
- **Compute processes** `iws_ui_compute` (other programs: `iws_ui_compute_<program>`): supervise-and-restart
  children hosting workers (`iws_api`, `markdown`, ...) that speak compute protocol v1 (JSON lines on
  stdin/stdout). Spawned and supervised by the UI process through `ui_management::ComputePool`.

`JobQueue` worker threads inside the UI process still exist for short, non-blocking work and for
result marshalling; child processes of arsenal bridges (§7.5) are unchanged. If no compute host is
available (`--no-compute`, missing executable, failed handshake) the shell falls back to
in-process I/O and still starts.

### 6.2 Main loop (event-driven)

```text
init: SDL_Init(SDL_INIT_VIDEO | SDL_INIT_EVENTS) → GL attributes (§7.1) → window → context → ImGui → fonts/theme → shell
loop:
  wait = app.needs_continuous_redraw() ? 0 : (has_pending_jobs ? 100 ms : 500 ms)
  SDL_WaitEventTimeout(&e, wait); then drain with SDL_PollEvent → ImGui_ImplSDL3_ProcessEvent
  if SDL_EVENT_QUIT / window close → request shutdown (ask modules: can_close())
  jobs.drain_completions()           // run completion callbacks on the UI thread (§6.3)
  timers.tick(now)                   // polling schedules (§8.6)
  if minimized → SDL_Delay(10); continue
  ImGui_ImplOpenGL3_NewFrame(); ImGui_ImplSDL3_NewFrame(); ImGui::NewFrame();
  shell.draw()                       // all UI code
  ImGui::Render(); glViewport/glClear; ImGui_ImplOpenGL3_RenderDrawData(ImGui::GetDrawData()); SDL_GL_SwapWindow
  frames_left_after_input = 2        // ImGui needs ≥2 frames to settle after input
```

- `needs_continuous_redraw()` is true while: any animation runs (§9.6), a mouse button is held, text input is
  active with a blinking cursor (≤ 2 Hz is enough), a 3-D view is being orbited, or a widget calls
  `iws::ui::request_redraw()`.
- Workers wake the loop with `SDL_PushEvent` of a registered user event (`SDL_RegisterEvents(1)`).
- **Never block the loop.** HTTP, subprocess supervision and parsing go through `ComputePool`
  (compute processes, §6.1 / UI_PROCESS_ARCHITECTURE.md) or a `JobQueue` job; the fold-back always
  happens in `jobs.drain_completions()` on the UI thread. `IwsApi` forwards to the `iws_api` worker
  through an installed `IwsApiTransport`, so existing call sites are unchanged.
- `MarkdownView` caches parse results (64 entries, keyed by source content) so redrawing unchanged
  chat messages does not re-parse them every frame.
- VSync on (`SDL_GL_SetSwapInterval(1)`; fall back to 0 on failure).

### 6.3 Jobs and threading (`iws_ui/core/job_queue.h`)

- `JobQueue` owns a fixed worker pool (`max(2, min(8, hardware_concurrency))`) built on `std::thread` with an
  in-house `iws::core::StopToken` (shared atomic flag). Do not use `std::jthread`/`std::stop_token`: AppleClang 15's
  libc++ does not provide them.
- `template<class T> JobHandle<T> submit(std::function<Result<T>(const StopToken&)> work, std::function<void(Result<T>)> on_done)`.
  `work` runs on a worker; `on_done` is queued and runs **on the UI thread** during `drain_completions()`.
- **Hard rule:** no ImGui, GL, `SDL_Window` or shell-state access from `work`. (Same rule as the PySide6 memory note:
  widget access from a worker crashes.) Debug builds assert `is_ui_thread()` in every widget entry point and in
  `ShellState` mutators.
- Exceptions thrown by `work` are caught and converted to `Result::error(code="UI_JOB_EXCEPTION")`.
- Cancellation: `JobHandle::cancel()` sets the stop token; network calls check it between reads.
- **Stale results** (INV §1 "generation numbers"): every async read that targets a selection carries
  `{generation, session_id}`; `on_done` compares with current state and drops stale results. A helper
  `Generation` counter type is provided in `core/job_queue.h`.

### 6.4 State management

- Shell state is a plain struct `ShellState` (fields of INV §1 "Global state") owned by `Shell`.
  Views read it and call **actions** (`ShellActions::send_message(...)`, `select_session(...)`), which mutate state
  and submit jobs. No view mutates state directly except local UI-only fields (text buffers, open flags).
- Arsenal modules own their own state struct; they never touch `ShellState`. They interact with the shell through
  `ArsenalContext` (§11.1).
- `std::string` is UTF-8 everywhere. `std::filesystem::path` is created with `iws::core::path_from_utf8()` and
  converted with `path_to_utf8()` (on Windows `std::filesystem::path(std::u8string)`), never from narrow ANSI strings.

### 6.5 Errors and logging

- `iws::core::Result<T>`: `std::variant<T, Error>`-like type with `Error{std::string code; std::string message; int http_status;}`.
  Codes reuse backend codes (`UI_AUTH_REQUIRED`, `API_RESPONSE_INVALID`, …) and IWS-local codes prefixed `UI_`.
- Logging: `IWS_LOG_{DEBUG,INFO,WARN,ERROR}(fmt, ...)` → stderr + rotating file
  `<pref path>/logs/iws_ui_core.log` (2 × 4 MiB). Thread-safe. **Never** log tokens, cookies, API keys, message
  content or capability input (log lengths/ids instead).

### 6.6 Persistence

- Pref directory: `SDL_GetPrefPath("IWS", "iws_ui")`.
- `imgui.ini` (window/dock layout) there; `io.IniFilename` points to it. `--reset-layout` deletes it.
- `iws_ui_settings.json`: API base URL, last view, window size/position/maximized, UI scale, theme. Never secrets.
- The session cookie is kept **in memory only**; a restart needs a new launch link or the configured sign-in token
  (decision D-07, §19).

---

## 7. Platform and render layer (`iws_ui/platform`, `iws_ui/render`)

### 7.1 Window and GL context

- GL attributes before window creation (as `_source/imgui/examples/example_sdl3_opengl3/main.cpp`):
  Windows/Linux `3.3 CORE`, GLSL `"#version 330 core"`; macOS `3.2 CORE + FORWARD_COMPATIBLE`, GLSL `"#version 150"`.
  `DOUBLEBUFFER 1`, `DEPTH_SIZE 24`, `STENCIL_SIZE 8`.
- Window flags: `SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIDDEN | SDL_WINDOW_HIGH_PIXEL_DENSITY`;
  show after the first frame is rendered (no white flash). Title `"IWS — Information Welfare System"`.
- Default size: computed by `IWS_UI/ui_size` (`default_window_size`: 1440×900 × auto scale, capped to
  90 % of the usable work area); minimum: `minimum_window_size` (960×600 × layout scale) through
  `Window::apply_minimum_layout_size(layout_scale)`. `--width/--height` override the size in points.
- If GL 3.3 context creation fails: show `SDL_ShowSimpleMessageBox` with the GL error and the driver hint, exit code 3.

### 7.2 DPI and scaling

All automatic scaling is defined by [`IWS_UI/ui_size/UI_SIZE_SCALING.md`](../ui_size/UI_SIZE_SCALING.md)
(`iws::size`, library `iws_ui_size_lib`):

- `platform::Window` reads the hosting display into `iws::size::DisplayMetrics` (`SDL_GetDisplayContentScale`,
  `SDL_GetCurrentDisplayMode` pixels, `SDL_GetDisplayUsableBounds`) and refreshes it on display-scale,
  display-change, move and resize events.
- `Shell::update_scale()` computes one `layout_scale` per frame from
  `compute_scale(display, WindowMetrics{logical size}, user_zoom, policy)`: resolution factor divided by
  the OS content scale (never below 1.0), a bounded window factor (0.85 … 1.20), user zoom (0.75 … 2.0),
  clamped to 0.60 … 3.0. When it changes by more than 0.002 the shell calls `theme::apply(layout_scale)`
  and `Window::apply_minimum_layout_size(layout_scale)`.
- `theme::apply(layout_scale)` resets `ImGuiStyle`, keeps `ScaleAllSizes(1)`, sets
  `style.FontScaleMain = layout_scale` and `style.FontScaleDpi = 1` (the OS content scale is already in
  the layout scale, so nothing is counted twice), and writes every style value as `theme::dp(token)`.
- `theme::dp(x) = x * layout_scale`; `theme::scale()` returns the layout scale. Font sizes passed to
  `ImGui::PushFont(font, size)` stay **unscaled** (ImGui applies `FontScaleMain` itself).
- Windows and breakpoints are compared in **design units** (`points / layout_scale`) so a scaled window
  keeps the INV §9.5 composition.
- User zoom (`Ctrl +/-/0`, `--scale <f>`, `IWS_UI_SCALE`) adjusts `user_zoom` and is persisted as
  `ui.zoom` in `iws_ui_settings.json`.

### 7.3 Input, text and IME

- `io.ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard` (docking: `| ImGuiConfigFlags_DockingEnable`).
- IME: handled by `imgui_impl_sdl3` (`SDL_StartTextInput` when an InputText is active).
- Clipboard: ImGui default via the SDL3 backend. `platform/clipboard.h` wraps `SDL_SetClipboardText` for buttons.
- Drag and drop of files (`SDL_EVENT_DROP_FILE`) is forwarded to the focused module via `ArsenalModule::on_file_drop`.

### 7.4 File dialogs and URLs

- `platform/file_dialog.h`: async wrappers over `SDL_ShowOpenFileDialog`, `SDL_ShowSaveFileDialog`,
  `SDL_ShowOpenFolderDialog`; the SDL callback may run on another thread, so the wrapper posts the result to the
  UI-thread queue (§6.3).
- `SDL_OpenURL` only for `http`, `https`, `mailto` and local `file:` paths the user clicked explicitly.

### 7.5 Child processes (`platform/process.h`) — replaces `QProcess`/`subprocess`

- Built on `SDL_CreateProcessWithProperties` with `SDL_PROP_PROCESS_CREATE_ARGS_POINTER`,
  `..._ENVIRONMENT_POINTER`, `..._WORKING_DIRECTORY_STRING`, `..._STDIN/STDOUT/STDERR_NUMBER = SDL_PROCESS_STDIO_APP`,
  `..._BACKGROUND_BOOLEAN` as needed.
- `ProcessRunner` reads stdout/stderr on worker threads line by line and delivers `on_line`, `on_exit(code)` on the UI thread;
  `kill(force)`, timeout, max captured bytes (default 8 MiB per stream, then truncated with a marker).
- Arguments are always an argv array — never a shell command string.
- Executable discovery helpers: `find_on_path(name)`, `find_freecad()` (env `FREECAD_BIN`, then
  `C:\Program Files\FreeCAD*\bin`, `/usr/bin/freecad*`, `/Applications/FreeCAD.app`) — mirrors ARS §3.

### 7.6 Shared libraries (`platform/shared_library.h`) — replaces `ctypes`

- `SharedLibrary::open(path)` → `SDL_LoadObject`; `symbol<Fn>(name)` → `SDL_LoadFunction`.
- File name per OS: `name.dll` / `libname.so` / `libname.dylib`; search order: explicit env override (e.g.
  `CYBER_ARSENAL_UI_CORE`), the arsenal's documented build folder, next to the executable.
- A missing library or symbol is **not** fatal: the module shows a "backend not built" banner with the build command.

### 7.7 Rendering helpers (`iws_ui/render`)

- `render/gl_api.h`: a minimal loader for the GL 3.3 functions IWS code itself uses (FBOs, VAOs, buffers, shaders,
  textures, `glReadPixels`), loaded once with `SDL_GL_GetProcAddress` into a function table. Do **not** include
  `imgui_impl_opengl3_loader.h` from IWS code (it is private to the backend).
- `render/texture.h`: `Texture` RAII (GL texture id + size), `upload_rgba8(...)`, `from_surface(SDL_Surface*)`;
  `ImTextureID` = GL texture id cast via `(ImTextureID)(intptr_t)id`. Deleted only on the UI thread.
- `render/offscreen_target.h`: FBO with colour + depth, resized lazily, used by `MeshViewer3D` and screenshots.
- `--screenshot <file.png>`: after N frames (`--frames`, default 3) read the back buffer with `glReadPixels`, flip
  rows, `SDL_CreateSurfaceFrom` + `SDL_SavePNG`, exit 0. Used by tests and docs (replaces the Qt `--screenshot` modes).

### 7.8 Images (`platform/image_loader.h`)

`SDL_LoadPNG` / `SDL_LoadJPG` (or `SDL_LoadSurface` for BMP) → convert to `SDL_PIXELFORMAT_RGBA32` → `Texture`.
Decoding runs on a worker; the GL upload happens on the UI thread. Max 16384 px per side; larger images are
down-sampled on the worker. SVG is not supported (§3.3).

### 7.9 Read-only SQLite (`iws_ui/data/sqlite_readonly.h`)

- Only for arsenal modules whose current UI reads SQLite directly and whose backend offers no API
  (ARS §7 `hk_stocks.sqlite3`, ARS §8 `research_log.db`, ARS §15 SI corpus when `iws_si.exe` lacks the operation).
- Open with `sqlite3_open_v2("file:<path>?mode=ro", ..., SQLITE_OPEN_READONLY | SQLITE_OPEN_URI, nullptr)`.
  Queries run on workers. The shell (`iws_ui/src/shell`) MUST NOT use SQLite — it only uses the HTTP API.
- Linked only into arsenal targets that call `iws_arsenal_use_sqlite(<target>)` (in `IwsArsenal.cmake`):
  Windows `winsqlite3.lib` with `#include <winsqlite/winsqlite3.h>`; elsewhere `find_package(SQLite3 REQUIRED)`.

---

## 8. Networking and the IWS API client

### 8.1 HTTP client (`iws_ui/net/http_client.h`)

- HTTP/1.1 over plain TCP to **loopback only** (`127.0.0.1`, `::1`, `localhost`). Any other host is refused with
  `UI_NON_LOOPBACK_URL`. No TLS. Remote data (arXiv, news sources, LLM providers) is always fetched by backends.
- Sockets: Winsock2 (`ws2_32`, `WSAStartup` once) / BSD sockets; blocking sockets on worker threads with
  connect timeout 3 s, per-request timeout configurable (default 30 s; `sendMessage` and `runCapability` 15 min;
  `runAutomation` 15 min), `SO_RCVTIMEO/SO_SNDTIMEO` + stop-token checks.
- One connection per request, `Connection: close` (simple and adequate on loopback at ≤ 3 req/s).
- Request headers: `Host: <api_authority>` (MUST equal the server authority exactly, e.g. `127.0.0.1:8787`, or the
  server answers `403 UI_ORIGIN_REJECTED`), `Accept: application/json`, `User-Agent: iws_ui/<version>`,
  `Cookie: iws_session=<value>` when known, `Content-Type: application/json` **only** when there is a body.
  **No `Origin` header** — the server accepts requests without `Origin` (`valid_local_request`, `lib.rs`).
- Response parsing: status line, headers (case-insensitive), `Content-Length` **and** `Transfer-Encoding: chunked`,
  max body 64 MiB. `Set-Cookie: iws_session=...` is captured by `CookieJar` (in memory, §6.6).
- URL handling (`net/url.h`): parse `http://host:port/path?query#fragment`; percent-encode path segments
  (INV §3 "path ids are URL-encoded") and query values.

### 8.2 Connection discovery and sign-in

Base URL resolution, first match wins:

1. `--api <url>` CLI flag, 2. `IWS_UI_API` env, 3. `IWS_UI/runtime/connection.json` → `payload.api_authority`
   (searched from `--connection <path>`, `IWS_UI_CONNECTION`, then upward from the executable and the working
   directory for `IWS_UI/runtime/connection.json`), 4. `http://127.0.0.1:8787`.

Sign-in (replaces the browser `#token=` flow, INV §1 "Token bootstrap"):

1. `--launch-url <url>` or `IWS_UI_LAUNCH_URL` → `token_from_launch_value()` (port of `tokenFromLaunchValue`;
   the launch URL's origin may be `:5173` — ignore it, keep the API base from steps above unless `--api` is absent
   and the launch origin port equals the API port).
2. `--token-stdin`: read one line from stdin (for a future `iws serve --native-ui` launcher; never on the command line).
3. Otherwise the **auth screen** (INV §1) where the user pastes the launch link or the configured sign-in token.

Then `POST /api/v1/auth/bootstrap {token}` → cookie. The token string is wiped (`std::fill` + `clear`) after use.

Operator launcher (outside `IWS_UI`): `IWS_System/system_start/start.py` runs
`iws-system --config <profile> serve`, reads the `IWS local interface:` launch link it prints, waits
for `GET /api/v1/health` → `status: ready`, and then starts `iws_ui_core --api <origin> --launch-url <link>`.
Closing the UI stops the backend. `IWS_System/system_tests` holds the Python system-level tests (CLI,
deployment artefacts, HTTP API, launcher, `iws_ui_core` binary); the C++ UI tests remain in `ui_tests`.

### 8.3 JSON (`iws_ui/core/json.h`)

- In-house DOM: `json::Value` = null | bool | int64 | double | string | array | object (insertion-ordered
  `std::vector<std::pair<std::string, Value>>`). RFC 8259 strict parser: UTF-8 validation, `\uXXXX` incl. surrogate
  pairs, max depth 128, max size = HTTP body limit, duplicate keys → last wins (match browsers).
- Serializer: compact, UTF-8, escapes control chars; `pretty(indent=2)` for the approval panel (INV §2.0).
- Typed access helpers returning `Result<T>`: `get_string(obj,"key")`, `get_opt_int64`, …

### 8.4 API client (`iws_ui/api/iws_api.h`)

- One C++ function per row of INV §3 table, same names in snake_case (`health`, `bootstrap`, `runtime`,
  `list_sessions`, …, `run_automation`). Each returns `JobHandle<T>` with typed structs in `api_types.h`
  (`RuntimeInfo`, `SessionSummary`, `ChatMessage`, `TurnEnvelope`, `ToolActivity`, `TurnTrace`, `Capability`,
  `Automation`, `AutomationInput`, `ManagedBackend`, `BackendSpec`, …) mirroring INV §3 exactly.
- Optional request fields that are unset are **omitted** from the JSON body (INV §5 `api.test.ts`).
- Error mapping (INV §3 "Transport"): non-2xx → `Error{http_status, body.error.code ?? "HTTP_ERROR",
  body.error.message ?? "The local service could not complete the request."}`; invalid 2xx body →
  `API_RESPONSE_INVALID` / "The local service returned an invalid response."; void calls accept empty bodies/204.
- Validators (`api_validate.h`) port every ✓ validator and the outcome rules of INV §3 ("Outcome validator rules",
  reason-code regex `^[A-Z0-9_]{1,64}$`, envelope version 1, ≤ 64 unavailable profiles, profile-file pattern).
- `HISTORY_PAGE_SIZE = 100`; session list `limit=200` (INV §3).

### 8.5 Arsenal service HTTP

Arsenal modules that talk to their own loopback services (ARS §6 medical 8765/8770, ARS §7 FastAPI 8765, ARS §9–§12
Rust servers) use the same `HttpClient` with their own base URL setting. Several arsenals default to port **8765**;
modules MUST read the port from their arsenal's config/env (e.g. `IWS_NEWS_BIND`) and show a clear
"service not running on <url>" banner rather than guessing.

### 8.6 Polling schedules (INV §1 "Polling")

Implemented with a UI-thread `Timer` service, never with sleeping threads:
tool activity 350 ms (only while the visible conversation has a turn in progress and view = chat);
diagnostics on change triggers; automations 15 s (conditions of INV §1); `cancelTurn` retries on 404 ×6 at 350 ms.
At most **one in-flight request per poll key**; a new tick is skipped while the previous request is pending.

---

## 9. Theme, fonts, icons and layout

### 9.1 Design tokens (`theme/tokens.h`)

All colours of INV §4 as `constexpr ImU32` (`IM_COL32`) named after the CSS tokens:
`ink #202d29`, `muted #74807b`, `line #e1e8e2`, `paper #fbfcfa`, `page #f4f7f4`, `green #176657`,
`green_deep #124f44`, `mint #e0f2e7`, `coral #d96853`, `sidebar #edf2ed`, `details #f7f9f6`, `nav_hover #e4ebe4`,
`nav_active #dce9dd`, `focus #8cceab`, `ready #37a879`, `idle #c3ccc4`, error banner `#fff2ee/#f0c6bb/#9a4838`,
`danger #9e4135` (hover `#81372b`), `danger_text #a14536`, stop `#ac493a`/`#89372c`/`#f5e0dc`/`#9b5145`,
pill pairs, run-status colours, avatars, `code_bg #edf2ee`, `pre_bg #f3f6f2`, switch colours, shadows.

`theme::apply(scale)` maps tokens to `ImGuiStyle`: `WindowBg=paper`, `ChildBg=transparent`, `Text=ink`,
`TextDisabled=muted`, `Border=line`, `FrameBg=paper`, `Button=paper` (quiet), `ButtonHovered=nav_hover`,
`Header*=nav_*`, `CheckMark=green`, `SliderGrab=green`, `NavCursor=focus`, `ModalWindowDimBg=rgba(28,43,35,0.34)`
(INV §2.7 scrim), `TableHeaderBg=code_bg`; `FrameRounding=6`, `ChildRounding=8`, `PopupRounding=8`,
`WindowRounding=8`, `GrabRounding=999→ half height`, `FramePadding=(10,6)`, `ItemSpacing=(8,8)`,
`ScrollbarSize=10`, `WindowBorderSize=0`, `FrameBorderSize=1`. Light theme only (INV §4). Arsenal modules that
used dark themes (ARS §1 `#1e1e1e` editor, ARS §4 `#102638`, ARS §8 `#0b1016`) MAY keep a dark *canvas*
background inside their canvases, but chrome uses the IWS theme.

### 9.2 Fonts (`theme/fonts.h`)

| Role | File (operator-provided, `ui_core/assets/fonts/`) | Base size (logical px) |
|---|---|---|
| `Body` | `IBMPlexSans-Regular.ttf` | 13 |
| `BodyMedium` / `BodySemibold` / `BodyBold` | `IBMPlexSans-Medium/SemiBold/Bold.ttf` | 13 |
| `Mono` / `MonoMedium` | `IBMPlexMono-Regular/Medium.ttf` | 12 |
| `CJK` (merged fallback) | system font found at run time (Windows `msyh.ttc`/`YuGothM.ttc`, macOS `PingFang.ttc`, Linux `NotoSansCJK-Regular.ttc`) | merged into Body |

- The npm `@fontsource` packages in `IWS_UI_system_front/node_modules` contain WOFF/WOFF2 only, which
  stb_truetype cannot read — the operator copies the TTFs from the official IBM Plex release (SIL OFL 1.1) with `OFL.txt`.
- Missing files → fallback to `_source/imgui/misc/fonts/Roboto-Medium.ttf` (body) and `Cousine-Regular.ttf` (mono),
  copied by `IwsAssets.cmake`, with a one-time warning in the log.
- ImGui ≥ 1.92 renders any size on demand: headings use `ImGui::PushFont(fonts.semibold, size)` with the INV §4
  sizes (H1 21/22, auth H1 25, dialog H2 18, H3 14, eyebrow 9 mono uppercase, micro 8–10 mono).

### 9.3 Icons (`theme/icons.h`)

Vector icons drawn with `ImDrawList` paths, no icon font (avoids an extra asset/licence):
`Icon::{Workflow, Archive, Chart, Book, Folder, Message, Plus, Refresh, Gear, More, Close, ArrowUp, Stop, Sparkles,
Activity, Shield, Key, Wrench, Search, Chevron{Left,Right,Down}, Check, Play, Edit, Trash, ExternalLink, Image, Cube}`.
API: `void draw_icon(ImDrawList*, Icon, ImVec2 center, float size, ImU32 col, float stroke=1.5f)` and
`bool icon_button(const char* id, Icon, const char* tooltip)` (32×32 logical, INV §4).

### 9.4 Shell layout

Fixed three-column layout inside one full-viewport window (`ImGuiWindowFlags_NoDecoration|NoMove|NoSavedSettings|
NoBringToFrontOnFocus`): left `BeginChild` 248 px, centre flexible (min 420), right 276 px (INV §1).

### 9.5 Responsive rules (window width in logical px)

`≥1121`: three columns (right panel hidden when a tool is attached to chat, INV §1).
`≤1120`: hide right panel. `≤900`: attached tool goes under the chat (INV §2.0).
Below the 960 px window minimum the ≤720/≤370 mobile rules of INV §4 never trigger; the mobile conversation
selector row is therefore **not** implemented (decision D-05).

### 9.6 Animation

Rise-in (7 px, 230–360 ms), load sweep, pulse (INV §4) via `widgets::anim` helpers keyed by ImGuiID; they set
`request_redraw()` while active. `--reduce-motion` / settings flag disables them (INV §4 "reduced motion").

---

## 10. Widget catalog

### 10.1 Rule: official first

Use Dear ImGui's own widgets whenever they meet the INV/ARS behaviour, styled through the theme:
`Button`, `Checkbox`, `RadioButton`, `BeginCombo/Selectable` (all `<select>`s), `InputText(WithHint)`,
`InputTextMultiline` (with `imgui_stdlib` `std::string` overloads), `InputInt`, `DragFloat`, `BeginTabBar/TabItem`,
`TreeNodeEx`, `CollapsingHeader`, `BeginTable` (+ `ImGuiListClipper` for long lists), `BeginPopup`,
`BeginPopupModal`, `BeginTooltip`, `ProgressBar`, `BeginMenuBar/BeginMenu/MenuItem`, `ColorEdit3`, `Image`, `ImageButton`,
`BeginChild`, `DockSpace` (docking branch).

Create a custom widget only when an official one cannot express the behaviour (painted canvases, rich text,
switch visuals, etc.).

### 10.2 Placement rule

| Used by | Lives in | Namespace |
|---|---|---|
| shell only, and not reusable | `iws_ui/src/shell/views/` (private) | `iws::ui::shell` |
| shell **or** ≥ 2 arsenals, or clearly generic | `ui_core/include/iws_ui/widgets/` | `iws::ui::widgets` |
| exactly one arsenal | `arsenal_ui/<arsenal>/src/widgets/` | `iws::ui::arsenal::<arsenal>` |

When a second arsenal needs an arsenal-local widget it is **promoted** to `iws_ui/widgets` in a dedicated commit
(move + generalise + tests), never copied.

### 10.3 Widget API conventions

- Free functions in immediate-mode style, `bool` return = "activated/changed" (like ImGui):
  `bool Switch(const char* label, bool* value, SwitchOpts = {})`.
- Stateful widgets are classes with `void draw(...)` / `bool draw(...)` and an explicit state object owned by the
  caller (`MarkdownView view; view.set_source(md); view.draw(width);`).
- Every widget pushes its own ID scope (`ImGui::PushID`) and uses `ImGui::GetID` for persistent per-instance UI state.
- Every interactive widget registers itself with the test probe (§12.3) via `IWS_PROBE(label, rect, kind)`, a no-op
  in release builds without tests.
- Accessible names: labels of INV (e.g. "Enable {name}", "Actions for {name}", "Send message") are the ImGui labels
  or tooltips, so tests can find them by text.

### 10.4 Shared custom widgets (`iws_ui/widgets`)

| Widget | Header | Purpose / behaviour | First consumer | Phase |
|---|---|---|---|---|
| `Button(label, Kind)` | `buttons.h` | Kinds `Primary` (green), `Quiet`, `Danger`, `Stop`, `Link`; disabled styling | shell | 2 |
| `IconButton`, `IconLabelButton` | `buttons.h` | §9.3 icons, tooltip | shell | 2 |
| `Switch` | `switch.h` | 34×20 track, 14 knob, INV §4 colours, label + state text ("On/Off/Loading/Unavailable") | shell, all | 2 |
| `Pill`, `Badge`, `StatusDot` | `badges.h` | outcome pills, READY/UNAVAILABLE, ready/idle/coral dots with ring | shell | 2 |
| `Banner` | `banner.h` | error/info banner (`role=alert` equivalent: also logged + probe kind `alert`) | shell, all | 2 |
| `Card` (`BeginCard/EndCard`) | `card.h` | rounded 8, border `line`, optional shadow | shell, all | 2 |
| `Eyebrow`, `Heading(level)`, `MonoText`, `MutedText` | `text.h` | typography of INV §4 | shell, all | 2 |
| `Dialog` (`BeginDialog/EndDialog`) | `dialog.h` | modal ≤540 px, title + X, Esc closes unless busy (INV §2.7) | shell, all | 2 |
| `ContextMenu` | `menu.h` | popup at cursor or anchor, 182 px, clamped, Up/Down wrap, Esc/Tab close (INV §2.1) | shell | 2 |
| `RadioCard` | `radio_card.h` | title + description card group (INV §2.2 Mode / permissions) | shell | 3 |
| `SearchField` | `search_field.h` | `InputTextWithHint` + search icon + clear | shell, many | 2 |
| `LoadingBar`, `Spinner` | `progress.h` | INV §1 "Loading local workspace" sweep | shell | 2 |
| `Avatar` | `avatar.h` | "L" circle / assistant sparkles tile | shell | 3 |
| `Collapsible` | `collapsible.h` | INV "Run history · N", "Thinking trace …" toggles with custom header content | shell | 3 |
| `RichText` | `rich_text.h` | word-wrapped spans with font/colour/link/code style, selection + copy | markdown, chat | 2 |
| `MarkdownView` | `../markdown/markdown_view.h` | §10.5 | shell, cyber, research, medical, financial, SI | 2 |
| `LogConsole` | `log_console.h` | bounded ring buffer (default 5 000 lines), clipper, filter, copy, auto-scroll when at bottom | chip_design, cyber, research | 5 |
| `KeyValueTable` | `kv_table.h` | 2-column facts table (INV §1 Runtime card, ARS §15 Record tab) | shell, SI | 3 |
| `MetricCard` | `metric_card.h` | KPI/summary card: title, value, unit, delta, colour | x301 (`KpiCard`), medical (`SummaryCard`) | 5 |
| `ImageView` | `image_view.h` | texture with fit/1:1, wheel zoom at cursor, drag pan, double-click fit | FFR, x301, litho, SI facsimiles | 5 |
| `Plot2D` | `plot2d.h` | axes with nice ticks, line/scatter/bar/area series, heatmap (+colour bar), legend, hover read-out, wheel zoom/drag pan/double-click fit, pick callback (cell/point) | x301, litho, financial, news, medical | 5 |
| `GraphCanvas` | `graph_canvas.h` | nodes+edges, layouts: Fruchterman–Reingold, live force sim, layered (Sugiyama-lite) or external positions (e.g. `uc_layout`); pan/zoom/select/drag/hover tooltip/edge labels/fit; optional edit mode (add/connect/delete) | research, knowledge_graph, cyber, medical, multi_agent_constract, financial | 5 |
| `MeshViewer3D` | `mesh_viewer3d.h` | GL 3.3 offscreen FBO, per-component colour/visibility/highlight, orbit/pan/zoom/reset, pick, overlay callback for 2-D callouts (FFR) | FFR, chip_manufacture | 5 |
| `CodeView` | `code_view.h` | read-only monospace text with line numbers & highlighted line (not an editor) | chip_design reports, bridges | 5 |
| `ProcessPanel` | `process_panel.h` | runs `ProcessRunner`, shows status, live log, Cancel | FFR, x301, litho, chip_design | 5 |

Each shared widget ships with headless tests (§12.3) before it is used by a second consumer.

### 10.5 Markdown (`iws_ui/markdown`)

- Parser: in-house CommonMark subset + GFM extensions required by INV §6 — paragraphs, ATX headings h1–h6, emphasis,
  strong, strikethrough, inline code, fenced/indented code blocks, block quotes, ordered/unordered lists, task lists,
  thematic breaks, links, autolinks, **tables** (alignment), hard/soft breaks. Output: block/inline AST.
- Safety (INV §6): raw HTML is **dropped**; images render **alt text only**; no network access.
- Links: `LinkPolicy{ local_links (href→callback), allow_external }` reproduces the three INV §6 cases;
  external links open with `SDL_OpenURL` after a tooltip showing the URL.
- Rendering via `RichText`; tables via `BeginTable` with horizontal scroll and `line` borders, header `code_bg`.
- Body 13 px, line-height 1.65 → `ItemSpacing.y` derived from font size.
- Layout cache keyed by `(source hash, width)`; re-layout only on width change.
- Extensions hook `MarkdownView::set_fence_renderer(lang, fn)` so research_arsenal can plug in LaTeX/Mermaid/DOT
  renderers (ARS §8) without touching `iws_ui`.

### 10.6 Arsenal-local widgets (initial assignment; promotion rule §10.2 applies)

| Arsenal | Widgets |
|---|---|
| chip_design | `CodeEditor` (gap buffer, Python/.eda highlighter, gutter, error marker, undo), `GdsLayoutCanvas` (culling, 120 k polygon budget, proxy boxes, rulers, highlights), `LayerListPanel`, `CellHierarchyTree`, `DrcViolationTree`, `NtqcPanel` |
| chip_manufacture_arsenal | `LithoProfilePlot` (thin wrapper on `Plot2D`), `ResearchParamsForm` |
| FFR_arsenal | `CalloutOverlay` (leader lines + labels with occlusion), `PartTree` |
| x301_arsenal | `FlowForceDiagram`, `AirfoilGeometryView` |
| cyber_security | `AgentStatusBar`, `EventLogView`, `ToolCatalogTable` |
| medical_arsenal | `EvidenceGraphCanvas` (fixed 1000×858 logical card graph), `ProbabilityBar`, `FindingsTable`, `ImageDropPanel` |
| financial_futures_arsenal | `StockTable`, `PayoffChart`, `OptionCalculatorPanel`, `QuoteTape` |
| research_arsenal | `LatexMathRenderer`, `MermaidDotRenderer` (fence renderers), `NodeDrawer`, `ProcessTraceView` |
| knowledge_graph | `SiRecordInspector`, `GraphFilterBar` |
| news_monitor | `ArticleTable`, `ArticleBodyView`, `WorkerStatusPanel` |
| recursive_improvement | `RunTimeline`, `DiffView` |
| multi_agent_constract | `AgentRosterPanel` (workflow editing uses `GraphCanvas` edit mode) |

---

## 11. Arsenal module architecture

### 11.1 Interface (`ui_core/include/iws_ui/arsenal/arsenal_module.h`)

```cpp
namespace iws::ui {

struct ArsenalDescriptor {
    std::string_view id;              // folder name, lower-case: "x301_arsenal", "multi_agent_constract"
    std::string_view title;           // "X301", "Multi-Agent Construct"
    std::string_view arsenal_folder;  // "IWS_Aresenal/x301_arsenal"
    std::string_view capability_id;   // IWS capability bound in INV §2.3 ("arsenal_knowledge_graph") or ""
    std::string_view summary;         // one line for lists
    bool uses_docking = false;        // module wants a DockSpace (ignored on master)
};

struct ArsenalContext {               // services provided by the host (shell or standalone host)
    core::JobQueue&        jobs;
    core::Settings&        settings;     // namespaced per module: settings.section(id)
    core::Timers&          timers;
    platform::Processes&   processes;
    platform::FileDialogs& dialogs;
    theme::Fonts&          fonts;
    api::IwsApi*           iws_api;      // nullptr in standalone mode without a backend
    std::filesystem::path  repo_root;    // resolved IWS root (contains IWS_Aresenal/)
    std::function<void(std::string_view)> attach_to_chat;  // shell only: "Open with agent" (INV §2.4)
    std::function<void()>  request_redraw;
};

class ArsenalModule {
public:
    virtual ~ArsenalModule() = default;
    virtual const ArsenalDescriptor& descriptor() const = 0;
    virtual void on_attach(ArsenalContext& ctx) = 0;     // first open; start no work before this
    virtual void draw(ImVec2 available) = 0;            // UI thread, inside a host-provided child region
    virtual void draw_menu() {}                          // optional items for the host menu bar
    virtual void on_file_drop(const std::filesystem::path&) {}
    virtual bool can_close() { return true; }            // false → host asks to confirm (running jobs)
    virtual void on_detach() {}                          // cancel jobs, kill child processes, free textures
};

using ArsenalFactory = std::unique_ptr<ArsenalModule> (*)();
}
```

### 11.2 Arsenal folders

One `arsenal_ui/<id>` folder per arsenal folder in `IWS_Aresenal` (ARS §1–§13 plus OCR; since 2026-12-30
also the nine arsenals without a UI, ARS §14). The UI arsenals use the full folder template of
`arsenal_ui/README.md`; the no-UI arsenals carry a `GenericArsenalModule` scaffold until they get native
views. Every arsenal also has a root `requirements.txt`, the `IWS_Aresenal/templet_arsenal` folder skeleton
and a `ui_restructure.md` note — the master checklist is `IWS_Aresenal/Arsenal_restructure_todo.md`.

### 11.3 Registration and CMake (`cmake/IwsArsenal.cmake`)

```cmake
iws_add_arsenal_ui(
  ID          x301_arsenal
  FACTORY     iws::ui::arsenal::x301_arsenal::create      # function returning std::unique_ptr<ArsenalModule>
  SOURCES     src/module.cpp src/views/simulation_view.cpp ...
  TESTS       tests/x301_tests.cpp
  STANDALONE  ON                                          # also build iws_arsenal_x301_arsenal_app
  SQLITE      OFF)
```

The function creates `iws_arsenal_<id>` (STATIC), applies compile options, links `iws_ui_arsenal_api`, appends
`<id>|<factory>` to a global property; the top level generates `build/.../arsenal_registry.cpp` with
`std::span<const ArsenalRegistration> registered_arsenals()`. No static-initialiser self-registration (it is
dropped by the linker for static libraries).

### 11.4 Backend integration patterns

Each arsenal README states which pattern(s) it uses.

| Pattern | When | How |
|---|---|---|
| **A. IWS API capability** | the shell already reaches the arsenal through `runCapability` (INV §2.3/§2.4: OCR, news_monitor, knowledge_graph, recursive_improvement, multi_agent_constract, medical_image, Spear, Skill) | `ctx.iws_api->run_capability(id, input)`; the knowledge-graph iframe protocol of INV §2.3 becomes direct calls (`overview`, `search:q`, `graph:{json}`, `read:{id}`) |
| **B. Arsenal loopback HTTP service** | arsenal already runs a local HTTP service (medical 8765/8770, financial FastAPI 8765, Rust `serve` commands) | `net::HttpClient` with the arsenal's base URL; module can start the service with `ProcessRunner` if the arsenal's README documents the command |
| **C. Native C ABI library** | arsenal already ships a C ABI DLL used through ctypes: `iws_gds_qt` (`gds_session_*`, GDSR frames), cyber `ui_core` (`uc_*`), `medical_arsenal_async` (`ma_async_*`) | `platform::SharedLibrary` + a typed C++ wrapper in the module; same ABI as the Python ctypes binding; buffers freed with the library's own free function; calls on worker threads unless documented as fast |
| **D. JSON-lines bridge process** | backend logic exists only as Python (eda2, lithography, research_agent, x301/FFR scripts, cyber agents) or as a CLI | §11.5 |
| **E. Files** | read results written by solvers/FreeCAD (JSON, PNG, mesh JSON) | worker-thread parse with `core::json`; watch by re-reading after the producing process exits (no file watchers) |

### 11.5 Bridge protocol ("IWS UI bridge v1", pattern D)

- The UI starts `<interpreter or exe> <adapter> --iws-ui-bridge` with the arsenal folder as working directory,
  `PYTHONUTF8=1`, `PYTHONUNBUFFERED=1`. Interpreter discovery: the arsenal's own `.venv` (`.venv\Scripts\python.exe` /
  `.venv/bin/python`), else env `IWS_<ARSENAL>_PYTHON`. FreeCAD scripts keep using FreeCAD's bundled Python (§7.5).
- Framing: one UTF-8 JSON object per line on stdin/stdout; stderr is free-form log text (shown in `LogConsole`).
- Request `{"v":1,"id":<int>,"method":"<name>","params":{...}}` → response `{"v":1,"id":<int>,"ok":true,"result":...}` or
  `{"v":1,"id":<int>,"ok":false,"error":{"code":"...","message":"..."}}`; notifications
  `{"v":1,"event":"progress|log|partial","id":<int>,"data":...}`. Methods `hello` (returns `{protocol:1, methods:[...]}`),
  `cancel {id}`, `shutdown` are mandatory.
- Binary payloads (render frames, images) are written to a temp file whose path is returned, never inlined.
- Limits: line ≤ 32 MiB; request timeout per method (default 120 s); bridge restarts at most 3 times per session.
- `iws_ui/arsenal/bridge_client.h` implements the client; adapters live **in the arsenal** at
  `IWS_Aresenal/<arsenal>/_subsystem/ui_bridge/` (Python for Python backends) and are approval-gated (PLAN §2.3).
  The C++ UI never imports or embeds Python.

### 11.6 Hosting modes

- **In shell:** Arsenal view (INV §2.3) → "Open" → if a native module is registered for the capability/folder,
  the centre column shows `module->draw(...)` under the breadcrumb and "Back to IPP capabilities" header; otherwise
  the generic `CapabilityWorkbench` (INV §2.4). Modules are created lazily on first open and kept alive until the
  shell exits (switching views does not lose state), except when `can_close()` allows unloading under memory pressure.
- **Standalone:** `iws_arsenal_<id>_app [--repo-root <path>] [module-specific args]` opens one window with only that
  module (replaces each arsenal's `start.py ui`). The same CLI flags as §13 `--smoke-test/--screenshot` apply.

---

## 12. Testing

### 12.1 Test framework

In-house header-only `ui_tests/support/iws_test.h` (`IWS_TEST(suite, name)`, `IWS_CHECK`, `IWS_CHECK_EQ`,
`IWS_REQUIRE`), registry-based runner with `--filter` and `--list`; each test executable is registered with CTest
(`add_test`) and labelled `core`, `ui`, `arsenal`, `slow`. No third-party test framework (§3.3).

### 12.2 Unit tests (`iws_ui_core_tests`)

JSON (RFC 8259 conformance cases, depth, surrogates), URL/percent-encoding, HTTP parsing (content-length, chunked,
malformed), cookie capture, token parsing (port of `api.test.ts`), every API validator (good + each rejection in
INV §5 `api.test.ts`), `sendMessage` omits undefined fields, Generation/stale-result logic, bridge framing.

### 12.3 Headless UI tests (`iws_ui_tests`, `iws_arsenal_<id>_tests`)

- ImGui with `imgui_impl_null` (no window, no GL). Fonts are built from the fallback TTFs for deterministic metrics.
- Test sources live in `ui_tests` (`core/`, `ui/`, `shell/`, `support/`), never inside `iws_ui/`.
- `UiDriver` (`ui_tests/support/ui_driver.h`): `frame()`, `frames()`, `click("label")`, `press_key(ImGuiKey)`,
  `type_text("...")`, `find("label")`, `exists(...)` — implemented on top of the probe registry
  (`IWS_PROBE`) and `io.AddMousePosEvent/AddMouseButtonEvent/AddKeyEvent/AddInputCharactersUTF8`.
- `MockHttpServer` (`ui_tests/support/mock_http_server.h`; loopback, random port, scripted routes,
  request capture) stands in for the Rust backend.
- **Acceptance:** each numbered scenario of INV §5 (`App.test.tsx` 1–23, `WorkspacePanels.test.tsx`,
  `api.test.ts`) becomes one or more tests named `inv5_<n>_<slug>`; each arsenal ports its existing PySide6
  test intent (ARS "Tests" lines) into `arsenal_ui/<id>/tests`.

### 12.4 Smoke and screenshot tests

`iws_ui_core --smoke-test` (create window, render 3 frames against a mock or no backend, exit 0) and
`--screenshot out.png --view <name>` are CTest tests with label `slow` (need a GL driver; skipped when
`IWS_UI_HEADLESS_CI=1`). `ui_tests/core/test_compute.cpp` (`iws_ui_compute_tests`, label `core`) covers
the compute protocol, `WorkerHost` and a `ComputePool` round trip against the real `iws_ui_compute`
executable; `ui_tests/core/test_ui_size.cpp` covers the scaling policy table of `UI_SIZE_SCALING.md`.

### 12.5 Commands

```powershell
cd "IWS_UI"
.\build.ps1 -Preset win-msvc-debug -Test          # configure + build + all CTest tests
.\build.ps1 -Preset win-msvc-debug -Run -- --demo # run the shell with the ImGui demo window
```

```bash
cd IWS_UI && ./build.sh --preset linux-gcc-debug --test
```

System-level tests (outside `IWS_UI`, `IWS_System/system_tests`, Python 3.9+ stdlib only):

```powershell
python IWS_System\system_tests\run_tests.py                 # CLI, artefacts, HTTP API, launcher, iws_ui_core binary
python IWS_System\system_tests\run_tests.py launcher        # filter modules by name substring
```

Set `IWS_SYSTEM_SKIP_SERVE_TESTS=1` to skip the `iws-system serve` tests and `IWS_UI_HEADLESS_CI=1` to
skip the GL tests. One-button start of backend + UI: `python IWS_System\system_start\start.py` (§8.2).

---

## 13. Command line (`iws_ui_core`) and compute host (`iws_ui_compute`)

| Flag | Meaning |
|---|---|
| `--api <url>` | API base URL (§8.2) |
| `--connection <path>` | path to `connection.json` |
| `--launch-url <url>` | sign in with a launch link (§8.2) |
| `--token-stdin` | read sign-in token from stdin |
| `--view <chat\|projects\|sessions\|automations\|arsenal\|spear\|iws_si>` | initial view |
| `--arsenal <id>` | open the Arsenal view with module `<id>` |
| `--width/--height <px>` | window client size in points (default: `ui_size` policy, 0 = automatic) |
| `--scale <f>` | pin the layout scale, 0.6 … 3.0 (default: automatic, `UI_SIZE_SCALING.md`) |
| `--no-compute` | keep API/markdown work in this process (no compute host) |
| `--compute <path>` | compute host executable (default: `iws_ui_compute` next to the UI executable) |
| `--compute-workers <ids>` | comma-separated worker ids to host (default `iws_api`) |
| `--smoke-test`, `--screenshot <png>`, `--frames <n>` | automation (§7.7, §12.4) |
| `--reset-layout`, `--reduce-motion`, `--demo`, `--console` | misc |
| `--log-level <debug\|info\|warn\|error>`, `--log-file <path>` | logging |

Environment: `IWS_UI_API`, `IWS_UI_LAUNCH_URL`, `IWS_UI_ASSETS`, `IWS_UI_SCALE`,
`IWS_UI_COMPUTE`, `IWS_UI_COMPUTE_WORKERS`.

Exit codes: 0 ok, 1 usage, 2 startup error (SDL/window), 3 GL context error, 4 smoke/screenshot failure.

`iws_ui_compute` (compute host, §6.1 / UI_PROCESS_ARCHITECTURE.md §3.2): `--worker <id>` (repeatable),
`--workers a,b`, `--all`, `--threads <n>`, `--list` (print workers and methods), `--help`,
`-- <worker args>`. It is launched by the UI process; it can also be run by hand for diagnostics.

The one-button launcher `IWS_System/system_start/start.py` passes `--api <origin>`,
`--launch-url <link>` and `--compute <iws_ui_compute>` to `iws_ui_core`;
`IWS_System/system_tests/test_ui_binary.py` drives `--help`, `--smoke-test`, `--screenshot`,
`--scale` and `--view` against the built executable and `iws_ui_compute --list` against the host.

---

## 14. Coding standards

- Files `snake_case.{h,cpp}`; types `PascalCase`; functions/variables `snake_case`; constants `kPascalCase`;
  macros `IWS_UPPER`. Namespaces `iws::core`, `iws::net`, `iws::api`, `iws::ui`, `iws::ui::widgets`,
  `iws::ui::shell`, `iws::ui::arsenal::<id>`.
- Headers: `#pragma once`; include what you use; public headers never include SDL or GL headers (only `imgui.h`
  where needed) so arsenal code stays platform-neutral.
- No `using namespace` in headers. No global mutable state except the ImGui context and the log sink.
- RAII for every SDL/GL/OS handle. No raw `new`/`delete`.
- UI strings in INV/ARS are copied **verbatim** (they are test oracles). Keep them as `constexpr` literals near the view.
- Bounded inputs: every text field has the INV max length (`ImGuiInputTextFlags_CallbackResize` + check).
- Long lists use `ImGuiListClipper`. No per-frame allocation in hot paths (reuse buffers).
- Every change to behaviour adds or updates a test (§12), mirroring the repository-wide rule used in the arsenals.
- Comments only where intent is not obvious; cite INV/ARS sections for ported behaviour (`// INV §2.2 daily rule`).

## 15. Performance budgets

| Metric | Budget |
|---|---|
| Idle CPU (window focused, no animation, no polling) | < 1 % of one core |
| Frame time during interaction (1440×900, integrated GPU) | < 8 ms CPU, 60 fps |
| Cold start to first frame (Release, warm disk) | < 400 ms |
| Chat transcript of 2 000 messages | scrolls at 60 fps (clipper + layout cache) |
| `GdsLayoutCanvas` | ≤ 120 000 polygons per frame (ARS §1), proxy boxes below 2 px |
| `GraphCanvas` | 2 000 nodes / 5 000 edges interactive; force layout on a worker |
| `MeshViewer3D` | 1 M triangles orbit at 60 fps |
| Memory (shell only) | < 150 MB working set |

## 16. Security and privacy

- Loopback only (§8.1). The client refuses redirects.
- Secrets: tokens, cookies and API keys live only in memory; API-key fields use `ImGuiInputTextFlags_Password` and
  are cleared after submit (INV §2.5); never logged, never written to settings or `imgui.ini`.
- Markdown never renders HTML or loads images (§10.5). External links require an explicit click.
- Child processes get an explicit argv and an explicit environment allow-list (PATH, SYSTEMROOT, TEMP/TMP, HOME,
  arsenal-specific variables).
- Bridge and HTTP inputs are validated before use; size limits per §8.1/§11.5.

## 17. Accessibility and internationalisation

- Full keyboard navigation (`NavEnableKeyboard`), visible focus ring (`focus` token), Esc closes dialogs/menus,
  Tab order follows layout. Menu keyboard behaviour per INV §2.1.
- UI zoom 75–200 % (§7.2). `--reduce-motion` (§9.6).
- UTF-8 everywhere; CJK fallback font (§9.2). Dates/times: local time, INV formats (`h:mm`, medium date + short time).
- UI language: English strings as in INV/ARS. No translation framework in this phase.

## 18. Platform matrix

| Platform | Compiler | Status | Notes |
|---|---|---|---|
| Windows 10/11 x64 | MSVC 14.4x+ | primary, CI-gated | PerMonitorV2 manifest |
| Linux x64 (X11, Wayland) | GCC 13+, Clang 17+ | supported | packages: `build-essential cmake ninja-build libgl1-mesa-dev libx11-dev libxext-dev libxrandr-dev libxcursor-dev libxi-dev libxss-dev libxkbcommon-dev libwayland-dev libegl1-mesa-dev libdbus-1-dev libudev-dev libsqlite3-dev` |
| macOS 12+ arm64 | AppleClang 15+ | supported | GL 3.2 core (deprecated by Apple, still functional); `-DGL_SILENCE_DEPRECATION`; Metal path = future `imgui_impl_sdlgpu3` swap (§3.2) |

## 19. Decision log

| ID | Decision | Reason |
|---|---|---|
| D-01 | SDL3 is the platform layer; GLFW not linked | user decision: maintenance and broader services (§3.2) |
| D-02 | OpenGL 3.3 core renderer, isolated in `iws_ui/render` | portable, no shader toolchain; swap path to SDL_GPU kept |
| D-03 | Static linking of ImGui/SDL/IWS libraries; arsenal modules are static libraries | single ImGui context; no plugin ABI |
| D-04 | Native arsenal backends loaded at run time with `SDL_LoadObject` | UI builds/starts without every arsenal built |
| D-05 | Minimum window 960×600; mobile layout rules not implemented | desktop application |
| D-06 | In-house JSON, HTTP (loopback), Markdown, plots, graph canvas, icons | `_source` limited to approved clones (§3.3) |
| D-07 | Session cookie kept in memory only | matches one-time launch-link model; no secrets on disk |
| D-08 | No `Origin` header from the native client | server accepts missing Origin; avoids allow-list changes |
| D-09 | Python backends reached only through the bridge protocol (§11.5) | no embedded interpreter, no GIL, crash isolation |
| D-10 | Old React and PySide6 UIs stay until per-area parity sign-off (PLAN Phase 9) | side-by-side migration |

## 20. Open questions (owner: operator/user)

1. Pin ImGui to `v1.93.1-docking` and SDL to `release-3.4.22`? (recommended, `_source/README.md` §4)
2. Approve any of the deferred libraries in §3.3 (ImPlot, imnodes, md4c, nanosvg)?
3. Provide IBM Plex Sans/Mono TTF files (OFL) for `ui_core/assets/fonts/`.
4. Approve the out-of-folder work items of PLAN §2.3 (arsenal bridge adapters; optional `iws serve --native-ui`).
5. `medical_image` capability (INV §2.3) points to `IWS_Aresenal/medical_image`, which does not exist — map it to
   `medical_arsenal` or keep it generic?
6. `OCR_module_arsenal`, `earth_visual` and `knowledge_graph` web sources could not be read during the survey
   (ARS coverage gaps); their module READMEs list what must be inventoried first.
