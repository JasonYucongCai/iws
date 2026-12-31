# IWS Setup and Operation

This guide covers a local Windows development setup for the Rust system, the
IWS_SI utilities, and the native C++ UI (`IWS_UI`, Dear ImGui + SDL3).
For project context and screenshots, see the [GitHub overview](README.md).

## Requirements

- Rust and Cargo with edition 2024 support.
- Python 3.9+ (standard library only) for the one-button launcher
  `IWS_System/system_start` and the system tests `IWS_System/system_tests`.
- Windows MSVC build tools, CMake and Ninja for the C++ UI and SI kernel builds;
  the UI build script finds CMake/Ninja in Visual Studio even when they are not on
  `PATH`.
- The local corpus files expected by the SI file map. The map stores paths; it
  does not copy or migrate corpus databases.

Node.js/npm are no longer required: the former React shell is archived at
`assets/20261229 pyside6 IWS_UI/IWS_UI_system_front`. The SI v4.0.0 kernel is C++
(`IWS_Kernel/SI_protocol`); the main IWS runtime calls its `iws_si` executable
rather than linking SI crates. Core chat does not require Python.

## Build and Check

From the repository root, build and test the SI kernel first. This produces
`IWS_Kernel/SI_protocol/si_core/build/iws_si.exe`, which reads the file map
`IWS_SI/runtime/si_file_map.sqlite` without moving corpus files.

```powershell
& './IWS_Kernel/SI_protocol/si_core/build.ps1' -Test
cargo test --workspace
cargo fmt --all -- --check
```

Build and test the native C++ UI (see
[IWS_UI/README.md](IWS_UI/README.md) and [IWS_UI/ui_core/README.md](IWS_UI/ui_core/README.md)):

```powershell
.\IWS_UI\build.ps1 -Preset win-msvc-release -Test   # iws_ui_core + iws_ui_compute + CTest (core, compute, ui, shell tests)
.\IWS_UI\build.ps1 -Preset win-msvc-debug -Run -- --demo
```

On Linux/macOS use `./IWS_UI/build.sh --preset linux-gcc-release --test`.
Run the system-level tests (CLI contracts, deployment artefacts, HTTP API, launcher,
`iws_ui_core` binary):

```powershell
python IWS_System\system_tests\run_tests.py
```

If Cargo reports `no matching package named medical-image-graph`, this checkout is
missing the optional `IWS_Aresenal/medical_image` package; restore it or use an
already built `target/debug/iws-system.exe`.

Initialize local agent and deployment profiles once on a fresh checkout:

```powershell
cargo run -p iws-system -- init
cargo run -p iws-system -- --config IWS_System/runtime/profiles/deployment.offline.toml validate
```

`init` creates new files only and refuses to overwrite existing profiles. The
default CLI profile is
`IWS_System/runtime/profiles/deployment.offline.toml`; the checked-in offline
profile includes the generated prompt resources required to start without
provider credentials. Prefer it over the resource-light example declaration.

## Start the System

### One-button start (recommended)

```powershell
python IWS_System\system_start\start.py
```

or double-click `IWS_System\system_start\start.cmd`. The launcher runs
`iws-system --config IWS_System/runtime/profiles/deployment.offline.toml serve`,
reads the fresh one-time launch link the service prints, waits until
`GET /api/v1/health` reports `status: ready`, and then opens the native C++ UI
`iws_ui_core.exe --api http://127.0.0.1:8787 --launch-url "<link>" --compute <.../iws_ui_compute.exe>`,
which signs in automatically. Closing the UI window stops the backend again.

The UI runs in two processes: `iws_ui_core` draws the interface and `iws_ui_compute` (started next to it)
does the HTTP/JSON and other heavy work. Both scale automatically to the display resolution, DPI and window
size (`IWS_UI/ui_size/UI_SIZE_SCALING.md`).

Useful launcher options: `--build` (rebuild `iws-system` and the UI first),
`--no-ui` (backend only), `--keep-serving` (leave the backend running after the UI
window closes), `--check` (verify executables and profile), `--verify` (start the
backend, confirm health, stop it) and `--dry-run` (print the commands). See
[IWS_System/system_start/README.md](IWS_System/system_start/README.md).

### Manual start

In the first PowerShell terminal, start the local API:

```powershell
cargo run -p iws-system -- --config IWS_System/runtime/profiles/deployment.offline.toml serve
```

The service prints a fresh one-time launch link (`IWS local interface: ...`). It is
valid for 120 seconds and one successful sign-in; keep it private. The Rust API
listens on `127.0.0.1:8787` by default and refreshes
`IWS_UI/runtime/connection.json`.

In a second terminal, start the native C++ UI with that link:

```powershell
.\IWS_UI\build\win-msvc-release\bin\iws_ui_core.exe --api http://127.0.0.1:8787 --launch-url "<launch link from the API terminal>"
```

`iws_ui_core` also accepts `IWS_UI_API`, `IWS_UI_LAUNCH_URL` and `--token-stdin`, and
falls back to `IWS_UI/runtime/connection.json` for the API address. Without a
launch link it shows the auth screen where the link or the configured sign-in token
can be pasted. `iws_ui_core --help` lists every option (`--view`, `--arsenal`,
`--scale`, `--no-compute`, `--screenshot`, `--demo`, ...). The layout scale can be
pinned with `--scale 1.5` or `IWS_UI_SCALE=1.5` (default: automatic), and
`--no-compute` keeps all work inside the UI process.

For reusable sign-in, set `token` in
`IWS_System/IWS_System_settings/system.env.json` to a private 24-256 character
ASCII value using letters, digits, hyphens, or underscores, then restart the
service. Set it back to `null` to disable reusable sign-in. Never commit the
token or paste it into source-controlled files.

## Provider Setup

Provider credentials are resolved by the backend and are never sent to the
UI. Add or edit a provider in **Local profile settings > LLM backends**.
The live managed catalog is
`IWS_IPP/IWS_IPP_LLM_backend/.env.json`; key values in this file are stored as
plaintext, so keep it private and do not commit it. Changes made in the UI take
effect immediately. Restart the API after manual file edits.

To store a credential through the operating system credential store instead of
putting it in a command line or deployment file:

```powershell
cargo run -p iws-system -- secrets set secret://llm-primary
```

Live model requests may incur charges. Check the provider's model ID, account
access, and pricing before using a non-offline profile. Local validation checks
construction and credential availability, not whether a provider accepts a key.

## Use the Workspace

The standard workspace keeps sessions and transcripts in
`IWS_Agent/IWS_IPP_Agent_chat_history/sessions_history/sessions.db`. In
`IWS_Agent/IWS_IPP_Agent_chat_history/projects_and_automations_history`, each
`project-<id>.db` stores one project's name and session membership, and each
`automation-<id>.db` stores one automation's settings, schedule state, and run
history. Automation runs link to their project and session by ID.
First startup imports the former shared database or legacy data without removing
the source files. The former shared database is retained for migration metadata
and recovery, not live project or automation records. Audit records and capability
preferences stay in `IWS_System/runtime/data/iws-profile.sqlite3`. Alternate data
directories stay isolated.

Project history is limited to 10,000 projects in the legacy shared-table path and
uses the same project-count ceiling for migration to per-file storage. Per-file
discovery also counts unrelated directory entries against its 10,000-entry scan
limit. Over-limit lists and imports fail closed, and new projects are rejected
when the applicable capacity is full.

- **Chat:** choose a constructed agent channel and available model profile. The
  offline profile is a deterministic fallback. Stop cancels the local turn but
  does not reverse actions already taken.
- **Projects and Sessions:** group conversations into projects; rename, move, or
  delete them from each row's action menu.
- **Automations:** save instructions, a workspace-relative folder context, agent,
  model, Interactive/Plan/Autopilot mode, and Always ask/Assisted/Approve all
  tool permissions. Manual runs open a guarded chat session with activity and
  approval controls. Daily triggers use the computer's local time and only run
  while the IWS server is running; they require Autopilot plus Approve all.
  Recent outcomes and linked sessions appear in each automation's run history.
  Folder selection supplies working context but does not expand deployment
  permissions.
- **Arsenal:** open connected local tools and representations. Capability
  switches govern agent access; they do not grant workspace-write or shell
  permissions.
- **Spear:** browse fixed data-source catalogs and capture the documented public
  samples. Fetching uses the normal approval flow.
- **IWS_SI:** browse mapped SL_V4.0.0 corpora found under
  `IWS_SI/SI_construct`. Open a search result or use **Read > Open index** to
  follow local map links and turn pages. You can also enter a document ID,
  inspect metadata, or verify corpus integrity through the C++ `iws_si` kernel.
  The tab's switch controls
  agent access to the matching IPP tools. The UI does not expose corpus
  writes, conversions, arbitrary executable paths, or arbitrary shell commands.
- **Local profile settings:** configure guardrails and managed model backends.
  Provider keys are never returned to the UI.

The IWS_SI tab requires the file map `IWS_SI/runtime/si_file_map.sqlite` and the
kernel executable `IWS_Kernel/SI_protocol/si_core/build/iws_si.exe` (override with
`IWS_SI_EXECUTABLE`). If the tab reports the kernel unavailable, run
`IWS_Kernel/SI_protocol/si_core/build.ps1` and check that the mapped corpus paths
still exist.

Useful offline CLI checks:

```powershell
cargo run -p iws-system -- validate
cargo run -p iws-system -- chat --agent claude "Hello"
cargo run -p iws-system -- chat --agent codex "Hello"
cargo run -p iws-system -- chat --agent copilot "Hello"
cargo run -p iws-system -- chat --agent grok "Hello"
```

## Boundaries

The local UI and the API are intended for loopback use. Enabling shell grants host
process access; it is not an OS sandbox. File checks are not a hostile-filesystem
sandbox. IWS_SI verification checks database structure and integrity, not the
semantic correctness of OCR, equations, sources, or summaries. The full legacy
editor/Jupyter integrations, plugin/skill systems, subagent orchestration,
schedulers, and distributed settlement are not implemented. See the
[implementation report](IMPLEMENTATION_REPORT%2020261021.md) for the broader
status and verification record.