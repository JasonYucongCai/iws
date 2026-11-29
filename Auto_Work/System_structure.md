








# System Structure of Information Welfare System

## Gradually update the Mermaid graph section and paramaters, functions, and internal file dependencies to show the structure of the Information Welfare System



# Mermaid graph

## IWS in total

## IWS Agent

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
- [Agent model-round evidence](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) appends bounded, content-free provider/model/API identity, request IDs, reported or conservative-fallback usage, and cumulative totals to the shared SQLite hash chain; unconfigured model revisions and API versions remain null.
- [Agent audit event IDs](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) length-prefix each identity field before hashing tool and model-round IDs, avoiding ambiguity between variable-length values; the existing audit schema and payload are unchanged.
- [Agent tool binding](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) requires `tool_results` in the manifest whenever tools are bound and fails before model or tool execution if absent; a focused regression verifies this fail-closed boundary.
- [Offline protocol evaluation v1](../IWS_Agent/IWS_IPP_Agent_core/src/offline_agent_evaluation_v1.json) drives five scripted cases on temporary workspaces and reports terminal outcomes, model steps, proposed/dispatched tool calls, and token totals against fixed limits; it is test-only and does not measure stochastic answer quality or gate activation.

## IWS Arsenals

### IWS Arsenal system

### IWS Arsenal ORC

### IWS Arsenal cybersecurity

## IWS Sper

## IWS SI



# paramaters, functions, and internal file dependencies(exclude individual arsenals)