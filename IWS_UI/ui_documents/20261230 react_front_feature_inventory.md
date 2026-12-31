# IWS React front-end feature inventory (parity reference for the C++ rewrite)

> Generated 2026-12-30 from a read-only review of `IWS_UI/IWS_UI_system_front/src` (React 19 + TypeScript).
> This is the **behavioural contract** that the Dear ImGui + SDL3 shell (`iws_ui`) must reproduce.
> Section numbers are referenced from `IWS_UI_TECHNICAL_SPECIFICATION.md` and `IWS_UI_RESTRUCTURE_PLAN.md` as `INV §n`.


Source folder: `IWS_UI\IWS_UI_system_front\src`. This was a read-only review; no files were changed.

Screenshots in `IWS_UI\screenshots`: `iws-arsenal.png`, `iws-automations.png`, `iws-knowledge-graph.png`, `iws-si-utilities.png`, `iws-si-workbench.png`, `iws-spear.png`, `iws-workspace.png`.

Not reviewed: `IWS_Aresenal\OCR_module_arsenal\OCR_module_representations\ocr-view` (`ocrRepresentation`). Permission to read it was denied. The tests show its title is "OCR", its input label is "OCR inbox filename", and its result display shows "Review required" when `review_required` is set.

---

## 1. Application shell (`App.tsx`)

### Startup (`App.tsx:227-283`)
1. `GET /api/v1/health`. `serviceReady = status === "ready"`.
2. **Finding the API:** there is no `connection.json` and no environment variable. Every path is **relative to the page origin** (`/api/...`), and requests send cookies (`credentials:"include"`). For the C++ port, you need a configurable base URL plus a cookie jar.
3. **Token bootstrap:** read `#token=…` from the URL fragment (`tokenFromLocationHash`, `api.ts:452`), then strip the fragment from the URL.
   - Send `POST /api/v1/auth/bootstrap {token}`. The server sets a session cookie.
   - A 401 response shows the auth screen with: "The launch link is invalid or expired. Use your configured sign-in token or a fresh launch link."
4. Load `listSessions`, `runtime` and `listProjects` in parallel.
5. Set `agentChannel = runtime.default_channel`.
6. Set `modelProfileId = default_model_profile_id ?? model_profiles[0].id ?? ""`.
7. Set `reasoningEffort = defaultReasoningEffort()` (`App.tsx:54`). Rule: the profile default if it is supported, otherwise `"medium"` if supported, otherwise the first supported value, otherwise `""`.
8. Select the first session and load its messages with `GET messages`.
9. Error handling for the whole sequence:
   - Any 401 sets `authRequired` (auth screen).
   - Any other error shows `error` text; the fallback is "The local service is unavailable."
   - `loading` becomes false in all cases.

### Auth screen (`App.tsx:546-573`), shown when `authRequired`
- Layout: an "IW" mark at the top-left and a green 9px strip on the left edge.
- Centered card (410px wide):
  - Eyebrow "LOCAL WORKSPACE", heading "Connect to IWS", and explanatory copy.
  - Password input labeled "Launch link or token", placeholder `http://127.0.0.1:8787/#token=...`.
  - Primary button "Connect locally"; it reads "Connecting" while busy.
  - Error banner when there is an error.
  - Footer: status dot plus "Local service ready" or "Local service checking".
- Submit (`App.tsx:390`):
  - `tokenFromLaunchValue`: parse as a URL and read `#token`; otherwise treat the raw text as the token. Blank input gives the error "Paste your configured sign-in token or a fresh launch link."
  - Then: bootstrap → runtime → set defaults → listProjects + refreshSessions.

### Main layout: CSS grid `248px | minmax(420px,1fr) | 276px`, full height (`styles.css:27`)
**Left sidebar** (`App.tsx:578-604`), top to bottom:
- Brand row: "IW" mark (34px, green, radius 10) plus "**Information** / Welfare System".
- "+ New conversation" button. Calls `createSession`; disabled when `busy || !runtime`.
- Workspace nav (`sidebarViews`, `App.tsx:33`), with icons:
  - Automations (Workflow)
  - Arsenal (Archive)
  - Spear (ChartNoAxesCombined)
  - IWS_SI (BookOpen)
  - Projects (Folder)
  - Sessions (MessageSquareText)
  - Active item is highlighted. All items are disabled when `busy || !runtime`.
- "RECENT" label plus a refresh icon. Calls `refreshWorkspace()`: listProjects + listSessions + getMessages.
- The first 8 sessions as `HistoryRow` (see §2.1). Empty text: "Your conversations will appear here."
- Bottom profile chip: avatar "L" (#bd725c), "Local profile" / "Private workspace", and a gear button that opens `BackendDialog`.

**Center workspace:**
- Topbar (58px):
  - Breadcrumbs "Workspace / {view label or "Assistant"}". In an Arsenal subview, a third segment is added.
  - "Agent" select listing `runtime.channels`. Labels are capitalized; `copilot` displays as "Copilot".
  - Connection pill: green dot + "Connected locally", or coral dot + "Service unavailable".
  - Avatar "L".
- Mobile row (≤720px, chat view only): conversation select (first option "New conversation") plus a "+" button.
- The view body:
  - `chat` (the default; it is not in the nav) — conversation screen.
  - `projects`, `sessions`, `automations`, `arsenal` (with an optional subview), `spear`, `iws_si`.
  - Outside chat, errors appear as a banner at the top of the view.

**Right details panel** (`App.tsx:771-787`). Hidden below 1120px, and also hidden when a tool is attached to the chat at widths ≥1121px.
- Section title "Runtime".
- Runtime card:
  - Activity icon and badge "READY" or "UNAVAILABLE".
  - Heading "Local node".
  - Facts table: Agent = channel; Provider = selected profile's provider, else runtime provider, else "Unavailable"; Model = profile `model_name ?? model`, else runtime model, else "Model unavailable"; History = "SQLite".
- "Execution path" with label "IPP": a fixed checklist of three items with shield icons:
  - Input guard / "Schema and origin checked"
  - Policy / "Local request authorized"
  - Audit / "Persisted before dispatch"
- Footer note in mono: "Session {first 8 characters of id}" or "No session selected".

### Navigation (`App.tsx:381`)
- `navigate(view)` closes the mobile drawer and the history menu and clears the error.
- Leaving Arsenal, or clicking Arsenal again, resets its subview.
- Selecting a session (`selectSession`) loads messages and then switches to `chat`.
  - Selection is blocked while `busy` and no turn is in progress.
  - Every request has a generation number (`messageRequest`). Stale responses are discarded; this is tested.

### Global state (`App.tsx:64-100`)
- Data: `sessions`, `activeSession`, `messages`, `draft`, `runtime`, `projects`, `selectedProject`.
- Composer choices: `agentChannel`, `modelProfileId`, `reasoningEffort`, `permission` (default `"assisted"`).
- Pending turns: `pendingTurns: Map<sessionId, {message, stop?, approvalId?, deciding?, approvalError?}>`. Several conversations can each have a turn running at the same time.
- Attachments: `attachments: Record<sessionId, {view, input?}>`. An attached tool belongs to one conversation.
- Activity and traces: `activity {sessionId, data: ToolActivity}`; `traces: Record<messageId, TurnTrace>`.
- UI flags and dialogs: `view`, `arsenalSubview`, `settingsOpen`, `incidenceSession`, `historyMenu`, `createProject`, `historyRevision`, `busy`, `loading`, `error`, `authRequired`, `serviceReady`, `mobileSidebar`.

### Polling
- **Tool activity:** `GET /api/v2/sessions/{id}/activity`, re-polled every **350 ms** while the visible conversation has a turn in progress (`App.tsx:139`). It is fetched once when a tool is attached or activity is already present. It only runs in the chat view.
- **Turn diagnostics:** `GET …/diagnostics?limit=100` runs again whenever `activeSession`, the message count or the sending session changes. Failures are ignored.
- **Automations:** reloaded every **15 s** while the window is visible. This only happens when some automation is daily-and-enabled or its last run is `running`, and no editor or delete confirmation is open (`AutomationsPanel.tsx:102`).
- **Stop retries:** `cancelTurn` retries on 404 up to 6 attempts, 350 ms apart (`App.tsx:178`).
- No SSE or WebSocket is used anywhere.

### Errors and offline
- A single `error` string, shown as an error banner (`role=alert`).
- Turn failures are formatted as `"{Label} ({reason_code}): {message}"`. Outcome labels: completed = "Completed", escalated = "Needs input", cancelled = "Cancelled", budget_exhausted = "Budget exhausted", failed = "Failed".
- If the send succeeded but the history refresh failed: "Message sent, but the conversation could not be refreshed: {reason}".
- Results that arrive for a conversation that is no longer selected never change what is shown.

---

## 2. Views and components

### 2.0 Chat view (`App.tsx:629-768`)
**Layout:** `conversation-layout`. With a tool attached it becomes a two-column grid `1.25fr | minmax(250px, 1fr)`; below 900px the tool goes underneath.

**Heading:** eyebrow "PRIVATE SESSION", H1 = session title or "A clear place to think", and a "Refresh" quiet button that calls `refreshWorkspace`.

**Message viewport:**
- Auto-scrolls to the bottom only if the user was already within 40px of the bottom.
- Loading state: animated bar + "Loading local workspace".
- Empty state:
  - Sparkles icon, eyebrow = channel name (or "ASSISTANT").
  - "What are you working through?" and "Conversation history is saved in this local profile."
  - Two suggestion buttons that fill the draft: "Organize my next steps" → "Help me organize my next steps."; "Clarify a problem" → "Summarize the problem I am trying to solve."
- Each message row:
  - Avatar: Sparkles for the assistant, "L" for the user.
  - Meta line: "Assistant" or "You", plus the time (local `h:mm`).
  - Optional outcome pill with the label and an optional `<code>reason_code</code>`.
  - Body: assistant text is rendered as Markdown; user text is shown as plain pre-wrap text.
  - **"Use Offline" button:** shown when the outcome is `failed` with reason `LLM_UNAVAILABLE` or `LLM_REJECTED`, an offline profile exists (provider `deterministic` or `offline`), and it is not already selected. It switches the model profile, clears reasoning effort and focuses the composer. It does **not** resend the message.
  - The optimistic user message (pending turn) is appended until the server copy arrives.
- **TurnDiagnostics** (`App.tsx:832`), shown under a message when there is live activity, a pending turn or a saved trace for it:
  - Phase text, in priority order: "Stopping" / "Waiting for approval" / "Running tool" / "Waiting for model" (round > 0) / "Starting turn" / "Activity recorded".
  - Chips: "Model round N[/max]" and "Tools x/max".
  - Notes (pre-wrap paragraphs), then an event list: `<code>tool</code> status [· input]`.
  - Once finished it collapses to a toggle "Thinking trace · N model round(s) · N tool call(s) ›". When expanded there is a "Hide" button.

**Composer area:**
- Error banner.
- **Guardrail approval panel** (inline, `role=dialog`, "Guardrail approval"). Shown only when the activity's `turn_id` matches the pending turn and the approval has not already been answered.
  - Text: tool name (mapped through `capabilityInfo`) · authority; then the input, or the arguments as pretty-printed JSON.
  - Optional approval error.
  - Buttons: "Stop turn" (danger), "Deny", "Approve once" (primary).
  - Deny / Approve call `POST /api/v2/sessions/{sid}/activity {turn_id, id, allow}`.
  - Navigating away does not deny; the request stays until answered.
- **Composer form:**
  - Textarea "Message", placeholder "Write a message...", 2 rows, max 64000 characters. **Enter sends; Shift+Enter inserts a newline.** Disabled while `busy`, while this conversation's turn is running, or when the service is not ready.
  - Toolbar, left: "Attach tool" select — "" (Attach), `arsenal` "Arsenal: OCR", `spear` "Spear: Catalog".
  - Toolbar, right:
    - "Choose backend" select: model profiles, labeled "Offline" for deterministic profiles, otherwise "{provider} - {model_name ?? model}".
    - "Reasoning effort" select, only if the profile supports any; options are the capitalized effort names.
    - "Tool permissions" select: Manual / Allow all / Assisted.
    - The send button (green, arrow-up, label "Send message") becomes a red Stop button while the turn runs (label "Stop response", or "Stopping" and disabled once requested).
- **Footer:**
  - Disclaimer: "Offline profile" or "Remote model requests use the configured provider."
  - "IPP_Incidence" button (disabled with no session) opens the **IncidenceDialog**.

**Send flow** (`App.tsx:470`):
1. Generate a client-side `messageId` (UUID) and show the optimistic message.
2. If there is no session, create one first with `createSession`.
3. Call `POST /api/v2/sessions/{sid}/messages` with:
   - content, channel_id, model_profile_id, reasoning_effort, permission, `turn_id = messageId`;
   - attachment `{tool: capabilityInfo[view].id, input}`. For Spear the default input is "overview".
4. Then reload messages and clear the pending turn.

**IncidenceDialog** (`App.tsx:793-830`), modal "IPP Incidence":
- Calls `turnDiagnostics(session, 100)` and keeps only entries that have `incidence`, newest first.
- States: "Loading IPP traces…" / error "Could not read the recorded IPP traces." / empty "No saved incidence evidence in the recent turn history. Older turns may predate incidence recording; their identifiers cannot be recovered from chat text."
- Each entry is a collapsible section "Incidence {n}"; the first is open.
  - "Installed graph" (if present): node code · channels joined by commas; a route list `from → to · mode`, or "No installed routes."; and "Additional graph entries not retained." when truncated.
  - "Observed flow": events with stage `received`, shown as `[from_channel →] node/channel [· edge]`.
  - "Executor events": numbered list of `channel · stage` (underscores shown as spaces).
  - "Additional events not retained." when truncated.

**Attached CapabilityWorkbench** (right column): see §2.4 with `detach`, `askAgent` and `activity` set.

### 2.1 History components (`HistoryViews.tsx`)
**HistoryRow (`:15`):**
- Icon (Folder for projects, chat icon for sessions) and the name (ellipsized; "New conversation" if the title is empty), plus a "⋯" button labeled "Actions for {name}".
- Right-click opens the menu at the cursor; the ⋯ button opens it at the button's bottom-right.

**HistoryActions menu (`:78`):**
- Fixed popup, 182px wide, clamped inside the window. A transparent scrim behind it closes it on click.
- Items: Rename, "Move to project" (chats only), Delete (danger).
- Keys: Up/Down move focus in a loop; Esc or Tab close. Focus returns to the previous element when it closes.

**Action dialogs** (one modal form):
- Create project: title "New project"; Name field (required, max 100); `POST /api/v1/projects {name}`.
- Rename: title "Rename conversation" or "Rename project"; Name field (required, max 100). Uses `PATCH /api/v1/projects/{id} {name}` or `PATCH /api/v1/sessions/{id} {action:"rename",name}`.
- Move: title "Move conversation"; "Project" select with "No project" plus the project list. Calls `PATCH sessions/{id} {action:"move",project_id|null}`.
- Delete: title "Delete conversation" / "Delete project". Text: "Delete **name**?" followed by "Its conversations will stay in Sessions." (project) or "This permanently removes the conversation and its messages." (chat). Calls `DELETE /api/v1/projects/{id}` or `/sessions/{id}`.
- Buttons: Cancel, then Save / Move / Delete (Delete is the danger style). Save is disabled when the name is empty.
- On success, `refreshWorkspace(createdProjectId)` runs.

**SessionsView (`:31`):**
- Eyebrow "History", title "Sessions", and a count of visible sessions.
- Search box "Search sessions": case-insensitive substring match on the name.
- List of HistoryRows. Empty text: "No matching sessions." or "No sessions yet."

**ProjectsView (`:44`):**
- Eyebrow "History", title "Projects", "+ New project" button.
- Project rows; clicking one selects it, clicking again deselects. Empty text: "No projects yet."
- The selected project shows its name as H2 and loads `GET /api/v1/projects/{id}/sessions?limit=200` (it reloads when `historyRevision` changes).
- States: "Loading sessions...", "No sessions in this project.", error banner.
- Creating a new conversation while a project is selected also moves it into that project.

### 2.2 AutomationsPanel (`AutomationsPanel.tsx`)
**Header:**
- Eyebrow "Agent workspace", title "Automations".
- Refresh icon ("Refresh automations"), which also clears the error.
- "+ New automation", disabled when `busy`, before items load, or when there are no folders.
- Note: "Daily triggers use local time and run while IWS is serving."

**Loading:** `GET /api/v1/automations` and `GET /api/v1/automation-folders` in parallel. Messages: "Loading automations...", "No saved automations.", or the error banner.

**Each automation entry:**
- Workflow icon, **name**, and the folder (mono, with a folder icon; "." when empty).
- Subline: `"Daily at HH:MM · " | "Manual · "` + channel (or "Default agent") + " · " + model name (or "Unavailable model" / "Default model").
- On/Off switch "Enable {name}". It PATCHes the full input with the new `enabled` value.
- Action icons:
  - Run "Run {name}": disabled when busy, while any automation is starting, or when the latest run is `running`.
  - Edit "Edit {name}".
  - Open project (only if `project_id`): goes to Projects with that project selected.
  - Delete (danger).
- Collapsible "Run history · N", plus "Latest: {status}" colored green (completed) or red (failed/cancelled).
  - Inside: an "Open project" button and the runs, newest first.
  - Each run shows: status label, date/time (medium date, short time), the summary if it differs from the status label, and an "Open chat" button that selects that session.
  - Empty: "No runs recorded."
- While starting a run: "Starting {name}..."

**Run (`App.tsx runAutomation:417`):**
1. Create a session with `createSession`, generate a `turnId`, and register a pending turn whose message is the automation prompt.
2. Switch to chat. Channel, profile, reasoning default and permission come from the automation.
3. Call `POST /api/v1/automations/{id}/run {session_id, turn_id}`, which returns a TurnEnvelope.
4. Reload messages.

**Editor dialog** ("New automation" / "Edit automation"):
- Name: required, max 100, autofocus.
- Trigger: Manual or Daily.
  - Daily shows "Run at local time" (time input, default 09:00).
  - Manual shows the note "Run on demand".
- Working folder select: folders, with "." labeled "Workspace root". A saved folder that no longer exists appears as "X · unavailable". Note: "Folder is task context; actual file access remains controlled by deployment workspace permissions."
- Instructions: textarea, required, max 8192, 5 rows, placeholder "Describe what this automation should do."
- Agent select: "Default agent", the channels, or "Unavailable agent" for a saved channel that no longer exists.
- Model select: "Default model", the profiles (by `name || model_name || model`), or "Unavailable model".
- Mode: three radio cards — Interactive "Step-by-step, with tool approvals" / Plan "Plan only; no tool calls" / Autopilot "Complete the task end to end".
- Tool permissions: three radio cards — "Always ask" (manual) "Approve every tool call" / "Assisted" "Auto-allow read-only tools" / "Approve all" (allow_all) "Run without browser prompts".
- If Daily: note "Daily runs are local. They require Autopilot with Approve all; deployment permissions still apply."
- "Enabled" switch, default on.
- Validation: Daily requires `mode=autopilot` **and** `permission=allow_all`. Otherwise "Save automation" is disabled and the form error says "Daily schedules require Autopilot and Approve all so they can run without an interactive approval dialog."
- Save: `POST /api/v1/automations` (new) or `PATCH /api/v1/automations/{id}`, with an AutomationInput body.

**Delete dialog:** "Delete **name**? Run history will be deleted with it; completed chats stay in its Project." Buttons Cancel / Delete. Calls `DELETE /api/v1/automations/{id}`.

### 2.3 CapabilityView: Arsenal and Spear lists (`WorkspacePanels.tsx:100`)
**`capabilityInfo` (`:21`)** — view key, tool id, folder, title, name, detail line:

| view | tool id | folder | title / name | detail |
|---|---|---|---|---|
| arsenal | `arsenal_ocr` | IWS_Aresenal/OCR_module_arsenal | Arsenal / OCR | RapidOCR · local image text extraction |
| recursive_improvement | arsenal_recursive_improvement | IWS_Aresenal/recursive_improvement | Recursive Improvement / Candidate review | Bounded IPP revision evidence · human review required |
| medical_image | arsenal_medical_image | IWS_Aresenal/medical_image | Medical Image / Analysis graph | Research-only graph · not a diagnosis |
| multi_agent_construct | arsenal_multi_agent_construct | IWS_Aresenal/multi_agent_constract | Multi-Agent Construct / IPP and workflow validation | Validation only · no agents are activated |
| news_monitor | arsenal_news_monitor | IWS_Aresenal/news_monitor | News Monitor / Local news monitor | Fixed NPR, BBC, and CNN sources · one-shot fetch |
| knowledge_graph | arsenal_knowledge_graph | IWS_Aresenal/knowledge_graph | Knowledge Graph / SI corpus graph | Read-only SL v4.0.0 corpus search and traversal |
| spear | spear_catalog | IWS_Spear/Spear | Spear / Data source catalog | Historical and global catalog · fixed public samples can be captured locally |

**Panel layout:**
- Eyebrow "IPP capabilities", H1 = title, and an emblem icon.
- Loads `GET /api/v1/capabilities`. The Arsenal view also loads `GET /api/v1/arsenal/inventory`.
- One record per capability: icon, **name**, folder (mono), detail line.
  - On/Off switch "Enable {name}": shows "Loading" or "Unavailable" when appropriate; disabled if not available. Calls `PATCH /api/v1/capabilities/{id} {enabled}`, which returns the full `Capability[]`.
  - "Open {name}" button.
- Arsenal: "Open" goes to the full-page subview (breadcrumb gains a segment; header has a "Back to IPP capabilities" button).
- Spear: "Open" shows the workbench inline under the record; clicking again closes it.
- Arsenal-only extras:
  - A **Skill** record (folder `IWS_Aresenal/skill_arsenal`) with switch "Enable Skill" (id `arsenal_skill`) and "Open Skill", which opens SkillDialog.
  - Inventory folders that are not bound to a known capability, shown as plain records: folder name plus "On", "Off" or "Unbound".

**SkillDialog (`:170`):**
- Switch "Enable Skill staging".
- "Draft name": pattern `[a-z0-9-]{1,48}`.
- "Pinned raw GitHub URL": url, max 512; disabled once a file is chosen.
- "Markdown methodology": file picker for `.md`, max 12 KB.
- "Prepare draft": disabled unless enabled, a name is given, and a source URL or file is given.
- Calls `runCapability("arsenal_skill", JSON {name, source} or {name, markdown})`. Shows the result text or "Draft prepared.", then refreshes the inventory.

**Arsenal subviews (`ArsenalRepresentationView`, `:497`):**
- `arsenal` (OCR): just the CapabilityWorkbench.
- `news_monitor`:
  - "Refresh dashboard" button.
  - `runCapability(news_monitor, "dashboard")` returns HTML. Meta refresh tags are removed and `.actions` is hidden; the HTML is shown in a sandboxed iframe titled "News Monitor representation".
  - The workbench is shown below.
- recursive_improvement / medical_image / multi_agent_construct / knowledge_graph:
  - An iframe built from HTML/CSS/JS bundled at build time from `IWS_Aresenal/*/_representations`, titled "{title} representation", height `100dvh-230px`, minimum 460px. The workbench is shown below.
  - **Port note:** these iframes are embedded web apps. In C++ you would need native equivalents or an external browser.
  - For Knowledge Graph, the iframe's `fetch('/api/...')` calls are relayed to the parent window via `postMessage` (`:335-426`) and become `runCapability("arsenal_knowledge_graph", …)`:

    | Iframe request | Capability input |
    |---|---|
    | `/api/overview` | `overview` |
    | `/api/search?q=` | `search:q` (the result's `results` array is returned) |
    | `/api/graph?anchor&depth&direction&kind` | `graph:{json}` (an empty graph if there is no anchor) |
    | `/api/document/{id}` | `read:{id}` |

    Only GET is allowed. The global-scope switch is hidden.

### 2.4 CapabilityWorkbench (`WorkspacePanels.tsx:218`)
**Header:**
- Icon and name as H2.
- When attached to the chat: an X button "Detach {title}".
- When not attached: "Open with agent" (Sparkles). This attaches the tool with its current input to the conversation and switches to chat.

**Spear switch when attached:** "Enable Spear workbench"; it loads its own state from `capabilities`.

**Input per view** (the initial value comes from `initialCapabilityInput`):

| View | Control(s) | Run button | Value sent / limits |
|---|---|---|---|
| arsenal (OCR) | "OCR inbox filename" text input, placeholder `scan.png` | "Extract text" | max 200 |
| spear | "Source catalog" select: overview=Overview, usa=United States, china=China, global=Global, realtime=Frequently updated, `fetch:bls_cpi_2024`="Fetch BLS CPI 2024", `fetch:qcew_ca_2024_q1`="Fetch QCEW California Q1 2024", `fetch:owid_life_expectancy`="Fetch OWID life expectancy" | "View catalog", or "Fetch public sample" for `fetch:*` | disabled while Spear is not enabled |
| news_monitor | "Operation" select: status="Service status", sources="Configured sources", fetch="Fetch once" | "Read status" / "List sources" / "Fetch once" | — |
| knowledge_graph | "Operation" select (search / view) plus "Search terms" or "SI ID or title" input | "Search corpus" / "Open graph" | sent as `"search:q"` / `"view:q"`; max 256 |
| recursive_improvement | "Candidate review request" textarea | none (agent-only) | max 1200 |
| medical_image | "OpenMedical analysis JSON" textarea | none (agent-only) | max 65536 |
| multi_agent_construct | "IPP declaration or workflow JSON" textarea | none (agent-only) | max 65536 |

**Actions:**
- The run button shows "Running…" while pending. It calls `POST /api/v1/capabilities/{id}/run {input}`.
- "Ask agent" (only when attached) fills the composer draft with `capabilityPrompt()` (`:72`): a fixed instruction template per tool. Disabled when the agent is busy or the input is invalid.

**Results:**
- `error` → error banner.
- Spear with `markdown` → rendered Markdown.
- OCR → an optional bold "review" line, then pre text.
- Everything else → `<pre>{text}</pre>`.

**Spear errors:** after a failed run, capabilities are re-checked. If Spear is available but disabled: "Spear is off. Enable it before opening the catalog."

**"Agent activity" section (attached only):**
- "Awaiting approval" when the pending approval is for this tool.
- Otherwise "Waiting for tool calls" (activity active) or "No tool activity".
- Events for this tool, newest first: input (or the tool name) plus status, with the result rendered below.

### 2.5 BackendDialog — "Local profile settings" (`WorkspacePanels.tsx:526`)
**Tabs:** "Guardrails" | "LLM backends" (default). Left/Right/Home/End switch tabs.

**Guardrails tab:**
- Loads `GET /api/v1/settings/guardrails`.
- Fields: "Maximum tool calls per chat turn" (integer 1–128); "Maximum model rounds (think/act steps) per chat turn" (integer 1–200).
- "Save guardrails" calls `PATCH {max_tool_calls, max_rounds}` and shows the status text "Saved".
- Loading text: "Loading guardrails...".

**Backends list:**
- Header "LLM backends" plus "+ Add backend". Loads `GET /api/v1/settings/backends`.
- Each record: key icon, **model_name or model**, and "{Provider label} · {model} · Key configured / No API key" (the key part is omitted for offline). Buttons: Edit ("Edit {model}") and Remove ("Remove {model}").
- Empty: "No managed backends." Loading: "Loading backends...".
- "Deployment profiles": runtime profiles whose id does not start with `local-`, shown as model plus "provider · Default/Deployment".
- "Unavailable deployment profiles": `profile_file` plus the reason text. The reason texts map 1:1 from `profileDiagnosticText` (`:82`), for example credential_unavailable = "Credential is missing or unavailable."

**Editor ("New LLM backend" / "Edit LLM backend"):**
- Provider select: DeepSeek, OpenAI, Anthropic, Grok, Custom endpoint, Copilot, Offline.
  - Changing it resets the endpoint to the provider default: deepseek `https://api.deepseek.com`, openai `https://api.openai.com/v1`, anthropic `https://api.anthropic.com/v1`, grok `https://api.x.ai/v1`.
  - Choosing Offline turns off all three capability switches.
- "Provider name" (max 128, placeholder = the provider label).
- "Model ID" (required, autofocus) and "Model name" (required); max 128 each.
- "API URL": url; required for custom and copilot; disabled for offline.
- "API type": Responses / Chat completions (default chat-completions).
- "API key" (or "Replace API key", placeholder "Leave blank to keep the stored key"): password field, cleared after submit. Required when there is no previous backend or the provider changed.
- "Maximum input tokens" (default 131072) and "Maximum output tokens" (default 4096).
- "Input USD / 1K tokens" and "Output USD / 1K tokens": optional; empty is sent as null.
- "Model capabilities" switches: Tool calling (default on unless offline), Vision, Thinking.
- When Thinking is on: "Default reasoning effort" select with "Provider default" plus the efforts available for the provider and API type:

  | Provider | Efforts |
  |---|---|
  | deepseek | low, high, max |
  | openai, responses API | low, medium, high |
  | openai, chat-completions | minimal, low, medium, high |
  | grok | low, high |
  | custom, copilot | all five |
  | others | none |

- Client validation: if the provider or endpoint changed and no key was entered → "Enter a new API key for this provider or endpoint."
- Buttons: "Clear API key" (only if a key is stored; sends `clear_api_key:true`), Cancel, "Save backend".
  - Save: POST or PATCH, then reload the list, then `refreshRuntime(savedId)`.

**Remove confirmation:** "Remove **model** and its stored API key?" → `DELETE /api/v1/settings/backends/{id}`.

### 2.6 SIWorkbench — IWS_SI (`SIWorkbench.tsx:111`)
**Header:**
- Eyebrow "Scientific Infrastructure · SL V4.0.0", H1 "IWS_SI".
- Switch "Enable IWS_SI for agents" with text "Agent access on" / "Agent access off" / "Router unavailable". Enabling it reloads the catalog.
- Refresh icon "Refresh SI catalog".

**Loading:**
- `capabilities`, then `runCapability("iws_si", '{"action":"catalog"}')`.
- The response text must parse as `{protocol:"SL_V4.0.0", databases[{database_key,title,collection,constructed,document_count?}], unavailable_mappings?[{database_key,title}], utilities[{id,name,operations[],read_only}]}`.
- If every database is constructed, the tab switches automatically from Corpora to "SI Construct".
- States: "Loading SI catalog...", "The local SI router is not available.", error banner.

**Summary row:** "{n} readable corpora", "{n} read-only utilities", protocol (mono, right-aligned). A collapsible "{n} unavailable mappings" lists title · `key`.

**Tabs:** Corpora (not constructed) | SI Construct (constructed) | Utilities.
- **Utilities tab:** rows with a wrench icon, **name**, operations (capitalized, joined by " · ") and a "Read only" badge. Footer note: "Corpus writing and conversion remain operator-managed."
- **Corpora / Construct tabs:** two columns, `minmax(230px,.78fr) | 1.42fr`.
  - **Left:** "Filter corpora" search (matches title + key) and a list of selectable buttons showing title, key (mono) and "N documents". Empty: "No constructed corpora found." / "No matching corpora."
  - **Right:**
    - Detail heading: title, key, "N docs".
    - Operation tabs: Search | Read | Inspect | Verify.
    - Search: "Search terms" input (max 256). Sent as a literal quoted query (`"x"`, with internal `"` doubled) as `{action:"search",database_key,query}`.
      - If the response is `{ok:true,result:[{si_id,title,excerpt}]}`, show hits: a link-button with the title plus the excerpt; clicking opens the reader. Empty: "No matching documents."
      - Otherwise show the raw text under "Utility result".
    - Read: "SI document ID" input. "Open index" (or "First document" when a page without an index is shown) calls reader without a selector; "Open document" calls `{action:"reader",database_key,selector}`.
    - Inspect: description "Read corpus metadata from the selected database." → `{action:"inspect",database_key}`.
    - Verify: description "Verify against SI v4.0.0: schema, SQLite integrity, full-text index, SI_IDs, classification, local maps, and facsimiles." → `{action:"verify",…}`.
    - The submit button label follows the tab: Search corpus / Open document / Inspect corpus / Verify corpus, or "Running..." while pending. It is disabled when the router is not available.
  - **Reader:** expects `{id,title,markdown,index|null,previous|null,next|null,links[{href,label,direction:outgoing|incoming,target{id,title}}]}`.
    - "‹ Previous" / "Next ›" buttons (tooltip = target title), H2 title, Markdown body.
    - Links inside the Markdown whose href appears in `links` become buttons that open the target. Other non-http links render as plain text.
    - Collapsible "Linked documents (N)" with Outgoing and Incoming lists.
  - With no corpus selected: "Select a corpus to open its SI utilities."

### 2.7 WorkspaceDialog (`WorkspaceDialog.tsx`)
- Native modal, max 540px wide, scrim `rgb(28 43 35/34%)`.
- Header: H2 title plus an X button "Close". Escape closes unless `busy`; while busy the X is disabled.

---

## 3. API (`api.ts`)
**Transport (`responseBody`, `api.ts:315`):**
- `fetch(relativePath, {credentials:"include"})`. `Content-Type: application/json` is set only when there is a body.
- No CSRF header, no Authorization header, no timeouts, no streaming. Auth is the cookie set by bootstrap.
- **Errors:** a non-2xx response becomes `ApiError(status, body.error.code ?? "HTTP_ERROR", body.error.message ?? "The local service could not complete the request.")`.
- **Validation:** a 2xx body that is not JSON, or is null, or fails its validator becomes `ApiError(status, "API_RESPONSE_INVALID", "The local service returned an invalid response.")`.
- **Empty responses:** void calls accept empty bodies such as 204.
- Path ids are URL-encoded. `HISTORY_PAGE_SIZE = 100`.

| Function | Method / path | Body / query | Response |
|---|---|---|---|
| health | GET /api/v1/health | – | `{status:"ready"\|"not_ready"}` |
| bootstrap | POST /api/v1/auth/bootstrap | `{token}` | `{authenticated}` |
| runtime ✓ | GET /api/v1/runtime | – | RuntimeInfo `{channels[], default_channel, provider, model, model_profiles?[{id,name?,provider,model,model_name?,api_type?,supports_reasoning_effort?[],default_reasoning_effort?}], default_model_profile_id?, unavailable_model_profiles?[≤64 {profile_file (pattern A-Za-z0-9._- 1..64), reason_code}]}` |
| listSessions ✓ | GET /api/v1/sessions?limit=200 | – | SessionSummary[] `{session_id,title,created_at_unix_ms,updated_at_unix_ms}` |
| createSession ✓ | POST /api/v1/sessions | (none) | SessionSummary |
| updateSession | PATCH /api/v1/sessions/{id} | `{action:"rename",name}` \| `{action:"move",project_id\|null}` | void |
| deleteSession | DELETE /api/v1/sessions/{id} | – | void |
| listProjects | GET /api/v1/projects | – | `{project_id,name}[]` |
| createProject | POST /api/v1/projects | `{name}` | Project |
| renameProject | PATCH /api/v1/projects/{id} | `{name}` | void |
| deleteProject | DELETE /api/v1/projects/{id} | – | void |
| projectSessions ✓ | GET /api/v1/projects/{id}/sessions?limit=200 | – | SessionSummary[] |
| getMessages ✓ | GET /api/v2/sessions/{id}/messages?limit=100 | – | ChatMessage[] `{message_id,session_id,role:user\|assistant,content,created_at_unix_ms,outcome?}` |
| sendMessage ✓ | POST /api/v2/sessions/{id}/messages | `{content, channel_id?, model_profile_id?, reasoning_effort?, permission?, attachment?{tool,input?}, turn_id?}` (undefined keys are omitted) | TurnEnvelope `{version:1, outcome{version:1,status,reason_code?}, message (assistant, no outcome), error?{code,message}}` |
| toolActivity | GET /api/v2/sessions/{id}/activity | – | ToolActivity = TurnTrace + `{active, approval:{id,tool,authority,input\|null,arguments}\|null}` |
| decideTool | POST /api/v2/sessions/{id}/activity | `{turn_id, id, allow}` | void |
| cancelTurn | POST /api/v2/sessions/{sid}/turns/{turnId}/cancel | – | void |
| turnDiagnostics | GET /api/v2/sessions/{id}/diagnostics?limit=N (100) | – | `[{message_id, diagnostics: TurnTrace}]` |
| capabilities | GET /api/v1/capabilities | – | `{id,enabled,available}[]` |
| setCapability | PATCH /api/v1/capabilities/{id} | `{enabled}` | Capability[] |
| runCapability | POST /api/v1/capabilities/{id}/run | `{input:string}` | `{text?,markdown?,review_required?,error?}` |
| arsenalInventory | GET /api/v1/arsenal/inventory | – | `{folder,capability\|null,declares_node,available,enabled}[]` |
| guardrails / saveGuardrails | GET / PATCH /api/v1/settings/guardrails | `{max_tool_calls,max_rounds}` | same |
| backends | GET /api/v1/settings/backends | – | ManagedBackend `{id,name?,provider,model,backend:BackendSpec,key_configured?}[]` |
| saveBackend | POST /api/v1/settings/backends, or PATCH …/{id} | `{name?, backend, api_key?, clear_api_key?}` | `{id}` |
| deleteBackend | DELETE /api/v1/settings/backends/{id} | – | void |
| automations | GET /api/v1/automations | – | Automation[] = AutomationInput + `{id, project_id?, last_scheduled_date?, run_history?[{id,started_at_unix_ms,finished_at_unix_ms?,status:running\|completed\|failed\|cancelled,session_id?,summary?}]}` |
| automationFolders ✓ | GET /api/v1/automation-folders | – | string[] |
| saveAutomation | POST /api/v1/automations, or PATCH …/{id} | AutomationInput `{name,prompt,channel_id?,model_profile_id?,enabled,trigger:manual\|daily,schedule_time?,folder_path?,mode:interactive\|plan\|autopilot,permission_mode:manual\|assisted\|allow_all}` | Automation |
| deleteAutomation | DELETE /api/v1/automations/{id} | – | void |
| runAutomation | POST /api/v1/automations/{id}/run | `{session_id, turn_id}` | TurnEnvelope |

✓ = the response is checked by a validator.

**Other shapes and rules:**
- **TurnTrace:** `{turn_id?, incidence?{IPP_incidence, truncated, events[{node,channel,stage,from_channel,edge}], graph?{node,channels[],routes[{from,to,edge,mode}],truncated}}, model_round?, max_rounds?, tool_calls?, max_tool_calls?, notes?[{round,text}], events[{id,tool,input,status:running|completed|failed|denied|interrupted,result?}]}`.
- **BackendSpec:** `{provider, model, endpoint|null, model_name, api_type, input_cost_per_1k|null, output_cost_per_1k|null, tool_calling, vision, max_input_tokens, max_output_tokens, thinking, supports_reasoning_effort[], reasoning_effort_format|null, default_reasoning_effort|null}`.
- **Outcome validator rules:**
  - A completed outcome must have no `reason_code`; any other status requires a `reason_code` matching `^[A-Z0-9_]{1,64}$`.
  - In a TurnEnvelope with status cancelled, budget_exhausted or failed, `error` is required, `error.code` must equal `reason_code`, and `error.message` must be non-empty and equal to `message.content`.
  - With any other status, `error` must be absent.

---

## 4. Design tokens (`styles.css`): light theme only, no dark mode

| Token | Value | Use |
|---|---|---|
| --ink | #202d29 | main text |
| --muted | #74807b | secondary text |
| --line | #e1e8e2 | borders and dividers |
| --paper | #fbfcfa | app and workspace background, inputs |
| page background | #f4f7f4 | `:root` |
| --green | #176657 | accent, primary buttons, brand mark, active indicators |
| --green-deep | #124f44 | hover and active text, links |
| --mint | #e0f2e7 | icon tiles |
| --acid | #d8ff77 | defined but unused |
| --coral | #d96853 | offline status dot |
| sidebar background | #edf2ed (right border #e2e9e2) | |
| details panel / attached tool background | #f7f9f6 | |
| nav hover / active | #e4ebe4 / #dce9dd | |
| focus ring | 3px #8cceab, offset 2 | |
| ready dot | #37a879 + 3px ring rgba(55,168,121,.12) | |
| idle dot | #c3ccc4 | |
| error banner | background #fff2ee, border #f0c6bb, text #9a4838 | |
| danger button | #9e4135 (hover #81372b) | |
| danger text | #a14536 | |
| stop button | #ac493a (hover #89372c; disabled background #f5e0dc, text #9b5145) | |
| outcome pills | default #edf2ef / #57635d; escalated #fff4db / #855d12; failed, cancelled, budget #fff0e9 / #985027 | |
| run status colors | completed #35784d; failed/cancelled #a14536 | |
| user avatar | #b86d58 (message), #bd725c (profile) | |
| assistant avatar | background #e1f0e4, icon green | |
| code / table-header background | #edf2ee; pre #f3f6f2 | |
| switch | off track #d9e1da, border #abb8ad; on = green; 34×20, knob 14 | |
| shadow | 0 10px 30px rgb(32 55 46/7%); dialog 0 16px 52px rgb(25 53 40/20%) | |

**Fonts:**
- IBM Plex Sans (weights 400, 500, 600, 700) and IBM Plex Mono (400, 500).
- Sizes: body 13px; small text 11–12px; eyebrows 9px mono uppercase; micro labels 8–10px mono.
- Headings: conversation H1 21px/600; panel H1 22px; empty-state H2 22px; auth H1 25px; dialog H2 18px; H3 14px.
- Markdown body 13px, line-height 1.65.

**Radii:** buttons and inputs 5–7px; cards 8px; dialogs 8px; brand mark 10px; pills 999px.

**Spacing:** sidebar padding 20/14; topbar height 58 (52 on mobile), horizontal padding 26; panel padding 27px with `clamp(20px,4vw,52px)` sides; list rows 36–58px tall; icon buttons 32×32.

**Breakpoints:** ≤1120px hide the details panel; ≤900px stack the attached tool under the chat; ≤720px mobile layout (drawer sidebar, session select row); ≤370px compact topbar.

**Animation:** rise-in (7px, 230–360ms), load-sweep, pulse. All are reduced when the user prefers reduced motion.

---

## 5. Tests as acceptance criteria

**`App.test.tsx`:**
1. Automations: the list shows the folder, "Latest: Completed" and "Run history · 1". The switch PATCHes `enabled:false`. Editing to daily/08:30/docs/autopilot/allow_all saves all of those fields.
2. If loading automations fails, an alert is shown. Refresh retries, and the alert clears on success.
3. Running an automation creates a session, calls `runAutomation(id, sid, uuid)` and opens the Conversation region.
4. The IPP_Incidence dialog shows "Incidence 42", "local/worker" and "handoff".
5. Arsenal lists unbound inventory folders. "Prepare draft" stays disabled until "Enable Skill staging" is on, then sends `{name, source}`. The outer Skill switch also becomes checked.
6. Each of the six Arsenal capabilities opens to its H1 and an iframe with the right title. News Monitor calls `"dashboard"`. The SI Construct verifier is not listed in Arsenal.
7. News Monitor "Fetch once" sends `"fetch"`. Knowledge Graph search sends `"search:growth"`. IWS_SI has no legacy verifier switch.
8. IWS_SI:
   - The tab switches automatically to SI Construct and "1 unavailable mappings" is shown.
   - Search sends a quoted query.
   - Read → "Open index", then an inline Markdown link opens the chapter, then "Previous" returns to the index.
   - A search hit opens its document, and "Open document" sends the typed selector.
   - Verify sends `{action:"verify",database_key}`.
   - The agent-access switch calls `setCapability("iws_si", true)`.
9. A sent message appears immediately. Diagnostics show "Model round 2" and "Tools 1/24". Stop calls `cancelTurn(sid, turnId)`; the button reads "Stopping" and is disabled. After settlement the message is not duplicated.
10. A finished trace is collapsed as "Thinking trace". Expanding it shows notes, tool and "Model round 4/50"; "Hide" collapses it again.
11. Markdown: bold renders as strong, inline code as code, GFM tables render, raw HTML is not rendered, and images show only their alt text.
12. Spear:
    - "View catalog" is disabled until the switch is on; then it sends `"global"` and renders the markdown result.
    - "Open with agent" attaches the "Spear workbench" with the same selection and the switch checked.
    - Switching to another conversation removes the workbench.
13. A Spear `fetch:` option sends `fetch:bls_cpi_2024` and shows the result.
14. "Use Offline" switches the backend to the offline profile without sending anything.
15. Manual approval: the Guardrail approval panel appears. "Approve once" calls `decideTool(sid, turnId, "permit", true)`. The send includes the attachment `{tool:"arsenal_ocr",input:"scan.png"}`, and the OCR result shows "Review required".
16. Reasoning effort defaults to the profile default ("high"); choosing "max" sends it.
17. A slow session load does not replace a later selection.
18. A send that finishes after the user switched sessions does not replace the visible transcript.
19. Several turns run independently: an approval waiting in A, a send in B and an automation can all be active. Navigating away does not deny. Deny is tied to A's turn. B settling does not affect A.
20. A budget-exhausted envelope shows an alert with "Budget exhausted (AGENT_TOKEN_BUDGET)" and the message.
21. A saved outcome pill and reason code render from history.
22. A failed refresh keeps the current transcript and shows the error.
23. No state updates happen after unmount.

**`WorkspacePanels.test.tsx`:** the guardrails tab edits 16/50 → 24/60, shows "Saved", and does not show "Add backend". Unavailable profiles show the file name and reason. Saving a backend works without prices: null costs, chat-completions, tool_calling true, name "".

**`api.test.ts`:**
- Token parsing reads the fragment and rejects blank or unrelated values.
- `sendMessage` omits undefined fields and URL-encodes the session id.
- Validators accept good shapes and reject: null bodies, wrong shapes, role "system", non-array channels, malformed or more than 64 diagnostics, envelope version ≠ 1, and mismatched error codes.
- `decideTool` sends the exact body shape.
- Structured 503 errors are preserved; 204 void responses resolve to undefined.

---

## 6. Markdown (`MarkdownContent.tsx`)
- Uses react-markdown with remark-gfm (tables, strikethrough, task lists, autolinks).
- `skipHtml`: raw HTML is dropped.
- Images: only the alt text is rendered as a span; nothing is loaded.
- Tables are wrapped in a horizontal scroll container with 1px `--line` borders and an #edf2ee header.
- Links:
  - When `localLinks` is given and the href matches, render a button that opens the document (SI reader).
  - When `localLinks` is given and the href is not `http(s)`/`mailto`, render plain text.
  - Otherwise render an external link (opens a new tab, `noopener`).
- Styled elements: p, h1–h6 (h1/h2 at 1.2em, others 1em), ul/ol, inline code, pre code blocks (no syntax highlighting), blockquote (3px left border), hr.
- Used for assistant messages, Spear markdown results and SI reader pages.
