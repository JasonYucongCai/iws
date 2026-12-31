# Information Welfare System

This workspace contains the Rust implementation of the Information Welfare
System. The protocol authority is
[`IWS_Kernel/IPP_specification/IPP_v0.3.0_Specification.md`](IWS_Kernel/IPP_specification/IPP_v0.3.0_Specification.md);
the previous Python IPP project is a historical example, not the runtime source.

IWS is a local-first agent workspace combining IPP-governed tools, the Agent
Arsenal, Spear, Scientific Infrastructure (IWS_SI), and a private native UI
(`IWS_UI`, C++20 + Dear ImGui + SDL3).
The screenshots show the running local UI with demo chat, automation, and SI
reader data. They do not include private workspace history or credentials.

![IWS chat workspace with an offline agent conversation](IWS_UI/screenshots/iws-workspace.png)

![IWS Automations panel with saved tasks and run history](IWS_UI/screenshots/iws-automations.png)

![IWS_SI reader with a corpus index and document navigation](IWS_UI/screenshots/iws-si-workbench.png)

More views: [Arsenal](IWS_UI/screenshots/iws-arsenal.png),
[Knowledge Graph](IWS_UI/screenshots/iws-knowledge-graph.png),
[Spear](IWS_UI/screenshots/iws-spear.png), and
[IWS_SI Utilities](IWS_UI/screenshots/iws-si-utilities.png).

For installation, first-run setup, and day-to-day operation, see
[IWS Setup and Operation](IWS_SETUP_AND_OPERATION.md). The detailed architecture,
implementation status, and supported boundaries are documented below.

See [IMPLEMENTATION_REPORT 20261021.md](IMPLEMENTATION_REPORT%2020261021.md) for the file-by-file
architecture, dependency/build record, verification limits, cleanup inventory,
and debugging history.

## Workspace boundaries

- `IWS_IPP/IWS_IPP_core`: versioned IPP declarations, schema validation, and
  protocol contracts.
- `IWS_IPP/IWS_IPP_runtime`: guarded Object/Executor invocation and injected
  audit, policy, and dispatch ports.
- `IWS_IPP/IWS_IPP_LLM_backend`: deterministic and OpenAI-compatible buffered
  model backends.
- `IWS_IPP/IWS_IPP_system_settings`: strict, versioned TOML deployment settings.
- `IWS_Agent`: versioned agent contract, session history, and an
  RMCP stdio adapter whose tool allowlist is schema-pinned.
- `IWS_Aresenal/IWS_Agent_Advanced_Tools`: four family-specific stateful tool
  catalogs composed with the basic filesystem tools at runtime.
- `IWS_System`: local composition, CLI, SQLite audit/history, and OS credential
  store integration.
- `IWS_UI`: native C++20 UI platform (`ui_core` essential library + `ui_management`/`ui_compute`, the
  `iws_ui` customization with the `iws_ui_core` UI process and `iws_ui_compute` compute host, and one module
  per arsenal in `arsenal_ui`) on Dear ImGui + SDL3 (`_source/` holds the vendored sources), with automatic
  display scaling in `ui_size`. The Rust Axum
  connection layer (`iws_ui_connection`, still a workspace member) and the former
  React/TypeScript client were relocated to `assets/20261229 pyside6 IWS_UI/`;
  the C++ shell is the client of the same local API.
- `IWS_SI`: SL_V4.0.0 corpora (`SI_construct`) and the file map (`runtime`);
  data only, exposed through the IWS_SI workbench.
- `IWS_Kernel/Utility_package`: small shared runtime interfaces.
- `IWS_Kernel/Agentic_package`: reusable agent identity, prompt, and workflow
  contracts.
- `IWS_Kernel/SI_protocol`: the C++ SI v4.0.0 kernel (`si_core` services and the
  `iws_si` CLI, `si_operation` operations), built with
  `IWS_Kernel/SI_protocol/si_core/build.ps1`. The legacy Rust SI is archived in
  `assets/20261228 IWS_SI`.

## Current implementation status

The Rust runtime now constructs four independently bound Agent channels:
**Claude, Codex, Copilot, and Grok**. These are local harness families inspired by
the older IPP project, not bundled proprietary vendor agents. Agent family and
model provider are independent: all four can use DeepSeek.

- `IWS_Agent/IWS_IPP_Agent_core/src/{claude,codex,copilot,grok}/` holds each
  family’s binding and loop policy. These feed a shared bounded execution engine
  for manifest allowlists, cancellation/steering, schema checks, token/step/time
  limits, repetition detection, and common stop handling.
- `IWS_Agent/IWS_IPP_Agent_basic_tools/src/{claude,codex,copilot,grok}/` holds
  each family’s bounded filesystem/search/shell catalog. The separate Arsenal
  crate provides Claude memory/permissions, Codex planning/input, Copilot
  todos/questions/completion, and Grok planning/goals/completion. Their combined
  catalogs expose 12, 12, 15, and 16 tools, respectively.
- `IWS_IPP/IWS_IPP_runtime` owns guarded invocation and immutable internal
  routing, including blocking, non-blocking, callback, and request-scoped
  in-process delivery. Routing uses constructed state, not topology-file reloads.
- `IWS_IPP/IWS_IPP_LLM_backend` implements DeepSeek, OpenAI, Anthropic Messages,
  Grok/xAI, and custom OpenAI-compatible endpoints with native tool continuations.
- `IWS_System` owns Rust composition, profile generation, CLI, local storage,
  and backend-only environment/OS credential resolution.
- The UI is the native C++ shell in `IWS_UI` (Dear ImGui + SDL3, no
  Node.js or browser); it selects a constructed channel and locally available
  model profile per message. Provider credentials are resolved by the backend and
  never sent to the UI. The former React client is archived under
  `assets/20261229 pyside6 IWS_UI/`.

This is **not full parity with the older Python engines or complete IPP v0.3.0
conformance**. Legacy editor/Jupyter integrations, full plugin/skill systems,
subagent orchestration, general-purpose scheduling and monitoring, media/deployment services, external
registry resolution, durable distributed settlement, scoped recall, and full
policy enforcement remain unimplemented. Unsupported tools are not advertised.
Enabling shell grants host-process access, not an OS sandbox; canonicalized file
checks are not a hostile-filesystem sandbox.

## Checks

From this directory:
On a fresh checkout, run `cargo run -p iws-system -- init` once to generate the
local offline profile and its prompt resources before running these commands.

```powershell
cargo test --workspace
cargo fmt --all -- --check
cargo run -p iws-system -- --config IWS_System/runtime/profiles/deployment.offline.toml validate
cargo run -p iws-system -- --config IWS_System/runtime/profiles/deployment.offline.toml serve

# native C++ UI: configure, build, CTest (core, compute, ui, shell)
.\IWS_UI\build.ps1 -Preset win-msvc-release -Test
# system-level tests: CLI, deployment artefacts, HTTP API, launcher, iws_ui_core binary
python IWS_System\system_tests\run_tests.py
```

Start the whole system (Rust service + native UI, signed in from the printed launch
link) with one command or by double-clicking
`IWS_System\system_start\start.cmd`:

```powershell
python IWS_System\system_start\start.py
```

See [IWS_System/system_start/README.md](IWS_System/system_start/README.md) and
[IWS_SETUP_AND_OPERATION.md](IWS_SETUP_AND_OPERATION.md).

The default API address is `127.0.0.1:8787`. In the standard workspace, audit
and capability preferences remain under `IWS_System/runtime/data/`. Transcripts
live in `IWS_Agent/IWS_IPP_Agent_chat_history/sessions_history/sessions.db`.
Each project and automation has its own SQLite file under
`IWS_Agent/IWS_IPP_Agent_chat_history/projects_and_automations_history/`.
`validate` and `doctor` perform read-only inspection of deployment settings, IPP
obligations, selected supplements, and Agent resources. They do not create runtime
directories, open databases, bind listeners, construct providers, or write
snapshots; a successful inspection is not runtime readiness.

## Four-Agent Runtime

Local profiles have been initialized under `IWS_System/runtime/profiles/`.
On a fresh checkout generate them once:

```powershell
cargo run -p iws-system -- init
```

`init` creates new files only and refuses overwrites. It generates relocatable
paths, four manifests, their IPP declaration, and an offline deployment profile.
Provider and model entries are stored together in
`IWS_IPP/IWS_IPP_LLM_backend/.env.json`; the checked-in
`IWS_IPP/IWS_IPP_LLM_backend/.env.example.json` contains example metadata.
Machine-wide listener and resource-limit overrides live in
`IWS_System/IWS_System_settings/system.env.json`, not in the backend catalog.
A `null` section keeps the selected deployment's settings for that section.
Runtime snapshots in the respective module folders include
the Agent registry, core loop policies, basic and
advanced tool catalogs, IPP node, System profile, and UI connection metadata.
`init` ensures the folders exist; each successful `serve` startup refreshes the
snapshots. They contain no credentials or bootstrap tokens. The runtime
connection metadata is written to `IWS_UI/runtime/connection.json`. Core chat does
not require Python. The default CLI profile is
`IWS_System/runtime/profiles/deployment.offline.toml`.

The ignored `IWS_IPP/IWS_IPP_LLM_backend/.env.json` is the only live managed
backend catalog. The example is documentation and is never loaded at startup.
If the live catalog is missing, startup moves the old System catalog or imports
the old `managed-backends.json` when present; otherwise it creates an empty
catalog. Keys added in Local profile settings are stored as plaintext `apiKey`
values in the live file and are not returned to the UI. Keep the file
private and never commit it or put secrets in source-controlled files.
Existing `secret://local-backend/…` values still resolve through the operating
system credential store until cleared or replaced. Restart the API after manual
file edits; changes made in the UI take effect immediately.

```powershell
cargo run -p iws-system -- validate
cargo run -p iws-system -- chat --agent claude "Hello"
cargo run -p iws-system -- chat --agent codex "Hello"
cargo run -p iws-system -- chat --agent copilot "Hello"
cargo run -p iws-system -- chat --agent grok "Hello"
cargo run -p iws-system -- --config IWS_System/runtime/profiles/deployment.offline.toml chat --agent copilot "Offline check"
```

Live commands can incur charges. Confirm provider model IDs, account access, and
pricing before deployment; generated pricing values are configuration examples,
not billing quotes. Tests use local mock providers, not paid requests. `serve`
activates the selected profile and its local resources; provider availability is
not proven until an actual provider request succeeds.

Each `[[agents]]` entry selects the family, mode, manifest, workspace, and
`allow_write`/`allow_shell` grants. Both mutation grants default to false. Question
tools request human input rather than inventing it. Tool memory is family/session-private
and volatile, separate from persisted chat history.

Named agents load their family instructions at startup from the matching
`<family>_prompt.md` in [the agent instructions folder](IWS_Agent/IWS_IPP_and_Agent_instructions).

Although generic Agentic manifests may declare a positive
`execution_budget.max_child_tasks`, this Rust runtime does not schedule child
tasks and rejects positive values at Object construction and runtime admission,
before model or tool dispatch. Keep this budget at `0`; child-task execution
needs a separate scheduler and authorization design.

See the [IPP node map](IWS_System/IPP_NODES.md) for node declarations, binding
points, and what System capability exposure does and does not authorize.
The Markdown is added as trusted family instructions alongside the manifest's
role. Restart the Rust service after editing it. Missing, blank, or oversized
prompt files prevent the corresponding deployment from loading.

The UI uses the v2 message API, which returns versioned terminal outcomes
(`completed`, `escalated`, `cancelled`, `budget_exhausted`, or `failed`) with
safe reason codes. Assistant history persists these outcomes; the v1 message
routes retain their legacy response shape. Tool approvals in the UI pause the
active turn until the decision or the turn deadline. **Deny** blocks that tool
call and returns a failed tool result to the agent in the same turn; it does not
cancel the turn. Approvals are not durable or resumable across process restarts.
While a turn runs or waits for approval, you can open a different conversation,
create one, or start an automation. Each independent run uses a separate IPP
incidence and counts toward the deployment's concurrent-task limit. Return to
the originating conversation to approve, deny, or stop that turn.

The UI backend menu lists the active deployment and configured provider
models from `.env.json`. The Offline profile remains available as a deterministic
fallback. Selecting a model routes the message server-side without exposing
credentials. Backend, reasoning effort (when supported), and tool permission
are next to Send. Manual prompts before each eligible tool call. Assisted
automatically allows idempotent read-only calls and prompts for other calls.
Use **Approve once** in the **Guardrail approval** dialog; a chat reply such as
`A` does not approve a tool call. Deployment-disabled workspace tools are not
offered to the agent. To make workspace writes or shell execution eligible,
an operator must enable `allow_write` or `allow_shell`, respectively, on the
selected agent's `[[agents]]` entry in the active deployment profile and
restart the service. Allow all skips tool prompts but cannot override
deployment grants, capability switches, or other runtime rules.

Chat shows the submitted message immediately and reports model rounds, tool
activity, and any public pre-tool narration while the turn runs. Stop cancels
the local turn without reversing actions already taken. Local profile settings
has separate Guardrails and LLM backends tabs. `guardrails.max_tool_calls` in
`system.env.json` is a per-chat-turn budget (1 to 128) read at the start of each //DeepSeek-V4-flash
turn, and `guardrails.max_rounds` caps model rounds per turn (1 to 200, default //DeepSeek-V4-flash
50). Rounds count think/act iterations, so a long turn is limited by both; the //DeepSeek-V4-flash
UI shows `Model round n/max_rounds` and `Tools n/max_tool_calls`. //DeepSeek-V4-flash
A finished turn keeps its thinking trace as a collapsed **Thinking trace** row //DeepSeek-V4-flash
under the reply; open it to inspect the recorded notes and tool events. The //DeepSeek-V4-flash
deployment's model-round, timeout, and aggregate token budgets and
the per-round tool batch limit still apply independently.

### Terminal Workspace

- **Projects and Sessions:** Projects group saved conversations. Use the row's
  action menu or right-click to rename, move, or delete. Deleting a project
  keeps its chats in Sessions. Deleting a conversation removes its transcript.
- **Automations:** Save instructions, a workspace-relative folder context, agent,
  model, mode, permissions, and Manual or Daily trigger. Each run creates a
  separate chat in the automation's project; the automation retains its latest
  50 run records. Daily runs use local time and
  require the IWS server to be running, Autopilot mode, and Approve all; the
  agent remains limited by deployment permissions. Folder selection is task
  context, not a permission boundary.
- **Local profile settings:** Add, edit, or remove provider/model entries with the
  gear beside Local profile. Configure API URL/type, model capabilities, and
  a default reasoning effort. The system derives supported choices from the
  provider and API type. Input/output prices in USD per 1,000 tokens are
  optional; without both, request cost preauthorization is unavailable.
  Add or replace an API key in the backend editor, or use Clear API key to keep
  the backend without its key. Remove backend deletes the entry and its key.
  Changes are written to the live `.env.json`, not SQLite.
- **Arsenal:** See the [Agent Arsenal inventory](IWS_Aresenal/20261125%20README.md)
  for source and runtime boundaries. The workspace exposes OCR, Recursive
  Improvement, News Monitor, Knowledge Graph, Medical Image, and Multi-Agent
  Construct in Arsenal. SI construction tools are under IWS_SI Utilities.
  Agent capability switches default off; they do not grant
  workspace-write or shell permissions. News fetching and Spear sample capture
  are network/write operations and use the normal approval flow.
  Put raster images in `IWS_Aresenal/OCR_module_arsenal/runtime/inbox/`.
  The system uses the local RapidOCR adapter and expects its
  Python dependencies and ONNX models to be provisioned. The availability check
  verifies the runner and inbox, not dependency/model readiness. Set
  `IWS_OCR_PYTHON` to choose the Python executable. OCR output needs review.
  From the workspace root, run `cargo run -p iws-system -- ocr scan.png --json`
  for the terminal representation, or omit `--json` for text.
- **Spear:** The `spear_catalog` capability exposes the source catalogs plus
  one-shot fetches for fixed BLS CPI 2024, California QCEW 2024 Q1, and OWID life
  expectancy examples. Captures are saved with SHA-256 provenance under
  `IWS_Spear/Spear/runtime/captures/`; no arbitrary URL, date, credentials, or
  scheduler is exposed. Enabling the switch gives tool-capable agents access;
  direct workbench use remains available. All capability switches are stored
  per local data directory. The activity feed is in memory, not a persisted
  transcript.
- **IWS_SI:** The tab below Arsenal and Spear browses the mapped SL_V4.0.0
  corpora discovered under `IWS_SI/SI_construct`. Open a search result or
  the book index, follow local document links, and turn pages in index order.
  The workbench also inspects and verifies corpora through the C++ `iws_si`
  kernel. Agent access is controlled
  separately; corpus writes and conversion remain operator-managed.

For the native C++ UI, start the API and the UI together with the one-button
launcher, or start them in two terminals:

```powershell
python IWS_System\system_start\start.py

# or manually:
cargo run -p iws-system -- serve
.\IWS_UI\build\win-msvc-release\bin\iws_ui_core.exe --api http://127.0.0.1:8787 --launch-url "<link printed by serve>"
```

The fresh bootstrap link printed by `serve` is valid for 120 seconds and one
successful sign-in. `iws_ui_core` also accepts `--launch-url`/`IWS_UI_LAUNCH_URL`,
`--token-stdin`, and falls back to `IWS_UI/runtime/connection.json`; without a
link it shows the auth screen. It starts `iws_ui_compute` next to it for HTTP and
other heavy work (`--no-compute` keeps everything in one process) and scales the
layout to the display automatically (`--scale <f>` pins it; see
`IWS_UI/ui_size/UI_SIZE_SCALING.md`). The former React/Vite client is archived at
`assets/20261229 pyside6 IWS_UI/IWS_UI_system_front` and is no longer required.

For reusable sign-in, set `token` in
`IWS_System/IWS_System_settings/system.env.json` to a random value and restart
the Rust service. On Windows, `[guid]::NewGuid().ToString('N') | Set-Clipboard`
generates a value without printing it. Paste it as a JSON string, then paste the
same value into the UI auth screen. The service accepts 24 to 256 ASCII
letters, digits, hyphens, or underscores; keep the value private and do not
commit it. Set `token` back to `null` and restart to disable reusable sign-in.

Store a live model credential without putting it in a command line or config:

```powershell
cargo run -p iws-system -- secrets set secret://llm-primary
```

Then select an `open_ai_compatible` model binding in a private deployment TOML
with an HTTPS endpoint, credential reference, finite request/response/token
limits, and a documented pricing reference. The configured cost estimate is a
preauthorization bound based on request bytes and configured per-token pricing;
both input and output rates must be known for provider construction to enforce
the finite per-call cap. Missing rates are rejected rather than treated as zero.
Provider billing accuracy remains a deployment assumption.

The IPP validator accepts only the v0.3.0 declaration schema, rejects duplicate
JSON object keys and unsafe large integer values, and returns compatibility
obligations for connected ports whose schema equivalence has not been proven.
It does not construct or activate nodes.