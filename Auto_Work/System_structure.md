
# System Structure of the Information Welfare System

This document maps the running IWS components and the files that own their
interfaces. The [IPP v0.3.0 specification](../IWS_Kernel/IPP_specification/IPP_v0.3.0_Specification.md)
defines the protocol roles; the [Arsenal framework](../IWS_Kernel/Arsenal_framework/Arsenal_V0.0.3_framework.md)
defines tool, methodology, and representation boundaries. The [work log](Auto_work_log.md)
records implementation and verification evidence separately.
# Mermaid graph

## IWS in total

```mermaid
flowchart LR
	declaration["IPP declaration and agent manifests"] --> constructor["System constructor"]
	deployment["Deployment profile and private backend catalog"] --> constructor
	browser["IWS browser workspace"] <-->|"Authenticated loopback HTTP"| adapter["UI connection adapter"]
	adapter <--> application["System application"]
	constructor -.->|"Builds application and installs bindings"| application

	subgraph channel["Bound IPP channel pair"]
		executor["IPP Executor: integrity, policy, audit, routing"]
		object["Agent Object: model and tool loop"]
		executor <-->|"Validated invocation and typed result"| object
	end

	constructor -.->|"Binds Object and Executor"| executor
	application -->|"Chat or automation turn"| executor
	object <-->|"Model request and response"| backend["LLM adapter: offline or configured provider"]
	object -->|"Declared and permission-checked tools"| providers["Bound tool providers"]
	application -->|"Direct workbench action"| capabilities["Capability registry and handlers"]
	capabilities --> providers
	application --> history["Session, project, and automation stores"]
	executor --> audit["SQLite audit chain"]
	object -->|"Bounded model and tool evidence"| audit
```

The browser is not the IPP Executor. The constructor validates and binds
the channel pairs before serving requests. Provider URLs and credentials are
deployment bindings, not edges in the IPP declaration. Direct workbench actions
use the local capability API without starting an Agent turn.

## IWS Agent

```mermaid
flowchart TD
	start["Chat request or manual or daily automation"] --> admission["System task admission and turn controls"]
	admission --> input["IPP Executor validates input and policy"]
	input --> round["Agent Object starts a bounded model round"]
	round --> response{"Tool calls or candidate answer?"}
	response -->|"Tool calls"| guard["Validate contract, permissions, approval, and budget"]
	guard --> provider["Invoke the selected tool provider"]
	provider -->|"Bounded, untrusted tool result"| round
	response -->|"Candidate answer"| stopgate{"Agent stop gate"}
	stopgate -->|"Continue within budget"| round
	stopgate -->|"Accept final answer"| final["Validate final schema and content"]
	final --> settlement["IPP Executor validates output and audits settlement"]
	settlement --> history["Persist transcript and terminal outcome"]
	input -.->|"Reject"| failure["Typed failure, cancellation, or timeout"]
	round -.->|"Provider error or exhausted budget"| failure
	final -.->|"Invalid output"| failure
	failure --> history
```

### Automation and history ownership

```mermaid
flowchart LR
	panel["Automations panel"] --> manual["Manual trigger"]
	scheduler["Local daily scheduler"] --> daily["Claim one eligible run when capacity is available"]
	manual --> turn["Shared guarded Agent turn path"]
	daily --> turn
	daily --> automation["automation ID database: settings, claims, runs"]
	turn --> session["sessions.db: independent chat, outcome, diagnostics"]
	turn --> project["project ID database: name and session membership"]
	turn -->|"Record outcome and session ID"| automation
	automation -.->|"Project ID"| project
	automation -.->|"Run session ID"| session
	project -.->|"Session membership by ID"| session
```

Automations are an Agent module, not an Arsenal. On the standard profile,
`project-<id>.db` and `automation-<id>.db` live under
`IWS_Agent/IWS_IPP_Agent_chat_history/projects_and_automations_history`.
`sessions.db` remains under `sessions_history`; run records link to chats rather
than copying them. The old shared database is retained for migration metadata
and recovery, not live project or automation state. Each automation groups its
separate run chats in one project. Daily runs require an enabled schedule,
Autopilot, and Approve all while IWS is serving; deployment permissions still
apply. An overlapping run of the same automation conflicts, while other
automations can run within the shared capacity limit.

### Implementation notes

- [Workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs) provide bounded Find/Search traversal, with result reasons distinguishing complete traversal from match, entry, or serialized-byte limits.
- [Disk instruction loading](../IWS_Agent/IWS_IPP_Agent_core/src/instruction_pointer.rs) canonicalizes the selected workspace and rejects instruction files resolving outside it before their content is trusted; it reads at most 65,537 bytes to detect content beyond the 65,536-byte prompt limit, accepting an exact-limit UTF-8 file and rejecting one byte over.
- [Agent control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) enforces response schemas only after completion is accepted, so intermediate stop-hook continuations may differ from the final structured output.
- [IPP Executor](../IWS_IPP/IWS_IPP_runtime/src/executor.rs) applies one monotonic deadline across policy, Object processing, pre-dispatch audit, dispatch, and completion audit; failure-event finalization has a separate one-second bound. Timeouts do not prove accepted audit writes or dispatch effects were undone.
- [Provider multi-round adapter](../IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs) returns no-tool responses for the Agent stop gate to classify; one-shot `complete` still validates its final structured output.
- Workspace write path resolution uses symlink-aware metadata to reject dangling links instead of treating them as new in-workspace files; this does not prevent concurrent filesystem replacement races.
- Shell execution owns its stdout/stderr reader tasks and aborts unfinished readers when the invocation is dropped; this does not guarantee spawned descendants or side effects stop.
- Shell cancellation now signals a bounded supervisor that invokes existing Windows process-tree cleanup while the shell runs or inherited pipes drain; this does not undo completed side effects or guarantee descendant cleanup on non-Windows platforms.
- Cancelled shell invocations retain the WorkspaceTools serialization lock in the detached supervisor until it returns, preventing overlapping file and shell tool calls during bounded cleanup; this does not guarantee non-Windows descendant termination.
- [Workspace filesystem tool worker](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs) owns the shared file/shell serialization lock while `spawn_blocking` runs; cancelling its awaiting Agent future does not allow overlap until the worker exits, but does not stop or undo the filesystem operation.
- [Agent turn envelopes](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs) reject blank or whitespace-only assistant content for `completed` and `escalated` outcomes, keeping successful persisted/API results consistent with the Agent's final-content contract.
- [Agent turn envelopes](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs) validate session IDs during deserialization and enforce shared message-ID/content limits, SQLite-compatible timestamps, and matching failure text; [SQLite history](../IWS_System/IWS_System_utility/src/audit.rs) uses the same message limits.
- [Persisted turn diagnostics](../IWS_System/IWS_System_utility/src/audit.rs) load only the newest requested 1-500 records in chronological order; the [diagnostics endpoint](../IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs) and browser share a 100-record default matching the visible message window, while older traces remain stored.
- [Agent tool-result routing](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) reports known result-size or schema rejection as one failed observer outcome with a bounded error-code summary; cancellation while a tool remains in flight is still unknown/interrupted.
- [Standalone Agent execution](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs) uses `TurnControl`'s gated model-request admission before backend invocation, exposing `Interpreting` while the request is pending and rejecting cancellation accepted before admission; this does not imply provider-side cancellation after dispatch.
- [Agent identity validation](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) rejects whitespace-only request and tool-scope IDs before backend invocation; AgentObject applies the same checks to invocation and runtime correlation IDs.
- [Agent workbench prompt assembly](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs) distinguishes capability exposure at turn admission from separately supplied input, which remains untrusted user context and grants no tool authority.
- [System application admission](../IWS_System/IWS_System_core/src/application.rs) shares configured `max_concurrent_tasks` across chat, automation and capability runs using non-queuing permits; saturation returns HTTP 429 (`UI_CAPACITY_EXCEEDED`) before history or turn registration, while readiness, reads and turn controls remain available. [Composition](../IWS_System/IWS_System_core/src/composition.rs) supplies the validated deployment setting.
- [Agent request parsing](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs) reads the optional reasoning-effort enum from a borrowed lowercase string, avoiding an Agent-side clone of arbitrary JSON; null remains optional and invalid values fail before model invocation.
- [Agent tool-call validation](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) rejects whitespace-only model-proposed call IDs before provider invocation, preserving nonblank IDs for tool-result correlation.
- [MCP tool provider](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs) checks text-result size before parsing and bounds structured-result serialization after RMCP decoding; Agent core applies a separate 65,536-byte result cap, not a transport-frame allocation bound.
- [MCP tool provider](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs) bounds each local tool-call wait; RMCP 3.6.0 sends best-effort `notifications/cancelled` when the request future is dropped, but the provider awaits no remote terminal acknowledgment and permits later calls, so completion and side effects remain unknown.
- [Agent turn control](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) accepts bounded steering as untrusted input for a later model round; steering accepted during an asynchronous final stop gate now triggers another bounded round, while the completion commit atomically rejects later input and an exhausted round budget returns `AGENT_STEP_BUDGET`. The local race is covered by IWS-164; System/API registry and terminal-integration coverage remains in IWS-024.
- [Workspace tool provider](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs) rejects whitespace-only scope IDs before request serialization or file actions, matching Agent-core's nonblank scope validation; valid direct/default scopes keep existing behavior.
- [Agent turn control](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) rejects steering with `AGENT_CANCELLED` when cancellation wins the lifecycle lock, preventing accepted-but-later-discarded input from entering the queue.
- [Persisted turn diagnostics](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs) and [SQLite history](../IWS_System/IWS_System_utility/src/audit.rs) cap each serialized diagnostic at 65,536 bytes before insertion and reject oversized legacy BLOBs before application-level materialization; rejected snapshots do not change turn outcomes. The existing 500-record page cap remains, so the theoretical page maximum is 32 MiB.
- [Agent finalization](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) validates schema and nonblank content before committing `Completed`, but rechecks cancellation and queued steering around validation; steering accepted meanwhile reopens a bounded round, and invalid terminal output never transiently reports success.
- [Agent tool audit](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) appends bounded, payload-free authorization and outcome events to the shared SQLite hash chain; audit failure blocks tool dispatch, while interrupted calls remain explicitly unknown.
- [Agent tool routing](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) catches unwinding panics from the `ToolProvider::invoke_in` future, records an `OutcomeUnknown`, and returns `AGENT_TOOL_PROVIDER_PANICKED` with only a bounded code to the observer; the runtime panic hook may still log locally, and an accepted provider side effect may already have occurred.
- [Agent model-round evidence](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) appends bounded, content-free provider/model/API identity, request IDs, reported or conservative-fallback usage, and cumulative totals to the shared SQLite hash chain; unconfigured model revisions and API versions remain null.
- [Agent audit event IDs](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) length-prefix each identity field before hashing tool and model-round IDs, avoiding ambiguity between variable-length values; the existing audit schema and payload are unchanged.
- [Agent tool binding](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) requires `tool_results` in the manifest whenever tools are bound and fails before model or tool execution if absent; a focused regression verifies this fail-closed boundary.
- [Offline protocol evaluation v1](../IWS_Agent/IWS_IPP_Agent_core/src/offline_agent_evaluation_v1.json) drives five scripted cases on temporary workspaces and reports terminal outcomes, model steps, proposed/dispatched tool calls, and token totals against fixed limits; it is test-only and does not measure stochastic answer quality or gate activation.

## IWS Arsenals

```mermaid
flowchart LR
	workbench["Browser workbench"] --> direct["Local API capability action"]
	agent["Agent Object"] --> permission["Tool contract and agent-access check"]
	direct --> registry["System capability registry"]
	permission --> registry
	registry --> arsenal["Arsenal: optional tools and representations"]
	registry --> spear["Spear: catalog and bounded public-data capture"]
	registry --> si["IWS_SI: corpus reader and utilities"]
	arsenal --> graph["Knowledge Graph provider"]
	graph -->|"Independent read-only binding"| corpus["Approved SI corpus databases"]
	si -->|"Known corpus key"| corpus
	si --> construction["SI construction tools: verify existing conversions"]
```

Availability and agent enablement are separate. A reachable workbench does
not grant Agent tool access; an enabled capability does not grant filesystem
write or shell permissions. Arsenal representations are presentation layers,
not an alternate execution path around capability checks.

### Spear

Spear is a separate capability: browsing a catalog is read-only, whereas
capturing a bounded public sample is a network and write operation.

### IWS_SI

The SI router uses its file map and known corpus locations for search, read,
inspect, and verify. The browser reader opens search hits or a book index,
follows resolved links inside the selected corpus, and turns pages in index
order when an index sequence is available. The [construction tools](../IWS_SI/SI_construct_construction_tools/readme.md)
belong to IWS_SI, not Arsenal. IWS_SI Utilities verifies converted corpora;
conversion remains operator-run. Knowledge Graph reads its corpus directly
and does not require the SI workbench to initialize.

# Parameters, functions, and internal file dependencies

The inventory covers shared integration files, not individual Arsenal implementations.

| Responsibility | Owning files | Key inputs and dependencies |
| --- | --- | --- |
| Startup and binding | [Composition](../IWS_System/IWS_System_core/src/composition.rs), [Agent facilitation](../IWS_System/IWS_System_core/src/facilitation.rs), [backend settings](../IWS_System/IWS_System_core/src/backend_settings.rs) | Deployment profile, IPP declaration, agent manifests, and server-side provider configuration. |
| Browser and admission | [Browser workspace](../IWS_UI/IWS_UI_system_front/src/App.tsx), [HTTP adapter](../IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs), [System application](../IWS_System/IWS_System_core/src/application.rs) | Session ID, channel, model profile, reasoning effort, permissions, and `max_concurrent_tasks`. |
| Protocol and Agent execution | [Executor](../IWS_IPP/IWS_IPP_runtime/src/executor.rs), [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs), [control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs), [tool guardrails](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs), [provider adapters](../IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs) | Request deadline, port schemas, tool contracts, permissions, and round, tool-call, and token budgets. |
| SQLite history and audit | [History contracts](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs), [project storage](../IWS_Agent/IWS_IPP_Agent_chat_history/src/sqlite.rs), [audit and session worker](../IWS_System/IWS_System_utility/src/audit.rs) | Sessions own transcripts; projects own membership; the profile database owns audit and capability preferences. |
| Automation lifecycle | [Automation store](../IWS_Agent/IWS_IPP_Agent_Automations/src/lib.rs), [System scheduler](../IWS_System/IWS_System_core/src/application.rs), [Automations panel](../IWS_UI/IWS_UI_system_front/src/AutomationsPanel.tsx) | Definition, local trigger, mode, permissions, run ID, and linked project and session IDs. |
| Capability and corpus routing | [Capability registry](../IWS_System/IWS_System_core/src/capabilities.rs), [SI router](../IWS_System/IWS_System_core/src/si_workbench.rs), [SI browser](../IWS_UI/IWS_UI_system_front/src/SIWorkbench.tsx) | Availability and agent permission are separate; SI resolves known corpus keys and document selectors read-only. |