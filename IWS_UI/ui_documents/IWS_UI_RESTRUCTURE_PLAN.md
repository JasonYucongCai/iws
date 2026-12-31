# IWS UI — Restructure Plan (React + PySide6 → C++ Dear ImGui + SDL3)

| Field | Value |
|---|---|
| Document | `IWS_UI/ui_documents/IWS_UI_RESTRUCTURE_PLAN.md` (cited as **PLAN §n**) |
| Binding technical rules | [IWS_UI_TECHNICAL_SPECIFICATION.md](./IWS_UI_TECHNICAL_SPECIFICATION.md) (**TECH §n**) |
| Behaviour to reproduce | [React shell inventory](./20261230%20react_front_feature_inventory.md) (**INV §n**) · [Arsenal UI inventory](./20261230%20arsenal_ui_inventory.md) (**ARS §n**) |
| Status | Version 1.2, 2026-12-30. P1–P3 first pass, workspace cleanup, launcher and system tests done; see §12. |

This plan is written for **implementation agents**. Each task (`P<phase>.<n>`) is sized so that one agent can
finish it in one session, verify it, and hand over. Read §0 first, then only the task you were given plus the
TECH/INV/ARS sections it cites.

---

## 0. How an agent executes a task

1. **Read** this §0, §2, your task, and every TECH/INV/ARS section the task cites. Do not read the whole repo.
2. **Check prerequisites**: all tasks in "Depends on" are ✅ in §12. If not, stop and report.
3. **Stay inside the task's "Outputs"**. Files outside `IWS_UI` are never touched unless the task is
   one of the approval-gated items in §2.3 *and* the user approved it.
4. **Never modify `IWS_UI/_source/**`** (TECH §3.3, `_source/README.md`).
5. **Build and test** with the commands of TECH §12.5. A task is done only when:
   - `.\build.ps1 -Preset win-msvc-debug -Test` passes (and `win-msvc-release` builds) with zero warnings in IWS code;
   - the task's acceptance tests exist and pass;
   - `git -C IWS_UI\_source\<d> status --porcelain` is empty for `imgui`, `sdl`, `glfw`;
   - the module/folder `README.md` touched by the task is updated (status, how to run, what is missing).
6. **Update §12** (tracker) in this file: set the task to ✅ and add one line of notes (date, deviations).
7. If a TECH rule blocks you, do **not** work around it silently: write the problem under §14 "Agent notes" and stop.
8. Commit message format: `iws-ui: P<phase>.<n> <short title>` with the Copilot co-author trailer when applicable.

---

## 1. Target and strategy

- **Target**: one C++20 code base in `IWS_UI` — the essential, program-independent UI core in `ui_core/`
  (library, compute supervision, compute host) with the IWS shell and executables in `iws_ui/` and one
  module per arsenal in `arsenal_ui/<arsenal>`, plus `ui_size/`, `ui_tests/`, `ui_documents/` at the root
  — using Dear ImGui + SDL3 + OpenGL 3.3, built with CMake/Ninja (TECH §3–§5, §4).
- **What is replaced**: the React shell `IWS_UI/IWS_UI_system_front` (INV) and the PySide6/web arsenal UIs (ARS).
  The Rust API (`IWS_UI_IPP_backend_connection`) and all arsenal backends stay.
- **Strategy**: side-by-side. Old UIs keep working until each area passes its parity gate (§9). Order:
  1. build skeleton and foundation (no features), 2. shell parity (largest user-facing value, clear contract),
  3. shared heavy widgets, 4. arsenals from simplest/most-reused to largest, 5. decommission per area.
- **Parity definition**: every user-visible string, state, control, request and rule in the cited INV/ARS sections,
  plus their tests (INV §5, ARS "Tests"). Visual fidelity: same layout, tokens and typography (TECH §9); pixel
  equality with the browser is **not** required.

---

## 2. Ground rules

### 2.1 Folder ownership (summary of TECH §4)

| Path | Who |
|---|---|
| `_source/**` | operator only |
| `{CMakeLists.txt,CMakePresets.json,build.*,cmake/**}` (`IWS_UI/`) | build tasks; later tasks only append (new targets/options) |
| `ui_core/**` | essential UI functionality — library, `ui_management`, `ui_compute`; public API changes update callers in the same commit |
| `ui_size/**` | scaling policy |
| `iws_ui/**` | IWS customization — P3 shell, P4 app, P10 worker |
| `arsenal_ui/<id>/**` | that arsenal's P6 task only |
| `ui_core/assets/fonts/**` | operator only |
| `ui_tests/**`, `ui_documents/**` | tests and documents |

### 2.2 Global rules

- No new third-party code (TECH §3.3). Use the in-house fallback listed there.
- No Python/Node/Qt code in `IWS_UI`. (Bridge adapters live in the arsenals, §2.3.)
- Strings from INV/ARS are copied verbatim (TECH §14).
- No ImGui/GL/SDL-window calls from worker threads (TECH §6.3).
- Each task adds tests for the behaviour it introduces (TECH §12).

### 2.3 Approval-gated work outside `IWS_UI`

These are **separate tasks** that an agent may execute only after the user explicitly approves them. Until then
the dependent module shows "backend bridge not installed" and its README marks the gap.

| ID | Location | Change | Needed by |
|---|---|---|---|
| G-1 | `IWS_Aresenal/chip_design/_subsystem/ui_bridge/` | Python bridge adapter (TECH §11.5) exposing `eda2` run/read_gds/flatten/drc/ntqc | P6.12 |
| G-2 | `IWS_Aresenal/chip_manufacture_arsenal/_subsystem/ui_bridge/` | adapter for `lithography.study.evaluate`, FreeCAD catalog | P6.7 |
| G-3 | `IWS_Aresenal/FFR_arsenal/_subsystem/ui_bridge/` | adapter for example catalog/callouts (FreeCAD runs stay QProcess-style processes) | P6.8 |
| G-4 | `IWS_Aresenal/x301_arsenal/_subsystem/ui_bridge/` | optional: only if JSON result files are insufficient | P6.6 |
| G-5 | `IWS_Aresenal/cyber_security/_subsystem/ui_bridge/` | adapter for attack/kali agent runs + project store | P6.9 |
| G-6 | `IWS_Aresenal/research_arsenal/_subsystem/ui_bridge/` | adapter for `ResearchEngine`, arXiv, knowledge-graph service | P6.11 |
| G-7 | `IWS_System/IWS_System_core` | optional `iws serve --native-ui <path>`: start `iws_ui --token-stdin` and pipe the bootstrap token | P4.2 |
| G-8 | `.gitignore` (repo root) | ignore `IWS_UI/build/` and decide how the `_source` clones are tracked (TECH §4) | P1.1 |
| G-9 | `IWS_Aresenal/*/README` / `start.py` | add a `ui-native` command that starts `iws_arsenal_<id>_app` | P6.x (each) |

---

## 3. Phase overview

| Phase | Name | Goal | Depends on | Size |
|---|---|---|---|---|
| P0 | Operator preparation | pins, fonts, approvals | – | S |
| P1 | Build skeleton | CMake/presets/scripts, third-party targets, empty window, test runner | P0.1 (pins optional) | M |
| P2 | Foundation | core (json/http/jobs/log/settings/process/dlopen), theme, fonts, icons, base widgets, markdown, headless test driver | P1 | L |
| P3 | Shell parity | every INV view, dialog, poll and rule; INV §5 tests | P2 | XL |
| P4 | Launch integration | `connection.json`, launch URL, optional `iws serve --native-ui` | P3.1 | S |
| P5 | Shared heavy widgets | Plot2D, GraphCanvas, MeshViewer3D, ImageView, LogConsole, ProcessPanel, MetricCard, bridge client | P2 | L |
| P6 | Arsenal modules | one task per arsenal (ARS §1–§13, OCR) | P3.6 (arsenal host), P5 parts | XL |
| P7 | SI viewer (optional) | native replacement for `IWS_SI/si_viewer` | P5, P3.9 | M |
| P8 | Packaging and CI | install layout, notices, Linux/macOS builds, CI scripts | P3 | M |
| P9 | Decommission | retire old UIs per area after sign-off | per-area parity | S each |

```text
P0 ─► P1 ─► P2 ─┬─► P3 ─┬─► P4
                │       ├─► P8
                │       └─► P6 (needs P3.6 + the P5 widgets each arsenal uses) ─► P9
                └─► P5 ─┴─► P7
```

---

## 4. Phase 0 — Operator preparation (human)

| ID | Task | Acceptance |
|---|---|---|
| P0.1 | Decide pins: `imgui` → `v1.93.1-docking`, `sdl` → `release-3.4.22` (`_source/README.md` §4–§5). Record commits in `_source/README.md` §1 | table updated |
| P0.2 | Copy IBM Plex Sans (Regular, Medium, SemiBold, Bold) and IBM Plex Mono (Regular, Medium) **TTF** + `OFL.txt` into `ui_core/assets/fonts/` (TECH §9.2) and fill `ui_core/assets/README.md` | files present |
| P0.3 | Answer TECH §20 open questions (deferred libraries, G-items, `medical_image`, unread sources) | answers written into TECH §19/§20 |
| P0.4 | Confirm toolchain: VS Build Tools with C++ workload (present: VS 18, MSVC 14.52) | `.\build.ps1` finds vcvars, cmake, ninja |

P1–P3 do **not** block on P0.2/P0.3 (fallback fonts and in-house libraries are used).

---

## 5. Phase 1 — Build skeleton

### P1.1 CMake project, presets, scripts
- **Cites**: TECH §4, §5.1–§5.2, §5.5–§5.6, §5.8.
- **Outputs**: `IWS_UI/CMakeLists.txt`, `CMakePresets.json`, `build.ps1`, `build.sh`, `cmake/IwsCompileOptions.cmake`,
  `cmake/IwsAssets.cmake`; `ui_core/CMakeLists.txt`; `iws_ui/CMakeLists.txt`; `arsenal_ui/CMakeLists.txt` (loop over enabled modules).
- **Acceptance**: `.\build.ps1 -Preset win-msvc-debug` configures and builds an empty `iws_ui_core_lib`;
  `-Clean` works; script finds VS-bundled CMake/Ninja when not on PATH; no file appears under `_source`.
- If G-8 is not approved: list the needed `.gitignore` lines in `IWS_UI/README.md` instead.

### P1.2 Third-party targets
- **Cites**: TECH §5.3–§5.4, §5.7.
- **Outputs**: `cmake/IwsThirdParty.cmake`; `ui_core/include/iws_ui/iws_imconfig.h`; `ui_core/src/core/imgui_assert.cpp`.
- **Acceptance**: targets `iws_imgui_core`, `iws_imgui_sdl3_gl3`, `iws_imgui_null`, `SDL3::SDL3-static` build
  in Debug and Release; ImGui compiled once; IWS warnings flags not applied to third-party targets.

### P1.3 Minimal application window
- **Cites**: TECH §6.2, §7.1–§7.3, §7.7 (`--screenshot`), §13 (`--smoke-test`, `--demo`, `--frames`).
- **Outputs**: `iws_ui/src/app/{main.cpp,cli.cpp,app_loop.cpp}`, `ui_core/src/platform/window.cpp`,
  `iws_ui/src/render/{gl_api.cpp,texture.cpp}`, `iws_ui.rc` + manifest.
- **Acceptance**: `iws_ui --demo` shows the ImGui demo window with SDL3+GL3, DPI-correct; idle CPU < 1 % (TECH §15);
  `iws_ui --smoke-test` exits 0; `--screenshot out.png` writes a PNG; CTest runs the smoke test (label `slow`).

### P1.4 Test framework
- **Cites**: TECH §12.1, §12.3 (skeleton only).
- **Outputs**: all tests live in `ui_tests` (`support/iws_test.h`, runner `main`, `core/`, `ui/`, `shell/`);
  targets `iws_ui_core_tests`, `iws_ui_tests`, `iws_ui_shell_tests`.
- **Acceptance**: `ctest --preset win-msvc-debug` runs all executables; `--filter`/`--list` work.

---

## 6. Phase 2 — Foundation

| ID | Task | Cites | Outputs (under `iws_ui/`) | Acceptance tests |
|---|---|---|---|---|
| P2.1 | `Result`, logging, UTF-8 path helpers, UUID v4, time formatting (`h:mm`, medium date) | TECH §6.4–§6.5, §14 | `core/{result,log,strings,uuid,time}.*` | unit tests; log never prints strings marked secret |
| P2.2 | JSON DOM, parser, serializer, typed getters | TECH §8.3 | `core/json.*` | RFC 8259 suite (valid/invalid), depth 128, surrogates, pretty print |
| P2.3 | JobQueue, StopToken, Generation, Timers, UI-thread assertion, wake event | TECH §6.2–§6.3, §8.6 | `core/{job_queue,timers}.*` | completion runs on UI thread; stale generation dropped; exception → `UI_JOB_EXCEPTION` |
| P2.4 | Settings (`iws_ui_settings.json`, pref path, `imgui.ini` location, `--reset-layout`) | TECH §6.6 | `core/settings.*` | round-trip; no secret keys accepted |
| P2.5 | HTTP client, URL, cookie jar, loopback guard | TECH §8.1 | `net/*` | against `MockHttpServer`: content-length, chunked, 204, timeouts, `Host` header, no `Origin`, cookie capture, non-loopback refused |
| P2.6 | Platform services: process runner, shared library, file dialogs, clipboard, image loader, open URL | TECH §7.4–§7.8 | `platform/*`, `render/texture.*` | spawn `cmake --version`-like known exe and read lines; missing DLL → typed error; PNG load→texture (UI test) |
| P2.7 | Theme tokens, `theme::apply(scale)`, fonts (Plex or fallback, CJK merge), DPI change handling, user zoom | TECH §7.2, §9.1–§9.2 | `theme/{tokens,theme,fonts}.*` | style values match tokens; fallback fonts used when Plex missing; scale change rebuilds style |
| P2.8 | Vector icons | TECH §9.3 | `theme/icons.*` | each icon renders without asserts; screenshot test (slow) |
| P2.9 | Base widgets: Button kinds, IconButton, Switch, Pill/Badge/StatusDot, Banner, Card, text styles, Dialog, ContextMenu, SearchField, LoadingBar/Spinner, KeyValueTable, animations + reduce-motion | TECH §9.6, §10.1–§10.4 | `widgets/*` | headless tests per widget: click/toggle/Esc/keyboard behaviour (ContextMenu keys INV §2.1, Dialog Esc rule INV §2.7) |
| P2.10 | RichText + Markdown parser/view with link policy and fence hook | TECH §10.5, INV §6 | `markdown/*`, `widgets/rich_text.*` | INV §5 #11 (bold→strong, inline code, GFM table, raw HTML dropped, image→alt), link-policy cases of INV §6 |
| P2.11 | Headless `UiDriver` + `MockHttpServer` + probe registry (`IWS_PROBE`) | TECH §10.3, §12.3 | `ui_tests/support/*` | driver can click/type/find by label; mock records requests |

P2.1–P2.4 first (sequential); then P2.5, P2.6, P2.7→P2.8→P2.9→P2.10 can run in parallel agents; P2.11 any time
after P1.4 (P2.9/P2.10 tests need it).

---

## 7. Phase 3 — Shell parity (`iws_ui/src/shell`)

Every task ports the cited INV section **completely** (strings, states, requests, polls, errors) and the listed
INV §5 tests (`inv5_<n>_*`).

| ID | Task | Cites | Outputs | INV §5 tests |
|---|---|---|---|---|
| P3.1 | API types, client functions, validators, error mapping | TECH §8.4, INV §3 | `api/*` | all `api.test.ts` cases |
| P3.2 | Shell state, actions, startup sequence, auth screen, sign-in, error banner | INV §1 (Startup, Auth screen, Global state, Errors), TECH §8.2 | `shell/{shell_state,shell_actions,shell}.*`, `views/auth_view.cpp` | token parsing, 401 → auth screen, startup defaults (#16 reasoning default) |
| P3.3 | Layout: sidebar, topbar, breadcrumbs, agent select, connection pill, details panel, responsive rules, navigation | INV §1 (Main layout, Navigation), TECH §9.4–§9.5 | `views/{sidebar,topbar,details_panel}.cpp` | nav resets arsenal subview; breakpoints hide panel |
| P3.4 | History: HistoryRow, actions menu, dialogs (create/rename/move/delete), Sessions view, Projects view | INV §2.1 | `views/{history_row,history_dialogs,sessions_view,projects_view}.cpp` | #17 slow load does not replace later selection; project create+move |
| P3.5 | Chat view: transcript (auto-scroll rule, optimistic message, outcome pills, Use Offline), TurnDiagnostics, guardrail approval, composer (Enter/Shift+Enter, selects, Stop), send flow, cancel retries, activity polling, IncidenceDialog | INV §2.0, §1 (Polling) | `views/{chat_view,transcript,turn_diagnostics,approval_panel,composer,incidence_dialog}.cpp` | #4, #9, #10, #14, #15 (approval part), #18, #19, #20, #21, #22 |
| P3.6 | Capabilities: Arsenal/Spear lists, switches, unbound inventory, Skill dialog, **arsenal module host** (registry lookup, lazy create, breadcrumb, Back), generic CapabilityWorkbench (inputs per view, run, Ask agent, results, agent activity), attach/detach to chat | INV §2.3–§2.4, TECH §11.1, §11.3, §11.6 | `views/{capability_view,capability_workbench,skill_dialog,arsenal_host}.cpp`, `arsenal/*` (public API), generated registry | #5, #6 (with generic workbench until modules exist), #7, #12, #13, #15 (OCR attach + result) |
| P3.7 | Automations panel + editor + delete + run + 15 s poll | INV §2.2, §1 (Polling) | `views/automations_view.cpp`, `views/automation_editor.cpp` | #1, #2, #3 |
| P3.8 | Backend dialog: Guardrails tab, LLM backends list/editor/remove, deployment + unavailable profiles | INV §2.5 | `views/backend_dialog.cpp` | `WorkspacePanels.test.tsx` cases |
| P3.9 | SI workbench: catalog, tabs, corpora filter, operations, reader with local links, linked documents | INV §2.6 | `views/si_workbench.cpp`, `views/si_reader.cpp` | #8 (all bullets) |
| P3.10 | Shell polish: animations, focus/keyboard pass, screenshot set for all views vs `IWS_UI/screenshots/*.png` | INV §4, TECH §9.6, §17 | screenshots in `build/.../screenshots` (not committed) | #23 equivalent: no callbacks after shell destruction (jobs cancelled) |

**Parity gate G-SHELL** (enables P9.1): all P3 tasks ✅; every INV §5 scenario has a passing test; manual run
against a real `iws serve` backend for: sign-in via launch link, chat send/stop/approve, automation run, backend
edit, SI read; user sign-off recorded in §12.

---

## 8. Phase 4 — Launch integration

| ID | Task | Acceptance |
|---|---|---|
| P4.1 | `connection.json` discovery, `--api`, `--launch-url`, `IWS_UI_LAUNCH_URL`, `--token-stdin` (TECH §8.2) | unit tests for resolution order; manual: paste of `iws serve` launch URL signs in |
| P4.2 | (G-7, approval-gated) `iws serve --native-ui <exe>` in `IWS_System_core`: spawn `iws_ui --api http://<authority> --token-stdin`, write the bootstrap token to its stdin | Rust test in `IWS_System_core`; manual run |
| P4.3 | Document start-up in `ui_core/README.md` and `iws_ui/README.md` | docs updated |

> 2026-12-30: P4.2 was delivered as the operator launcher `IWS_System/system_start/start.py` (one
> command / `start.cmd` double-click): it starts `iws-system serve`, reads the printed launch link and
> opens `iws_ui --api <origin> --launch-url <link>`. No `iws serve --native-ui` flag was added to the
> Rust binary. See §12.3.

---

## 9. Phase 5 — Shared heavy widgets (`iws_ui/widgets`)

| ID | Widget(s) | Cites | Acceptance |
|---|---|---|---|
| P5.1 | `LogConsole`, `CodeView`, `MetricCard`, `Collapsible`, `RadioCard` (if not done in P3) | TECH §10.4 | headless tests; 100 k-line LogConsole scrolls with clipper |
| P5.2 | `ImageView` | TECH §10.4, §7.8 | fit/zoom-at-cursor/pan/double-click tests; 8 k image upload on UI thread only |
| P5.3 | `Plot2D` (line, scatter, bar, area, heatmap + colour bar, legend, hover, pick, pan/zoom/fit, nice ticks) | TECH §10.4 | tick algorithm unit tests; pick returns correct cell; screenshot |
| P5.4 | `GraphCanvas` (FR, live force, layered, external positions; select/drag/hover/edge labels/fit; edit mode) | TECH §10.4 | layout determinism with fixed seed; 2 000 nodes interactive (perf test, label `slow`) |
| P5.5 | `MeshViewer3D` (FBO, components, visibility, highlight, orbit/pan/zoom/reset, pick, 2-D overlay callback) | TECH §7.7, §10.4 | loads ARS §2 mesh JSON format; pick test; screenshot |
| P5.6 | `ProcessPanel` + `ProcessRunner` UI glue | TECH §7.5 | run/cancel/exit-code tests with a helper exe built in tests |
| P5.7 | `BridgeClient` (bridge v1) + test bridge executable (C++ echo bridge in `tests/support`) | TECH §11.5 | request/response/event/cancel/restart tests |

All P5 tasks are independent of each other and of P3 (only P2 needed).

---

## 10. Phase 6 — Arsenal modules (`arsenal_ui/<arsenal>`)

Each task: create the module per `arsenal_ui/README.md`, register it (TECH §11.3), port the ARS section's
behaviour and tests, build the standalone app, update the arsenal README in `arsenal_ui/<arsenal>/README.md`.
Backends are reached only by the patterns of TECH §11.4. Order is by dependency and reuse value.

| ID | Arsenal (folder) | ARS | Pattern(s) | Needs | Size |
|---|---|---|---|---|---|
| P6.1 | `OCR_module_arsenal` | INV §2.3–§2.4 (OCR) | A | P3.6 | S |
| P6.2 | `news_monitor` | ARS §10, INV §2.3 | A (dashboard/status/sources/fetch) + B (article list/body, charts data) | P5.3 | M |
| P6.3 | `knowledge_graph` | ARS §9, INV §2.3 (iframe relay table) | A (`overview`/`search:`/`graph:`/`read:`) | P5.4, P2.10 | M |
| P6.4 | `recursive_improvement` | ARS §12 | A + B | P5.1 | S–M |
| P6.5 | `multi_agent_constract` | ARS §11 | A + B (8844) | P5.4 (edit mode) | S–M |
| P6.6 | `x301_arsenal` | ARS §4 | E (JSON results) + D-light (`ProcessPanel` runs `start.py sim/foam/build`) | P5.2, P5.3, P5.6 | L |
| P6.7 | `chip_manufacture_arsenal` | ARS §2 | D (G-2) + E (mesh JSON, PNG) | P5.3, P5.5, P5.6, P5.7 | M |
| P6.8 | `FFR_arsenal` | ARS §3 | E (mesh JSON/PNG via FreeCAD processes) + D (G-3) | P5.2, P5.5, P5.6 | M–L |
| P6.9 | `cyber_security` | ARS §5 | C (`ui_core.dll` `uc_*`) + D (G-5) | P5.1, P5.4 | L |
| P6.10 | `medical_arsenal` | ARS §6 | B (8765/8770; optionally C `medical_arsenal_async`) | P5.1, P5.4 | L |
| P6.11 | `research_arsenal` | ARS §8 | D (G-6) + read-only SQLite (TECH §7.9) | P5.1, P5.4, P2.10 fence hook | XL |
| P6.12 | `chip_design` | ARS §1 | C (`iws_gds_qt` `gds_session_*`, GDSR frames) + D (G-1) | P5.1, P5.6, P5.7 | XL |
| P6.13 | `financial_futures_arsenal` | ARS §7 | B (FastAPI 8765) + read-only SQLite | P5.3, P5.4 | XL (web screens) |
| P6.14 | `ZDR_arsenal` | ARS §13 | E (static status content) | P2.10 | S |

Per-arsenal **parity gate G-<id>**: module's ARS behaviours implemented, its ported tests pass, standalone app
works, user sign-off in §12. Large arsenals (chip_design, research, financial, cyber) MAY be split by the executing
agent into sub-tasks `P6.n.a/b/c` (one per window/tab group in ARS), recorded in §12 before starting.

Arsenals with no UI (ARS §14) get no task. `medical_image` waits for TECH §20 Q5.

---

## 11. Phases 7–9

### P7 — SI viewer (optional)
| ID | Task | Acceptance |
|---|---|---|
| P7.1 | Native SI viewer as a shell-independent app `iws_si_viewer` in `iws_ui` (not an arsenal): corpus tree, documents/search tabs, Reader (MarkdownView with SI links), Facsimiles (ImageView), Record (KeyValueTable), Corpus (ARS §15). Data via `iws_si.exe` JSON-lines service where available, else read-only SQLite (TECH §7.9) | ports `IWS_SI/si_viewer` behaviour; Python viewer untouched |

### P8 — Packaging and CI
| ID | Task | Acceptance |
|---|---|---|
| P8.1 | `cmake --install` layout + `THIRD_PARTY_NOTICES.md` generation (TECH §5.8–§5.9) | `dist/iws_ui` runs from a clean folder |
| P8.2 | Linux and macOS builds via `build.sh` (TECH §18) | presets build and tests pass on each OS |
| P8.3 | CI script (`ui_core/ci/ci.ps1`, `ci.sh`) running build + headless tests (`IWS_UI_HEADLESS_CI=1`) | green run documented |

### P9 — Decommission (each item needs explicit user approval)
| ID | Retire | Gate |
|---|---|---|
| P9.1 | `IWS_UI/IWS_UI_system_front` (React), `IWS_UI/runtime/browser`, vite dev origin in `connection.json` allow-list | G-SHELL + P4 |
| P9.2 | Each arsenal's `_representations/*` PySide6/web UI and its Qt tests | G-<id> |
| P9.3 | `IWS_SI/si_viewer` (Python) | P7 gate + user decision (the Python viewer was requested explicitly) |

Decommission = move to the arsenal's `_data/assets/<date> legacy pre-rewrite/` (existing repo convention, see
`cyber_security/_data/assets/20261227 legacy pre-rewrite/`) or delete, as the user chooses.

---

## 12. Progress tracker

Status: ⬜ open · 🟨 in progress · ✅ done · ⛔ blocked (reason in notes)

> **Name change (2026-12-30, pass 4):** the UI executable is now `iws_ui_core` (UI process) plus
> `iws_ui_compute` (compute host); the `iws_ui` module/library folder and the `iws_ui_*_lib` library targets
> keep their names. Entries written before pass 4 say `iws_ui` where the executable is meant — see §12.4
> and `UI_PROCESS_ARCHITECTURE.md`.

| Task | Status | Notes (date, agent, deviations) |
|---|---|---|
| P0.1 pins | ⬜ | `_source` still tracks development heads; recommended pins recorded in `_source/README.md` §4 |
| P0.2 fonts | ⬜ | IBM Plex TTFs to be copied by the operator; the code falls back to Roboto/Cousine |
| P0.3 open questions | ⬜ | |
| P0.4 toolchain | ✅ | 2026-12-30: VS 18 Build Tools, MSVC 14.52.37025, CMake 4.3.1-msvc1, Ninja 1.13.2 found (not on PATH) |
| P1.1 CMake/presets/scripts | ✅ | 2026-12-30: `CMakeLists.txt`, `CMakePresets.json` (win/linux/macos), `cmake/Iws*Options`, `build.ps1`/`build.sh` (vswhere + bundled CMake/Ninja, `_source` clean check) |
| P1.2 third-party targets | ✅ | 2026-12-30: `cmake/IwsThirdParty.cmake` → `iws_imgui_core`, `iws_imgui_sdl3_gl3`, `iws_imgui_null`, `SDL3::SDL3-static`, `iws_ui_assert`; `iws_imconfig.h` |
| P1.3 minimal window | ✅ | 2026-12-30: `iws_ui` runs with SDL3+GL3, `--smoke-test`, `--screenshot`, `--frames`, `--demo`, `--reset-layout`; PerMonitorV2 manifest + `.rc`; smoke test registered (label `slow`) |
| P1.4 test framework | ✅ | 2026-12-30: `ui_tests/support/iws_test.h` + runner (`--filter`, `--list`), `iws_ui_core_tests`, `iws_ui_tests`, `iws_ui_shell_tests` (tests relocated to `ui_tests`, see §12.2) |
| P2.1 Result/log/strings/uuid/time | ✅ | 2026-12-30: `core/{result,log,strings,time,uuid}.*`; tests for JSON/URL/time/uuid/settings |
| P2.2 JSON | ✅ | 2026-12-30: in-house RFC 8259 parser (`iws::core::json`), depth 128, surrogates, pretty print |
| P2.3 JobQueue/Timers/Generation | ✅ | 2026-12-30: in-house `StopToken`, workers, completions on UI thread, `UI_JOB_EXCEPTION` |
| P2.4 Settings | ✅ | 2026-12-30: `iws_ui_settings.json` in SDL pref path, secret keys rejected |
| P2.5 HTTP/URL/cookie | ✅ | 2026-12-30: loopback-only HTTP/1.1 client (content-length + chunked), URL parser, in-memory cookie jar |
| P2.6 platform services | 🟨 | 2026-12-30: window, clipboard, open URL, base/pref path done; process runner, shared library, file dialogs, image loader still open |
| P2.7 theme/fonts | ✅ | 2026-12-30: INV §4 tokens, `theme::apply`, IBM Plex + fallback fonts, zoom 75–200 % |
| P2.8 vector icons | ✅ | 2026-12-30: `theme/icons.*` draws all 29 icons with `ImDrawList` |
| P2.9 base widgets | ✅ | 2026-12-30: `Button` kinds, `Switch`, `Pill`/`Badge`/`StatusDot`, `Banner`, `Card`, text styles, `Dialog`, `SearchField`, `LoadingBar`/`Spinner`, `KeyValueTable`, probe registry |
| P2.10 RichText + Markdown | ✅ | 2026-12-30: in-house CommonMark subset + GFM tables, raw HTML dropped, images → alt text, link policy hook |
| P2.11 headless UiDriver + MockHttp | ✅ | 2026-12-30: `ui_tests/support/{ui_driver,mock_http_server}.*` (click/press_key/type_text by probe label; loopback scripted server with request capture) |
| P3.1 API types/client/validators | ✅ | 2026-12-30: every INV §3 endpoint in `iws::api::IwsApi`, outcome/reason-code validators, error mapping |
| P3.2 shell state/actions/auth | ✅ | 2026-12-30: startup sequence, token bootstrap, auth screen, reasoning default rule |
| P3.3 layout (sidebar/topbar/details) | ✅ | 2026-12-30: 248 / flexible / 276 columns, breakpoints 1120, breadcrumbs, agent select, connection pill |
| P3.4 history views/dialogs | 🟨 | 2026-12-30: Sessions, Projects, create/rename/move/delete dialogs; the sidebar `⋯` context menu (INV §2.1 key handling) is not wired yet |
| P3.5 chat view | 🟨 | 2026-12-30: transcript, optimistic turn, outcome pills, Use Offline, approval panel, composer, Stop with 404 retry, IncidenceDialog; TurnDiagnostics summary only (collapsed trace toggle missing) |
| P3.6 capabilities + arsenal host | 🟨 | 2026-12-30: Arsenal/Spear lists, switches, inventory, generic workbench, attach/detach, native module host, registry; SkillDialog form still open |
| P3.7 automations | ✅ | 2026-12-30: list, switches, run, editor with daily validation, delete dialog, 15 s poll not wired yet |
| P3.8 backend dialog | 🟨 | 2026-12-30: Guardrails tab + LLM backends list/editor/remove; capability switches and reasoning-effort editor rows still open |
| P3.9 SI workbench | 🟨 | 2026-12-30: catalog, corpora/construct/utilities tabs, search/read/inspect/verify, reader, linked docs; SI markdown links not routed to the reader yet |
| P3.10 shell polish | ⬜ | animations, focus/keyboard pass, screenshot set |
| G-SHELL sign-off | ⬜ | |
| P4.1 launch inputs | 🟨 | 2026-12-30: `--api`, `--connection`, `--launch-url`, `IWS_UI_API`, `IWS_UI_LAUNCH_URL`, `--token-stdin` implemented; token parsing/sign-in covered by `iws_ui_shell_tests` (an explicit resolution-order unit test is still open) |
| P4.2 native launch | ✅ | 2026-12-30: delivered as `IWS_System/system_start/start.py` + `start.cmd` (user request) instead of `iws serve --native-ui`; `--verify` and launcher tests exercise the real backend |
| P4.3 start-up docs | ✅ | 2026-12-30: `ui_core/README.md`, `iws_ui/README.md`, `IWS_SETUP_AND_OPERATION.md`, `README.md`, `IWS_System/system_start/README.md`, `IWS_System/system_tests/README.md` |
| P5.1 – P5.7 | ⬜ | |
| P6.1 OCR_module_arsenal | 🟨 | 2026-12-30: registered module (generic host view); native OCR views open |
| P6.2 news_monitor | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.3 knowledge_graph | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.4 recursive_improvement | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.5 multi_agent_constract | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.6 x301_arsenal | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.7 chip_manufacture_arsenal | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.8 FFR_arsenal | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.9 cyber_security | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.10 medical_arsenal | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.11 research_arsenal | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.12 chip_design | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.13 financial_futures_arsenal | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P6.14 ZDR_arsenal | 🟨 | 2026-12-30: registered module (generic host view); native views open |
| P7.1 SI viewer | ⬜ | |
| P8.1 – P8.3 | ⬜ | |
| P9.x | ⬜ | |
| P10.1 auto scaling (`IWS_UI/ui_size`) | ✅ | 2026-12-30: `iws_ui_size_lib` (resolution + OS content scale + window size + user zoom → one layout scale), `Window::display_metrics`, `Shell::update_scale`, `--scale`/`IWS_UI_SCALE`, docs `IWS_UI/ui_size/UI_SIZE_SCALING.md`, tests `ui_tests/core/test_ui_size.cpp` |
| P10.2 compute processes (`ui_management` + `ui_compute`) | ✅ | 2026-12-30: protocol v1 + `ComputePool` supervision (`iws_ui_management_lib`), `iws_ui_compute` host + `iws_api`/`markdown` workers, `cmake/IwsCompute.cmake`, exe renamed `iws_ui_core`, `ComputeApiTransport`, `MarkdownView` parse cache, docs `UI_PROCESS_ARCHITECTURE.md`, tests `iws_ui_compute_tests` |

### 12.1 Completed in the initial C++ reconstruction (2026-12-30)

- `IWS_UI/IWS_UI_IPP_backend_connection`, `IWS_UI/IWS_UI_system_front` and `IWS_UI/runtime` were moved to
  `assets/20261229 pyside6 IWS_UI/` (see `assets/20261229 pyside6 IWS_UI/RELOCATION.md`). Both the root
  `Cargo.toml` member list and the `iws-ui-connection` workspace dependency path were updated (the workspace still
  resolves); `IWS_System_core` still writes `IWS_UI/runtime/connection.json` at run time.
- `ui_core` builds with `.\build.ps1 -Preset win-msvc-debug -Test` and `-Preset win-msvc-release -Test`; both
  configurations pass `iws_ui_core_tests`, `iws_ui_tests`, `iws_ui_shell_tests` and the `iws_ui_smoke` test.
- `arsenal_ui/` holds one registered module per arsenal (see `arsenal_ui/ARSENAL_UI_SETUP_NOTE.md`). Each module
  is a `GenericArsenalModule` (descriptor + backend note) hosted by the shell; the native arsenal views of
  PLAN Phase 6 replace the generic body without touching the shell.
- Remaining work is the `🟨`/`⬜` rows above; in particular the INV §5 acceptance tests (`inv5_<n>_*`) and the
  heavy widgets of Phase 5.

### 12.2 Workspace cleanup (2026-12-30, second pass)

- `IWS_UI_RESTRUCTURE_PLAN.md` and `IWS_UI_TECHNICAL_SPECIFICATION.md` moved from `ui_core/` into
  `ui_documents/` (all reference documents now live there). Their relative links were updated.
- All test sources moved from `iws_ui/tests/` into `ui_tests/` (`support/`, `core/`, `ui/`, `shell/`),
  registered from `ui_tests/CMakeLists.txt`. See `ui_tests/README.md`.
- Removed residue: stray `ui_core/imgui.ini`; the shell no longer writes `imgui.ini` into the working directory
  unless `--reset-layout`/pref path asks for it (`Window` defaults `io.IniFilename` to `nullptr`).
- `.gitignore`: removed the stale React shell rules (`IWS_UI/IWS_UI_system_front/...`), collapsed the legacy
  runtime rules into `IWS_UI/runtime/` (still recreated by `IWS_System_core`), and added
  `IWS_UI/build/` and `IWS_UI/ui_core/imgui.ini` (since pass 5: `IWS_UI/build/` and `IWS_UI/imgui.ini`,
  because the CMake root moved to `IWS_UI/`).
- Test totals after this pass: `iws_ui_core_tests` 31, `iws_ui_tests` 27, `iws_ui_shell_tests` 7 (all green in
  Debug and Release).

### 12.3 Launcher, system tests and documentation (2026-12-30, third pass)

- `IWS_System/system_start/start.py` (+ `start.cmd`): one-button start of the Rust backend and this C++ UI.
  It runs `iws-system --config <profile> serve`, parses the `IWS local interface:` launch link, waits for
  `/api/v1/health` → `ready`, then starts `iws_ui --api <origin> --launch-url <link>`; closing the UI stops the
  backend. Modes: `--build`, `--no-ui`, `--keep-serving`, `--check`, `--verify`, `--dry-run`, `--view`,
  `--arsenal`. Documented in `IWS_System/system_start/README.md`.
- `IWS_System/system_tests/`: Python `unittest` suite (stdlib only) based on the Auto Work log records —
  `test_system_cli.py` (validate/doctor/init), `test_system_assets.py` (profiles, manifests, `ipp.node.json`,
  `system.env.json`, snapshots, relocated UI layout), `test_launcher.py` (helpers, `--check`, `--dry-run`,
  `--verify`), `test_ui_binary.py` (`--help`, smoke test, screenshots), `test_service_e2e.py` (isolated
  `serve`: launch link, health, one-time bootstrap cookie, four channels). `serve` tests run on a temporary
  profile copy on an OS-assigned port; `IWS_SYSTEM_SKIP_SERVE_TESTS=1` and `IWS_UI_HEADLESS_CI=1` skip them.
  47 tests, all green.
- Documents refreshed for the native UI: `README.md`, `IWS_SETUP_AND_OPERATION.md`, `IWS_UI/ui_core/README.md`,
  `IWS_UI/iws_ui/README.md`, TECH §8.2/§13. The React/Vite/npm instructions were replaced by the
  launcher, the manual `iws_ui --api --launch-url` start and the C++ build/test commands.
- Tracker: P4.1 🟨, P4.2 ✅ (launcher deviation), P4.3 ✅.

### 12.4 Automatic scaling and the UI/compute process split (2026-12-30, fourth pass)

- **Automatic scaling** — new top-level module `IWS_UI/ui_size` (`include/iws_size/ui_scale.h`, `src/ui_scale.cpp`,
  library `iws_ui_size_lib`, no ImGui/SDL dependency). `layout_scale` = resolution factor (relative to 1920×1080,
  divided by the OS content scale, never below 1.0) × window factor (0.85–1.20) × user zoom (0.75–2.0), clamped
  0.60–3.0. `platform::Window` reads `DisplayMetrics` from SDL and derives the default window size
  (1440×900 × auto scale, capped at 90 % of the work area) and the minimum size; `theme::apply(layout_scale)`
  sets `FontScaleMain` and `dp()`; `PushFont` sizes stay unscaled. `Shell::update_scale()` applies it per frame,
  `Ctrl +/-/0` changes the user zoom (persisted as `ui.zoom`), `--scale`/`IWS_UI_SCALE` pin it, and the INV
  breakpoints are compared in design units. Table, tuning and limits: `IWS_UI/ui_size/UI_SIZE_SCALING.md`.
- **Process split** — the UI executable is now `iws_ui_core` and only draws; `iws_ui_compute` hosts workers
  (JSON lines on stdio, protocol v1) supervised by `ui_management::ComputePool` (spawn, `hello` handshake,
  routing, timeouts, bounded restarts, graceful shutdown, stats). `IwsApi` gained an `IwsApiTransport` hook so
  the shell's API traffic goes through the `iws_api` worker without a dependency cycle; the session cookie lives
  in that worker. `MarkdownView` caches parses. `--no-compute` / a missing host falls back to in-process I/O, so
  the UI still starts. `cmake/IwsCompute.cmake` registers workers (`iws_add_compute_worker`), generates the
  registry and builds hosts (`iws_add_compute_host`), so other programs can configure their own compute
  processes. Design: `ui_documents/UI_PROCESS_ARCHITECTURE.md`.
- **Tests** — `ui_tests/core/test_ui_size.cpp` (policy table), `ui_tests/core/test_compute.cpp`
  (`iws_ui_compute_tests`: protocol, `WorkerHost`, `ComputePool` against the real host), updated
  `ui_tests/ui/test_theme.cpp` (`apply`/`dp`/`FontScaleMain` instead of the removed zoom API),
  `test_ui_binary.py` (`--help`, `--scale` screenshot, `iws_ui_compute --list`), `test_launcher.py`,
  `test_system_assets.py` (new modules). CTest 5/5 in Debug and Release; 50 Python system tests green.
- **Launcher** — `start.py`/`start.cmd` locate `iws_ui_core`, pass `--compute <iws_ui_compute>` when present and
  build the default `all` target (`iws_ui_core` + `iws_ui_compute`).

### 12.5 Folder restructure: ui_core core, customizations at the root (2026-12-30, fifth pass)

- **Reason**: `ui_core` mixed essential, reusable UI functionality with IWS-specific code. The user asked for
  `ui_core` to hold only the core and for `iws_ui`, `arsenal_ui`, `ui_tests` and `ui_documents` to live directly
  under `IWS_UI/` as customizations built on `ui_core`.
- **New layout (`IWS_UI/` is the CMake project root)**:

  ```text
  IWS_UI/
  ├── CMakeLists.txt, CMakePresets.json, build.ps1, build.sh, README.md
  ├── cmake/, _source/, screenshots/, runtime/, build/
  ├── ui_core/    include/, src/, assets/, ui_management/, ui_compute/      (essential, reusable)
  ├── ui_size/    scaling policy
  ├── iws_ui/     src/{shell,app,compute}   (shell views, iws_ui_core exe, iws_api worker)
  ├── arsenal_ui/ per-arsenal modules
  ├── ui_tests/   all tests
  └── ui_documents/  TECH, PLAN, INV, ARS, guide, process architecture
  ```

- **Code split**: the former `ui_core/iws_ui` module was split — `include/iws_ui/**`, `src/{core,net,api,platform,
  theme,widgets,markdown,arsenal}`, `src/app/standalone_main.cpp` and `assets/` moved to `ui_core/`; `src/shell/`,
  `src/app/main.cpp` (+ `.rc`/`.manifest`) and `src/compute/iws_api_worker.cpp` stayed in `iws_ui/`. Target names
  are unchanged (`iws_ui_core_lib`, `iws_ui_widgets_lib`, `iws_ui_arsenal_api`, `iws_ui_shell_lib`,
  `iws_ui_management_lib`, `iws_ui_compute_host_lib`, `iws_ui_size_lib`, executables `iws_ui_core`,
  `iws_ui_compute`, `iws_arsenal_<id>_app`).
- **Build**: top-level `IWS_UI/CMakeLists.txt` adds `ui_size`, `ui_core`, `iws_ui`, `arsenal_ui`, `ui_tests`,
  generates the arsenal and compute registries and builds the two aggregating executables (`iws_ui_core` links
  shell + arsenal modules + registry; `iws_ui_compute` links every registered worker, now `markdown` from
  `ui_core/ui_compute` and `iws_api` from `iws_ui`). The build output is `IWS_UI/build/<preset>/bin/`; presets
  are unchanged because `sourceDir` moved with the files. The cmake modules use `IWS_UI_ROOT`,
  `IWS_UI_CORE_ROOT`, `IWS_UI_COMPUTE_ROOT`, `IWS_UI_IWS_ROOT` and `IWS_UI_SIZE_ROOT`.
- **Tooling**: launcher (`start.py`) and system test harness (`system_cli.py`) look for the UI in
  `IWS_UI/build/<preset>/bin/iws_ui_core` and build via `IWS_UI/build.ps1`; `.gitignore` ignores `IWS_UI/build/`;
  `test_system_assets.py` asserts the new layout (core vs customization folders, no `ui_tests`/`ui_documents`/
  `iws_ui`/`arsenal_ui` inside `ui_core`).
- **Docs**: `IWS_UI/README.md` (platform index) and `ui_core/README.md` (core library) and `iws_ui/README.md`
  (customization) rewritten; TECH §4/§5.1/§5.3/§5.7/§5.8/§12.5 and all path references updated.

---

## 13. Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Rich text/Markdown in ImGui is costly to get right (wrapping, selection, tables) | shell chat, SI reader | dedicated P2.10 with INV §6 tests; layout cache (TECH §10.5) |
| Python-only backends (eda2, lithography, research_agent) | P6 blocked without bridges | bridge protocol TECH §11.5; G-items approved early; modules degrade gracefully |
| Several arsenal services default to port 8765 | wrong service contacted | per-module configured base URL + `hello`/health check before use (TECH §8.5) |
| No SVG rasterizer | FreeCAD/x301 drawings | show PNG exports; approval request for nanosvg (TECH §3.3) |
| OpenGL deprecation on macOS | future macOS builds | renderer isolated (TECH §3.2, D-02) |
| ImGui `master` API churn (1.93 WIP) | build breaks after operator updates | pin tags (P0.1); `IMGUI_DISABLE_OBSOLETE_FUNCTIONS` surfaces breaks early |
| Unread sources (OCR, earth_visual, knowledge_graph web, part of research/litho) | incomplete parity list | module READMEs require an inventory step before coding (P6.x first sub-step) |
| Large XL arsenals exceed one agent session | stalled tasks | split rule in §10 |

---

## 14. Agent notes

(Append-only. Format: `YYYY-MM-DD P<task> — note`.)

- 2026-12-30 P1–P3 (initial reconstruction) — Built the full CMake skeleton, core/net/api/platform/theme/
  widgets/markdown layers, the shell views of INV §1–§2.6 and the arsenal module registry in one pass.
  Deviations recorded in §12.1: arsenal modules are generic host views, animations are not implemented,
  and the INV §5 test suite (`inv5_<n>_*`) is still to be written.
- 2026-12-30 P2.7 — ImGui ≥ 1.92 renders in logical units; `theme::dp()` therefore multiplies by the user zoom
  only and the display DPI is handled by the backend framebuffer scale (TECH §7.2 still holds for zoom).
  The CJK system-font merge is opt-in through `IWS_UI_CJK_FONT` because merging a full CJK collection makes the
  first frame slow.
- 2026-12-30 cleanup + P2.11 — Documents moved to `ui_documents/`, tests consolidated in `ui_tests` above
  three CTest executables (core, ui, shell). `UiDriver` clicks by probe rect and `MockHttpServer` serves scripted
  loopback routes; the shell sign-in, view and composer behaviour is tested against it (INV §1–§2).
  `IWS_REQUIRE` now evaluates its expression once (it used to run side-effecting setup twice).
- 2026-12-30 third pass (launcher + system tests + docs) — `IWS_System/system_start/start.py` gives a
  one-button start (Rust `serve` → launch link → `/api/v1/health` → `iws_ui --api --launch-url`), verified
  end to end (UI window opened, closing it stopped the backend). `IWS_System/system_tests` adds 47 Python
  tests covering the CLI, deployment artefacts, the isolated `serve` HTTP contract, the launcher and the
  `iws_ui` binary. `start.py --verify` was added so the launcher's start/health path is testable without a
  GUI. Documents updated (root README, setup guide, ui_core READMEs, TECH §8.2/§13, PLAN §12.3).
- 2026-12-30 fourth pass (scaling + process split) — the UI was too small and stuttered. `IWS_UI/ui_size`
  now derives one layout scale from display resolution, OS content scale, window size and user zoom (no raw
  DPI reads anywhere else), which fixed the tiny 1440×900 window on 4K/125 % displays. The UI executable was
  renamed `iws_ui_core` and split from `iws_ui_compute`: HTTP/JSON/cookie work moved into the `iws_api` worker
  through an `IwsApiTransport` hook (no core↔management dependency cycle), markdown parses are cached, and the
  pool falls back to in-process mode when no host is available. Verified: CTest 5/5 in Debug/Release, 50 Python
  system tests, and a live session through `iws-system serve` that logged `compute pool: 6 requests,
  0 failures` with the runtime panel and session list rendered from the compute process. See §12.4 and
  `ui_documents/UI_PROCESS_ARCHITECTURE.md`.
- 2026-12-30 fifth pass (folder restructure) — the user asked for `ui_core` to contain only the essential UI
  functionality, with `iws_ui`, `arsenal_ui`, `ui_tests` and `ui_documents` moved under `IWS_UI/`. The CMake
  project root moved to `IWS_UI/` (`IWS_UI/build/<preset>/`), the former `ui_core/iws_ui` module was split into
  `ui_core` (headers, library sources, generic standalone entry point, assets) and `iws_ui` (shell, app, IWS
  worker), and target names were kept. Build and tests are green in Debug and Release from the new root; the
  launcher and system tests follow the new paths. See §12.5.
