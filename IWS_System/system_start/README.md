# `IWS_System/system_start` — one-button start of IWS and its UI

Starts the whole local system with one command or one double-click:

1. runs the Rust backend `iws-system --config <profile> serve`;
2. reads the fresh one-time launch link that `serve` prints (`IWS local interface: http://.../#token=...`);
3. waits until `GET /api/v1/health` reports `status: ready`;
4. starts the native C++ UI `iws_ui_core.exe --api <origin> --launch-url <link> --compute <iws_ui_compute>`
   so it signs in automatically with that link (the UI process starts the compute host for HTTP/JSON work);
5. when the UI window closes, stops the backend again (unless `--keep-serving`).

No shell, browser, Node.js or Vite is involved: the UI is `IWS_UI` (Dear ImGui + SDL3; essential core in
`IWS_UI/ui_core`, IWS customization in `IWS_UI/iws_ui`).

## Files

| File | Purpose |
|---|---|
| `start.py` | the launcher (Python 3.9+ standard library only) |
| `start.cmd` | Windows double-click wrapper around `start.py`; pauses on failure |

## Usage

```powershell
cd "IWS_System\.."                          # repository root
python IWS_System\system_start\start.py     # backend + C++ UI
```

or double-click `start.cmd`.

| Option | Effect |
|---|---|
| `--config <path>` | deployment profile (default `IWS_System/runtime/profiles/deployment.offline.toml`) |
| `--preset <name>` | CMake preset used to find/build the UI (default: platform release preset, e.g. `win-msvc-release`) |
| `--build` | build `iws-system` (`cargo build -p iws-system --locked --offline`) and the UI (`IWS_UI/build.ps1`/`build.sh`, default `all` target: `iws_ui_core` + `iws_ui_compute`) first |
| `--no-ui` | backend only, same as running `iws-system serve` directly |
| `--keep-serving` | keep the backend running after the UI window closes |
| `--check` | verify executables and the profile (`--version` + read-only `validate`) and exit |
| `--verify` | start the backend, confirm the launch link and `/api/v1/health`, stop it and exit (no UI) |
| `--dry-run` | print the commands that would run and exit |
| `--view <name>` | initial UI view (`chat`, `projects`, `sessions`, `automations`, `arsenal`, `spear`, `iws_si`) |
| `--arsenal <id>` | open the Arsenal view with a registered arsenal module |
| `--startup-timeout <s>` | seconds to wait for the launch link (default 120) |
| `--no-health-wait` | skip the `/api/v1/health` readiness wait |

Environment overrides: `IWS_SYSTEM_EXECUTABLE` (Rust CLI), `IWS_UI_EXECUTABLE` (UI process),
`IWS_UI_COMPUTE` (compute host; default: `iws_ui_compute` next to the UI executable).

## Prerequisites

- **Rust runtime**: `target/release/iws-system.exe` or `target/debug/iws-system.exe`
  (`cargo build -p iws-system`). `--check` reports which one is found.
- **Native UI**: `IWS_UI/build/<preset>/bin/iws_ui_core.exe` and `iws_ui_compute.exe`
  (`.\IWS_UI\build.ps1 -Preset win-msvc-release`, or `--build`). If `iws_ui_compute` is missing
  the UI still starts in in-process mode, and `--check` reports it as MISSING next to the UI path.
- **Offline profile** initialized once on a fresh checkout:
  `cargo run -p iws-system -- init` (then `validate`).

`--check` prints all four items and exits non-zero when one is missing.

## Behaviour details

- The launch link is valid for one sign-in and a 120-second window; the launcher passes it straight
  to `iws_ui_core` so the UI signs in before it expires. Pasting it by hand into the UI auth screen also
  works.
- Closing the UI window stops the backend. `--keep-serving` leaves it running so another UI start
  only needs `iws_ui_core.exe --api http://127.0.0.1:8787 --launch-url ...` or the auth screen with the
  configured `token` from `IWS_System/IWS_System_settings/system.env.json`.
- `Ctrl+C` stops both processes.
- The launcher prints every backend line prefixed with `[iws-system]`; `iws_ui_core` shares the console
  (Debug builds keep their own console). `iws_ui_compute` runs without a console window.
- The UI scales automatically to the display (`IWS_UI/ui_size/UI_SIZE_SCALING.md`); pass `--scale` to
  `iws_ui_core` directly to pin a layout scale.
- A remembered UI layout lives in the SDL pref directory (`%APPDATA%\IWS\iws_ui\imgui.ini`), never
  inside `IWS_UI`.

## Troubleshooting

| Symptom | Cause / fix |
|---|---|
| `iws-system executable not found` | build it (`cargo build -p iws-system`), set `IWS_SYSTEM_EXECUTABLE`, or pass `--build` |
| `--build` fails: `no matching package named medical-image-graph` | `IWS_Aresenal/medical_image` is absent from this checkout; use an existing `target/debug/iws-system.exe` or restore the package |
| `iws_ui_core executable not found` | run `.\IWS_UI\build.ps1 -Preset win-msvc-release`, set `IWS_UI_EXECUTABLE`, or pass `--build` |
| `Deployment profile not found` | run `cargo run -p iws-system -- init` or pass the right `--config` |
| `iws-system did not print the launch link` | the profile failed to construct (missing supplement, prompts, or port in use); the `[iws-system]` lines above show the error |
| `did not answer /api/v1/health` | the listener bound but the service did not report ready; check the [iws-system] output |

Run `python IWS_System\system_tests\run_tests.py launcher` to check the launcher itself.
