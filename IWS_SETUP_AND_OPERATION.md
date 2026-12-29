# IWS Setup and Operation

This guide covers a local Windows development setup for the Rust system, the
IWS_SI utilities, and the React browser client. For project context and
screenshots, see the [GitHub overview](README.md).

## Requirements

- Rust and Cargo with edition 2024 support.
- Node.js and npm for the browser client.
- Windows MSVC build tools and the Windows SDK for the C++ SI kernel build.
- The local corpus files expected by the SI file map. The map stores paths; it
  does not copy or migrate corpus databases.

The SI v4.0.0 kernel is C++ (`IWS_Kernel/SI_protocol`); the main IWS runtime calls
its `iws_si` executable rather than linking SI crates. Core chat does not require
Python.

## Build and Check

From the repository root, build and test the SI kernel first. This produces
`IWS_Kernel/SI_protocol/si_core/build/iws_si.exe`, which reads the file map
`IWS_SI/runtime/si_file_map.sqlite` without moving corpus files.

```powershell
& './IWS_Kernel/SI_protocol/si_core/build.ps1' -Test
cargo test --workspace
cargo fmt --all -- --check
npm --prefix IWS_UI/IWS_UI_system_front ci
npm --prefix IWS_UI/IWS_UI_system_front run build
```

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

In the first PowerShell terminal, allow the Vite origin and start the local API:

```powershell
$env:IWS_UI_BROWSER_ORIGIN = "http://127.0.0.1:5173"
$env:IWS_UI_ALLOWED_ORIGINS = "http://127.0.0.1:5173"
cargo run -p iws-system -- --config IWS_System/runtime/profiles/deployment.offline.toml serve
```

The service prints a fresh one-time browser launch link. It is valid for 120
seconds and one successful sign-in; keep it private.

In a second terminal, start the browser client:

```powershell
npm --prefix IWS_UI/IWS_UI_system_front run dev -- --host 127.0.0.1
```

Open the launch link from the API terminal. Vite serves the browser client on
`http://127.0.0.1:5173`; the Rust API listens on `127.0.0.1:8787` by default.
If the API port changes, set `VITE_API_PROXY_TARGET` to the new loopback origin
before starting Vite.

For reusable sign-in, set `token` in
`IWS_System/IWS_System_settings/system.env.json` to a private 24-256 character
ASCII value using letters, digits, hyphens, or underscores, then restart the
service. Set it back to `null` to disable reusable sign-in. Never commit the
token or paste it into source-controlled files.

## Provider Setup

Provider credentials are resolved by the backend and are never sent to the
browser. Add or edit a provider in **Local profile settings > LLM backends**.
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
  agent access to the matching IPP tools. The browser does not expose corpus
  writes, conversions, arbitrary executable paths, or arbitrary shell commands.
- **Local profile settings:** configure guardrails and managed model backends.
  Provider keys are never returned to the browser.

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

The browser and API are intended for loopback use. Enabling shell grants host
process access; it is not an OS sandbox. File checks are not a hostile-filesystem
sandbox. IWS_SI verification checks database structure and integrity, not the
semantic correctness of OCR, equations, sources, or summaries. The full legacy
editor/Jupyter integrations, plugin/skill systems, subagent orchestration,
schedulers, and distributed settlement are not implemented. See the
[implementation report](IMPLEMENTATION_REPORT%2020261021.md) for the broader
status and verification record.