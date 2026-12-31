# `iws_ui` — the IWS customization built on `ui_core`

This folder holds everything that is specific to the IWS front end: the shell views of INV §1–§2,
the `iws_ui_core` UI process executable and the `iws_api` compute worker. It is built on the
reusable core in [`../ui_core`](../ui_core) (library, widgets, theme, scaling, compute supervision).

Status: **Phase 1–3 first pass done** (see the Status table below and
[`../ui_documents/IWS_UI_RESTRUCTURE_PLAN.md`](../ui_documents/IWS_UI_RESTRUCTURE_PLAN.md)).

## What lives here

| Part | Path | Target | Used by |
|---|---|---|---|
| Shell (INV §1–§2): state, actions, views — **private** | `src/shell/` | `iws_ui_shell_lib` | `iws_ui_core` only |
| IWS API transport through the compute process | `src/shell/compute_transport.*` | `iws_ui_shell_lib` | `iws_ui_core` |
| Entry point, CLI (TECH §13), resources | `src/app/` (`main.cpp`, `iws_ui.rc`, `iws_ui.manifest`) | `iws_ui_core` (exe) | — |
| `iws_api` compute worker (HTTP + session cookie in `iws_ui_compute`) | `src/compute/iws_api_worker.cpp` | `iws_compute_worker_iws_api` | `iws_ui_compute` |

The shared library (`iws_ui_core_lib`, `iws_ui_widgets_lib`, `iws_ui_arsenal_api`), the compute
supervision (`ui_management`) and the compute host framework (`ui_compute`) are in
[`../ui_core`](../ui_core/README.md). Tests live in [`../ui_tests`](../ui_tests/README.md),
documents in [`../ui_documents`](../ui_documents).

- `src/shell/` is never included from `arsenal_ui` or `ui_core`.
- The shell reads state from `ShellState`, mutates it through actions and draws views; heavy work
  goes to `JobQueue` completions or compute processes (`../ui_documents/UI_PROCESS_ARCHITECTURE.md`).

## Running

One-button start (Rust backend + this UI, signed in automatically):

```powershell
python IWS_System\system_start\start.py     # from the repository root; or start.cmd
```

The launcher runs `iws-system --config IWS_System/runtime/profiles/deployment.offline.toml serve`,
waits for the printed launch link and `/api/v1/health`, then starts
`iws_ui_core --api http://127.0.0.1:8787 --launch-url "<link>" --compute <.../iws_ui_compute>`. See
[`IWS_System/system_start/README.md`](../../IWS_System/system_start/README.md).

Run the executable directly:

```powershell
cd "IWS_UI"
.\build.ps1 -Preset win-msvc-debug -Run -- --view chat
.\build\win-msvc-debug\bin\iws_ui_core.exe --help
.\build\win-msvc-debug\bin\iws_ui_compute.exe --list      # workers available in the compute host
```

The UI process starts `iws_ui_compute` next to it with `--worker iws_api` and routes the IWS API there
(`--compute <path>` / `IWS_UI_COMPUTE` overrides the path, `--no-compute` keeps everything in-process).
If the host is missing, the UI falls back to in-process I/O and logs `in-process mode`.

Sign-in: `--launch-url "<link printed by iws serve>"` (or `IWS_UI_LAUNCH_URL`), `--token-stdin`,
or the auth screen (TECH §8.2). Without `--api`/`IWS_UI_API` the API address falls back to
`IWS_UI/runtime/connection.json`. Tests: `../ui_tests` (CMake/CTest) and
`IWS_System/system_tests` (Python).

## Status

| Area | PLAN task | Status |
|---|---|---|
| Shell parity | P3.1–P3.10 | 🟨 all INV §1–§2.6 views implemented; INV §5 acceptance tests and polish open |
| Launch integration | P4 | 🟨 `--api`, `--connection`, `--launch-url`, `IWS_UI_API`, `IWS_UI_LAUNCH_URL`, `--token-stdin` done; `IWS_System/system_start/start.py` launches backend + UI (G-7 `iws serve --native-ui` not added) |
| Auto scaling in the shell | P10.1 | ✅ `Shell::update_scale`, Ctrl +/-/0 zoom, `--scale`/`IWS_UI_SCALE` |
| UI/compute split | P10.2 | ✅ `iws_ui_core` UI process + `iws_api` worker through `ComputeApiTransport` |

### What is implemented now

- `src/shell/`: INV §1 layout (248 / flexible / 276 columns, breakpoints in design units), auth screen,
  chat (transcript, approval, composer, Stop with 404 retry, incidence dialog), Sessions, Projects,
  Automations (+ editor/delete), Arsenal/Spear capability lists + workbench + native module host,
  Backend settings dialog, SI workbench.
- `src/app/`: CLI (TECH §13), settings, compute pool start-up and shutdown, log, window creation with
  the `ui_size` default and minimum sizes.
- `src/compute/`: `iws_api` worker (`iws_api.call` → parsed JSON or `Error`), session cookie kept in
  the compute process.

### Known gaps

- INV §5 acceptance tests (`inv5_<n>_*`) are not written yet; the suite in `../ui_tests` covers core/API,
  compute, theme/widgets/markdown and the shell's INV §1–§2 behaviour with the mock backend.
- Sidebar `⋯` history context menu, animations, TurnDiagnostics collapsed-trace toggle, SkillDialog form and the
  15 s automation poll are still open (see PLAN §12).
- Fonts: IBM Plex TTF files still have to be dropped into `../ui_core/assets/fonts` by the operator.
