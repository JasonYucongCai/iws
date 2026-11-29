# IWS gradual improvement worklist

Improve IWS incrementally, with IWS_Agent as the first integration priority.
This worklist is intended for a GPT Luna lightweight agent working across
successive runs. Do not attempt the whole roadmap in one run.

## Read first

At the beginning of each run, read this worklist and its Log, then the source
and applicable kernel sections for the selected task:

- [Kernel instructions](../IWS_Kernel/Kernel_instruction.md).
- [IPP v0.3.0](../IWS_Kernel/IPP_specification/IPP_v0.3.0_Specification.md):
  Sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A are the main checklist.
- [Arsenal v0.0.3](../IWS_Kernel/Arsenal_framework/Arsenal_V0.0.3_framework.md).
- [Agentic supplement](../IWS_Kernel/IPP_specification/Agentic_System_Supplement_v0.01.md),
  [LLM supplement](../IWS_Kernel/IPP_specification/LLM_System_Supplement_v0.01.md),
  and [Flow Control supplement](../IWS_Kernel/IPP_specification/Flow_Control_System_Supplement_v0.01.md)
  when their requirements apply.
- [SL v3.0.9](../IWS_Kernel/SI_protocol/SL_V3.0.9_protocol.md) for SI work.
  Section 5 requires an explicit, double-confirmed request for SI tool construction.
- [Root runbook](../README.md) and
  [implementation report](<../IMPLEMENTATION_REPORT 20261021.md>) for context.
  The report contains historical sections; current source takes precedence for
  implementation status, not for changing normative requirements.

Kernel specifications are constraints, not files to weaken until tests pass.
Change a supplement only in an exceptionally necessary, explicitly approved
specification task. Before editing, preserve the original in
[IPP specification history](../IWS_Kernel/IPP_specification/IPP_specification_history/)
without overwriting an earlier backup. No kernel specification was changed by
this roadmap update.

## Run procedure for the lightweight agent

1. Select **one unchecked, unblocked task** whose dependencies are complete.
   Start with IWS-001, then prefer the earliest ready P0 item. Read only the
   listed owner files, relevant tests, and their immediate dependencies.
2. Recheck the observation against current source. A survey finding is not a
   reproduced failure. If already implemented, locate evidence and run the
   focused check rather than rewriting it.
3. Add a short `in_progress` note to the selected item. Define the smallest
   observable change and regression case. Usually change one crate or one
   vertical slice; split a larger item into stable child IDs before coding.
4. `GATED` means do not implement until the stated decision/authorization is
   recorded in the Log. Ask the user; never infer permission from this roadmap.
   If blocked, record the precise blocker and move to an independent ready task.
5. Preserve working behavior, existing edits, public contracts, and default-deny
   write/shell grants. Do not advertise unimplemented features. Do not add
   plugins, agents, providers, or dependencies merely because they are listed.
6. Validate the actual acceptance criteria with deterministic mocks and temporary
   fixtures. Do not call paid providers, launch third-party tools, modify live SI
   corpora, rewrite production databases, or expose credentials.
7. Mark `[x]` only after the outcome is persistent and verified. Append date,
   task ID, changed files, behavior, exact commands/results, limitations, and next
   ready task to the Log. Preserve previous entries; do not replace a nonempty
   roadmap with "No outstanding items."

Keep generated artifacts, credentials, vendor checkouts, old Python projects,
and real corpus contents out of routine searches and edits. The shared working
directory is not an isolated sandbox. Use temporary databases/ports for tests.
The workspace root is now a Git repository, but `Auto_Work/` is ignored. Do not
assume Git can restore local logs or data, or commit automatically.

## Survey baseline (2026-11-14)

This is a source/document survey, **not a fresh build, runtime certification, or
exhaustive audit**. Existing verification entries below remain historical.

| Area | Observed implementation and remaining boundary |
| --- | --- |
| Agent | Four Rust family bindings share bounded tool execution, trust checks, token accounting, cancellation and escalation state. Recent completed fixes are retained in the Log. Human-input handling currently returns text, not a resumable workflow. |
| Tools/Arsenal | Basic workspace tools and family-specific advanced tools are composed by System. Tool result schemas are generally only `type: object`. Advanced state is volatile and capped at 128 scopes; release/approval methods exist but are not wired through application lifecycle. |
| LLM | Buffered deterministic and provider adapters exist, including native tool continuations. Credentials stay server-side. Local cancellation is not remote termination; provider feature declarations are not live capability evidence. |
| IPP | Structural validation and guarded in-process routing exist. Runtime rejects channel cycles conservatively although the core permits opposite port edges. Full obligation gating, policy enforcement, recall and external resolution are not implemented. |
| System/history | SQLite persists chat and audit. Application history is selected by session, without channel/profile metadata; overlapping sends have no per-session admission guard. `max_concurrent_tasks` is parsed but not used in the inspected composition path. |
| UI | React client supports bootstrap authentication, sessions and channel/profile selection. It trusts successful JSON casts and has unguarded asynchronous session loads. No cancellation/approval UI or production static serving exists. |
| SI | A separate Rust/SQLite system already has a logical file map, readers, verifier and controlled writer. Agent SI tools still use the Markdown `si-local-map` corpus and are not composed into the normal four-agent runtime. Do not rebuild the SI system from scratch. |
| Spear | [Spear catalog](<../IWS_Spear/20261016 Spear/README.md>) explicitly documents sources/designs only. The current [kernel Spear framework](../IWS_Kernel/Spear_framework/Spear_framework_v0.0.1.md) is empty; it cannot authorize an invented connector contract. |
| Formal verification | [Existing Lean project](../IWS_Kernel/IPP_specification/LEAN_IV_support/README.md) targets IPP v0.2.9, not v0.3.0 or Rust execution. Preserve that evidence and its limitations. |

## Validation commands

Run from the workspace root in PowerShell. Use the smallest relevant package
selection, combining directly coupled packages in one Cargo invocation.

```powershell
# Examples; choose packages for the selected task.
cargo test --manifest-path '.\Cargo.toml' -p iws-agent-core
cargo test --manifest-path '.\Cargo.toml' -p iws-agent-tools -p iws-agent-advanced-tools
cargo test --manifest-path '.\Cargo.toml' -p iws-agent-mcp
cargo test --manifest-path '.\Cargo.toml' -p iws-system -p iws-system-utility -p iws-ui-connection
cargo test --manifest-path '.\Cargo.toml' -p iws-ipp -p iws-ipp-runtime
cargo test --manifest-path '.\Cargo.toml' -p iws-llm
cargo test --manifest-path '.\Cargo.toml' -p iws-agentic -p iws-settings
cargo fmt --manifest-path '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check

npm --prefix '.\IWS_UI\IWS_UI_system_front' test
npm --prefix '.\IWS_UI\IWS_UI_system_front' run typecheck
npm --prefix '.\IWS_UI\IWS_UI_system_front' run build
```

Use the changed crate's manifest for formatting. Run workspace tests and
`cargo fmt --all -- --check` at integration milestones, not after every small
edit. Documentation-only updates need no Rust/UI build. Restore dependencies
only after a missing-dependency failure or an intentional manifest change.
Record environmental failures separately from product failures.

Do not use the current `validate`, `doctor`, `chat`, or SI build/install script
as a supposedly read-only check: System preparation opens storage, binds a port
and writes runtime snapshots; the SI script installs tools and updates its map.
Use isolated fixtures until IWS-022 separates validation from activation.
The independent SI workspaces are not covered by root `cargo test --workspace`.

## To do List (updated 2026-11-29)

Priority: **P0** reliability and truthful contracts; **P1** integration and
conformance; **P2** approved extensions. Dependencies refer to task IDs, not just
list order. Unchecked items are pending; a GATED item is not ready to implement.

### A. Establish evidence and close small, local gaps

- [x] **IWS-001 | P0 | Establish a reproducible local baseline.** Depends: none.
  Read [workspace manifest](../Cargo.toml), the runbook and existing tests.
  Inventory available toolchains/lockfiles; reconcile the report's lockfile claim
  with the actual checkout before changing dependency resolution.
  Run Agent/core/tool/MCP tests first; record exact results and pre-existing
  failures. Add other package/UI baselines when their first task is selected.
  Done: the Log separates verified results, unavailable checks and known failures;
  no dependency upgrades or unrelated formatting changes.
  **Completed (2026-11-15):** The current root `Cargo.lock` is the 369-package
  offline-generated resolution created on 2026-11-14; it is not proven to be the
  original lock described by the report. The focused offline test initially
  remained blocked on uncached `arrayvec v0.7.8`. After that missing-dependency
  failure, the locked test downloaded the required crates and passed (20 unit
  tests). A repeat with `--offline --locked` passed from the local cache. No
  manifest or lock changes were made this run. `node`/`npm` remain unavailable,
  so no UI baseline was attempted; the root is not a Git repository. The current
  lock gives a reproducible baseline for this checkout, with original-lock
  provenance left as a limitation.

- [x] **IWS-002 | P0 | Map kernel obligations to actual evidence.** Depends: IWS-001.
  Owners: [obligation types](../IWS_IPP/IWS_IPP_core/src/obligation.rs),
  [composition](../IWS_System/IWS_System_core/src/composition.rs).
  Start with the selected Agentic profile: map AGT-001 through AGT-010 to source,
  tests, applicability and satisfied/conditional/unsupported/conflicting status.
  Extend to selected LLM/Flow requirements only when those profiles are supported.
  Done: an evidence table in this worklog distinguishes real checks from unresolved
  references and names blockers; merely reading a supplement is not conformance.
  **Completed (2026-11-15):** Added the Agentic AGT-001 through AGT-010 evidence
  map and blockers to the Log. Focused tests pass; no kernel specification changed.

- [x] **IWS-003 | P0 | Reject duplicate keys in agent manifests.** Depends: IWS-001.
  Owner: [read_manifest](../IWS_System/IWS_System_core/src/facilitation.rs).
  It previously deserialized directly, unlike strict IPP parsing; this task reuses
  the [strict JSON parser](../IWS_IPP/IWS_IPP_core/src/validation.rs) before
  typed decode.
  Done: duplicate nested budget/tool fields fail construction; valid manifests
  remain compatible. Verify with `iws-system` tests.
  **Completed (2026-11-16):** `read_manifest` uses the strict parser before typed
  decoding; nested duplicate budget/tool keys fail and valid contracts still load.

- [x] **IWS-004 | P0 | Bind tool schema references, not only tool names.** Depends: IWS-001.
  Owners: [executor guardrail](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs),
  [manifest contracts](../IWS_Kernel/Agentic_package/src/manifest.rs).
  Before this change, validation compared identity/version/scope/replay policy
  but not the referenced schemas. Support generated `tool://.../input` and
  `/output` references, while preserving the System's current
  `rust-tool://...` references; reject other unresolved references rather than
  adding a network resolver.
  Done: wrong-tool/wrong-direction references fail before backend execution;
  generated manifests still bind. Test `iws-agent-core` and `iws-system`.
  **Completed (2026-11-16):** `AgentRuntime::validate` now binds both supported
  local URI schemes to the exact registered tool's input/output descriptor schema.
  Wrong-tool, wrong-direction, and unsupported-scheme references fail before the
  model backend is called; current generated manifests remain compatible.

- [x] **IWS-005 | P0 | Bound Markdown SI reads before allocation.** Depends: IWS-001.
  Owner: [ReadOnlySiTools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs).
  Current reads parse/read whole documents before applying result-size limits.
  Add bounded file reads before parsing/JSON creation, accounting for encoded
  output size and multibyte text; reuse existing bounded-reader patterns.
  Done: oversized/growing input yields a typed limit error without full loading;
  normal fixtures retain their output shape. Test `iws-agent-tools`.
  **Completed (2026-11-16):** SI search and document reads accept files up to
  1 MiB; metadata and bounded-read checks reject oversized/growing input before
  parsing. The result schema is unchanged and serialized JSON remains byte-limited.

- [x] **IWS-006 | P0 | Make Markdown SI search bounds honest.** Depends: IWS-005.
  Owners: [SI search](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs),
  [local-map crate](../IWS_SI/SI_Utility_module/local_map_tools/).
  Current search enumerates all paths, examines only a prefix and does not always
  disclose omitted documents. Bound total traversal/work independently of both
  match count and Markdown document count.
  **Prior implementation (2026-11-17):** Added `Corpus::files_limited`, which
  stops after discovering an additional Markdown document beyond its configured
  budget. Search returns `ToolFault::LimitExceeded` without reading documents or
  returning partial matches; in-budget results keep their prior shape and sorted
  order, with one read per document. The search descriptor documents this behavior.
  **Review (2026-11-17):** The traversal still visits every non-Markdown entry
  until it finds that extra Markdown file or exhausts the tree. A corpus with
  arbitrarily many non-Markdown files/directories therefore has no traversal-work
  bound. This gap kept the item open until the traversal-budget follow-up below.
  **Completed (2026-11-17):** `Corpus::files_limited` now counts visited
  filesystem entries, including directories, and reports a distinct traversal
  limit without returning a partial listing. `si.search` has an independent
  16,384-entry budget and returns `ToolFault::LimitExceeded` on either budget
  limit before reading documents. Excluded `source_pages` descendants remain
  unvisited; complete results retain their sorted order and schema.
  Done: beyond-limit no-match and many-match fixtures explicitly report a limit;
  a large non-Markdown tree reaches an explicit traversal limit; no false
  exhaustive result. Avoid double reads.
  Test affected packages with temporary corpora, not the real corpus.

- [x] **IWS-007 | P0 | Bound the complete MCP connection lifecycle.** Depends: IWS-001.
  Owner: [MCP provider](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs).
  Preserve the completed call-lock deadline fix. Connect currently gives handshake
  and discovery separate timeout windows; close waits for a lock without a bound.
  Use one connect deadline and a bounded close path with explicit failure.
  Done: delayed handshake/discovery and contended close meet the configured total
  bounds in deterministic local tests; no third-party server is launched.
  **Completed (2026-11-17):** Handshake and discovery share one capped absolute
  connect deadline. Close uses the same configured cap for lock acquisition and
  shutdown, returning `McpFault::CloseTimeout` when the total deadline expires.

- [x] **IWS-008 | P0 | Tighten tool result contracts incrementally.** Depends: IWS-004.
  Owners: [basic descriptors](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs),
  [advanced descriptors](../IWS_Aresenal/IWS_Agent_Advanced_Tools/src/lib.rs).
  Start with human-question/plan-exit and task-completion results; replace
  permissive object-only schemas with their actual required fields and types.
  Done: malformed completion/question results cannot change workflow state.
  Test normal and malformed outcomes; version/update bound contracts together.
  Split remaining filesystem and state-tool families into follow-up tasks.
  **Completed (2026-11-17):** Added strict version-2 results for human questions,
  plan-exit approval requests, and task completion. Malformed results fail schema
  validation before escalation or completion transitions. Updated existing family
  profile bindings; the profile generator already derives bound versions from
  descriptors.

- [x] **IWS-009 | P0 | Prevent stale UI session loads.** Depends: IWS-001.
  Owner: [App](../IWS_UI/IWS_UI_system_front/src/App.tsx).
  Session selection, refresh and send completion can overwrite a newer selection.
  Associate asynchronous results with the active request/session; preserve
  conversation state on a failed refresh instead of silently clearing it.
  Done: deferred A/B responses, switch-during-send and unmount cases cannot show
  another session's messages. Add focused UI tests and run typecheck/build.
  **Completed (2026-11-23):** Added request/session guards for initial loads,
  selection, refresh, session creation, automation, and sends. Session/message
  state now commits only after a successful read; a failed refresh preserves the
  displayed conversation and reports the error. Existing-session switching is
  allowed during a send, while its completion updates only the same active
  request/session. Unmount invalidates pending message requests. Added deferred
  A/B, switch-during-send, failed-refresh, and unmount UI tests.

- [x] **IWS-010 | P0 | Validate successful API response shapes.** Depends: IWS-001.
  Owner: [API client](../IWS_UI/IWS_UI_system_front/src/api.ts).
  Successful bodies are currently cast to generic types. Validate runtime,
  session and message responses at the boundary, using small explicit guards or
  existing shared schemas rather than adding a framework by default.
  Done: HTML, malformed JSON, null and wrong-shaped success bodies yield explicit
  client errors; valid and API-error fixtures pass existing Vitest/typecheck.
  **Completed (2026-11-24):** Successful runtime, session, and message responses
  now pass explicit shape guards; malformed JSON, null bodies, and invalid
  records return `API_RESPONSE_INVALID`. Structured API errors retain their
  server code/message, and no-content operations still resolve as `undefined`.
  Added regression fixtures for valid and invalid responses, HTML/malformed JSON,
  API errors, and 204 responses.

- [x] **IWS-011 | P0 | Explain unavailable model profiles.** Depends: IWS-001.
  Owner: [profile discovery](../IWS_System/IWS_System_core/src/composition.rs).
  Current discovery silently skips read/parse/binding failures and duplicates.
  Return bounded, redacted reason codes while preserving optional-profile behavior;
  distinguish missing credentials from invalid configuration.
  Done: valid siblings remain usable, the active profile still fails explicitly,
  and diagnostics expose no credential values. Test with temporary profiles.
  **Completed (2026-11-24):** Optional profile discovery now returns bounded,
  redacted reason codes with sanitized basename labels. Valid siblings remain
  usable; duplicate IDs are rejected; missing credentials are distinguished from
  invalid configuration; active-profile construction remains fail-closed.
  Temporary fixtures cover discovery and runtime limits, read/parse/binding
  failures, duplicates, credential classification, and active-profile failure.

- [x] **IWS-048 | P0 | Tighten workspace tool result contracts.** Depends: IWS-008.
  Owner: [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  Replace the generic object result schema with action-specific required fields
  and types for filesystem, search, shell, and time results.
  **Completed (2026-11-18):** Workspace descriptors now declare strict,
  action-specific result fields/types and output bounds. Added valid, malformed,
  missing-field, extra-field, and over-limit checks across all four tool families;
  bumped workspace contracts to version 2 and updated their profile bindings.
  Existing permission and workspace-confinement behavior remains unchanged.
  Done: every workspace descriptor matches actual bounded success results; normal
  and malformed result fixtures verify the contract without changing permission
  or workspace-confinement behavior.

- [x] **IWS-049 | P0 | Tighten remaining advanced state result contracts.**
  Depends: IWS-008. Owner: [advanced tools](../IWS_Aresenal/IWS_Agent_Advanced_Tools/src/lib.rs).
  Replace generic object results for plan, todo, goal, memory, permission, and
  status actions with their actual required fields and types.
  Done: descriptors cover normal and empty/private-session states; malformed
  outcomes fail before any workflow decision consumes them. Preserve session
  isolation, completion gates, and existing permissions.
  **Completed (2026-11-18):** Replaced generic results with strict version-2
  schemas for plan/plan status, todo, goal/goal status, memory read/write/list,
  and permission tools. Schemas match empty and populated outputs, including
  nullable private state, bounded nested fields, and closed object shapes.
  Updated all affected Claude, Codex, Copilot, and Grok profile bindings.
  Added regressions for malformed shapes and rejection before model continuation.

- [x] **IWS-050 | P0 | Exercise the Agentic authority-injection boundary.**
  Depends: IWS-002, IWS-004. Owner: [agent loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  AGT-002 requires attempted authority-injection evidence; existing tests cover
  trust labels and undeclared-tool denial separately.
  Done: a deterministic untrusted user prompt requests an ungranted side-effect
  tool, the scripted model proposes it, and the runtime rejects it before any
  tool-provider invocation.
  **Completed (2026-11-20):** Added a deterministic fixture where untrusted
  `UserContent` asks for Copilot's side-effecting `run_in_terminal` tool, while
  only `read_file` is manifested. The scripted backend proposes the ungranted
  call; the runtime returns `AGENT_TOOL_NOT_AUTHORIZED`, and a recording provider
  confirms zero invocations. No real model or tool process is used.

- [x] **IWS-054 | P0 | Keep early AgentObject failures from reporting stale turn state.**
  Depends: IWS-001. Owners: [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs)
  and [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `process_with_control` validates input before entering `run_bounded`; after a
  completed turn, malformed input can therefore leave `Completed` visible.
  Start each invocation as admitted and mark pre-loop failures failed, while
  preserving explicit cancellation/escalation outcomes.
  Done: reuse a control after success, submit invalid input, and verify an
  explicit fault with `WorkflowState::Failed`; normal completion/escalation
  remains unchanged.
  **Completed (2026-11-20):** `AgentObject::process_with_control` now starts each
  invocation at `Admitted` and marks errors `Failed` when no terminal state has
  already been committed. `TurnControl::run_bounded` shares the same admission
  transition; cancellation and escalation states remain intact. A regression
  completes one invocation, then submits input missing `message` and verifies
  `AGENT_INPUT_MESSAGE_REQUIRED` with `WorkflowState::Failed`.

- [x] **IWS-055 | P0 | Discard steering at terminal Agent turn boundaries.**
  Depends: IWS-001. Owner: [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `steer` can enqueue after a turn reaches a terminal state, while accepted but
  unconsumed steering can survive normal completion or an early input failure.
  Clear pending steering whenever a run settles, and reject steering while the
  control is terminal; retain bounded steering during active turns.
  Done: deterministic tests show active-turn steering is accepted, pending text
  is cleared on completed and early-failed paths, and terminal controls reject
  new steering. Reusing the control cannot carry stale text into a later turn.
  **Completed (2026-11-21):** `TurnControl::run_bounded` now commits the
  terminal state and clears any unconsumed steering; `steer` rejects terminal
  controls with `AGENT_STEERING_NOT_ACTIVE`. Early pre-loop failures also clear
  queued text. Existing per-control bounds and active-turn steering behavior
  remain unchanged.

- [x] **IWS-056 | P0 | Enforce trust declarations on queued steering.**
  Depends: IWS-001. Owner: [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Queued steering is appended as a user conversation message after the initial
  prompt-source validation. Require `user_content` in the manifest whenever
  steering is injected.
  Done: undeclared steering fails before the next backend call; declared steering
  remains user content and follows the existing bounded queue behavior.
  **Completed (2026-11-21):** `AgentRuntime::run_inner` now rejects queued
  steering with `AGENT_PROMPT_TRUST_CONTRACT_MISMATCH` when `user_content` is
  undeclared, before the next backend call. Regressions cover both rejection and
  declared steering continuing as user content; queue bounds are unchanged.

- [x] **IWS-061 | P0 | Bound current Agent message size before prompt insertion.** Depends: IWS-001.
  Owner: [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  The current user message is copied into prompt assembly without the 65,536-byte
  bound already applied to history entries. Enforce the same UTF-8 byte limit
  before copying current content into the prompt and return
  `AGENT_INPUT_MESSAGE_LIMIT`.
  Done: exact-limit input remains compatible; an over-limit multibyte message
  fails before backend invocation; existing history behavior remains unchanged.
  **Completed (2026-11-23):** Added the shared message-byte limit and explicit
  input fault, with exact-boundary and over-limit UTF-8 regression tests.

- [x] **IWS-083 | P0 | Bound tool-result serialization before validation.** Depends: IWS-001.
  Owner: [executor guardrail](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs).
  `AgentRuntime` currently validates an unbounded provider result and builds its
  full compact JSON string before enforcing the 65,536-byte re-injection limit.
  Serialize into a capped buffer first; reject oversized results before schema
  validation or model continuation.
  Done: results at exactly 65,536 encoded bytes remain accepted, larger results
  return `AGENT_TOOL_RESULT_LIMIT` with bounded temporary output memory; test the
  boundary and oversized invalid results using local fixtures.
  **Completed (2026-11-23):** Added `CappedJsonWriter`; AgentRuntime now serializes
  into a 65,536-byte cap before schema validation and reuses the bounded JSON for
  model continuation. Exact-boundary, overflow, capped-buffer and oversized-invalid
  result regressions pass. ToolProvider still materializes its `Value` before the
  Agent boundary; the cap bounds subsequent encoding and validation, not provider
  allocation.

- [x] **IWS-084 | P0 | Detect token-usage overflow before accepting a turn.** Depends: IWS-001.
  Owners: [Agent runtime](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs),
  [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  Provider token counts and the configured budget are `u64`; saturating the
  input-plus-output total can make an impossible sum equal `u64::MAX` and pass
  when the budget is also maximal. Use checked aggregate and cumulative arithmetic.
  Done: no Agent entry point accepts an unrepresentable total or cumulative
  counter; overflow returns `AGENT_TOKEN_BUDGET` and settles the turn as failed.
  **Completed (2026-11-23):** Both the multi-round loop and standalone Object use
  checked token accumulation and reject overflowing aggregate totals. Tests cover
  provider total overflow, cumulative input overflow across rounds, and acceptance
  of an exact `u64::MAX` total.

- [x] **IWS-085 | P1 | Reject ambiguous bound tool descriptors.** Depends: IWS-004.
  Owner: [executor guardrail](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs).
  `AgentRuntime` accepts any `ToolProvider`, but binding validation currently
  selects the first descriptor matching a manifest tool ID. A provider with two
  descriptors for the same bound ID can advertise an ambiguous schema/name and
  route an authorized call unpredictably. Reject multiple descriptors for each
  manifest-bound ID before model invocation; leave unique bindings unchanged.
  Done: a custom provider with a duplicated bound ID fails validation before the
  backend is called; the normal composite provider and generated profiles remain
  compatible.
  **Completed (2026-11-23):** Validation now requires exactly one descriptor for
  each manifest-bound ID. A custom-provider regression confirms duplicates fail
  with `AGENT_TOOL_BINDING_INVALID` before the backend is invoked; normal composite
  bindings and the generated four-agent profiles remain compatible.

- [x] **IWS-086 | P0 | Bound Agent tool-call argument encoding.** Depends: IWS-001.
  Owner: [executor guardrail](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs).
  Model-proposed argument values are schema-validated and copied into repetition
  signatures without an Agent-side byte bound. Cap compact JSON encoding at
  65,536 bytes before schema validation, signature construction, or tool dispatch.
  Done: exact-limit encodings remain accepted; a one-byte-over argument fails with
  `AGENT_TOOL_ARGUMENTS_LIMIT` before schema validation or provider invocation.
  The selected backend may already have allocated the decoded value.
  **Completed (2026-11-23):** AgentRuntime now applies the capped JSON encoder
  before schema validation and repeat-signature construction. Tests cover the
  exact encoded limit, one byte over, and rejection before schema validation or
  provider invocation.

- [x] **IWS-087 | P0 | Require completion after the final tool action.** Depends: IWS-082.
  Owner: [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  A successful `task_complete` previously remained latched if
  another tool runs afterward, allowing a tool-using Grok turn to report success
  without completion after that later action.
  Done: success requires a valid `task_complete` result after the most recent tool
  action; completion before a later action is insufficient, while completion
  afterward remains accepted.
  **Completed (2026-11-23):** Every authorized tool invocation now clears the
  previous completion result before execution; only a later valid `task_complete`
  can restore it. A scripted Grok regression reproduces the former false success
  when `task_complete` precedes `memory_read`. The existing four-family
  regression still verifies completion after tool work.

### B. Make execution, state and operational limits reliable

- [x] **IWS-012 | P0 | Enforce configured top-level concurrency.** Depends: IWS-001.
  Owners: [resource settings](../IWS_IPP/IWS_IPP_system_settings/src/lib.rs),
  [System application](../IWS_System/IWS_System_core/src/application.rs).
  Routing capacity does not bound direct UI/model invocations. Add bounded
  admission at the appropriate System/Executor boundary using
  `max_concurrent_tasks`; reject saturation explicitly, without a hidden queue.
  **Completed (2026-11-28):** Composition now passes the configured
  `limits.max_concurrent_tasks` into a shared `SystemApplication` semaphore.
  Chat turns, automation runs, and capability execution use nonblocking
  admission; saturation returns `UI_CAPACITY_EXCEEDED` (HTTP 429) before chat
  history or turn activity is created. RAII permits release on success, fault,
  and cancellation. Readiness, history reads, and turn controls remain outside
  the limit. Direct `SystemApplication::new` construction defaults to four;
  production composition replaces that with the validated setting.
  Done: N+1 concurrent slow calls never exceed N active admitted calls; permits
  release on success, fault and cancellation. Keep control/health work responsive.

- [ ] **IWS-013 | P0 | Serialize or reject overlapping session turns.** Depends: IWS-012.
  Owners: [System send entry points](../IWS_System/IWS_System_core/src/application.rs),
  [turn activity](../IWS_System/IWS_System_core/src/turn_activity.rs).
  Guarded v2 chat already rejects a second active turn in the same session.
  Reconcile this behavior with legacy and internal send paths.
  GATED: record whether overlapping sends should return Conflict or queue within
  a finite bound. Do not hold one global lock across model calls.
  Done: two same-session requests cannot build from the same stale history or
  interleave state unexpectedly; independent sessions progress. Faults release
  the session guard and the agreed behavior is documented/tested.

- [ ] **IWS-014 | P0 | Release volatile tool scopes through application lifecycle.**
  Depends: IWS-013.
  Owners: [advanced state](../IWS_Aresenal/IWS_Agent_Advanced_Tools/src/lib.rs),
  [tool provider interface](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs),
  [composition](../IWS_System/IWS_System_core/src/facilitation.rs).
  GATED: choose explicit session close or approved idle-retention semantics.
  Wire existing release functionality through composition; never silently evict
  active work or clear memory after every turn.
  Done: create/use/release more than 128 scopes without exhausting the service;
  retained sessions and other families remain isolated. Test lifecycle and bounds.

- [x] **IWS-015 | P0 | Bound the full Executor operation.** Depends: IWS-001.
  Owner: [Executor](../IWS_IPP/IWS_IPP_runtime/src/executor.rs).
  The current latency timeout surrounds Object processing, not policy/audit/
  dispatch waits. Define a shared invocation deadline and a separately bounded
  failure-finalization path; preserve mandatory pre-dispatch audit.
  Done: stalled policy, storage and dispatcher fixtures terminate explicitly;
  nothing dispatches after failed guards. Cancellation of an await must not be
  described as undoing an already accepted storage write or side effect.
  **Completed (2026-11-28):** Policy, Object, pre-dispatch audit, dispatch, and
  completion audit now share one monotonic invocation deadline. Failure evidence
  uses a separate one-second bound and reports
  `FailureFinalizationTimeout` if it cannot be persisted. Regressions cover
  cumulative stage time, stalled policy/audit/dispatch, denied policy, and
  bounded failure finalization; failed guards and pre-dispatch audit never
  dispatch.

- [x] **IWS-144 | P0 | Reject blank final Agent responses.** Depends: IWS-001.
  Owners: [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs) and
  [Agent runtime](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Both standalone and multi-round paths can mark a blank final response
  completed. Reject empty or whitespace-only content only when the runtime
  actually accepts completion; stop-gated intermediate responses may continue.
  Done: blank final responses fail with an explicit Agent fault and failed
  workflow state; nonblank answers, empty-content tool-call rounds, and blank
  intermediate responses that continue remain compatible.
  **Completed (2026-11-26):** The standalone Object and multi-round runtime now
  reject empty/whitespace-only final messages as `AGENT_RESPONSE_EMPTY`. Blank
  tool-call rounds and blank responses that a stop hook continues remain valid.
  Regressions cover both failure states and continuation behavior.

- [x] **IWS-154 | P1 | Defer structured-output validation until completion.**
  Depends: IWS-001.
  Owners: [Agent runtime](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs),
  [control-loop tests](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs).
  Strict response schemas apply to final answers; intermediate no-tool responses
  must be allowed through readiness and stop-hook continuation gates.
  Done: schema-invalid intermediate content may continue to a valid final answer,
  while schema-invalid final content still fails.
  **Completed (2026-11-27):** Structured-output validation now occurs only after
  `StopDecision::Complete`. A scripted regression covers an invalid intermediate
  response followed by a schema-conforming final response; existing final-schema
  rejection coverage remains.

- [x] **IWS-155 | P1 | Defer provider schema rejection to Agent completion.**
  Depends: IWS-154. Owners:
  [provider adapter and tests](../IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs).
  `ProviderBackend::complete_turn` still treats each no-tool response as final
  and validates its schema before the Agent stop hook can continue.
  Done: multi-round adapters return intermediate no-tool content to the Agent;
  final Agent and one-shot outputs still enforce their declared schema.
  **Completed (2026-11-27):** `complete_turn` no longer validates each
  no-tool response before the Agent stop gate; one-shot `complete` still
  validates its final schema-constrained response. Mock-provider regressions
  cover every provider profile and one-shot schema mismatch.

- [x] **IWS-156 | P1 | Report known tool-result rejection to the turn observer.** Depends: IWS-001.
  Owners: [Agent tool routing](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs)
  and [control-loop tests](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs).
  After a tool returns, result-size or schema rejection currently exits before
  `TurnObserver::finished`, leaving a known failure marked interrupted at turn
  teardown. Done: report one failed, bounded summary for each known rejection;
  preserve in-flight cancellation as an unknown/interrupted outcome. This is
  volatile turn activity, not the durable audit required by IWS-017.
  **Completed (2026-11-27):** Result encoding-limit and schema failures now
  notify the observer exactly once with `failed=true` and a bounded error-code
  summary. In-flight cancellation remains an unknown/interrupted outcome.

- [x] **IWS-157 | P1 | Admit standalone model requests through TurnControl.** Depends: IWS-001.
  Owners: [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs) and
  [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Standalone completion entered `ModelBackend::complete` without the gated
  model-request transition used by the multi-round loop. This left an in-flight
  request in `Admitted` and skipped the pre-request cancellation check.
  Done: standalone calls transition atomically to `Interpreting` before backend
  invocation and use the existing cancellation admission check. In-flight
  cancellation and terminal outcomes retain their existing semantics.
  **Completed (2026-11-27):** Standalone completion now calls
  `TurnControl::admit_model_request` immediately before invoking the backend.
  The slow-backend regression confirms `Interpreting` while the call is pending;
  the shared-control regression confirms a rejected concurrent invocation leaves
  that state unchanged.

- [x] **IWS-158 | P1 | Reject whitespace-only Agent identifiers.** Depends:
  IWS-098. Owners: [AgentRuntime validators](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs)
  and [AgentObject entry point](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  Direct Agent request/scope validation rejects empty strings but accepts
  whitespace-only IDs, unlike the manifest and IPP invocation-context checks.
  Keep the existing fault codes and byte limits.
  Done: whitespace-only request, invocation, and correlation/scope IDs fail
  before backend invocation in both public Agent entry paths; nonblank IDs and
  exact-limit behavior remain unchanged.
  **Completed (2026-11-27):** `validate_request_id` and `validate_scope` now
  reject whitespace-only values with their existing required-ID fault codes.
  Four regressions cover direct AgentRuntime request/scope IDs and standalone
  AgentObject invocation/correlation IDs before backend execution. Existing
  empty, nonblank, and byte-limit behavior remains covered.

- [x] **IWS-159 | P1 | Reject whitespace-only model tool-call IDs.** Depends:
  IWS-096, IWS-158. Owner:
  [Agent tool-call validation](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs)
  and its control-loop tests.
  Existing tool-call ID validation rejects the empty string but accepts
  whitespace-only model-proposed correlation IDs. Reject them before tool
  dispatch while preserving the existing fault code, byte limit, and duplicate
  handling.
  Done: a whitespace-only ID fails before provider invocation or another model
  round; nonblank IDs and existing boundary behavior remain compatible.
  **Completed (2026-11-27):** `validate_tool_call_batch` now uses
  `trim().is_empty()` and retains `AGENT_TOOL_CALL_ID`. A deterministic
  regression confirms the turn fails before tool-provider invocation or model
  continuation; exact-limit, empty, and duplicate-ID coverage remains intact.

- [x] **IWS-016 | P1 | Enforce construction evidence and reference resolution.**
  Depends: IWS-002, IWS-004.
  Owners: [composition](../IWS_System/IWS_System_core/src/composition.rs),
  [manifest](../IWS_Kernel/Agentic_package/src/manifest.rs).
  Split into child tasks IWS-051 through IWS-053; keep this parent open until all
  children are complete. Resolve existing prompt/completion/evaluation reference
  conventions; persist actual supplement digests; gate mandatory unsupported or
  conflicting obligations. Unknown schemes must fail, not become placeholders.
  Done: a selected mandatory unresolved requirement prevents activation, with a
  useful report. Update affected examples explicitly; do not remove a selected
  supplement or relabel missing guarantees as optional merely to pass startup.
  **Completed (2026-11-20):** IWS-051 through IWS-053 are complete. System now
  distinguishes obligation dispositions, resolves supported Agentic resources,
  records actual supplement digests, and fails closed before activation for
  missing/invalid references, digest mismatches, and mandatory unresolved
  obligations.

- [x] **IWS-051 | P1 | Apply obligation disposition at System activation.**
  Depends: IWS-002. Owner: [System composition](../IWS_System/IWS_System_core/src/composition.rs).
  Child of IWS-016. Use the shared construction disposition rather than rejecting
  every non-satisfied obligation. Mandatory conditional obligations remain
  inactive; mandatory unsupported/conflicting obligations are rejected distinctly.
  Done: optional unresolved obligations do not block activation; mandatory
  conditional obligations block; mandatory unsupported/conflicting obligations
  return a rejection. Focused tests use local obligation fixtures only.
  **Completed (2026-11-19):** System composition now delegates activation
  eligibility to `disposition_for`: optional unresolved obligations are ignored,
  mandatory conditional ones return `ConditionalConstruction`, and mandatory
  unsupported/conflicting ones return `RejectedConstruction`. The gate runs
  before storage, profile construction, and listener binding.

- [x] **IWS-052 | P1 | Persist selected supplement content digests.**
  Depends: IWS-002. Owners: [composition](../IWS_System/IWS_System_core/src/composition.rs),
  [runtime artifacts](../IWS_System/IWS_System_core/src/runtime_artifacts.rs).
  Child of IWS-016. Record the actual digest of every selected supplement even
  when the selector omits an expected digest; keep pin mismatches fail-closed.
  Done: construction evidence contains supplement identity/version/path and
  actual digest, verified with temporary files and without exposing secrets.
  **Completed (2026-11-20):** `verify_supplements` now records verified identity,
  version, declared path, and actual SHA-256 in the active IPP runtime evidence
  snapshot. Tests cover omitted and matching pins, mismatch rejection, and the
  serialized construction-evidence fields.

- [x] **IWS-053 | P1 | Resolve Agentic manifest resource references.**
  Depends: IWS-004. Owners: [manifest](../IWS_Kernel/Agentic_package/src/manifest.rs),
  [composition](../IWS_System/IWS_System_core/src/composition.rs).
  Child of IWS-016. Resolve the existing prompt-template, completion-schema,
  and evaluation-policy reference conventions against deployment resources;
  unsupported or missing references fail before activation rather than becoming
  placeholders.
  Done: current generated profiles bind to concrete resources, unknown schemes
  and missing resources fail explicitly, and valid tool-schema bindings remain
  compatible.
  **Completed (2026-11-19):** System activation resolves supported
  `deployment://prompts/`, `deployment://schemas/`, and
  `deployment://evaluation/` references against bounded local resources beside
  each Agent manifest. Current profiles resolve; unknown schemes, missing or
  invalid resources, external schema references, and unimplemented
  non-regression gates fail explicitly. Existing tool-schema bindings remain
  unchanged and pass generated-profile construction tests.

- [x] **IWS-017 | P1 | Audit tool authorization and outcome.** Depends: IWS-008, IWS-015.
  Owners: [executor guardrail](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs),
  [audit ports](../IWS_IPP/IWS_IPP_runtime/src/ports.rs),
  [SQLite audit](../IWS_System/IWS_System_utility/src/audit.rs).
  Browser activity is volatile, not durable audit evidence. Add bounded audit
  events for allowed/denied calls and known/unknown outcomes,
  linked to invocation/session/tool identities; do not log raw prompts or secrets.
  Done: a scripted turn traces authorization through final disposition and audit
  failure does not silently authorize a side effect. Test failure ordering.
  **Completed (2026-11-28):** AgentRuntime now writes validated 16 KiB-bounded
  authorization, rejection, start, known-outcome, and unknown-outcome events
  through the System's shared `AuditStore` into the existing SQLite hash chain.
  Authorization and start events are durable before tool dispatch; an audit
  failure prevents invocation. Cancellation/timeout finalizes an in-flight call
  as unknown within a separate one-second bound. Events link node/channel,
  invocation/session, tool-call and tool IDs, and contain no prompt, arguments,
  result, or secret fields. Added scripted allowed/denied, fail-closed, unknown
  outcome, chain-integrity, and event-bound regressions.

- [x] **IWS-018 | P1 | Carry provider usage and identity into invocation evidence.**
  Depends: IWS-017.
  Owners: [provider adapters](../IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs),
  [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  Preserve provider/model/API identity, per-turn request ID and usage provenance
  (reported versus conservative fallback). Record unknown revision honestly.
  Done: multiple tool rounds reconcile totals to the final invocation; missing
  usage/overruns remain explicit and private reasoning is not persisted.
  Test `iws-llm`, `iws-agent-core` and the affected audit integration.
  **Completed (2026-11-28):** Backends expose provider/API contract identities
  where known; model revision/API version remain null when unpinned. Each model
  round appends bounded, content-free evidence to the shared SQLite hash chain
  with its request ID, reported usage or conservative fallback, and cumulative
  invocation usage. Provider faults and budget rejections are explicit; audit
  failure prevents model-proposed tool dispatch. Anthropic cache usage rejects
  malformed or overflowing counts. Tests cover multi-round reconciliation,
  fallback accounting, overrun rejection, private-payload exclusion, and
  persistent audit-chain behavior.

- [x] **IWS-019 | P0 | Preserve terminal outcomes across the API boundary.**
  Depends: IWS-008, IWS-010.
  Owners: [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs),
  [application error mapping](../IWS_System/IWS_System_core/src/application.rs),
  [UI connection](../IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs).
  Internal escalation currently becomes ordinary assistant text; most Object
  failures collapse to Unavailable. Define a versioned result/error envelope for
  completed, escalated, cancelled, budget-exhausted and failed outcomes.
  **Completed (2026-11-24):** Selected this Agent-boundary P0 for the explicit
  IWS_Agent scope; the earlier global P0, IWS-012, is outside this run's
  component boundary. AgentObject now emits versioned completed/escalated
  outcomes; System maps cancellation, budget exhaustion and failures into a
  versioned v2 result/error envelope. Safe outcome codes persist alongside
  assistant history and appear in the UI. The v1 message routes retain their
  legacy response shape. Refusal and truncation remain failed, never completed.
  Cancellation can be represented but is not user-triggerable until the
  active-turn control work. Updated the output contract/profile resources to v2;
  no IPP specification or supplement changed.
  Done: mocked end-to-end cases retain safe reason codes and status in UI/history;
  refusal/truncation is never reported as completed. Keep old clients compatible
  or document/version the intentional boundary change.

- [x] **IWS-130 | P1 | Reject invalid turn-envelope construction.** Depends: IWS-019.
  Owners: [envelope API](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs),
  [System callers](../IWS_System/IWS_System_core/src/application.rs).
  `TurnEnvelope::new` can return an envelope that fails its own validity check
  when given an invalid outcome or message. Make construction explicitly fail
  while preserving the serialized shape for valid outcomes.
  Done: every constructed envelope is valid; invalid outcomes and malformed
  messages are rejected, and callers map construction failure explicitly.
  **Completed (2026-11-25):** `TurnEnvelope::new` returns a
  `Result<TurnEnvelope, TurnEnvelopeError>` and validates the completed envelope
  before returning. System maps invalid internal construction to an unavailable
  result and validates before persisting assistant history; the UI test caller
  handles the fallible API. Tests cover invalid/unsafe reason codes, empty error
  text, non-assistant messages, valid completed/escalated/failed outcomes, and
  clearing the nested message outcome. The serialized envelope shape is unchanged.

- [ ] **IWS-020 | P1 | Preserve turn/channel/profile identity in history.**
  Depends: IWS-013, IWS-019.
  Owners: [history contract](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs),
  [SQLite schema](../IWS_System/IWS_System_utility/src/audit.rs),
  [System application](../IWS_System/IWS_System_core/src/application.rs).
  GATED: decide whether switching channel/profile shares visible chat context or
  starts a separate context. Separate visible transcript from private tool state.
  Done: additive migration preserves old messages; new turns record identity and
  final status, failed turns are distinguishable, and tests enforce the chosen
  sharing policy. Test migration/reopen using copied temporary databases only.

- [ ] **IWS-021 | P1 | Add safe retry identity before any automatic replay.**
  Depends: IWS-017, IWS-020.
  Owners: [application](../IWS_System/IWS_System_core/src/application.rs),
  [MCP adapter](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs),
  [LLM transport](../IWS_IPP/IWS_IPP_LLM_backend/src/lib.rs).
  GATED: approve operation/attempt IDs, deduplication retention and retryable
  classes. Start with duplicate UI sends, not a universal retry subsystem.
  Done: repeated operation IDs do not duplicate admitted work; timeout after a
  non-idempotent tool is an unknown outcome, not permission to retry. No
  exactly-once remote execution claim. Add crash/duplicate fixtures as applicable.

- [ ] **IWS-022 | P0 | Separate validation, runtime construction and serving.**
  Depends: IWS-011.
  Owners: [composition](../IWS_System/IWS_System_core/src/composition.rs),
  [CLI](../IWS_System/IWS_System_core/src/main.rs).
  Factor a read-only configuration/reference validation path out of `prepare`.
  `validate` must not create a DB, bind a listener, issue tokens or write snapshots;
  `doctor` must label any explicitly requested environmental probe.
  Done: validation succeeds with the serving port occupied and leaves a fixture
  directory unchanged. CLI chat no longer requires a browser listener. Test both
  validation rejection and normal offline construction.

- [ ] **IWS-023 | P1 | Make readiness and shutdown cover all constructed profiles.**
  Depends: IWS-012, IWS-015, IWS-022.
  Owners: [RunningSystem](../IWS_System/IWS_System_core/src/composition.rs),
  [readiness](../IWS_System/IWS_System_core/src/application.rs),
  [CLI shutdown](../IWS_System/IWS_System_core/src/main.rs).
  Split into health and shutdown child tasks. Readiness currently returns true;
  RunningSystem exposes only the primary node for drain although sibling nodes
  are constructed. Retain explicit ownership of every active runtime.
  Done: storage/supervisor failure affects readiness, shutdown stops admission,
  drains all profiles within a bound and reports unfinished/unknown work.

### C. Complete the human-controlled agent workflow

- [x] **IWS-057 | P0 | Reject overlapping Agent turns sharing one `TurnControl`.** Depends: IWS-001.
  Owners: [AgentRuntime](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs),
  [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  `TurnControl` is cloneable, but concurrent `run`/`process_with_control` calls
  can overwrite workflow state or consume/clear shared steering. Add atomic
  per-control admission covering validation through terminal cleanup, and reject
  overlap with `AGENT_TURN_ALREADY_ACTIVE` without changing the active invocation.
  Keep sequential reuse and direct entry points consistent.
  Done: a deferred first invocation plus a competing malformed request is
  explicitly rejected; the first completes with correct state. Direct
  `AgentRuntime` calls also reject overlap, and admission releases on all exits.
  **Completed (2026-11-22):** `TurnControl` now reserves one active invocation
  atomically and releases it with RAII. `AgentObject::process_with_control` holds
  admission across validation, execution, and cleanup; public `AgentRuntime::run`
  also admits exclusively, while the AgentObject path uses an already-admitted
  entry point. A slow-backend regression verifies a concurrent malformed request
  receives `AGENT_TURN_ALREADY_ACTIVE` without overwriting the first invocation.
  A direct runtime regression verifies rejection before backend execution.

- [x] **IWS-058 | P0 | Reject mismatched standalone model responses.**
  Depends: IWS-001. Owner: [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  The multi-turn runtime verifies each response request ID, but the standalone
  Object path does not. Reject a response whose ID differs from the invocation
  before accounting for or returning its content.
  Done: a deterministic mismatched-ID backend yields
  `AGENT_RESPONSE_IDENTITY`, marks the turn failed, and valid responses remain
  unchanged.
  **Completed (2026-11-22):** The standalone path now checks the response ID
  against the invocation before usage accounting or returning content. The
  deterministic mismatch fixture returns `AGENT_RESPONSE_IDENTITY` and leaves
  the turn failed; valid response behavior remains unchanged.

- [x] **IWS-059 | P0 | Scope cancellation signals to one Agent turn.**
  Depends: IWS-057. Owner: [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  A consumed cancellation remains set on a sequentially reused control, and a
  late cancellation after a terminal turn can poison the next invocation.
  Preserve pre-cancel and active-cancel behavior while consuming the signal at
  terminal cleanup.
  Done: a pre-cancelled first run is cancelled, the same control can complete a
  later run, and a cancellation sent after completion does not affect a still
  later run. Active-turn cancellation and overlapping-call rejection remain
  unchanged.
  **Completed (2026-11-22):** Cancellation, admission, and terminal transitions
  now share a short synchronous gate. The RAII admission guard consumes the
  cancellation signal on every exit; cancellation requests after a terminal
  state are ignored. Fresh-control pre-cancellation and active cancellation
  remain supported, and the same control can be reused sequentially.

- [x] **IWS-060 | P1 | Require active-turn admission for steering.**
  Depends: IWS-055, IWS-057. Owner:
  [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `steer` currently accepts messages on a fresh nonterminal control, before a turn
  has been admitted. Reject steering outside an admitted active turn using the
  existing explicit fault code; retain in-turn bounded user-content delivery.
  Done: pre-admission and terminal steering fail with
  `AGENT_STEERING_NOT_ACTIVE`; a deterministic active-turn fixture accepts
  steering, sends it as untrusted user content on the next model round, and proves
  no text leaks into a later turn.
  **Completed (2026-11-22):** `TurnControl::steer` now checks active admission and
  terminal state under the lifecycle transition gate before queueing. Fresh or
  settled controls return `AGENT_STEERING_NOT_ACTIVE`; active steering remains
  bounded and is validated as untrusted user content before the next model round.
  Regressions distinguish active admission from an initialized control.

- [ ] **IWS-024 | P1 | Expose a bounded active-turn control registry.**
  Depends: IWS-012, IWS-013, IWS-019, IWS-057.
  Owners: [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs),
  [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs),
  [turn activity registry](../IWS_System/IWS_System_core/src/turn_activity.rs).
  Browser chat has a bounded registry with per-turn cancellation and terminal
  approval cleanup. Pending: integrated capacity and terminal-race coverage.
  The local final-gate steering race is covered by IWS-164; this task retains its
  System/API prerequisites and integration scope.
  Do not share one control between active turns.
  Done: cancel/steer addresses only the selected turn; malformed/foreign/finished
  IDs fail explicitly; pending model calls can settle locally without claiming
  remote termination. Test capacity and terminal races.

- [ ] **IWS-025 | P1 | Verify authenticated cancellation and Stop end to end.**
  Depends: IWS-009, IWS-010, IWS-024.
  Owners: [HTTP adapter](../IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs),
  [API client](../IWS_UI/IWS_UI_system_front/src/api.ts),
  [App](../IWS_UI/IWS_UI_system_front/src/App.tsx).
  The versioned cancel endpoint and Stop controls already exist. Verify their
  combined behavior, including cancellation while awaiting tool approval.
  Done: browser cancellation reaches the backend, duplicate Stop is well-defined,
  unrelated sessions continue and terminal state survives refresh. Aborting fetch
  alone is not backend cancellation. Verify API and deferred-response UI tests.

- [ ] **IWS-026 | P1 | Specify resumable human input and approval.**
  Depends: IWS-019, IWS-020, IWS-024.
  Owners: [workflow types](../IWS_Kernel/Agentic_package/src/workflow.rs),
  [advanced tools](../IWS_Aresenal/IWS_Agent_Advanced_Tools/src/lib.rs).
  GATED design task: obtain decisions on pending-work lifetime, reviewer identity,
  restart persistence, budget accounting and whether resume continues or creates
  a linked turn. Preserve the exact outstanding tool call and question.
  Done: accepted contract and test cases are logged for expiry, denial, duplicate
  answers, cancellation and wrong-session approval. No implementation in this item.

- [ ] **IWS-027 | P1 | Implement one resumable question/plan-approval slice.**
  Depends: IWS-008, IWS-017, IWS-021, IWS-026.
  Owners: [agent loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs),
  [advanced tools](../IWS_Aresenal/IWS_Agent_Advanced_Tools/src/lib.rs),
  [System application](../IWS_System/IWS_System_core/src/application.rs).
  GATED by IWS-026. First implement backend pending/resume behavior, then split a
  UI child task for question/approval cards. Do not replay earlier mutations.
  Done: a real authorized answer reaches the original tool continuation; models
  cannot approve themselves; expired/foreign/duplicate replies are rejected or
  safely deduplicated, and cancellation retains an honest terminal outcome.

- [ ] **IWS-028 | P1 | Define bounded long-conversation context selection.**
  Depends: IWS-018, IWS-020.
  Owners: [history selection](../IWS_System/IWS_System_core/src/application.rs),
  [token accounting](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs).
  Current context takes 20 messages regardless of their byte/token cost.
  GATED: agree on a deterministic truncation policy and user-visible omissions;
  do not silently introduce model-generated summaries or promote old text to trust.
  Done: long/Unicode/tool-heavy fixtures remain within the selected input budget,
  retain required conversation structure and report omitted context. Preserve the
  recent standalone and loop total-token protections.

### D. Close IPP/LLM conformance gaps without overstating support

- [ ] **IWS-029 | P1 | Make supported flow semantics explicit.** Depends: IWS-002.
  Owners: [routing](../IWS_IPP/IWS_IPP_runtime/src/routing.rs),
  [flow declarations](../IWS_IPP/IWS_IPP_core/src/flow.rs).
  Add focused fixtures comparing all four modes with core Definition 18. Current
  blocking/request-scoped delivery shares a branch and deployment rejects channel
  cycles. Document those runtime restrictions separately from core validation.
  Done: a slow source distinguishes required wait scope, and opposite valid port
  edges are not mislabeled invalid IPP. Unsupported deployment behavior is rejected
  clearly; do not simply remove cycle checks without a liveness design.

- [ ] **IWS-030 | P1 | Model typed, request-owned settlement.**
  Depends: IWS-015, IWS-029.
  Owners: [routing](../IWS_IPP/IWS_IPP_runtime/src/routing.rs),
  [records](../IWS_IPP/IWS_IPP_runtime/src/records.rs).
  Replace pending string-only membership with a typed identity/state boundary for
  request-scoped work; keep the implementation in-process initially.
  Done: each attempt settles at most once; wrong/duplicate/late results cannot
  resume it again; failed/cancelled/timed-out/completed outcomes are distinct and
  unrelated work progresses. Add bounded-capacity and identity-collision fixtures.

- [ ] **IWS-031 | P1 | Propagate monotonic deadlines and test expiry races.**
  Depends: IWS-030.
  Owners: [routing](../IWS_IPP/IWS_IPP_runtime/src/routing.rs),
  [clock interface](../IWS_Kernel/Utility_package/src/clock.rs).
  Carry the strictest invocation/edge deadline rather than restarting a duration
  at each wait; document callback-specific lifetime separately. Reuse a suitable
  clock abstraction or Tokio test time, without conflating wall and monotonic time.
  Done: before/at/after-expiry cases enforce timeout at expiry, late results are
  audited, and waiting does not retain another channel's worker/lock.

- [ ] **IWS-032 | P1 | Record partial dispatch and audit failure honestly.**
  Depends: IWS-017, IWS-030.
  Owners: [Executor](../IWS_IPP/IWS_IPP_runtime/src/executor.rs),
  [router](../IWS_IPP/IWS_IPP_runtime/src/routing.rs),
  [audit store](../IWS_System/IWS_System_utility/src/audit.rs).
  Test one destination accepted followed by another failing, and audit failure
  after dispatch. Preserve known receipts and expose reconciliation needs.
  Done: a failure cannot imply that no side effect occurred or trigger blind replay;
  pre-dispatch audit failure still withholds dispatch. Document the durability
  boundary: a hash chain alone is not a protected external integrity anchor.

- [ ] **IWS-033 | P1 | Enforce or explicitly reject declared policy features.**
  Depends: IWS-012, IWS-016.
  Owners: [LocalPolicy](../IWS_System/IWS_System_core/src/facilitation.rs),
  [IPP policy declarations](../IWS_IPP/IWS_IPP_core/src/definition.rs).
  LocalPolicy currently checks node/channel identity only. Build a supported-policy
  table and reject required unsupported clearance/signature/rate/retry features.
  Done: declarations cannot appear enforced when their fields are ignored.
  Implement one approved policy at a time with allow/deny/boundary fixtures; do not
  claim general authorization, hostile-filesystem isolation or an OS sandbox.

- [x] **IWS-034 | P1 | Strengthen provider fault and capability fixtures.**
  Depends: IWS-001.
  Owners: [provider codecs](../IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs),
  [transport](../IWS_IPP/IWS_IPP_LLM_backend/src/lib.rs).
  Inventory current tests first. Add only missing cases for malformed/empty/
  refused/truncated responses, duplicate tool IDs, native continuations, bounded
  responses, rate limits and timeout. Use local mocked HTTP, not live endpoints.
  Done: capability flags are backed by named fixtures or scoped deployment
  assumptions; unsupported structured output/tool behavior fails explicitly.
  **Completed (2026-11-22):** Added local fixtures for all five provider profiles
  covering buffered native tool calls, configured structured output, continuation
  replay, malformed/empty/refused/truncated results, duplicate tool IDs, response
  bounds, rate limits, and timeout. The default turn path rejects tool-bearing
  requests it cannot serialize; unsupported structured output is rejected. Agent
  sends tool declarations only to capable backends and rejects tool calls returned
  by an incapable backend. Empty successful responses fail, truncated schema
  output retains `FinishReason::Length`, and HTTP 429 maps to `RateLimited`
  (`LLM_RATE_LIMITED` at the Agent boundary) without automatic retry.

### E. Integrate existing SI and Arsenal capability carefully

- [ ] **IWS-035 | P1 | Design the existing SQL SI read adapter.**
  Depends: IWS-002, IWS-004.
  Owners: [SI runbook](../IWS_SI/README.md),
  [file-map library](../IWS_SI/SI_core/system-core/src/lib.rs),
  [Agent SI tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs).
  GATED design task: request the SI-required double confirmation before tool
  construction. Select direct library versus registered-tool process adaptation,
  approved database keys, read-only operations and bounded result/provenance fields.
  Done: an approved adapter contract reuses the current file map and immutable SI
  identities; no new corpus store, migration or writer permission is invented.

- [ ] **IWS-036 | P1 | Add one read-only SQL SI search/read slice.**
  Depends: IWS-005, IWS-006, IWS-008, IWS-035.
  Owners: [Agent tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs),
  [System composition](../IWS_System/IWS_System_core/src/facilitation.rs).
  GATED by IWS-035. Begin with one approved operation and temporary SQL fixtures,
  then add the paired read/search operation as a child task.
  Done: the selected agent retrieves evidence with database key, SI_ID and section
  provenance; moved mapped paths work; unknown keys/oversize results fail.
  Corpora remain unchanged and tool output remains untrusted prompt content.

- [x] **IWS-037 | P1 | Inventory Arsenal packages and methodology contracts.**
  Depends: IWS-002.
  Owners: [Arsenal tree](../IWS_Aresenal/),
  [current Arsenal framework](../IWS_Kernel/Arsenal_framework/Arsenal_V0.0.3_framework.md).
  Documentation-only first: distinguish tool code/binaries, methodology/data,
  formal arsenal instructions, setup, license and actual runtime availability.
  Start with the active advanced-tools crate and one user-selected packaged
  arsenal; do not crawl vendor source or install everything.
  Done: missing metadata is explicit and each candidate has version, input/output
  contract, authority, resource limits and reproducible-check requirements.
  **Completed (2026-11-25):** Added
  [`IWS_Aresenal/README.md`](../IWS_Aresenal/README.md) covering the active
  advanced-tools crate and RapidOCR, using the existing IWS-069 RapidOCR-only
  scope as the package selection. It distinguishes the PDF CLI from the
  image-inbox Agent capability; records their contracts, authority, limits,
  versions, reproducible checks, and unverified license/model/runtime evidence.
  No vendor source, generated OCR job data, dependency installation, or model
  inference was used. IWS-069, IWS-070, and IWS-071 remain open for their
  separate package-contract, readiness/inference, and IPP-binding work.

- [ ] **IWS-038 | P2 | Integrate one explicitly approved Arsenal tool.**
  Depends: IWS-008, IWS-017, IWS-037.
  Owners: [ToolProvider](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs),
  [composition](../IWS_System/IWS_System_core/src/facilitation.rs).
  GATED: user selects one tool, methodology and permission scope. Do not enable
  arbitrary executable discovery or treat methodology text as authorization.
  Done: an opt-in, schema-pinned adapter works against a mock/local fixture,
  enforces time/size bounds and reports missing dependencies. Existing default
  catalogs and permissions remain unchanged; update only the selected package docs.

- [ ] **IWS-039 | P1 | Wire MCP as an opt-in deployment dependency.**
  Depends: IWS-004, IWS-007, IWS-017, IWS-023.
  Owners: [MCP provider](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs),
  [settings](../IWS_IPP/IWS_IPP_system_settings/src/lib.rs),
  [composition](../IWS_System/IWS_System_core/src/facilitation.rs).
  GATED: approve server executable/environment, tool allowlist and lifecycle.
  Done: an isolated fake stdio server is constructed, schema drift blocks binding,
  duplicate public IDs fail, and shutdown closes it. Document SDK-decoded result
  limits versus transport-frame/process-tree guarantees; do not claim the latter
  without evidence or silently inherit the host credential environment.
  Current boundary: text results are byte-checked before parsing; structured
  results are size-checked only after RMCP decoding. Agent core applies its own
  65,536-byte result limit, so retain both bounds in the integration contract.
  A `call_timeout_ms` expiry drops the local RMCP await. Locked RMCP 3.6.0 sends
  a best-effort `notifications/cancelled` for an abandoned request, but the
  provider does not await remote settlement; completion and side effects remain
  unknown, and later calls are permitted on the same service. Do not infer
  timeout safety or replay permission from local expiry or cancellation alone.

### F. Larger roadmap: design/approval before implementation

- [ ] **IWS-040 | P2 | Establish a minimal Spear contract.** Depends: IWS-002.
  Owners: [Spear documentation](<../IWS_Spear/20261016 Spear/project_documentation/README.md>),
  [empty framework](../IWS_Kernel/Spear_framework/Spear_framework_v0.0.1.md).
  GATED: obtain an explicit framework decision and choose one permitted source.
  Specify source/version/license, acquisition authority, provenance, units,
  revision/freshness and failure semantics without editing the kernel by default.
  Done: an approved small contract and offline fixture are identified; catalog
  descriptions are not presented as working connectors.

- [ ] **IWS-041 | P2 | Implement one offline Spear import before live collection.**
  Depends: IWS-017, IWS-040.
  GATED by IWS-040. Use a permitted local CSV/JSON fixture from the chosen catalog
  route; preserve raw hash, source, retrieval/release times, units and revisions.
  Done: import is bounded, malformed rows fail explicitly, repeated import has a
  defined deduplication result, and retrieval returns provenance. No scheduler,
  paid API, scraping service or automatic live recording in this task.

- [x] **IWS-042 | P1 | Create a small versioned offline agent evaluation set.**
  Depends: IWS-018, IWS-034.
  Owners: [family loop tests](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs),
  [evaluation policy](../IWS_Kernel/Agentic_package/src/manifest.rs).
  Define representative read/edit-denial, tool-error, contradictory-evidence,
  incomplete-task and completion cases. Reuse scripted providers and temporary
  workspaces; distinguish protocol correctness from stochastic answer quality.
  Done: each case has an explicit expected outcome and reports steps/tool calls/
  token bounds. Live quality/cost benchmarks remain separately opt-in.
  **Completed (2026-11-28):** Added the versioned test-only
  [offline evaluation set](../IWS_Agent/IWS_IPP_Agent_core/src/offline_agent_evaluation_v1.json)
  and scripted runner. Five Copilot/Grok cases use temporary workspaces and
  check terminal outcomes, tool-result visibility, unchanged fixture files,
  proposed/dispatched calls, and step/token ceilings. This is protocol evidence,
  not answer-quality evidence or an activation gate.

- [ ] **IWS-043 | P1 | Connect the declared evaluation gate to activation.**
  Depends: IWS-016, IWS-042.
  Owners: [construction](../IWS_System/IWS_System_core/src/composition.rs),
  [evaluation manifest](../IWS_Kernel/Agentic_package/src/manifest.rs).
  Resolve `policy_ref` and enforce a selected `non_regression_gate` against
  versioned evidence; do not assume that a flag or prompt proves quality.
  Done: missing/stale/failed required evidence blocks a candidate, an explicitly
  ungated profile is labeled honestly, and failures leave the old runtime intact.

- [ ] **IWS-044 | P2 | Design scoped recall, then implement only Object replacement.**
  Depends: IWS-023, IWS-030, IWS-031, IWS-043.
  Owners: [runtime bindings](../IWS_IPP/IWS_IPP_runtime/src/routing.rs),
  [core recall matrix](../IWS_Kernel/IPP_specification/IPP_v0.3.0_Specification.md).
  GATED: approve authorization, binding versions, drain/migration and rollback.
  First log the design and split implementation into child tasks.
  Initial done criterion: replacing one compatible Object retains its Executor
  and unrelated channels; incompatible candidates leave existing bindings intact.
  Executor-only replacement, external re-resolution, hot-add/remove and coordinated
  route changes remain separate gated follow-ups, not implicit full reconstruction.

- [ ] **IWS-045 | P2 | Define external routing and child-task scope before building it.**
  Depends: IWS-016, IWS-030, IWS-031, IWS-033, IWS-044.
  Owners: [topology declarations](../IWS_IPP/IWS_IPP_core/src/topology.rs),
  [runtime routing](../IWS_IPP/IWS_IPP_runtime/src/routing.rs).
  GATED design only: select one justified use case, language-neutral boundary,
  registry/capability rules, parent-child IDs, join/failure policy, child budget,
  durable settlement needs and wait-for analysis.
  Done: a bounded implementation plan with separate fixtures for zero external
  edges, unauthorized routes, missing/duplicate children and parent cancellation.
  No automatic subagent fan-out, distributed transport or unbounded scheduler.

- [ ] **IWS-046 | P2 | Plan production UI serving and streaming separately.**
  Depends: IWS-010, IWS-019, IWS-022, IWS-025.
  Owners: [UI backend](../IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs),
  [frontend](../IWS_UI/IWS_UI_system_front/).
  GATED: choose static bundle serving first or a versioned event stream.
  Split implementation: static serving needs correct API/fallback/cache behavior;
  streaming needs authenticated ordering, size bounds, cancellation, terminal and
  partial-failure semantics with guarded chunks. Do not relabel buffered text
  as streaming. Done: approved child tasks and acceptance fixtures, retaining the
  current buffered API and loopback/authentication protections.

- [ ] **IWS-047 | P2 | Extend formal verification to v0.3.0 without rewriting history.**
  Depends: IWS-002, IWS-029, IWS-030.
  Owner: [Lean verification project](../IWS_Kernel/IPP_specification/LEAN_IV_support/).
  GATED specialist task: keep v0.2.9 proofs/fingerprints intact and choose an
  additive v0.3.0 scope. Start with zero minima and request-settlement invariants.
  Done: kernel-checked results identify exact specification/version, assumptions
  and unproved boundaries; never claim Lean proves the Rust implementation,
  distributed liveness or natural-language agent correctness.


## Roadmap Addendum (2026-11-23)

These are additional tasks, not a replacement for sections A-F or the
historical Log. Keep existing priorities and approval gates. IWS-009 and IWS-012
are complete; IWS-062 remains the addendum evidence task. Take one
ready task per run and append its evidence to the work log. Design approval is
not implementation approval. No task below authorizes a live provider call,
unattended execution, a new Arsenal installation, broader tool permissions, or a
change to a kernel specification.

### Current Workspace Baseline (updated 2026-11-29)

This is a starting point for source rechecks, not a new build or conformance
claim. See the latest Log entries for the runtime, migration, and live smoke
checks. Use four distinct states when reporting features: **declared**,
**bound**, **available**, and **verified**. A visible switch, a tool descriptor,
or a passing offline UI smoke test is not evidence of provider or tool execution.

| Area | Start from | Do not assume |
| --- | --- | --- |
| Agent startup and execution | [Instruction pointer](../IWS_Agent/IWS_IPP_Agent_core/src/instruction_pointer.rs) loads the four [family prompts](../IWS_Agent/IWWS_IPP_Agent_instructions/) at startup; [control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) orchestrates rounds; [executor guardrail](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) validates and routes tool calls. | Prompt edits hot-reload or grant tools. |
| Browser chat | [App](../IWS_UI/IWS_UI_system_front/src/App.tsx), [turn activity](../IWS_System/IWS_System_core/src/turn_activity.rs), [System settings](../IWS_System/IWS_System_settings/src/lib.rs). Chat renders Markdown replies, shows messages immediately, and exposes polled activity, Stop, and Guardrails. The tool-call budget lives in `system.env.json`, independently of backend token limits. | Polling streams model output or private reasoning; Stop undoes completed actions; in-turn approval supports durable resume. |
| Projects and sessions | [History contracts](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs), [project storage](../IWS_Agent/IWS_IPP_Agent_chat_history/src/sqlite.rs). The standard profile keeps transcripts in `sessions.db` and project membership in per-project databases. | Deleting a project deletes its chats; deleting a chat erases separate audit records or backups. |
| Automations | [Automation store](../IWS_Agent/IWS_IPP_Agent_Automations/src/lib.rs), [System scheduler](../IWS_System/IWS_System_core/src/application.rs), [Automations panel](../IWS_UI/IWS_UI_system_front/src/AutomationsPanel.tsx). Manual and daily runs use guarded chat, and the standard profile persists settings and run history per automation. | Daily triggers run while the server is stopped, or imply durable resume, exactly-once execution, or broader tool permissions. |
| Backends | [Catalog example](../IWS_IPP/IWS_IPP_LLM_backend/.env.example.json) documents the live backend `.env.json`; [settings storage](../IWS_System/IWS_System_settings/src/lib.rs), [runtime binding](../IWS_System/IWS_System_core/src/backend_settings.rs), [LLM providers](../IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs). | The example is loaded at runtime; a saved key is valid with the provider; profile edits prove coherent drain or remote cancellation. |
| OCR | [Capability adapter](../IWS_System/IWS_System_core/src/capabilities.rs), [RapidOCR Arsenal](../IWS_Aresenal/OCR_module_arsenal/RapidOCR_source_arsenal.md) | Interpreter, dependencies and trusted weights are installed just because the adapter is present. Actual inference still needs a reproducible local fixture. |
| Spear | [Capability adapter](../IWS_System/IWS_System_core/src/capabilities.rs), [catalog](<../IWS_Spear/20261016 Spear/README.md>) | The read-only catalog is a working data connector, forecasting service, or authorization for collection. IWS-040/041 remain gated. |
| IWS_SI | [SI router](../IWS_System/IWS_System_core/src/si_workbench.rs), [reader](../IWS_UI/IWS_UI_system_front/src/SIWorkbench.tsx), [construction tools](../IWS_SI/SI_construct_construction_tools/readme.md). The reader follows same-corpus index and local-map links; Utilities verifies converted corpora. | Every corpus has an index or all source assets; browser verification can run a conversion or repair a missing asset. |

### G. System Construction and Operations

- [ ] **IWS-062 | P0 | Reconcile the terminal upgrade with existing evidence.**
  Depends: IWS-001, IWS-002. Owners: [UI](../IWS_UI/IWS_UI_system_front/),
  [System](../IWS_System/IWS_System_core/), and their local tests. Start with one
  workspace feature and separate implementation, historical smoke evidence, and
  remaining gaps. Link to IWS-009/010/011 rather than closing them from screenshots.
  Done: record exact source, fixture/command and result for each verified claim;
  missing evidence stays pending with a named owner and next small check.

- [ ] **IWS-063 | P0 | Give startup outcomes explicit reasons and ownership.**
  Depends: IWS-022, IWS-062. Owners: [composition](../IWS_System/IWS_System_core/src/composition.rs),
  [UI connection](../IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs).
  Distinguish validation, initial construction, activation, HTTP readiness and
  offline fallback. Separate configured, active, and unavailable backend states.
  Done: a missing provider key yields an explicit browser fallback reason while
  CLI validation stays strict; invalid required construction evidence still
  blocks activation. Test that validation alone neither binds nor opens storage.

- [ ] **IWS-064 | P0 | Harden profile store updates and recovery.**
  Depends: IWS-062. Owners: [SQLite worker](../IWS_System/IWS_System_utility/src/audit.rs),
  [Automation store](../IWS_Agent/IWS_IPP_Agent_Automations/src/lib.rs),
  [System settings](../IWS_System/IWS_System_settings/src/lib.rs). Identify who
  owns each store, its version, and supported single/multiple-writer behavior.
  Pick one store per run. Done: previous supported data loads without loss;
  unknown newer versions, malformed input and failed writes produce explicit
  outcomes; concurrent writers cannot silently replace another writer's update.
  Use disposable fixtures, not production databases or real credentials.

- [ ] **IWS-065 | P0 | Make destructive history actions consistent with running turns.**
  Depends: IWS-013, IWS-019, IWS-020, IWS-062.
  Owners: [history storage](../IWS_Agent/IWS_IPP_Agent_chat_history/src/sqlite.rs),
  [application](../IWS_System/IWS_System_core/src/application.rs),
  [history UI](../IWS_UI/IWS_UI_system_front/src/HistoryViews.tsx).
  Define admission for deletion during a guarded turn. Keep transcripts,
  project membership, automation run records, audit and backups distinct.
  Done: deleting a project preserves chats, deleting an idle chat removes its
  transcript, and a concurrent delete/send race has a documented result with no
  orphaned messages or lost terminal disposition. Do not claim physical erasure.

- [ ] **IWS-066 | P0 | Reconcile managed profile edits and credential rotation.**
  Depends: IWS-062. Owners: [profile service](../IWS_System/IWS_System_core/src/backend_settings.rs),
  [credential store](../IWS_System/IWS_System_utility/src/secrets.rs),
  [provider binding](../IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs). The live
  backend catalog now stores new keys directly; legacy OS-vault references are
  still supported. Test a failed catalog replacement or legacy cleanup with a
  disposable fixture. Pin provider
  identity and endpoint; do not reuse credentials after changing either.
  Done: failed saves leave the prior profile usable; interrupted rotation or
  removal has a recoverable, redacted status; stale credential cleanup cannot
  delete an active key. No key values or references in browser responses, audit
  payloads, runtime snapshots, or test logs. Covers LLM-001/003/008 evidence.

- [ ] **IWS-067 | P1 | Define the lifecycle of every selectable backend node.**
  Depends: IWS-023, IWS-063, IWS-066. Owners: [composition](../IWS_System/IWS_System_core/src/composition.rs),
  [profile service](../IWS_System/IWS_System_core/src/backend_settings.rs),
  [routing](../IWS_IPP/IWS_IPP_runtime/src/routing.rs). Identify serving, draining
  and retired binding generations. Decide whether a committed edit affects only
  new requests; keep in-flight provider identity coherent until settlement.
  Done: a slow mock turn and a concurrent edit or removal cannot switch that
  turn's backend, drop its terminal evidence, or retire its credential early.
  Failed candidates and shutdown leave no untracked node. Keep formal recall
  scope and authorization under IWS-044; check I4/I11/I14 and FLW-009.

- [ ] **IWS-068 | P1 | Specify retention, recovery and redaction per data class.**
  Depends: IWS-020, IWS-064, IWS-065. Owners: [System Utility](../IWS_System/IWS_System_utility/)
  and [root runbook](../README.md). Specify retention/deletion for chats, run
  records, audit, profiles, artifacts and backups. Preserve chain verification;
  do not truncate a live audit chain as a transcript deletion side effect.
  Done: restore a temporary mixed-version profile and verify schema, audit chain,
  permissions, referential integrity, and lack of credentials in exports. Any
  destructive retention operation or production restore requires separate approval.

### H. Arsenal and Spear Through IPP

- [ ] **IWS-069 | P1 | Turn the Arsenal inventory into one reproducible package contract.**
  Depends: IWS-037, IWS-062. Owners: [Arsenal v0.0.3](../IWS_Kernel/Arsenal_framework/Arsenal_V0.0.3_framework.md),
  [OCR package](../IWS_Aresenal/OCR_module_arsenal/). Use RapidOCR only. Map its
  runnable tools directory, methodologies containing data/knowledge/instructions,
  its `*_arsenal.md` formal instructions, and its existing
  [UI and terminal representations](../IWS_Aresenal/OCR_module_arsenal/OCR_module_representations/)
  to explicit stable IDs and versions.
  Record interpreter/OS, dependency and model provenance, expected licenses and
  digests, supported input/output, authority, bounds and availability checks.
  Done: one contract resolves local versioned references without executing a
  package; missing or mismatched metadata is distinguishable from verified setup.
  Do not move vendor assets or expose other Arsenals as part of this task.

- [ ] **IWS-070 | P0 | Verify OCR prerequisites and one offline inference.**
  Depends: IWS-062; use the package metadata from IWS-069 when available.
  Owners: [RapidOCR runner](../IWS_Aresenal/OCR_module_arsenal/RapidOCR_source_tools/rapidocr_tool.py),
  [capability adapter](../IWS_System/IWS_System_core/src/capabilities.rs).
  First distinguish absent/untrusted prerequisites from an installed runner;
  validate switch status and typed faults with a fake local runner. Use one
  synthetic raster and an already provisioned trusted environment for inference,
  or record the exact blocker. Done: missing model/dependency, malformed or
  oversized input, timeout and bounded output have repeatable outcomes; successful
  output names the tool/model version and remains untrusted, review-required text.
  No automatic package or model download; provisioning is a separate approved step.

- [ ] **IWS-071 | P1 | Bind approved Arsenal capabilities through IPP construction.**
  Depends: IWS-004, IWS-016, IWS-017, IWS-069, IWS-070, IWS-081, IWS-082.
  Owners: [capability adapter](../IWS_System/IWS_System_core/src/capabilities.rs),
  [facilitation](../IWS_System/IWS_System_core/src/facilitation.rs),
  [Agent loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs). Start with
  the existing OCR binding. Make the installed tool version, schema references,
  read scope, methodology provenance and replay rules explicit in construction
  evidence. Distinguish deployment allow, operator toggle, backend tool support,
  mode, and readiness; a switch cannot expand deployment authorization.
  Done: disabled or unauthorized tools are absent from discovery and rejected
  at dispatch, including a tool call proposed before a toggle-off. Document what
  happens to a call already running. Reject contract drift and duplicate tool IDs;
  do not add a generic tool-discovery service or turn on any other Arsenal.

- [x] **IWS-081 | P1 | Refresh tool availability per model round and at dispatch.**
  Depends: IWS-004. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `is_enabled` is currently snapshotted for the whole Agent invocation even
  though capability state can change while the model or an authorization hook
  awaits. Rebuild advertised tools each round and reject a stale call before
  invocation, including a tool disabled during authorization.
  Done: deterministic fixtures show tool offers refresh each model round, calls
  disabled before or during authorization are rejected before invocation, and a
  disabled required completion tool cannot turn an incomplete run into success.
  Provider-side enforcement still owns a toggle racing the final Agent check;
  this change does not cancel in-flight calls. Do not claim completion of
  IWS-071 or broader AGT-003 conformance.
  **Completed (2026-11-23):** AgentRuntime refreshes enabled tools per model
  round and rechecks enablement before and after authorization. Stale calls fail
  with `AGENT_TOOL_NOT_AUTHORIZED`; a required completion tool disabled during
  the turn fails with `AGENT_REQUIRED_TOOL_UNAVAILABLE`.
  Scripted regressions cover a toggle during model response, during authorization,
  after a tool call, and loss of a required completion tool.

- [x] **IWS-082 | P1 | Keep required completion gates when initially disabled.**
  Depends: IWS-081. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `completion_tool_required` currently depends on `is_enabled` at admission. If
  Grok's manifest binds `task_complete` but it is disabled before the first model
  round, a tool-using run may complete through ordinary assistant text. Derive the
  requirement from policy, mode, and manifest binding; keep refreshing actual
  offers and availability each round.
  Done: a disabled-at-start required tool is omitted from offers and cannot permit
  success after another tool is used; a turn that uses no tools remains compatible.
  **Completed (2026-11-23):** The required gate now depends on policy, mode, and
  manifest binding rather than admission-time availability; live availability
  continues to control each model-round offer and completion check. Scripted
  regressions prove an initially disabled tool is omitted and cannot let a
  tool-using run report success, while a tool-free turn still completes.

- [ ] **IWS-072 | P1 | Audit capability changes and bounded tool effects.**
  Depends: IWS-017, IWS-032, IWS-071. Owners: [Executor](../IWS_IPP/IWS_IPP_runtime/src/executor.rs),
  [audit store](../IWS_System/IWS_System_utility/src/audit.rs). Treat capability
  changes as operator control, not agent tool commands or route rewrites. Link
  the policy decision, actual tool/version, outcome, and bound/timeout class to
  the invocation without storing image content, raw paths, or credentials.
  Done: allowed/denied calls and failed or interrupted changes are traceable;
  an audit gap or a failed preference write is explicit, never a success status.

- [ ] **IWS-073 | P1 | Make Spear catalog evidence traceable without adding a connector.**
  Depends: IWS-062. Owners: [Spear catalog](<../IWS_Spear/20261016 Spear/README.md>),
  [capability adapter](../IWS_System/IWS_System_core/src/capabilities.rs).
  Give the existing read-only route a catalog ID, digest/version, source links,
  and an explicit truncation indicator. Keep catalog prose untrusted and separate
  from authorization to acquire/process data. Done: valid and unknown IDs,
  oversized entries, switch-off, and a fixed offline catalog snapshot are tested.
  Source acquisition, licensing decisions, imports and forecasts remain IWS-040/041 work.

### I. Durable Agent Automations and Human Control

- [ ] **IWS-074 | P0 | Separate automation definitions from run identity.**
  Depends: IWS-062, IWS-064. Owners: [Automations crate](../IWS_Agent/IWS_IPP_Agent_Automations/src/lib.rs),
  [application](../IWS_System/IWS_System_core/src/application.rs).
  Design one versioned manual run record with definition revision, run ID,
  requester, session and invocation correlation, resolved channel/backend and
  terminal reason. Store references rather than copying full transcripts or
  credentials. Done: editing/deleting a definition cannot rewrite run evidence;
  stale agent/backend selections and unsupported versions fail before dispatch.

- [ ] **IWS-075 | P0 | Admit manual automation runs through shared System limits.**
  Depends: IWS-012, IWS-013, IWS-019, IWS-074. Owners: [application](../IWS_System/IWS_System_core/src/application.rs)
  and [Executor](../IWS_IPP/IWS_IPP_runtime/src/executor.rs). Run the same guarded
  IPP request path as chat; resolve and bound the prompt, tool authority, queue
  wait, execution budget and cancellation before reporting completion. Done:
  repeated submissions with the same request identity do not dispatch twice;
  distinct runs and interactive work respect shared limits; rejected or failed
  work has an honest outcome. No automatic retry; reuse IWS-021 for replay policy.

- [ ] **IWS-076 | P1 | Settle and recover automation runs without replaying effects.**
  Depends: IWS-021, IWS-030, IWS-031, IWS-032, IWS-075.
  Owners: [Automations crate](../IWS_Agent/IWS_IPP_Agent_Automations/),
  [request records](../IWS_IPP/IWS_IPP_runtime/src/records.rs).
  Persist and test admission, start and one terminal transition; separate timeout,
  cancellation, rejection, incomplete/unknown effect and success. Done: a crash
  between dispatch and settlement produces a visible reconciliation state, not a
  rerun or a fabricated success; foreign, duplicate and late completions cannot
  overwrite a terminal record. Map evidence to I20, FLW-003/005/006/008 and AGT-007.

- [ ] **IWS-077 | P1 | Show automation run outcomes and human intervention.**
  Depends: IWS-010, IWS-025, IWS-075, IWS-076. Owners: [workspace panels](../IWS_UI/IWS_UI_system_front/src/WorkspacePanels.tsx)
  and [UI connection](../IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs).
  Show recent runs, resolved agent/backend, and a transcript link when present.
  Use the authorized active-turn controls for Stop; report local settlement
  separately from provider acknowledgment. Done: offline browser checks cover
  success, failure, cancelled and unknown outcomes, reload recovery, stale
  selections and keyboard use. Resumable approvals depend on IWS-026/027;
  an automation must never answer or approve its own escalation.

- [ ] **IWS-078 | P2 | Decide whether to add one bounded local trigger.**
  Depends: IWS-021, IWS-027, IWS-068, IWS-075, IWS-076, IWS-077.
  GATED design only: obtain explicit operator approval for one benign local
  offline workload. Choose missed-run and restart behavior, time zone, dedupe
  identity, maximum concurrency/frequency, approval and emergency disable.
  Done: a threat/authority review and fake-clock fixtures specify catch-up,
  overlaps, revocation, clock shifts and shutdown. Do not implement or enable
  unattended actions, remote triggers, agent fan-out, or new tool permissions here.

### J. Release Evidence and Conformance

- [ ] **IWS-079 | P1 | Build a profile-specific IPP evidence register.**
  Depends: IWS-002, IWS-051, IWS-052, IWS-062.
  Owners: [IPP v0.3.0](../IWS_Kernel/IPP_specification/IPP_v0.3.0_Specification.md),
  [obligations](../IWS_IPP/IWS_IPP_core/src/obligation.rs),
  [composition](../IWS_System/IWS_System_core/src/composition.rs).
  Cover I1-I21 and Appendix A.1-A.6 plus applicable AGT/LLM/FLW obligations;
  record profile/binding identity, normative source/digest, applicability,
  owner, disposition, test or artifact, and next blocker. Start with one profile.
  Done: required unresolved items block activation or a conformance claim as
  applicable. Non-selected or inapplicable claims include a reason; optional
  gaps, pending approvals and approved unsupported scope remain visible.

- [ ] **IWS-080 | P1 | Verify one release candidate from construction to settlement.**
  Depends: IWS-023, IWS-031, IWS-043, IWS-063, IWS-065, IWS-067, IWS-068,
  IWS-072, IWS-073, IWS-077, IWS-079. Split checks into small tasks by owner.
  Use deterministic, tool-capable mock backends and isolated profiles. Exercise
  ordered guards, no-edge/source-only/sink-only topologies, request-local waiting,
  invalid input and result schemas, denied calls, cancellation and late results,
  private state isolation, audit verification, failed activation and safe restart.
  Add a language-neutral serialized fixture for the supported boundary, separate
  from formal proof or distributed execution. Done: record exact tested profile,
  fixtures, pass/fail results and unproved or gated scope. Report only supported
  profile conformance; never infer full IPP, provider quality, or live availability.

### K. Agent control-loop completion boundaries

- [x] **IWS-088 | P0 | Reserve an observation step before tool dispatch.**
  Depends: IWS-001. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  On the final `max_steps` iteration, `run_inner` can execute a tool and then
  return `AGENT_STEP_BUDGET` without exposing its result to a following model
  step. Reject non-empty tool-call batches on that iteration before dispatch.
  **Completed (2026-11-23):** The final-step guard prevents tool invocation when
  there is no remaining model round to observe its result. Regression cases cover
  zero dispatch at `max_steps = 1`, continued tool/result observation at
  `max_steps = 2`, and one-step text-only completion.
  Done: one-step tool calls fail with `AGENT_STEP_BUDGET` before provider
  invocation; a tool call with one observation step available is executed and
  its result is observed on the next model round; one-step text-only completion
  remains unchanged.

- [x] **IWS-089 | P1 | Bound model-provided tool-call IDs.** Depends: IWS-001.
  Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `call_id` is checked for emptiness and duplication but copied into a turn-wide
  set and echoed into later model turns without an Agent byte limit. Cap it at
  1,024 UTF-8 bytes and reject oversize IDs before retaining or dispatching them.
  **Completed (2026-11-23):** Added scripted regressions for the exact limit
  and a one-byte UTF-8 byte overflow; oversized IDs are rejected before provider
  invocation.
  Done: exact-limit IDs remain compatible; oversize IDs return
  `AGENT_TOOL_CALL_ID_LIMIT` before dispatch; empty and duplicate IDs keep their
  existing error. No live model/provider is used.

- [x] **IWS-090 | P0 | Bound direct AgentRuntime prompt messages.** Depends:
  IWS-061. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `AgentObject` bounds each user/history message, but direct callers of public
  `AgentRuntime::run` can provide an oversized initial `PromptSegment`. Enforce
  the same 65,536 UTF-8 byte limit before prompt insertion or backend invocation.
  **Completed (2026-11-23):** Runtime validates every initial prompt segment
  against the existing byte cap before adding family instructions. Regressions
  cover exact-limit multibyte input and one-byte-over rejection before backend
  invocation.
  Done: exact-limit segments remain accepted; oversized segments return
  `AGENT_INPUT_MESSAGE_LIMIT`; prompt-source checks and `AgentObject` behavior
  remain unchanged.

- [x] **IWS-091 | P0 | Bound Agent model-response text.** Depends: IWS-001.
  Owners: [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs),
  [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs). The
  `ModelBackend` contract has no response-content byte guarantee, while the
  runtime can return or re-inject arbitrary response text. Enforce the existing
  65,536-byte message bound before output or continuation.
  **Completed (2026-11-23):** Both paths now return
  `AGENT_RESPONSE_LIMIT` before forwarding oversized text. Four regressions
  cover the exact byte limit and one-byte UTF-8 overflow in the loop and
  standalone Object; an oversized tool-bearing response is rejected before
  invocation.
  Done: both paths accept the exact limit and reject larger responses with
  `AGENT_RESPONSE_LIMIT` before tool dispatch, continuation, or output; tests use
  local scripted backends.

- [x] **IWS-092 | P0 | Bound opaque model continuation data.** Depends: IWS-091.
  Owner: [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `ModelResponse.content` is bounded, but provider-specific
  `TurnResponse.continuation` is retained and re-serialized without an Agent-side
  byte bound. Cap its compact JSON encoding at 2 MiB before accepting the model
  turn, tool dispatch, or continuation. The backend may already have allocated
  the `Value`; this bounds subsequent Agent processing.
  **Completed (2026-11-23):** `AgentRuntime` now validates continuations with the
  capped JSON encoder before tool dispatch or a later model round. Exact-limit
  data is re-injected; one byte over returns `AGENT_CONTINUATION_LIMIT` before
  tool execution. Existing truncation/refusal outcomes retain precedence. The
  scripted backend already owns the `Value`, so the cap bounds subsequent Agent
  serialization, not backend allocation.
  Done: exactly 2 MiB remains compatible; 2 MiB + 1 byte returns
  `AGENT_CONTINUATION_LIMIT` before any side effect or later model call.

- [x] **IWS-093 | P0 | Bound Agent invocation identifiers.** Depends: IWS-058,
  IWS-090. Owners: [AgentRuntime](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs)
  and [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs). Both public
  paths accept unbounded request/invocation IDs; the loop copies each ID into a
  per-step backend request, and the Object selects an unbounded correlation ID as
  tool/session scope. Reject identifiers over 1,024 UTF-8 bytes before cloning or
  backend/tool use. Preserve exact-limit IDs.
  **Completed (2026-11-23):** Both public paths now reject oversized request
  IDs and runtime scopes before backend/tool use; UTF-8 exact-boundary and
  one-byte-over regressions cover AgentRuntime and AgentObject.
  Done: direct AgentRuntime and standalone/runtime AgentObject calls accept
  identifiers at the limit and reject one-byte-over identifiers before backend
  or tool invocation; no kernel specification changes.

- [x] **IWS-094 | P0 | Bound direct Agent prompt segment count.** Depends:
  IWS-090. Owner: [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Direct Runtime callers can supply unlimited empty prompt segments; per-segment
  byte bounds do not limit message-array overhead or repeated cloning. Preserve
  the existing AgentObject envelope of 20 history messages, role, and current
  message.
  Done: accept exactly 22 initial segments and reject larger arrays with a typed
  fault before backend invocation; the AgentObject path remains compatible.
  **Completed (2026-11-23):** Shared the 20-message AgentObject history limit
  and 22-segment initial prompt limit. AgentRuntime rejects larger arrays with
  `AGENT_INPUT_MESSAGE_COUNT_LIMIT` before scanning segments or cloning model
  requests. Exact-limit and 23-segment regressions confirm compatibility and
  rejection before backend invocation.

- [x] **IWS-095 | P0 | Bound manifest role text before prompt assembly.**
  Depends: IWS-090. Owner:
  [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs). `AgentObject`
  clones `manifest.role` into trusted prompt input, but the standalone backend
  path does not apply the 65,536-byte segment limit enforced by AgentRuntime.
  Check the role before cloning so both paths reject oversize text consistently.
  Done: exact-limit role text remains accepted; one-byte-over UTF-8 role text
  returns `AGENT_INPUT_MESSAGE_LIMIT` before backend invocation. Test the
  standalone path and preserve AgentRuntime behavior.
  **Completed (2026-11-23):** `AgentObject` now checks the UTF-8 byte length
  before cloning the manifest role into prompt assembly. Exactly 65,536 bytes
  remain accepted; a one-byte-over role returns `AGENT_INPUT_MESSAGE_LIMIT`
  before backend invocation. The standalone boundary regressions and existing
  AgentRuntime prompt-bound tests pass.

- [x] **IWS-096 | P1 | Bound model-proposed tool IDs before descriptor matching.**
  Depends: IWS-089. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `ToolCall.tool_id` is model-controlled and has no byte bound before matching
  against the advertised descriptor list, unlike the already bounded call ID
  and invocation IDs. Enforce a 1,024-byte UTF-8 limit on bound tool identities
  and proposed tool IDs.
  Done: an exact-limit bound ID remains usable; a larger bound ID fails
  configuration validation, and an oversized proposed ID returns
  `AGENT_TOOL_ID_LIMIT` before descriptor matching or provider invocation.
  Test exact/over-limit UTF-8 boundaries with local fixtures.
  **Completed (2026-11-23):** `AgentRuntime::validate` rejects bound tool IDs
  over 1,024 UTF-8 bytes; `run_inner` rejects oversized proposed IDs with
  `AGENT_TOOL_ID_LIMIT` before descriptor matching. Exact-limit multibyte IDs
  remain usable. Regressions cover exact/over-limit proposed IDs and reject an
  oversized configured binding before the backend is called.

- [x] **IWS-097 | P0 | Bound serialized Agent context before backend calls.**
  Depends: IWS-083, IWS-092. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `run_inner` materializes full JSON byte vectors for accumulated conversation
  and tool definitions before enforcing the token budget; configured step/token
  budgets do not give those temporary encodings a practical fixed ceiling. Use
  capped compact-JSON sizing with an 8 MiB conversation ceiling (to allow the
  existing 2 MiB continuation plus a maximum bounded tool batch) and the existing
  2 MiB limit for tool definitions, before backend invocation.
  Done: exact-limit conversations/tool definitions remain accepted; an oversized
  component returns `AGENT_MODEL_CONTEXT_LIMIT` before model invocation; normal
  histories, tool offers, and token-budget outcomes remain compatible.
  **Completed (2026-11-23):** Capped compact-JSON sizing now rejects conversations
  over 8 MiB and tool definitions over 2 MiB with
  `AGENT_MODEL_CONTEXT_LIMIT`. Tool definitions are streamed and checked before
  cloning into model offers; conversation size is checked before backend
  invocation. Exact-limit/overflow cases and a scripted no-dispatch regression
  pass; existing 2 MiB continuation behavior remains intact.

- [x] **IWS-098 | P0 | Reject empty Agent identity and scope values.** Depends:
  IWS-093. Owners: [AgentRuntime](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs)
  and [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs). The shared
  identifier check enforces only a maximum length, so empty request/invocation
  IDs and tool scopes pass. Empty scopes can alias stateful providers' session
  buckets. Return distinct required-ID faults before backend or tool access.
  Done: AgentRuntime rejects empty request IDs/scopes, and AgentObject rejects
  empty invocation/correlation IDs before backend or tool access; ordinary and
  exact-limit IDs remain compatible. Deterministic regressions cover each path.
  **Completed (2026-11-23):** Empty AgentRuntime request IDs and scopes now
  fail with `AGENT_REQUEST_ID_REQUIRED` and `AGENT_SCOPE_ID_REQUIRED`;
  AgentObject's standalone invocation and runtime correlation paths use the
  same checks before backend invocation. Four regressions verify the direct
  runtime and Object boundaries; existing exact-byte-limit tests remain passing.

- [x] **IWS-099 | P0 | Bound direct Agent model-request fields.** Depends:
  IWS-097, IWS-098. Owners:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs)
  and [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs). Public
  `AgentRuntime::run` accepts an unbounded `ModelRequest.model_id` and
  `response_schema`; the schema is passed to the backend without a byte cap or
  token-budget accounting, and is cloned on each model round. Cap UTF-8 model
  IDs at the existing 1,024-byte Agent identifier limit and compact-JSON
  response schemas at the existing 2 MiB model-definition limit before backend
  invocation or request cloning. Include encoded schema bytes in the request
  budget and enforce the same model-ID cap at AgentObject construction.
  **Completed (2026-11-23):** Runtime rejects empty and oversized model IDs
  before backend invocation; AgentObject rejects model IDs over 1,024 UTF-8
  bytes. Response schemas are capped at 2 MiB and included in token budgeting.
  Regressions cover exact/over-limit UTF-8 model IDs, the exact/over-limit
  serialized-schema boundary, rejection before backend invocation, and budget
  exhaustion when schema bytes are included.
  Done: exact limits remain compatible; invalid fields fail before backend use;
  no kernel specification or supplement changes.

- [x] **IWS-100 | P0 | Validate manifests at the direct AgentRuntime boundary.**
  Depends: IWS-001. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Public `AgentRuntime::run` validates bound tool references but does not call
  `AgentManifest::validate`, so invalid identity/version values can reach model
  execution and invalid budgets can be reported as runtime errors. Validate the
  manifest before backend/tool use and report it separately from invalid tool
  bindings.
  Done: invalid manifests fail explicitly before backend invocation; existing
  tool-binding faults and valid manifest behavior remain unchanged.
  **Completed (2026-11-23):** Both `AgentRuntime::validate` and execution now
  use `AgentManifest::validate`. Invalid manifests return
  `AGENT_MANIFEST_INVALID` and settle the control as failed before model or tool
  use, including a zero timeout; tool-binding failures retain their separate
  `AGENT_TOOL_BINDING_INVALID` result. Tests cover unsupported IPP version,
  zero steps, and zero timeout.

- [x] **IWS-101 | P0 | Honor backend output-token ceilings in direct AgentRuntime.**
  Depends: IWS-099. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Direct `AgentRuntime::run` currently forwards the requested output-token limit
  without intersecting it with `ModelBackend::max_output_tokens`, and unlike the
  standalone `AgentObject` path does not reject zero. Cap each direct request by
  the caller's limit, backend ceiling, and remaining turn budget; reject a zero
  effective limit before invoking the backend.
  Done: zero caller/backend limits fail explicitly without a model call; a
  requested limit above the backend ceiling is reduced to that ceiling, and a
  lower caller limit remains in force. Existing AgentObject behavior is unchanged.
  **Completed (2026-11-23):** `AgentRuntime::run_inner` now intersects the
  request limit with `ModelBackend::max_output_tokens` before prompt processing;
  zero requested or backend limits return `AGENT_OUTPUT_BUDGET_INVALID` before
  backend invocation. Tests verify zero-limit rejection, backend-cap enforcement,
  and preservation of a lower caller limit.

- [x] **IWS-102 | P0 | Guard stop-hook continuation trust labels.** Depends:
  IWS-056. Owner: [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `LoopHooks::stop` may return `Continue`, whose text is appended as a
  `TurnMessage::User` without requiring `user_content` to be declared untrusted.
  Reject undeclared user-role continuation before the next backend call; preserve
  the declared-input continuation path.
  Done: a direct runtime with no `UserContent` declaration returns
  `AGENT_PROMPT_TRUST_CONTRACT_MISMATCH` before another backend call, while a
  declared user-content profile continues normally.
  **Completed (2026-11-24):** Added the trust-declaration check before
  continuation is appended or another model call is made. Deterministic fixtures
  confirm undeclared user content fails and declared user content continues.

- [x] **IWS-103 | P0 | Linearize cancellation with terminal settlement.** Depends:
  IWS-057, IWS-059. Owner: [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `run_bounded` checks cancellation before polling the work future, but the
  future can request cancellation and return ready in that same poll. Ensure an
  accepted cancellation is not lost before terminal state is committed.
  Done: a deterministic future that cancels immediately before returning success
  yields `AGENT_CANCELLED` and `WorkflowState::Cancelled`; cancellation after
  terminal settlement remains ignored, and sequential reuse remains valid.
  **Completed (2026-11-24):** `run_bounded` now checks the cancellation signal
  under the lifecycle transition lock before publishing its terminal state.
  Cancellation accepted before that commit returns `AGENT_CANCELLED`; terminal
  and sequential-reuse behavior remains covered by the existing regressions.

- [x] **IWS-104 | P0 | Detect action-budget arithmetic overflow before dispatch.**
  Depends: IWS-001. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `run_inner` uses `saturating_add` to check cumulative tool actions. At
  `max_steps = u32::MAX`, a count already at the ceiling can saturate and pass
  the check, then overflow on a later increment. Reserve each proposed batch
  with checked arithmetic before dispatch.
  Done: exact-limit reservations remain valid; overflow and over-budget batches
  return `AGENT_ACTION_BUDGET` before tool invocation.
  **Completed (2026-11-24):** Added `reserve_tool_action_batch`, which converts
  the proposed batch size and accumulates it with `checked_add` before dispatch.
  Overflow and over-budget reservations return `AGENT_ACTION_BUDGET`; exact-limit
  reservations remain accepted. Boundary regressions cover the exact maximum,
  overflow, and configured-budget rejection.

- [x] **IWS-105 | P0 | Settle abandoned Agent turns and clear steering.**
  Depends: IWS-057. Owner:
  [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Dropping an active Agent invocation drops its admission guard, but the guard
  currently only releases the active flag and cancellation signal. The control
  can remain nonterminal and retain steering that a later turn may consume.
  Settle abandoned work as failed, or cancelled when cancellation was accepted,
  and clear queued steering while preserving already-terminal outcomes.
  Done: deterministic guard-drop regressions verify terminal state, cancellation
  precedence, steering cleanup, and unchanged normal terminal behavior.
  **Completed (2026-11-24):** `TurnAdmissionGuard::drop` now settles unfinished
  work as `Failed`, or `Cancelled` when cancellation was accepted, clears queued
  steering, and preserves existing terminal states. The bounded steering queue
  uses a short-held synchronous mutex so abandonment cleanup is reliable from
  `Drop`; normal success, failure, cancellation, and sequential reuse remain
  covered.

- [x] **IWS-106 | P0 | Honor accepted cancellation when settling early failures.**
  Depends: IWS-054, IWS-103, IWS-105. Owners:
  [TurnControl](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) and
  [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  `fail_if_unsettled` commits `Failed` even when cancellation was accepted before
  an early validation failure settles, unlike bounded execution and guard-drop
  settlement. Resolve failure-versus-cancellation under the lifecycle transition
  lock; cancellation wins only when accepted before settlement.
  Done: pre-cancelled malformed Object input and invalid runtime manifests return
  `AGENT_CANCELLED` with `WorkflowState::Cancelled`; ordinary early failures stay
  explicit, terminal outcomes are preserved, and steering is still cleared.
  **Completed (2026-11-24):** `fail_if_unsettled` now commits `Cancelled` or
  `Failed` under the lifecycle transition lock and reports whether cancellation
  won. AgentObject and AgentRuntime return `AGENT_CANCELLED` when it did; ordinary
  early faults remain explicit, terminal outcomes are preserved, and steering
  cleanup is retained. Regressions cover pre-cancelled Object input, invalid
  manifests, and queued-steering cleanup.

- [x] **IWS-107 | P0 | Prevent new tool dispatch after accepted cancellation.**
  Depends: IWS-103, IWS-105, IWS-106. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  An asynchronous authorization hook can accept cancellation after the outer
  cancellation watcher was polled; a ready hook/provider may then invoke a tool
  before local settlement observes the signal. Check cancellation atomically at
  each action-admission boundary, after authorization and before tool invocation.
  Done: cancellation accepted during authorization prevents that invocation;
  cancellation before a later action in one batch withholds that action without
  implying that an earlier dispatch was undone. The turn settles cancelled. Do
  not claim to undo an in-flight call or remote side effect.
  **Completed (2026-11-24):** Added action admission under the same lifecycle
  transition lock as cancellation. The Agent rechecks the signal after
  authorization and before tool invocation; cancellation during authorization
  prevents dispatch, and cancellation before a later batched action withholds
  that action without claiming to undo earlier dispatches.

- [x] **IWS-108 | P0 | Stop new model requests after accepted cancellation.**
  Depends: IWS-103. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  The outer cancellation watcher cannot interrupt synchronous progress within a
  ready future. If an admitted tool completes while accepting cancellation,
  `run_inner` may continue into another model round before the watcher is polled.
  Admit each model request under the lifecycle transition lock; a cancellation
  accepted first must prevent the backend call. Do not claim cancellation stops
  an already-admitted provider call or undoes a started tool effect.
  Done: the deterministic regression proves no backend round starts after
  cancellation wins admission; an already-admitted call and prior tool effect
  remain explicitly outside the cancellation guarantee.
  **Completed (2026-11-24):** Each model round now checks cancellation and sets
  `Interpreting` under the lifecycle transition lock before
  `ModelBackend::complete_turn`. A ready tool-provider fixture reproduced the
  old second request after cancellation; the regression confirms the call is now
  withheld and the turn settles cancelled. Already-admitted calls and earlier
  tool effects remain outside this local cancellation guarantee.

- [x] **IWS-109 | P0 | Enforce structured output at the Agent boundary.**
  Depends: IWS-099. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Direct runtime requests can include `response_schema`, but a custom backend may
  advertise structured output and still return malformed or schema-invalid final
  content. Require the declared capability before dispatch and independently
  validate each no-tool response as strict JSON against the requested schema before
  stop handling.
  Done: unsupported capability, malformed JSON, and schema mismatch fail
  explicitly before success; valid output remains compatible and tool-call
  continuations are not mistaken for final structured output.
  **Completed (2026-11-24):** AgentRuntime rejects a requested schema when the
  backend does not advertise structured output, using `LLM_INVALID_REQUEST`
  before model invocation. A final no-tool response is strict-JSON parsed and
  schema-validated before stop handling; malformed or mismatched content returns
  `LLM_OUTPUT_SCHEMA_MISMATCH`. Tests cover unsupported capability, mismatched
  values, duplicate keys, valid content, and non-JSON tool-call rounds followed
  by a valid final response.

- [x] **IWS-110 | P1 | Bind Agent completion schema to the IPP output contract.**
  Depends: IWS-053. Owner:
  [Agent composition](../IWS_System/IWS_System_core/src/facilitation.rs).
  The resolved completion schema describes the final AgentObject result, including
  usage and outcome metadata; it is not the model-content schema accepted by
  `ModelRequest.response_schema`. The System currently validates the resource but
  does not check that its assertions match the selected IPP output schema. Require
  a conservative structural match (ignoring root `$schema` and `title` metadata)
  before backend/tool binding, and reject valid-but-drifted schemas.
  Done: generated profiles construct and invoke; a valid mismatched completion
  schema fails with a typed construction error before provider/tool binding. Do
  not change kernel specifications or pass the envelope schema to the model.
  **Completed (2026-11-24):** System composition now retains the resolved
  completion schema through manifest binding and requires its assertions to
  match the channel's IPP output schema before model/tool binding. The comparison
  accepts the declared Draft 2020-12 schema and ignores only root `$schema` and
  `title`; unsupported dialects and schema drift fail with typed
  `AgentCompletionSchemaMismatch`, classified as invalid profile configuration.
  Generated offline profiles still construct and invoke; a valid-but-mismatched
  schema is rejected.

- [x] **IWS-111 | P0 | Validate structured-output schemas before dispatch.**
  Depends: IWS-109. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Direct runtime requests can carry a malformed response schema. Final-output
  validation currently discovers schema compilation errors only after a backend
  request, potentially after tool actions. Preflight schema validity before any
  backend call while accepting valid schemas that simply reject `null`.
  Done: malformed schemas return `AGENT_RESPONSE_SCHEMA_INVALID` before backend
  or tool invocation; valid schemas, structured output checks, and tool-call
  continuations remain unchanged.
  **Completed (2026-11-24):** AgentRuntime now compiles the bounded response
  schema before backend capability checks, tool binding, or model invocation.
  Schema compilation errors return `AGENT_RESPONSE_SCHEMA_INVALID`; valid
  schemas that reject the null probe remain accepted, and final strict-JSON and
  payload validation is unchanged.

- [x] **IWS-112 | P0 | Bound serialized direct Agent prompt segments.**
  Depends: IWS-097. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Direct callers can supply oversized `ToolResult.tool_id` or
  `RetrievedText.document_ref` metadata; providers interpolate these values into
  the model prompt, but current limits cover only segment text/count. Preflight
  the fully assembled segments through the existing capped JSON encoder and
  include their encoded size in prompt-budget accounting.
  Done: exact 8 MiB serialized prompts remain accepted; a one-byte-over prompt
  returns `AGENT_MODEL_CONTEXT_LIMIT` before backend invocation; source metadata
  contributes to prompt-budget checks and normal AgentObject behavior is retained.
  **Completed (2026-11-24):** AgentRuntime now serializes the fully assembled
  prompt-segment array through the 8 MiB capped JSON writer before backend
  invocation and includes those encoded bytes in input-budget accounting.
  Retrieved-text and tool-result metadata is therefore bounded and accounted
  for along with message text. Exact-limit, one-byte-over, and metadata-budget
  regressions pass.

- [x] **IWS-113 | P0 | Enforce MCP result limits before local materialization.**
  Depends: IWS-001. Owner: [MCP tool provider](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs).
  Text results are parsed before any byte check, and structured values are
  serialized with `to_vec` before checking `max_result_bytes`; oversized
  responses can therefore trigger unnecessary parsing or a second unbounded
  allocation. Reject oversized text before parsing and count serialized bytes
  with a bounded writer before schema validation.
  Done: exact serialized-size results remain accepted; oversized structured
  values and text return `ToolFault::LimitExceeded` without an unbounded encoded
  buffer or JSON parse. No MCP server is launched in tests.
  **Completed (2026-11-24):** MCP text results are byte-checked before strict
  JSON parsing. Structured results are measured with a non-buffering bounded
  writer before result-schema validation; an extra serialized `Vec` is no longer
  built. Exact-size and one-byte-over structured fixtures pass, as does an
  oversized invalid-text fixture proving the size error precedes JSON parsing.

- [x] **IWS-114 | P0 | Preflight bounded schemas for bound Agent tools.**
  Depends: IWS-004. Owner:
  [AgentRuntime](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Bound request/result schemas are matched by reference but not compiled or
  size-checked at the Agent boundary; an invalid result schema can be discovered
  only after a tool has already performed an action. Preflight both schemas and
  bound their encoded size before backend or tool execution.
  Done: malformed or oversized schemas fail before model/tool calls; valid
  schemas that reject `null` remain accepted.
  **Completed (2026-11-24):** AgentRuntime now caps each bound request/result
  schema at 2 MiB and preflights schema compilation before model/tool execution.
  Malformed and oversized bindings fail with `AGENT_TOOL_BINDING_INVALID`;
  valid schemas that reject `null` remain accepted. Regression tests verify
  invalid request/result schemas and oversized schemas cause no backend/tool call.

- [x] **IWS-115 | P0 | Reject reported per-call output-token overruns.**
  Depends: IWS-101. Owner:
  [Agent runtime](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) and
  [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs). The cumulative
  token budget is enforced, but reported output usage above the exact
  `max_output_tokens` sent to a backend is accepted when the total budget has
  room. Reject an overrun before tool dispatch or successful completion in both
  AgentRuntime and standalone AgentObject paths.
  Done: exact per-call limits remain accepted; a one-token overrun returns the
  existing `AGENT_TOKEN_BUDGET`, and an over-limit tool-call response causes no
  tool invocation.
  **Completed (2026-11-24):** Both paths now check reported output tokens against
  the final per-call limit before accepting the response; AgentRuntime rejects
  an over-limit tool-call response before dispatch. Focused regressions confirm
  exact limits remain accepted and one-token overruns fail as
  `AGENT_TOKEN_BUDGET`.

### L. Bounded Agent tool results

- [x] **IWS-116 | P0 | Enforce SI result bounds during aggregation.** Depends:
  IWS-005, IWS-006, IWS-008. Owner:
  [ReadOnlySiTools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs).
  `invoke` currently serializes a completed result into an unbounded `Vec`
  before checking `max_result_bytes`; search can also retain many large titles
  before that final check. Use a streaming size counter, enforce search output
  capacity before retaining each match, and check read output before constructing
  its JSON `Value`.
  Done: exact serialized-size results remain accepted; oversized results return
  `ToolFault::LimitExceeded` without an unbounded encoded buffer or an
  over-budget search-result collection. Test `iws-agent-tools` with temporary
  corpora; preserve complete-search semantics and result shapes.
  **Completed (2026-11-24):** SI result sizes are counted with a non-buffering
  capped writer. Search checks cumulative serialized match sizes before
  retaining each match; document reads check a borrowed result before building
  the output `Value`. The provider boundary also rejects oversized results
  before schema validation, and tool descriptions disclose the configured cap.
  Exact and one-byte-over read/search fixtures pass; an over-budget first match
  stops before a later invalid-UTF-8 document is read, and a custom serializer
  fixture confirms serialization stops at the byte cap.

### M. Agent prompt budget consistency

- [x] **IWS-117 | P0 | Align standalone prompt accounting with the control loop.**
  Depends: IWS-084, IWS-097. Owners:
  [Agent Object](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs) and
  [prompt accounting](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  The standalone AgentObject path counts only segment text bytes, while the
  control loop uses a separate bounded prompt estimate. Text-only accounting
  can under-reserve model input and under-report fallback usage for
  multi-message framing and source metadata embedded by provider adapters.
  Reuse one bounded prompt-budget calculation in both paths while retaining the
  serialized-context cap.
  Done: maximum-count empty history is rejected before backend invocation when
  framing exceeds the budget; tool/retrieved source metadata is accounted for;
  fallback usage uses the same bound; normal and exact-budget inputs remain
  tested.
  **Completed (2026-11-24):** Standalone AgentObject and AgentRuntime now share
  a prompt budget estimate based on text bytes, provider-inserted tool/retrieved
  metadata, and a per-message framing allowance. The separate 8 MiB serialized
  prompt-context cap remains enforced. Regression tests cover the pre-change
  64-token undercount, exact prompt-plus-one-output-token acceptance, and the
  unchanged System profile behavior.

### N. Bound derived model request identifiers

- [x] **IWS-118 | P0 | Bound per-round model request identifiers.** Depends:
  IWS-093. Owner: [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `AgentRuntime` bounds the incoming invocation ID at 1,024 UTF-8 bytes but
  appends `:{step}` without bounding the backend-facing ID. Preserve exact-limit
  invocation IDs while ensuring every derived request ID stays within the same
  limit.
  Done: an exact-limit ID completes a multi-round scripted turn with all backend
  request IDs bounded; shorter IDs retain the existing `base:step` values.
  **Completed (2026-11-24):** The loop keeps `base:step` when it fits within
  1,024 bytes and reuses the already validated invocation ID otherwise. The
  scripted backend now asserts its request-ID bound; the exact-limit regression
  exercises two model rounds and a unit test preserves short-ID suffixes. The
  long-ID fallback was corrected by IWS-119; per-round audit evidence remains
  part of blocked IWS-018.

- [x] **IWS-119 | P1 | Preserve distinct bounded model-round IDs.** Depends:
  IWS-118. Owner: [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  When an invocation ID is too long for the `:{step}` suffix, the current helper
  reused that ID for every backend round. Derive deterministic per-round IDs
  within the existing 1,024-byte limit while retaining short-ID behavior.
  **Completed (2026-11-24):** Short IDs retain `base:step`; long IDs now use a
  bounded prefix, fixed-width step, and SHA-256 digest of the complete invocation
  ID. Tests cover distinct rounds, UTF-8 byte limits, and long IDs sharing the
  retained prefix. The digest makes such inputs distinct in the fixtures; as
  with any fixed-size hash, collisions are theoretically possible.
  Done: exact-limit UTF-8 invocation IDs produce distinct bounded round IDs;
  long IDs differing beyond the retained prefix produce distinct IDs in
  deterministic tests; response matching and the AgentObject output contract
  remain unchanged.

### O. Keep Ask and Plan tool authority read-only

- [x] **IWS-120 | P0 | Require read-only authority in Ask/Plan modes.** Depends:
  IWS-004. Owner:
  [AgentRuntime control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Ask/Plan previously treated `ReplayPolicy::Idempotent` as equivalent to
  read-only, although an idempotent operation can still mutate session/workspace
  state. They now require both replay safety and an explicit read-only authority
  scope. Recognized scopes are `read-only`, `read-only:<scope>`, and the existing
  `workspace_read` capability label; unknown scopes fail closed.
  Done: idempotent mutation descriptors are withheld and rejected before provider
  invocation in both modes; currently declared read-only tools remain usable.
  **Completed (2026-11-25):** A scripted `memory_write` descriptor with an
  idempotent replay contract and `session-or-workspace:explicit-grants` scope is
  rejected before provider invocation in Ask and Plan. Read-only `memory_read`
  remains usable in both modes. The separate `u64::MAX` timeout hypothesis did
  not reproduce on Windows and was dropped without a timeout change.

### P. Report workspace search match-limit overflow

- [x] **IWS-121 | P0 | Report workspace match-limit overflow explicitly.** Depends:
  IWS-048. Owner:
  [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `Find` and `Search` stop after 100 matches and return an ordinary success,
  which can make a partial result look complete. Return `LimitExceeded` when a
  101st match exists; preserve success and output shape for at most 100 matches.
  Update the affected tool contract versions and active profile bindings.
  Done: exact-limit and overflow fixtures cover both actions; no partial success
  is returned, and all four family profiles bind the updated versions.
  **Completed (2026-11-25):** Both actions now return
  `ToolFault::LimitExceeded` before adding a 101st match; exactly 100 still
  returns the unchanged success shape. The descriptors document the bound and
  move to version 3; all four active family profiles bind those versions. A
  temporary-workspace regression covers exact and over-limit results across both
  actions and all four tool families.
  **Limitation:** a `Search` still skips a file whose bounded read fails; this
  task addresses match-count truncation only and does not claim exhaustive search
  across unreadable files.

### Q. Report skipped files in workspace text search

- [x] **IWS-122 | P0 | Report skipped workspace text files.** Depends: IWS-121.
  Owner: [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `Search` silently discards failures from its bounded UTF-8 file read, so a
  successful result can look exhaustive despite unreadable, invalid-UTF-8, or
  oversized files. Return a bounded skipped-file count, retain fail-closed
  traversal/match-limit behavior, and update the Search contract and active
  profile bindings.
  Done: readable matches retain their shape; deterministic invalid-UTF-8 and
  oversized-file fixtures report skipped files; over-limit matches remain an
  explicit fault; all four agent profiles bind the new Search contract.
  **Completed (2026-11-25):** Search now reports bounded-read `ReadFailed` and
  `LimitExceeded` cases in the required `skipped_file_count` field; traversal
  failures and over-100-match searches still fail without partial results.
  The Search result contract and all four family profile bindings are version 4.
  Temporary fixtures cover invalid UTF-8 and oversized files across all four
  catalogs; `Find` retains its existing result shape.

**Agent scope status (2026-11-25; rechecked):** IWS-117 through IWS-126 are
complete. IWS-017 depends on IWS-015, IWS-024 depends on IWS-012 and IWS-013,
and automation work IWS-074 depends on IWS-062 and IWS-064. No unblocked
Agent-only roadmap task remains; the next global P0, IWS-012, is a System task
outside this request. Do not bypass the listed dependencies or start gated work
without its required decision.

### R. Bound workspace tool serialization

- [x] **IWS-123 | P0 | Bound workspace JSON size checks during serialization.**
  Depends: IWS-001. Owner:
  [WorkspaceTools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `invoke_in` currently creates a full request `String` before rejecting
  requests over 64 KiB and a full result `Vec` before rejecting oversized
  results. Reuse the capped JSON-size writer already used by the SI tools.
  Done: request size checking stops at the 64 KiB cap before schema validation
  or tool execution, and result size checking stops at the cap before return.
  Exact-size values remain accepted, oversized values return
  `ToolFault::LimitExceeded`, and the four tool contracts/profile bindings
  remain unchanged.
  **Completed (2026-11-25):** Both checks now use `serialized_json_size`, which
  stops writing at the 64 KiB cap without building the full encoded request or
  result buffer. Regressions cover a 65,536-byte request/result at the exact
  limit and oversized values; the existing capped-writer test confirms later
  fields are not serialized after overflow. Tool versions and profile bindings
  remain unchanged.

### S. Bound MCP request arguments

- [x] **IWS-124 | P0 | Bound MCP request size before schema validation.**
  Depends: IWS-001, IWS-113. Owner:
  [MCP tool provider](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs).
  `McpToolProvider::invoke` validates and forwards requests without a serialized
  size bound. AgentRuntime limits proposed tool arguments to 65,536 bytes, but
  direct provider callers do not receive that guard. Apply the same cap before
  schema validation and remote dispatch.
  Done: exact-limit JSON is accepted; one-byte-over input returns
  `ToolFault::LimitExceeded` before schema validation or MCP dispatch. Test the
  size boundary without launching an MCP child.
  **Completed (2026-11-25):** MCP requests now use the capped JSON writer with a
  65,536-byte limit before schema validation or remote dispatch. The exact-limit
  request succeeds; a one-byte-over request returns `ToolFault::LimitExceeded`
  even against a rejecting schema. The deterministic unit test launches no MCP
  child.


### T. Count filtered workspace entries toward traversal bounds

- [x] **IWS-125 | P0 | Bound workspace enumeration including excluded entries.**
  Depends: IWS-001. Owner:
  [WorkspaceTools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `List` counts only visible result entries, while `Find` and `Search` count
  entries only after `WalkDir::filter_entry`; arbitrarily many excluded names
  can therefore bypass the 4,096-entry traversal bound. Count every inspected
  filesystem entry before filtering, preserve blocked-directory pruning and
  no-follow symlink behavior, and bound `List` scans as well.
  Done: when result limits are not exceeded, exactly 4,096 inspected entries can
  complete; the next entry returns `LimitExceeded` without partial results for
  List/Find/Search. Temporary fixtures cover all four tool sets, and active
  profile versions match the updated contracts.
  **Completed (2026-11-25):** List counts inspected entries before filtering;
  Find/Search use a bounded traversal that counts excluded entries before
  pruning blocked names/directories and does not follow symlinks. Added exact-
  and over-limit `.env-*` fixtures plus blocked-directory regressions. Bumped
  List/Find/Search contracts to versions 3/4/5 and updated their active family
  profile bindings.

### U. Keep workspace search excerpts truthful

- [x] **IWS-126 | P0 | Report truncated workspace search lines.** Depends:
  IWS-125. Owners: [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs)
  and the four active Agent profiles. Search matches the full line but returns
  only its first 512 Unicode scalar values without indicating truncation. Add a
  required per-match `text_truncated` boolean and version the result contract
  and profile bindings together.
  Done: exact-limit and longer ASCII/multibyte lines report false/true correctly;
  regex still matches the full line, malformed outcomes fail contract validation,
  and all active profiles bind the new contract version.
  **Completed (2026-11-25):** Search results now include the required
  `text_truncated` flag; the version-6 result schema and all four active family
  profiles match. Focused fixtures cover short, exact-limit multibyte,
  over-limit multibyte, and late-in-line matches across all four tool sets.

### V. Expose workspace search match locations

- [x] **IWS-127 | P0 | Place workspace search excerpts around the match.**
  Depends: IWS-126. Owner:
  [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  Version-6 Search reports that an excerpt is truncated but always returns the
  line prefix, so a late regex match may not appear in the evidence. Return a
  bounded excerpt positioned around the first match when possible, plus
  zero-based Unicode-scalar offsets for the match and excerpt and the match
  length. Define truncation as omitted line content and bump the Search contract
  and active profile bindings together.
  Done: late ASCII/multibyte matches are visible and accurately located; exact
  512-character, over-limit, and longer-than-excerpt matches have deterministic
  offsets/lengths and truncation status. Full-line regex matching, search bounds,
  skipped-file reporting, and all four family catalogs remain compatible.
  **Completed (2026-11-25):** Search now returns a bounded excerpt around the
  first match where possible, with zero-based Unicode-scalar `match_start`,
  `match_length`, and `text_start`; `text_truncated` reports omitted content
  before or after the excerpt. The Search result contract and all four active
  family profile bindings are version 7. Tests cover late multibyte matches,
  exact/over 512-character lines, long matches, schema bounds, and all four
  catalogs. No search authority, traversal behavior, dependency, lockfile, or
  kernel specification changed.

### W. Bound aggregate workspace search reads

- [x] **IWS-128 | P0 | Bound total workspace Search bytes.** Depends: IWS-001.
  Owner: [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  Search caps each file at 1 MiB and traversal at 4,096 entries, but a no-match
  query can still read almost 4 GiB. Enforce a 16 MiB aggregate content-read
  budget and fail without returning partial results.
  Done: an exact-budget scan completes; further readable content returns
  `LimitExceeded`; invalid-UTF-8 and oversized files retain skipped-file
  reporting; all active family profile bindings match Search version 8.
  **Completed (2026-11-25):** Search counts aggregate bytes read across the full
  traversal, including invalid UTF-8 that is skipped, and returns
  `LimitExceeded` without partial results when the 16 MiB budget would be
  exceeded. Oversized files remain skipped; the Search descriptor and all four
  active family profile bindings are version 8.

### X. Reject ambiguous MCP tool discovery

- [x] **IWS-129 | P0 | Reject duplicate MCP discovery names.** Depends: IWS-001.
  Owner: [MCP tool provider](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs).
  `bind_allowed_tools` collects discovered remote tools into a name-keyed map;
  duplicate server names silently overwrite one another before the approved
  schema is checked. Reject ambiguous discovery rather than binding whichever
  duplicate happens to be retained.
  Done: duplicate names fail even when one schema matches; unique allowlisted
  bindings and schema-drift rejection remain unchanged. Test local MCP `Tool`
  values without launching a server.
  **Completed (2026-11-25):** `bind_allowed_tools` now returns
  `DuplicateRemoteToolName` when the server advertises any duplicate tool name,
  before schema binding. The regression reproduces the former overwrite with a
  mismatched duplicate followed by the approved schema; unique bindings and
  schema-drift rejection retain their existing behavior. No server activation,
  tool allowlist, or kernel specification changed.

### Y. Return every bounded workspace Search occurrence

- [x] **IWS-131 | P1 | Return every workspace Search occurrence.** Depends:
  IWS-127, IWS-128. Owner:
  [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  Search returned only the first regex occurrence per line. Emit one result per
  non-overlapping occurrence while preserving the bounded excerpt and Unicode-
  scalar locations; retain the 100-result all-or-error cap and update active
  profile bindings with the descriptor version.
  Done: repeated same-line ASCII/Unicode matches are all returned at accurate
  offsets across all four families; exactly 100 occurrences succeed, 101
  returns `LimitExceeded` without partial results, and profile bindings match
  descriptor version 9.
  **Completed (2026-11-25):** Search now returns each non-overlapping occurrence
  on a matching line with the existing result shape and excerpt bounds. The
  100-result limit applies across all occurrences. Search and all four active
  family profile bindings are version 9.

### Z. Reject ambiguous MCP tool result content

- [x] **IWS-132 | P1 | Reject ambiguous MCP text results.** Depends: IWS-001.
  Owner: [MCP tool provider](../IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs).
  When structured content is absent, `invoke` selects the first text block and
  ignores any later blocks. Require exactly one text block for the JSON-text
  fallback while preserving structured-content behavior.
  Done: one text block remains accepted; empty or multiple/mixed blocks return
  `InvalidResult` without passing partial content to schema validation. Test
  local MCP content values; do not launch a server or change allowlists.
  **Completed (2026-11-25):** The JSON-text fallback now requires exactly one
  text block. Empty content and multiple/mixed blocks return `InvalidResult`;
  a single JSON text block remains accepted, and the structured-content path is
  unchanged. Tests cover empty content, multiple text blocks, and mixed text/
  image blocks. No server, schema, allowlist, or profile binding was changed.

### AA. Improve bounded shell execution ergonomics //DeepSeek-V4-flash

- [x] **IWS-133 | P1 | Improve bounded shell execution ergonomics.** Depends: //DeepSeek-V4-flash
  IWS-048. Owner: //DeepSeek-V4-flash
  [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs). //DeepSeek-V4-flash
  The shell action hard-failed on any stream over 16 KiB, offered no bounded //DeepSeek-V4-flash
  timeout or confined working-directory choice, discarded partial output when //DeepSeek-V4-flash
  the 30-second budget expired, and required `pwsh` to be installed. Add bounded //DeepSeek-V4-flash
  `cwd`/`timeout_ms` request fields, retain a bounded output prefix with explicit //DeepSeek-V4-flash
  truncation flags instead of failing the whole call, report `timed_out` and //DeepSeek-V4-flash
  `duration_ms`, fall back to Windows PowerShell, and keep a cleared, //DeepSeek-V4-flash
  allowlisted environment. //DeepSeek-V4-flash
  Done: request/result contracts are version 3 with matching active profile //DeepSeek-V4-flash
  bindings; timeout expiry returns partial output; unconfined/blocked `cwd` //DeepSeek-V4-flash
  values fail before spawn; focused `iws-agent-tools` tests and formatting pass. //DeepSeek-V4-flash
  **Completed (2026-11-26):** Shell now accepts optional `cwd` (confined to the //DeepSeek-V4-flash
  approved workspace) and `timeout_ms` (1000-120000 ms, default 30000). Output //DeepSeek-V4-flash
  over the declared bound is truncated to an encodable prefix and flagged with //DeepSeek-V4-flash
  `stdout_truncated`/`stderr_truncated`; timeout expiry kills the process, //DeepSeek-V4-flash
  drains what was captured, and returns `timed_out` with a null exit code. //DeepSeek-V4-flash
  Windows tries `pwsh` then `powershell.exe`, and the child receives only the //DeepSeek-V4-flash
  documented environment allowlist. The four active family manifests bind //DeepSeek-V4-flash
  version 3. The operator also enabled `allow_shell` for the Copilot agent in //DeepSeek-V4-flash
  all six live `deployment.*.toml` profiles; the Claude/Codex/Grok grants and //DeepSeek-V4-flash
  both `examples/` templates remain default-deny. //DeepSeek-V4-flash

### AB. Bound injected workbench prompt segments

- [x] **IWS-143 | P1 | Enforce Agent prompt-segment limits on workbench data.** Depends: none. Owner: [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  Workbench input is encoded into an untrusted user prompt segment. Validate raw
  input before encoding, then validate the rendered segment and role after
  workbench metadata is injected. Keep standalone and runtime paths consistent.
  Done: oversized raw input and a 64 KiB input that expands past the
  per-segment limit are rejected as `AGENT_INPUT_MESSAGE_LIMIT` before model
  invocation. Test both byte boundaries with a local mock backend.
  **Completed (2026-11-26):** `AgentObject` now rejects oversized raw workbench
  input before JSON encoding, then checks the rendered workbench segment and
  role after metadata injection. This closes the standalone path's gap while
  keeping the runtime path's existing 64 KiB segment contract. Regression tests
  cover raw input above 64 KiB and exact-64-KiB input whose JSON framing would
  push the rendered segment past the limit; neither reaches the backend.

### AC. Explain workspace Find truncation

- [x] **IWS-145 | P1 | Disclose workspace Find stop reasons.** Depends:
  IWS-121, IWS-123, IWS-125. Owner: [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs)
  and the four active Agent profiles. Bounded Find results currently expose
  only `truncated`, unlike Search which identifies the stopping budget. Add a
  required `stopped_because` value (`complete`, `matches`, `entries`, or
  `bytes`), version the result contract and update the active bindings.
  **Completed (2026-11-27):** Find now returns the same
  `stopped_because` enum as Search. Its result schema requires
  `complete`, `matches`, `entries`, or `bytes`; contract version 6 is bound by
  all four active family profiles. Tests validate actual complete/truncated
  results and reject missing/unknown reasons. Traversal, matching, permissions,
  and truncation behavior are unchanged.
  Done: actual and malformed Find results validate against the versioned schema;
  all four active profiles bind the new version.

### AD. Verify workspace Find byte truncation

- [x] **IWS-146 | P1 | Verify workspace Find byte-budget truncation.** Depends:
  IWS-145. Owner:
  [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  IWS-145 added the `bytes` stop reason, but the Find regression covered complete
  and match-limited results only. Add a temporary-workspace case that reaches the
  serialized match-array byte budget before the match cap.
  Done: all four workspace tool sets return schema-valid bounded partial results
  with `truncated=true` and `stopped_because=bytes`; the complete serialized
  result remains within 64 KiB.
  **Completed (2026-11-27):** Added a 180-file temporary-workspace regression
  whose long filenames hit the Find match-array byte budget before 200 matches.
  Claude, Codex, Copilot, and Grok tool sets all report `bytes`, validate against
  the Find result schema, and remain within the 64 KiB response bound. No runtime
  behavior or tool/profile version changed.

### AE. Confine trusted disk instructions to their workspace

- [x] **IWS-147 | P1 | Reject Agent instruction files outside the selected workspace.** Depends: IWS-001. Owner: [instruction loader](../IWS_Agent/IWS_IPP_Agent_core/src/instruction_pointer.rs).
  `load_instructions` follows a fixed relative path but does not check the
  canonical target. A symlink can resolve outside the selected workspace, and
  loaded bytes are tagged `TrustedInstructions`. Canonicalize the workspace
  and file, reject resolved paths outside the workspace before reading, and
  preserve the existing UTF-8/size contract.
  Done: an external resolved target returns an explicit permission error;
  in-workspace instructions remain bounded and load normally. Test containment
  and loader behavior without changing prompt authority or reload semantics.
  **Completed (2026-11-27):** `load_instructions` now canonicalizes the selected
  workspace and instruction target, rejects targets outside the workspace with
  `PermissionDenied` before opening them, and retains the regular-file,
  nonempty UTF-8, and 65,536-byte checks. The new regression checks canonical
  in-workspace and external paths; the existing disk-instruction test confirms
  a valid in-workspace prompt is still loaded and used as trusted instructions.
  No prompt authority, reload behavior, dependency, profile, or specification
  changed. The check does not claim race-free protection against a concurrent
  local filesystem replacement between canonicalization and opening.

### AF. Reject dangling workspace write targets

- [x] **IWS-148 | P0 | Reject writes through dangling workspace symlinks.**
  Depends: IWS-001. Owner: [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `WorkspaceTools::path` uses `Path::exists`, which follows symlinks and reports
  a dangling symlink as absent; `Write` can then treat its lexical path as a new
  in-workspace file and create through the external link. Use symlink-aware
  entry metadata and reject unresolved links before opening. Preserve normal
  in-workspace creation and overwrite behavior; do not claim race-free protection
  against concurrent filesystem replacement.
  Done: a dangling link to an absent external target returns an explicit fault
  and does not create that target; normal missing-file and existing-file writes
  remain compatible. Run the focused Agent-tools tests and record any platform
  limitation on symlink fixtures.
  **Completed (2026-11-27):** `creating` path resolution now uses
  `symlink_metadata`; existing entries must canonicalize before containment,
  so dangling links fail with `PermissionDenied` instead of reaching
  `Write`'s create/truncate open. Ordinary in-workspace overwrites and missing
  file creation retain their behavior. The regression test checks the external
  target remains absent when symlink creation is available.
  **Limitation:** Windows denied the test's symlink creation with
  `ERROR_PRIVILEGE_NOT_HELD` (1314), so that assertion was not exercised here;
  no privilege escalation was attempted. The check is not race-free against a
  concurrent local filesystem replacement.

### AG. Abort cancelled shell capture readers

- [x] **IWS-149 | P1 | Abort detached shell capture tasks on invocation drop.**
  Depends: IWS-001. Owner:
  [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `WorkspaceTools::shell` owns stdout/stderr reader tasks, but dropping their
  Tokio join handles detaches them. An Agent timeout/cancellation can drop the
  shell invocation while a descendant retains an inherited pipe, leaving a
  reader task pending without bound. Guard both reader handles and abort any
  unfinished task on drop; preserve existing process timeout and side-effect
  semantics.
  Done: a deterministic Tokio test drops the guard and observes both pending
  readers terminate; focused and full Agent-tools tests pass.
  **Completed (2026-11-27):** Added `ShellCaptureTasks`, which owns both pipe
  readers and aborts unfinished tasks when the shell invocation is dropped.
  Normal capture, bounded draining, and process termination behavior are
  unchanged. The regression observes both pending readers terminate after
  dropping the guard.

### AH. Pin disk instruction byte-boundary behavior

- [x] **IWS-150 | P1 | Verify disk instruction byte-limit boundary.** Depends:
  IWS-147. Owner: [instruction loader](../IWS_Agent/IWS_IPP_Agent_core/src/instruction_pointer.rs).
  `load_instructions` already reads at most the configured prompt byte limit
  plus one byte, but its disk-file boundary lacks a direct regression. Add a
  temporary-workspace case that accepts exactly 65,536 bytes of valid UTF-8
  and rejects 65,537 bytes as `InvalidData`. Do not change prompt authority,
  size policy, or loader behavior.
  Done: the exact-limit multi-byte UTF-8 prompt loads unchanged, and the
  one-byte-over prompt is rejected without invoking a model.
  **Completed (2026-11-27):** The new temporary-workspace regression loads a
  65,536-byte multibyte UTF-8 instruction unchanged and rejects a 65,537-byte
  instruction with `InvalidData`. No runtime behavior or prompt authority
  changed.

### AI. Terminate cancelled Windows shell descendants

- [x] **IWS-151 | P1 | Terminate Windows shell descendants after cancellation.**
  Depends: IWS-149. Owner:
  [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  Dropping the `run_in_terminal` future lets Tokio kill the shell process but
  can leave a Windows descendant running, especially while it holds inherited
  output pipes. Keep process ownership in a supervised task and signal it when
  the invocation is dropped; use the existing bounded tree cleanup for active
  processes and inherited-pipe drains. Preserve timeout results; do not claim
  that completed side effects are rolled back.
  Done: a temporary Windows fixture's descendant cannot create its delayed
  marker after invocation cancellation; normal shell timeout behavior and
  bounded reader cleanup still pass.
  **Completed (2026-11-27):** Shell execution now runs in a supervised task.
  Dropping the invocation signals the supervisor, which invokes the existing
  bounded process-tree cleanup while the shell is active or while inherited
  pipes are draining. Added a Windows regression that cancels a shell after its
  child starts and verifies the child cannot write its delayed marker. Normal
  timeout and result contracts are unchanged.

### AJ. Keep workspace serialization through shell cleanup

- [x] **IWS-152 | P1 | Keep workspace operations serialized through shell cancellation cleanup.**
  Depends: IWS-151. Owner:
  [workspace tools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `invoke_in` holds the workspace lock in the caller's future while a cancelled
  shell continues in a detached supervisor. Transfer an owned guard so another
  file or shell tool call cannot overlap that cleanup.
  Done: a regression confirms the lock remains unavailable after caller
  cancellation until the supervisor finishes; normal shell results and timeout
  behavior remain unchanged.
  **Completed (2026-11-27):** The cancelled-shell regression reproduced the
  premature lock release before the fix. Shell execution now transfers an owned
  workspace lock to its detached supervisor, retaining serialization until the
  supervisor returns. Shell results and timeout behavior are unchanged.

### AK. Reject blank successful turn envelopes

- [x] **IWS-153 | P1 | Reject blank successful turn envelopes.** Depends: none.
  Owner: [turn envelope](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs).
  `TurnEnvelope::is_valid` currently accepts whitespace-only assistant content
  for `completed` and `escalated` outcomes. Keep the persisted/API success
  boundary consistent with the Agent's final-content contract.
  Done: construction and validation reject blank successful content while
  preserving nonempty success and existing failure semantics. Test
  `iws-agent-history`.
  **Completed (2026-11-27):** `TurnEnvelope::is_valid` now rejects blank or
  whitespace-only assistant content for both successful statuses. Constructor
  and direct-validation regressions cover `completed` and `escalated` outcomes,
  blank and nonempty content; failure semantics remain unchanged.

### AL. Align turn-envelope validation with history persistence

- [x] **IWS-160 | P1 | Reject malformed and unpersistable turn messages.** Depends: IWS-153.
  Owners: [turn-envelope contract](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs)
  and [SQLite history boundary](../IWS_System/IWS_System_utility/src/audit.rs).
  Envelope validation currently accepts message identities and bounds rejected
  by the history writer, while derived `SessionId` deserialization bypasses its
  parser. Align the public contract and persistence limits without changing valid
  envelope JSON.
  Done: invalid session/message IDs, oversized content, out-of-range timestamps,
  and inconsistent error/message content are rejected; exact boundaries remain
  valid and the SQLite writer uses the shared limits.
  **Completed (2026-11-27):** `SessionId` deserialization now uses parser
  validation; envelopes reject invalid message IDs, oversized content,
  out-of-range timestamps, and inconsistent error/message text. Exact limits
  remain valid, the valid JSON string representation is unchanged, and SQLite
  uses the shared message ID/content limits.

### AM. Bound persisted turn-diagnostics reads

- [x] **IWS-161 | P1 | Bound per-session turn-diagnostics reads.** Depends: IWS-160.
  Owners: [Agent history contract](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs),
  [SQLite history store](../IWS_System/IWS_System_utility/src/audit.rs), and
  [diagnostics endpoint](../IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs).
  The diagnostics query currently materializes every trace in a session although
  the browser loads at most 100 messages. Pass a bounded limit through the API
  and history store, select the newest traces, and return them chronologically.
  Done: exact and overflow fixtures prove the row bound and ordering; the browser
  requests its 100-message window; older persisted traces remain stored.
  **Completed (2026-11-27):** The history/API boundary now accepts limits from
  1 through 500; the browser defaults to 100, matching its message window.
  SQLite selects the newest requested traces by timestamp and sequence, then
  returns them chronologically. A temporary database regression covers same-
  timestamp ordering, recent-page selection, and invalid limits. Older records
  remain stored; no schema migration or deletion was needed.

### AN. Clarify workbench capability and context boundaries

- [x] **IWS-162 | P1 | Distinguish tool exposure from selected workbench input.**
  Depends: IWS-001. Owner:
  [Agent prompt assembly and tests](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  The trusted prompt says an attached workbench is "not exposed to agents" even
  when its explicitly selected input is separately passed to the model as
  untrusted user content. Clarify that the flag describes capability exposure
  at turn admission, that selected input remains untrusted, and that it grants
  no tool authority. Preserve the existing input-delivery behavior.
  Done: a deterministic fixture proves the capability state is clear, the
  selected value is absent from trusted instructions, and it appears only in
  the untrusted user-content segment; tool invocation still requires current
  offers and authorization.
  **Completed (2026-11-27):** Agent prompt assembly now identifies the capability
  as exposed or not exposed at turn admission, describes selected input as
  separate untrusted user content, and states that input grants no authority.
  It also keeps tool invocation tied to current-round offers and authorization.
  The input is still delivered through the same untrusted prompt segment.

**Agent scope status (2026-11-27; after IWS-161):**
The Log contains no entries for IWS-134 through IWS-142; treat those tasks as
undocumented, not as verification evidence. IWS-145 updated Find to v6 and its
four active profile bindings; IWS-146 added byte-budget truncation coverage;
IWS-147 confined trusted disk instructions to their canonical workspace;
IWS-148 rejects dangling symlink write targets; IWS-149 aborts detached shell
capture readers when their invocation is dropped; IWS-150 verifies the disk
instruction byte boundary; and IWS-151 supervises cancelled shell invocations
for bounded Windows process-tree cleanup. IWS-152 retains the workspace lock
through that detached cleanup. No other unlogged source behavior is claimed as
verified by these entries.

IWS-151 and IWS-152 are completed, local Agent-tools behavior fixes; IWS-153
adds a history/API boundary check for blank successful outcomes; IWS-154/155
defer structured-output acceptance across the Agent completion gate and provider
adapter; IWS-156 reports known tool-result rejection to the volatile turn
observer; IWS-157 admits standalone model requests through TurnControl and
exposes their in-flight `Interpreting` state; IWS-158/159 reject whitespace-only
Agent and model tool-call IDs; IWS-160 aligns turn-envelope and SQLite message
bounds while validating deserialized session IDs; and IWS-161 limits diagnostics
reads to a bounded, recent page without deleting older traces. No other
unchecked Agent-owned roadmap task is actionable without bypassing a dependency
or approval gate.
IWS-017 is blocked by IWS-015;
IWS-018 depends on IWS-017; IWS-042 depends on IWS-018 and completed IWS-034.
IWS-014 depends on IWS-013 and an unresolved lifecycle decision; IWS-020
retains its history-sharing decision and dependencies; IWS-024 depends on
IWS-012, IWS-013, and IWS-019.
IWS-035/036 and IWS-038/039 remain gated; IWS-074 depends on IWS-062/IWS-064;
IWS-069/070 await IWS-062; and IWS-071 retains its listed IPP, audit, and
Arsenal prerequisites. The next global P0, IWS-012, is System-owned and outside
this request. Do not bypass dependencies or approval gates. The generated
tool-catalog snapshot remains System-written; it was not manually edited or
refreshed through side-effecting startup.

The 2026-11-26 reviews of AgentRuntime/AgentObject limits, prompt assembly,
instruction loading, workbench context, and tool authorization remain historical
evidence for those checks. The 2026-11-27 work closed the Find truncation-reason
and byte-budget evidence gaps, confined disk instructions, rejected static
dangling-link workspace writes, added bounded Windows process-tree cleanup after
shell cancellation, retained the workspace lock until the detached shell
supervisor returned, rejected blank successful turn envelopes, and synchronized
standalone model-request admission with the `Interpreting` state. A general
Edit-mode capability filter remains unready: the current tool contract does not
distinguish shell execution from workspace writes, so a name-based rule would
need a separate contract decision.

### AO. Reject whitespace-only workspace tool scopes

- [x] **IWS-163 | P1 | Reject whitespace-only workspace tool scopes.** Depends: none. Owner: [WorkspaceTools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `WorkspaceTools::invoke_in` rejects empty and oversized scope IDs but accepts
  all-whitespace values, unlike the Agent core boundary. Reject a trimmed-empty
  scope before request serialization or tool execution.
  Done: whitespace-only scopes return the existing `LimitExceeded` fault without
  a permitted write side effect; valid/default scopes and the 256-byte cap remain
  unchanged.
  **Completed (2026-11-28):** `invoke_in` now rejects all-whitespace scopes
  before request serialization. A write-enabled regression verifies the
  existing `LimitExceeded` fault and confirms no file is created; valid scopes
  and the 256-byte cap are unchanged.

### AP. Preserve steering accepted at the final stop gate

- [x] **IWS-164 | P1 | Deliver steering accepted during the final stop gate.** Depends: IWS-057, IWS-060. Owner: [Agent control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `steer` can return success while the final readiness/stop check is awaiting,
  but a `Complete` result currently ends the turn and clears queued text without
  another model round. Keep this local loop behavior separate from IWS-024's
  registry and API prerequisites.
  Done: deterministic coverage proves accepted steering is passed only as
  untrusted user content in a subsequent bounded model round; terminal completion
  atomically rejects later steering; when no round budget remains, the turn does
  not report success. No accepted input is silently dropped or leaked to a later
  turn.
  **Completed (2026-11-28):** `TurnControl::complete_if_no_pending_steering`
  now checks the steering queue and commits `Completed` under the same lock order
  as `steer`. Accepted input is delivered as untrusted user content on another
  bounded model round; draining steering invalidates an earlier completion-tool
  result. If no round remains, the turn returns `AGENT_STEP_BUDGET`. Deterministic
  delayed-stop tests cover delivery, completion-time rejection, and exhausted
  round budget.

### AQ. Reject steering after accepted cancellation

- [x] **IWS-165 | P1 | Reject steering after accepted cancellation.** Depends: IWS-057, IWS-060. Owner: [Agent control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  `cancel()` records cancellation while the active workflow remains nonterminal,
  but `steer()` checks only activity and terminal state. It can therefore report
  accepted input after cancellation, even though turn settlement discards it.
  Done: cancellation-before-steering returns `AGENT_CANCELLED` and leaves the
  queue unchanged; the existing lifecycle lock gives concurrent cancel/steer
  calls one ordering. No queued steering is accepted after cancellation.
  **Completed (2026-11-28):** `TurnControl::steer` now checks the cancellation
  flag under the lifecycle transition lock and returns `AGENT_CANCELLED` before
  queue insertion. The regression reproduces the previous `Ok(())` response and
  verifies that no steering is queued. Existing inactive/terminal error behavior
  remains covered.

### AR. Bound persisted turn-diagnostics records

- [x] **IWS-166 | P1 | Bound serialized turn-diagnostics records.** Depends: IWS-161. Owners: [history contract](../IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs) and [SQLite store](../IWS_System/IWS_System_utility/src/audit.rs).
  `record_turn_diagnostics` serializes an unrestricted JSON value into an
  unbounded buffer, and recent-row limits do not bound an individual stored row.
  Add a 65,536-byte serialized-diagnostics cap before persistence and reject
  oversized stored rows before materializing or decoding their BLOBs. Validate
  the diagnostic message ID against the existing history limits.
  Done: exact-limit records persist and load; one-byte-over records are rejected
  without insertion; oversized legacy rows fail explicitly before BLOB decoding;
  ordinary recent-page ordering and limits remain unchanged.
  **Completed (2026-11-28):** SQLite stores now serialize diagnostic JSON through
  a 65,536-byte writer cap and reject blank or over-limit message IDs. Reads use
  SQLite `length()` to exclude oversized legacy BLOBs from application-level
  materialization; such rows return `HistoryError::Unavailable`. Exact-limit,
  one-byte-over, invalid-ID, legacy-row, round-trip and recent-order tests pass.
  Oversized snapshots remain best-effort diagnostics failures and do not change
  the turn result. With 500 rows still permitted, the theoretical page maximum
  is 32 MiB.

### AS. Retain workspace serialization through cancelled file work

- [x] **IWS-167 | P1 | Keep workspace serialization until blocking file work exits.** Depends: none. Owner: [WorkspaceTools](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs).
  `invoke_in` currently holds a borrowed workspace mutex guard while awaiting
  `spawn_blocking`; cancelling the Agent drops that guard although the blocking
  filesystem operation may continue. Move an owned guard into the worker.
  Done: a deterministic cancellation test proves the lock stays held until the
  worker exits and is released afterward; normal results and shell cleanup
  behavior remain unchanged.
  **Completed (2026-11-28):** `run_locked_blocking` now moves an owned guard
  into the blocking worker. The regression proves cancellation cannot permit an
  overlapping workspace operation before that worker exits.

### AT. Keep steered intermediate responses outside final validation

- [x] **IWS-168 | P1 | Defer final-response validation until steering settlement.** Depends: IWS-164. Owner: [Agent control loop](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs).
  Final schema/content validation currently runs before the final-stop-gate
  completion commit checks for queued steering. If steering reopens the turn,
  the preceding response is intermediate and need not satisfy the final schema.
  Done: accepted steering resumes on a bounded round despite invalid or blank
  intermediate content; a final invalid response still fails without transiently
  reporting `Completed`.
  **Completed (2026-11-28):** Final response validation now runs before the
  terminal state commit, with steering and cancellation rechecked under the
  lifecycle locks. A steering update during validation causes another bounded
  round; invalid terminal output remains a failure without transiently reporting
  `Completed`. Delayed-stop regressions cover schema-invalid and blank
  intermediate content, and a synchronized race test covers steering arriving
  during validation.

### AU. Parse reasoning-effort options without copying arbitrary payloads

- [x] **IWS-169 | P1 | Parse reasoning-effort options without cloning payload JSON.** Depends: none. Owner: [AgentObject](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs).
  `process_with_control_inner` clones the full caller-supplied JSON value under
  `reasoning_effort` before deserializing a fixed five-value enum. Parse the
  borrowed string directly, preserve null/valid/invalid behavior, and avoid an
  extra unbounded allocation before model invocation.
  Done: all five lowercase values remain accepted, null remains omitted, other
  shapes/values return `AGENT_REASONING_EFFORT_INVALID` before backend invocation,
  and parsing does not clone or serialize the input value.
  **Completed (2026-11-28):** `AgentObject` now matches the five declared
  lowercase strings directly from `&Value`; null remains omitted and invalid
  values keep `AGENT_REASONING_EFFORT_INVALID`. Added coverage for every enum
  variant, invalid JSON shapes/case, a 1 MiB invalid string, null, and rejection
  before backend invocation. The caller's input `Value` is already allocated;
  this removes only the Agent-side clone.

### AV. Encode Agent audit event identities unambiguously

- [x] **IWS-170 | P1 | Disambiguate Agent audit event identity fields.** Depends: IWS-017, IWS-018. Owner: [audit event IDs](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs).
  Tool and model-round audit IDs currently concatenate variable-length identity
  strings with NUL separators, while accepted identifiers may contain embedded
  NULs. Encode each identity field with an explicit length before hashing.
  Done: distinct invocation/correlation tuples produce distinct encoded inputs
  for both event-ID builders; audit payloads and event schemas remain unchanged.
  **Completed (2026-11-28):** Both builders now hash each identity field as its
  byte length followed by its bytes. A deterministic regression reproduces the
  prior collision and verifies distinct IDs for tool and model-round events.

### AW. Pin the Agent tool-result trust gate

- [x] **IWS-171 | P1 | Keep untrusted tool-result declarations fail-closed.** Depends: IWS-002. Owners: [tool binding validation](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs) and [control-loop tests](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs).
  Existing validation rejects a tool-bearing manifest without `tool_results`;
  add a focused regression proving the binding fails before model or tool
  execution and settles the turn as failed.
  Done: the invalid declaration returns `AGENT_TOOL_BINDING_INVALID`, while
  normal tool-bearing fixtures remain accepted.
  **Completed (2026-11-28):** Added a regression that removes the untrusted
  `tool_results` declaration and confirms configuration validation fails, the
  runtime returns `AGENT_TOOL_BINDING_INVALID`, the turn settles `Failed`, and
  neither the model backend nor a tool provider is invoked. Runtime behavior
  and kernel specifications are unchanged.

### AX. Contain tool-provider panics at the Agent boundary

- [x] **IWS-172 | P1 | Settle unwinding tool-provider panics as unknown.** Depends: IWS-017. Owner: [tool routing](../IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs).
  `ToolProvider::invoke_in` may unwind after `Started` is durably recorded;
  unwinding the Agent loop skips pending-outcome finalization and returns no
  typed Agent fault. Contain only unwinding panics from the provider invocation
  future, append `OutcomeUnknown` without propagating the panic payload, notify
  the observer with a bounded error-code result, and fail the turn.
  Done: a scripted provider panic returns `AGENT_TOOL_PROVIDER_PANICKED`,
  settles `Failed`, and appends exactly one `OutcomeUnknown` after `Started`;
  no panic payload reaches the model or audit. Existing cancellation, timeout,
  and ordinary provider-error behavior remain unchanged; no claim that an
  accepted side effect stopped.
  **Completed (2026-11-29):** The invocation boundary already caught unwinds;
  strengthened the fixture to panic from an overridden `invoke_in` after a
  yield, while direct `invoke` returns a distinct error. It verifies the typed
  fault, failed state, one `OutcomeUnknown` after `Started`, code-only observer
  and audit evidence, and no subsequent model round. The standard panic hook
  may still write its diagnostic to stderr; this does not suppress an already
  accepted provider side effect.

### Integration Checkpoints

| Checkpoint | Evidence required before advancing |
| --- | --- |
| Local System | One side-effect-free validation path; isolated startup, readiness, drain and restore; no key values in artifacts; migration and concurrent mutation tests. |
| Arsenal and Spear | Versioned package/catalog references; default-off and denied dispatch tests; bounded offline OCR fixture or explicit prerequisite blocker; no implied live Spear capability. |
| Agent Automations | Manual run and correlated history; durable terminal outcomes during timeout, duplicate and crash fixtures; no auto-replay or silent authority expansion. |
| IPP release | Profile evidence register plus focused and workspace checks; fixtures for applicable invariants and selected supplements. Gated work stays gated; progress is not itself conformance. |

### Milestone completion rules

- After A/B changes affecting composition: run the relevant combined package
  tests, then a workspace test checkpoint and isolated four-family offline smoke.
- After C/UI integration: verify API errors, authentication, session switching,
  cancellation and any approved resume flow; check desktop and narrow layouts.
- After SI/Arsenal work: verify opt-in catalogs, denied actions, schema drift,
  resource bounds and unchanged temporary corpus inputs.
- Before claiming IPP conformance: revisit **I1-I21**, Appendix A and every
  applicable AGT/LLM/FLW obligation. Keep unsupported/conditional items visible.
- Before marking the roadmap exhausted: review gated items and split deferred
  epics. "Blocked" and "not selected" do not mean "implemented."

## Log

- 2026-11-14 (roadmap survey): Read the kernel instructions, IPP v0.3.0 core
  architecture/guardrails/settlement/recall/construction/invariants, all three
  supplements, Arsenal framework, SL v3.0.9 requirements and Lean scope.
  Surveyed the active Agent, IPP, LLM, System/storage, UI, advanced tools,
  SI file-map boundary and Spear documentation. Replaced "No outstanding items"
  with 47 prioritized, dependency-linked tasks, acceptance checks and explicit
  approval gates for larger changes. Preserved the prior implementation log.
- Verification for this update: documentation-only; no Rust/UI tests, live model
  calls, server startup, SI builds or corpus/database mutations were performed.
  A PowerShell documentation check passed: 47 unique task IDs, no unknown task
  references or dependency cycles, all relative links resolve, and all six
  historical verification entries remain.
  Existing test counts below are historical, not reverified by this survey.
  Next task: IWS-001; then the earliest ready P0 task.

- 2026-11-11: Centralized timeout, cancellation, and terminal workflow-state
  handling in `TurnControl::run_bounded`; both the agent control loop and
  standalone `AgentObject` calls now use it. Standalone calls return
  `AGENT_TIMEOUT` or `AGENT_CANCELLED` as appropriate, and truncated/refused
  responses do not mark the turn completed. Added regression tests for timeout
  and cancellation during an in-flight backend call.
- Verification: `cargo test --manifest-path 'D:\20261016 Information Welfare
  System\Cargo.toml' -p iws-agent-core` passed (7 tests); `cargo fmt
  --manifest-path 'D:\20261016 Information Welfare
  System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check` passed.
- 2026-11-12: Standalone `AgentObject` calls now use the control loop's
  total-token budget. Prompt size is reserved before the output limit is set,
  and reported or fallback usage is checked against the budget. Added regression
  coverage for prompt-aware output limits, the default budget, exhausted prompts,
  and backend-reported overruns.
- Verification: `cargo test --manifest-path 'D:\20261016 Information Welfare
  System\Cargo.toml' -p iws-agent-core` passed (10 tests); `cargo fmt
  --manifest-path 'D:\20261016 Information Welfare
  System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check` passed.
- 2026-11-12: Human-input tool outcomes now leave the turn in the terminal
  `escalated` workflow state instead of being overwritten as `completed`.
  Bounded runs reset reused controls before admission and preserve explicit
  terminal outcomes. Added regression coverage for escalation and a later
  successful run using the same control.
- Verification: `cargo test --manifest-path 'D:\20261016 Information Welfare
  System\Cargo.toml' -p iws-agent-core` passed (11 tests); `cargo fmt
  --manifest-path 'D:\20261016 Information Welfare
  System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check` passed.
- 2026-11-13: `AgentRuntime` now checks caller-supplied prompt segments against
  the manifest's `untrusted_inputs` before invoking the model. Undeclared
  untrusted sources fail with `AGENT_PROMPT_TRUST_CONTRACT_MISMATCH`; regression
  coverage confirms the backend is not called. No IPP specification supplement
  changes were needed.
- Verification: `cargo test --manifest-path 'D:\20261016 Information Welfare
  System\Cargo.toml' -p iws-agent-core` passed (12 tests); `cargo fmt
  --manifest-path 'D:\20261016 Information Welfare
  System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check` passed.
- 2026-11-14: The shared workspace file reader now handles extreme line-range
  values without overflow; line-count arithmetic saturates and conversions are
  bounded to `usize`. Added a public-tool regression test for `end_line = u64::MAX`.
  No IPP specification supplement changes were needed.
- Verification: `cargo test --manifest-path 'D:\20261016 Information Welfare
  System\Cargo.toml' -p iws-agent-tools` passed (5 tests); `cargo fmt
  --manifest-path 'D:\20261016 Information Welfare
  System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check` passed.
- 2026-11-14: The MCP tool provider now starts its call deadline before waiting
  for the shared service lock, so lock contention and the remote tool call share
  one bounded timeout. Added regression coverage for lock contention. No IPP
  specification supplement changes were needed.
- Verification: `cargo test --manifest-path 'D:\20261016 Information Welfare
  System\Cargo.toml' -p iws-agent-mcp` passed (3 tests); `cargo fmt
  --manifest-path 'D:\20261016 Information Welfare
  System\IWS_Agent\IWS_IPP_Agent_mcp\Cargo.toml' -- --check` passed.
- 2026-11-14: Began IWS-001. Read the workspace manifest, runbook, implementation
  report, required kernel specifications, Agentic supplement, and focused Agent
  tests. The checkout reports `cargo 1.100.0`, `rustc 1.100.0`
  (`stable-x86_64-pc-windows-msvc`); Node.js/npm are unavailable. Root
  `Cargo.lock` is absent although the implementation report says it is retained;
  the frontend `package-lock.json` exists, and the independent SI lockfiles are
  absent. The root is not a Git repository.
- Verification attempt: from the workspace root,
  `cargo test --manifest-path '.\Cargo.toml' --frozen -p iws-agent-core
  -p iws-agent-tools -p iws-agent-mcp` exited 101 before compiling or running
  tests: Cargo reported it could not create `Cargo.lock` because `--frozen`
  prevents that. Cargo also emitted the existing workspace warning for unused
  dependency `iws-system` at `Cargo.toml:66`. The focused tests use deterministic/
  scripted backends and temporary fixtures; no live provider or MCP server is
  needed. A post-run check confirmed `Cargo.lock` remains absent. No dependency
  resolution, source code, or specification was changed. The Agent baseline is
  therefore unavailable, not a product test failure.
- Next: IWS-001 remains blocked until an authoritative root `Cargo.lock` is
  restored or offline dependency resolution is explicitly approved. All roadmap
  items depend directly or transitively on IWS-001, so no independent task is
  currently ready.
- 2026-11-14 (blocked run, IWS-001): Re-read this worklist and its Log, the full
  IPP v0.3.0 specification, Arsenal v0.0.2, Kernel instructions, README and
  implementation-report context. Following the direction to work autonomously,
  chose offline-only dependency resolution. `cargo generate-lockfile --offline`
  succeeded, locking 369 packages; the generated `Cargo.lock` is a new local
  resolution, not the authoritative lockfile mentioned in the report. The focused
  command `cargo test --offline --locked --manifest-path '.\Cargo.toml'
  -p iws-agent-core -p iws-agent-tools -p iws-agent-mcp` exited 101 before
  compilation because `arrayvec v0.7.8` was missing from the cache. A targeted
  cache check found no archive or unpacked source; existing target artifacts do
  not suffice. The command emitted the existing unused-workspace-dependency
  warning for `iws-system` at `Cargo.toml:66`. No network was accessed, no source
  or kernel specification changed, and no product test ran. Changed files:
  `Cargo.lock` and `Auto_Work/Auto_work_log.md`. IWS-001 and all dependent tasks
  remain blocked; next, obtain the authoritative lock/package inputs or authorize
  restoring the missing dependency, then rerun the focused baseline.

- 2026-11-15 (IWS-001): Re-read this worklist and Log, IPP v0.3.0, Arsenal
  v0.0.2, all three supplements, Kernel instructions, README, and the
  implementation-report context. Confirmed the root lockfile is still the
  previous run's generated 369-package lock (94,290 bytes; last write
  2026-11-14 20:05:35); no `.git` directory or `rust-toolchain.toml` is present.
  Toolchains: `cargo 1.100.0`, `rustc 1.100.0`; `node` and `npm` unavailable.
- Baseline verification: `cargo test --offline --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-agent-tools -p iws-agent-mcp` first exited 101 because
  `arrayvec v0.7.8` was uncached. After that missing-dependency failure,
  `cargo test --locked --manifest-path 'D:\20261016 Information Welfare
  System\Cargo.toml' -p iws-agent-core -p iws-agent-tools -p iws-agent-mcp`
  downloaded locked crates and passed: 12 `iws-agent-core`, 5 `iws-agent-tools`,
  and 3 `iws-agent-mcp` unit tests (20 total), with no failures. Repeating the
  same command with `--offline --locked` passed in 2.77 seconds; doc-tests had
  zero tests. The existing unused-workspace-dependency warning for `iws-system`
  at `Cargo.toml:66` remains. `Cargo.lock` kept its prior size and timestamp.
  No source, manifest, or kernel specification changed; Cargo populated the
  local crate cache. No live provider, MCP server, listener, database, or SI
  corpus was used. IWS-001 is complete for the current lock; its original-lock
  provenance remains unverified. Next ready P0 task: IWS-002.

- 2026-11-15 (IWS-002, Agentic profile evidence map): Scope is Agentic 0.01.
  Requirements are from the [Agentic supplement](../IWS_Kernel/IPP_specification/Agentic_System_Supplement_v0.01.md).
  System composition currently rejects selected LLM/Flow supplements, so those
  profiles are not assessed here. These are evidence statuses, not runtime
  ConstructionObligation records: the [generic obligation model](../IWS_IPP/IWS_IPP_core/src/obligation.rs)
  is used by [IPP validation](../IWS_IPP/IWS_IPP_core/src/validation.rs) for
  internal-edge schema compatibility, but no `AGT-*` records are created.
  [System startup](../IWS_System/IWS_System_core/src/composition.rs) gates the IPP
  validation result and verifies supplement identity/version/digest; it does not
  evaluate the Agentic rows. Statuses follow IPP Definition 23; `conditional`
  includes the stated activation restriction. No conflict was found.

  | ID | Applicability and status | Implemented evidence and focused tests | Unresolved requirement / blocker |
  | --- | --- | --- | --- |
  | AGT-001 | All selected Agentic channels; **conditional** | [`AgentManifest::validate`](../IWS_Kernel/Agentic_package/src/manifest.rs) checks required identity/version fields; [`read_manifest` and construction](../IWS_System/IWS_System_core/src/facilitation.rs) bind `owner_channel_id` to a declared channel. Tool request/result references are now descriptor-bound under **IWS-004**; duplicate nested-key regression tests were added under **IWS-003**. | Prompt/workflow/template and completion-result references remain non-empty-only and are not resolved or reviewed; construction evidence/report is missing (**IWS-016**). Do not claim a fully resolved profile. |
  | AGT-002 | Profiles containing user/history/tool/retrieved content; **conditional** | [`PromptSource`](../IWS_Kernel/Agentic_package/src/prompt.rs), [`AgentObject`](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs) and [`AgentRuntime`](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) distinguish sources and reject undeclared untrusted inputs. Tests: `user_text_and_tool_results_remain_untrusted_sources`, `agent_sends_trusted_role_and_untrusted_user_as_distinct_segments`, `rejects_prompt_sources_not_declared_untrusted_before_backend_call`. | Tests check labels/contracts, not an injected instruction attempting an unauthorized tool action. Keep authorization outside the model; add an attempted authority-injection fixture before claiming the acceptance evidence complete. |
  | AGT-003 | Tool-enabled profiles; **conditional** | [`AgentRuntime`](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) filters tools by manifest and mode, binds exact local input/output references to each registered descriptor, and validates arguments/results against those descriptor schemas; [`WorkspaceTools`](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs) gates writes/shell and validates requests. Tests: `local_tool_schema_references_bind_to_registered_schemas`, `unresolved_tool_schema_references_fail_before_backend_execution`, `four_families_observe_tool_results_before_completing`, and System's `generated_four_agent_profile_constructs_and_invokes_each_channel_offline`. | Several workspace/advanced result schemas accept any object (**IWS-008**); tool authorization/audit is not yet a trace through final disposition (**IWS-017**). |
  | AGT-004 | Agent turns; child-task limits apply only if child work is enabled; **conditional** | [`AgentRuntime`](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) bounds steps, tool actions, cumulative reported/fallback tokens and elapsed time; [`facilitation`](../IWS_System/IWS_System_core/src/facilitation.rs) caps provider per-call cost by the Agent and IPP limits, and the [provider](../IWS_IPP/IWS_IPP_LLM_backend/src/lib.rs) rejects requests exceeding its configured cost estimate. Tests: `read_only_modes_and_exhausted_turn_budgets_fail_closed`, `standalone_agent_rejects_exhausted_or_overrun_total_token_budgets`, `standalone_agent_enforces_execution_timeout_and_cancellation`. | `max_child_tasks` is not consumed; cost is a per-model-request preauthorization estimate, not aggregate actual spend across a turn. Do not enable child-task fan-out or claim an aggregate spend bound. |
  | AGT-005 | Sessions using advanced memory tools; **conditional** | [`AgentAdvancedTools`](../IWS_Aresenal/IWS_Agent_Advanced_Tools/src/lib.rs) keeps volatile state keyed by tool scope; [`SystemApplication`](../IWS_System/IWS_System_core/src/application.rs) supplies the chat session as correlation scope. Test: `advanced_state_is_session_private_and_completion_is_gated`. | `manifest.memory_policy` is not consumed; persistence/migration/retention are not policy-bound. `release_session` is not wired through System lifecycle and state has a 128-scope cap (**IWS-014**); visible chat history is shared across channel/profile selection pending **IWS-020**. Restrict claims to volatile in-process session state. |
  | AGT-006 | All Agentic runs; **conditional** | [`WorkflowState` and `TurnControl`](../IWS_Kernel/Agentic_package/src/workflow.rs) and [`control_loop`](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) distinguish completed, escalated, cancelled and failed internal states. Tests: `human_input_requests_escalate_and_new_runs_can_complete`, `cancellation_and_undeclared_tools_fail_closed`, `only_declared_terminal_states_report_completion`. | `completion_contract` references/stop conditions are not enforced; `Partial` has no runtime transition. [`AgentObject`](../IWS_Agent/IWS_IPP_Agent_core/src/lib.rs) returns message/finish-reason/usage, while [`SystemApplication`](../IWS_System/IWS_System_core/src/application.rs) stores only chat text; terminal status is not preserved at the API/history boundary (**IWS-008**, **IWS-019**). |
  | AGT-007 | Applicable only when a side-effecting tool is enabled; **conditional** | Workspace writes/shell require deployment grants and `Ask`/`Plan` expose only idempotent tools. Tests: `tools_reject_escape_secret_reads_and_unapproved_mutation`, `grok_plan_mode_gates_basic_mutations_until_operator_approval`. | No per-action confirmation path is wired into System; granted side effects also lack duplicate/unknown-outcome or compensation evidence. Replay policy is checked as metadata, not a deduplication guarantee. Retry identity is gated by **IWS-021**. Keep writes/shell default-denied and do not retry an ambiguous side effect. |
  | AGT-008 | Not applicable to the generated four-independent-channel profile; **conditional** if tasks cross channels | [`initialize_profiles`](../IWS_System/IWS_System_core/src/facilitation.rs) clears `internal_topology`; no child-task executor or `max_child_tasks` enforcement was found. | No agentic route/correlation/join/child-budget tests exist. Do not enable cross-agent task workflows until their construction and settlement contracts are implemented and tested. |
  | AGT-009 | Tool-enabled Agentic flows; **conditional** | [`AuditEvent`](../IWS_IPP/IWS_IPP_runtime/src/ports.rs) and [`SqliteAuditStore`](../IWS_System/IWS_System_utility/src/audit.rs) record invocation stages/digests in a hash chain. Tests: `two_chat_turns_are_guarded_audited_and_persisted_across_restart`, `appends_and_verifies_a_persistent_hash_chain`, `detects_modified_persisted_audit_bytes`. | [`AgentRuntime` hooks](../IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs) do not append tool authorization/action/result events; `AuditEvent` has no tool identity. Chat history separately stores user/assistant content, but is not a trace linking authorization through final disposition (**IWS-017**). |
  | AGT-010 | Reconstructed/candidate agents before activation; **unsupported** | [`EvaluationPolicy`](../IWS_Kernel/Agentic_package/src/manifest.rs) is typed and requires a non-empty `policy_ref`; deterministic unit tests exercise protocol behavior. | No resolver, versioned evaluation set, selected acceptance gate, compatibility check, or rollback gate exists (**IWS-042**, **IWS-043**). `non_regression_gate` is not consumed and current construction does not block activation on missing AGT evidence. |

- IWS-002 verification: Initial offline command
  `cargo test --offline --locked --manifest-path '.\Cargo.toml' -p iws-agentic
  -p iws-agent-core -p iws-agent-tools -p iws-agent-advanced-tools -p iws-ipp
  -p iws-ipp-runtime -p iws-system -p iws-system-utility` exited 101 before tests
  because `axum v0.8.9` was uncached. Online retry
  `cargo test --locked --manifest-path '.\Cargo.toml' -p iws-agentic
  -p iws-agent-core -p iws-agent-tools -p iws-agent-advanced-tools -p iws-ipp
  -p iws-ipp-runtime -p iws-system -p iws-system-utility` fetched it, then failed
  `application::tests::two_chat_turns_are_guarded_audited_and_persisted_across_restart`:
  the second turn exceeded the test fixture's 32-token budget with prior history.
  Raised only that test manifest budget to 128 in
  [`application.rs`](../IWS_System/IWS_System_core/src/application.rs); runtime
  limits were unchanged.
- Final verification passed with 51 unit/integration tests and zero doc-tests:
  `cargo test --offline --locked --manifest-path '.\Cargo.toml' -p iws-agentic
  -p iws-agent-core -p iws-agent-tools -p iws-agent-advanced-tools -p iws-ipp
  -p iws-ipp-runtime -p iws-llm -p iws-system -p iws-system-utility`.
  Formatting check passed:
  `cargo fmt --manifest-path '.\IWS_System\IWS_System_core\Cargo.toml' -- --check`.
  A documentation check verified all 15 evidence links and the ordered AGT-001
  through AGT-010 rows.
  Existing warnings remain for unused workspace dependency `iws-system` at
  `Cargo.toml:66` and unused `iws-utility` in the Agentic package manifest.
  Cargo populated the local crate cache; no lockfile, dependency manifest, or
  kernel specification changed. All tests used deterministic providers and
  temporary fixtures; no live provider, MCP server, listener, database, or SI
  corpus was used. Next ready P0 task: IWS-003.

- 2026-11-16 (IWS-003): Re-read the worklist and Log, IPP v0.3.0, Arsenal v0.0.2,
  Kernel instructions, README, and the Agentic supplement; selected the earliest
  ready P0 item. Reviewed the relevant implementation-report manifest notes.
  Added parser-level strict JSON validation in `read_manifest` before typed
  `AgentManifest` decoding. Focused fixtures cover duplicate nested
  `execution_budget.max_steps` and `tool_contracts[].tool_id`, plus a valid
  manifest containing a tool contract. The pre-change focused run showed the
  typed decoder rejected a duplicate `max_steps` as a duplicate struct field,
  but did not apply the shared parser's raw-object duplicate-key validation.
- Changed files: `IWS_System/IWS_System_core/src/facilitation.rs` and
  `Auto_Work/Auto_work_log.md`; no kernel specification or dependency manifest
  changed.
- Pre-change check: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system
  manifest_reader_` ran the valid-manifest case successfully and failed the new
  duplicate-key check because direct decoding returned a Serde duplicate-field
  error rather than the strict parser's duplicate-object-key error.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system` passed
  (6 unit tests; main and doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_System\IWS_System_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at `Cargo.toml:66` remains. Tests used temporary files/SQLite and
  deterministic offline fixtures; no live provider, MCP server, listener, or SI
  corpus was used. Next ready P0 task: IWS-004.

- 2026-11-16 (IWS-004): Re-read this worklist and Log, the applicable IPP v0.3.0
  sections (5.5, 5.8, 6.3, 8.2, 10, 11, and Appendix A), the Agentic supplement,
  and Arsenal v0.0.2. Confirmed `AgentRuntime::validate` checked tool identity,
  version, authority scope, and replay policy but did not bind schema references.
  It now accepts only exact descriptor-backed `tool://<tool>/input|output` and
  current System-generated `rust-tool://<tool>/input|output` references; all
  other schemes, tool IDs, and directions fail before backend invocation.
  No network resolver or kernel-specification change was added.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (14 `iws-agent-core` tests and 6 `iws-system` tests;
  main/doc-test targets had 0 tests). The System suite includes its generated
  four-agent offline construction/invocation test. `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at `Cargo.toml:66` remains. No live provider, MCP server, listener,
  persistent database, or SI corpus was used. Next ready P0 task: IWS-005.

- 2026-11-16 (IWS-005): Re-read the worklist and Log plus applicable IPP,
  Arsenal, Kernel, SI-tool, and Agentic requirements. `ReadOnlySiTools` previously
  parsed and read whole documents before enforcing result limits. Added a 1 MiB
  per-document bound with a metadata precheck and a `take(limit + 1)` reader;
  excess bytes return `ToolFault::LimitExceeded` before UTF-8 decoding or Markdown
  parsing, including when a file grows after metadata inspection. Search and read
  now parse the same bounded text once. Tool result shapes are unchanged, the
  encoded JSON byte limit remains enforced, and tool descriptions disclose the cap.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs` and
  `Auto_Work/Auto_work_log.md`; no dependency manifest, lockfile, SI corpus, or
  kernel specification changed.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools` passed
  (8 unit tests, 0 failures; doc-tests had 0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` passed. Regression cases cover normal corpus results, oversized
  search/read inputs, a growing reader stopping after the first excess byte,
  UTF-8 byte boundaries, and exact/undersized serialized JSON limits. The existing
  unused-workspace-dependency warning for `iws-system` at `Cargo.toml:66` remains.
  Tests used temporary fixtures only; no live provider, MCP server, listener,
  persistent database, or SI corpus was used. Next ready P0 task: IWS-006.

- 2026-11-17 (IWS-006): Re-read this worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and SL v3.0.9. Confirmed SI search called
  `Corpus::files()`, which materialized the entire Markdown path list, then
  silently returned an incomplete prefix when fewer than the document limit
  matched. Added `Corpus::files_limited`; it stops after discovering the first
  Markdown document beyond the budget. Search returns `ToolFault::LimitExceeded`
  for any over-budget corpus before reading content, regardless of match count.
  Complete in-budget searches retain their prior result schema and sorted order;
  document text is read once and reused for parsing and matching. Updated the
  tool descriptor to disclose the limit behavior.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs`,
  `IWS_SI/SI_Utility_module/local_map_tools/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. No kernel specification, dependency manifest,
  or root lockfile changed.
- Pre-change reproduction: `cargo test --locked --manifest-path '.\Cargo.toml'
  -p iws-agent-tools search_` failed the two new over-limit regressions: a
  no-match corpus returned `{"matches":[]}`, and a many-match corpus returned
  two matches while omitting later documents. The within-budget fixture passed.
- Verification: `cargo test --locked --manifest-path '.\Cargo.toml'
  -p iws-agent-tools` passed (11 unit tests; 0 failures; 0 doc-tests).
  `cargo fmt --manifest-path
  '.\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check` and
  `cargo fmt --manifest-path
  '.\IWS_SI\SI_Utility_module\local_map_tools\Cargo.toml' -- --check` passed.
  An offline standalone `si-local-map` test could not resolve uncached `image`
  from sibling workspace member `si-source-image`; its online retry stalled on
  zero-byte crates.io index transfers and was stopped. The passing Agent tests
  use temporary corpora and exercise the bounded local-map API through search.
  No temporary SI lockfile remains. The standalone SI package's own unit-test
  target remains unverified; no real SI corpus or database was accessed. The
  existing root warning for unused workspace dependency `iws-system` remains.
  Next ready P0 task: IWS-007.

- 2026-11-17 (IWS-007): Re-read this worklist and Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, the Flow Control supplement, root README, and
  MCP-specific implementation-report context. The pre-change
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-mcp` passed
  (3 unit tests).
- Changed files: `IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs` and
  `Auto_Work/Auto_work_log.md`. `McpToolProvider::connect` now applies one
  deadline, capped by `DEFAULT_CONNECT_TIMEOUT`, to both handshake and tool
  discovery. `close` applies the configured capped timeout as one deadline for
  service-lock acquisition and shutdown, returning the new
  `McpFault::CloseTimeout` on expiry. Added local delayed-stage, lock-contention,
  and shared-close-deadline tests. No third-party MCP server was launched; no
  config contract, dependency, lockfile, or kernel specification changed.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-mcp` passed
  (6 unit tests, 0 failures; doc-tests had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_mcp\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at `Cargo.toml:66` remains. Tests used local timer and mutex
  fixtures only; no live provider, MCP server, listener, database, or SI corpus
  was used. Next ready P0 task: IWS-008.

- 2026-11-17 (IWS-008): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic supplement. Confirmed the loop
  validates a tool result against its descriptor before interpreting
  `requires_input` or `completed`; the relevant advanced descriptors previously
  accepted any object. Human question and plan-exit results now require
  `requires_input: true` and a non-empty bounded `question`. Task completion
  requires `completed: true` plus non-empty bounded `summary` and `verification`.
  These changed descriptors are version 2. Updated the existing Claude, Codex,
  Copilot, and Grok manifests for their affected tool bindings; profile generation
  already copies descriptor versions.
- Changed files: `IWS_Aresenal/IWS_Agent_Advanced_Tools/src/lib.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_System/runtime/profiles/agent.claude.json`,
  `IWS_System/runtime/profiles/agent.codex.json`,
  `IWS_System/runtime/profiles/agent.copilot.json`,
  `IWS_System/runtime/profiles/agent.grok.json`, and
  `Auto_Work/Auto_work_log.md`. Added deterministic malformed-provider regressions:
  invalid question results return `AGENT_TOOL_RESULT_SCHEMA` without escalating;
  invalid completion results return the same fault without completing. Added
  schema tests for required fields/types and the successful plan-exit request.
  Split remaining workspace and advanced state result-contract work into
  IWS-048 and IWS-049. No dependency or kernel specification changed.
- Pre-change baseline: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-advanced-tools
  -p iws-agent-core -p iws-system` passed (3 advanced-tools, 14 agent-core,
  6 system tests).
- Verification: the same command after the change passed (4 advanced-tools,
  16 agent-core, 6 system tests; 26 total; 0 failures; doc-test targets had
  0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` and `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Aresenal\IWS_Agent_Advanced_Tools\Cargo.toml'
  -- --check` passed. PowerShell parsed all four profile manifests and verified
  their affected bindings use version 2. Workspace checkpoint
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' --workspace` passed
  (81 tests; 0 failures; doc-test targets had 0 tests). Existing unused-dependency
  warnings remain for `iws-system` at root `Cargo.toml:66` and `iws-utility` at
  `IWS_Kernel/Agentic_package/Cargo.toml:12`. Tests used scripted/local fixtures
  and the System's generated offline profiles; no live provider, database,
  listener, MCP server, or SI corpus was used. Next ready P0 task: IWS-009.

- 2026-11-17 (post-interruption review of IWS-006/007/008): Re-read this
  worklist and its Log, IPP v0.3.0, Arsenal v0.0.2, Kernel instructions, and
  the applicable Flow Control and Agentic supplements. Re-ran
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-agent-mcp -p iws-agent-advanced-tools -p iws-agent-core -p iws-system`:
  passed (11, 6, 4, 16, and 6 tests respectively; 43 total, no failures).
  Formatting checks passed for the five changed Rust packages.
- Review results: IWS-006 correctly prevents partial SI search results and
  avoids materializing an unbounded Markdown path list, but `WalkDir` has no
  visit counter and can still traverse an unbounded non-Markdown tree. Reopened
  IWS-006; no corpus was modified. The standalone SI workspace has no
  `Cargo.lock`; its own test target was not rerun. The passing root tool tests
  exercise the bounded API with temporary corpora.
- No correctness defect was found in IWS-007's shared handshake/discovery
  deadline or the single close deadline spanning service-lock acquisition and
  close; the close timeout is explicit. Its local timing tests cover the deadline
  wrappers and lock contention without launching a server.
- No result-validation defect was found in IWS-008: successful results are
  checked against required-field/type schemas before escalation or completion,
  and current family profiles bind the changed tools at version 2. Existing
  runtime profiles are not automatically migrated: profile generation uses
  `create_new`, so a pre-existing version-1 manifest fails closed until explicitly
  updated. No spec or implementation code changed in this review.
- 2026-11-17 (IWS-006 traversal-budget follow-up): Re-read this worklist and its
  Log, the full IPP v0.3.0 specification, Arsenal v0.0.2, Kernel instructions,
  the Agentic supplement, and SL v3.0.9 Section 5. Confirmed the reopened gap:
  the bounded SI search stopped at its Markdown-document limit but had no cap on
  non-Markdown entries. `Corpus::files_limited` now counts visited entries,
  including directories, and returns distinct document/traversal limit outcomes.
  It skips excluded `source_pages` subtrees without traversing their contents and
  only returns sorted paths after a complete in-budget traversal. `si.search`
  uses a separate 16,384-entry budget; either limit is translated to
  `ToolFault::LimitExceeded` before any document is read.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs`,
  `IWS_SI/SI_Utility_module/local_map_tools/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. Temporary-corpus tests cover an all-non-Markdown
  over-budget tree, an over-budget tree containing a matching Markdown document,
  and complete sorted in-budget results. No real SI corpus or kernel specification
  was changed.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools`
  passed (12 tests, 0 failures; doc-tests had 0 tests). Formatting checks passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` and `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_SI\SI_Utility_module\local_map_tools\Cargo.toml'
  -- --check`. The standalone SI utility test command
  `cargo test --manifest-path
  'D:\20261016 Information Welfare System\IWS_SI\SI_Utility_module\local_map_tools\Cargo.toml'
  --offline` could not resolve uncached `image` required by sibling package
  `si-source-image`; it exited before tests and created no SI lockfile. The Agent
  tests compile and exercise the bounded local-map API. The existing unused
  workspace-dependency warning for `iws-system` at root `Cargo.toml:66` remains.
  No dependency manifest or lockfile changed. Next ready P0 task: IWS-009.

- 2026-11-18 (IWS-048): Re-read this worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the Agentic supplement. IWS-009 is
  the earliest globally ready P0 item, but selected IWS-048 to match the request
  to improve `IWS_Agent`; its IWS-008 dependency is complete. Confirmed every
  workspace tool descriptor previously accepted any JSON object as a result.
  Added strict version-2 schemas for read, write/create/edit/patch, directory,
  list, find, search, shell, and time results. Schema caps share constants with
  the relevant runtime bounds. Updated workspace-tool bindings in all four
  Claude, Codex, Copilot, and Grok runtime profiles; grants and path-confinement
  behavior were not changed.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `IWS_System/runtime/profiles/agent.claude.json`,
  `IWS_System/runtime/profiles/agent.codex.json`,
  `IWS_System/runtime/profiles/agent.copilot.json`,
  `IWS_System/runtime/profiles/agent.grok.json`, and
  `Auto_Work/Auto_work_log.md`.
- Pre-change `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools`
  passed (12 tests). The new regression then failed as expected: the old `Read`
  schema accepted `content: false`. Final
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-system` passed (14 Agent-tools tests and 6 System tests; 20 total,
  no failures; doc-test targets had 0 tests). Formatting passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check`. A PowerShell JSON check confirmed all workspace tool contracts
  bound in the four runtime profiles use version 2.
- Tests use temporary workspaces and do not execute shell commands; shell output
  is checked with a local fixture. No live model/provider, server, database, or
  SI corpus was used. No dependency manifest, root lockfile, or kernel
  specification changed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. The workspace root has no Git
  metadata.
- Next globally ready P0 task: IWS-009. IWS-049 is the next ready
  Agent-specific P0 item if keeping the scope on `IWS_Agent`.

- 2026-11-18 (IWS-049): Re-read this worklist and its Log, the applicable IPP
  v0.3.0 sections (5.5, 5.8, 6.3, 8.2, 10, 11, and Appendix A), Arsenal v0.0.2,
  Kernel instructions, and the Agentic supplement. Chose IWS-049 over the
  globally earlier IWS-009 because this request is specifically to improve
  `IWS_Agent`; IWS-009 is UI-only. Reconfirmed that advanced state descriptors
  used generic object result schemas and that the loop validates successful
  tool results before passing them to the model.
- `AgentAdvancedTools` now declares strict version-2 result schemas for plan
  and plan status, todos, goals and goal status, memory read/write/list, and
  permissions. Contracts describe the emitted object fields, types, enum/fixed
  values, nested plan/todo/goal shapes, nullable empty state, and existing size
  bounds. Tests cover empty and populated results, session-private memory, and
  malformed fields, values, and extra properties. All 18 matching contracts in
  the four runtime profile manifests now bind version 2.
- Changed files: `IWS_Aresenal/IWS_Agent_Advanced_Tools/src/lib.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_System/runtime/profiles/agent.claude.json`,
  `IWS_System/runtime/profiles/agent.codex.json`,
  `IWS_System/runtime/profiles/agent.copilot.json`,
  `IWS_System/runtime/profiles/agent.grok.json`, and
  `Auto_Work/Auto_work_log.md`. No specification, dependency manifest, or
  lockfile changed; no backup was needed.
- Pre-change regressions reproduced the gap:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml'
  -p iws-agent-advanced-tools
  advanced_state_results_match_contracts_for_empty_and_populated_states`
  failed because the permission result contract was still version 1.
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml'
  -p iws-agent-core
  malformed_advanced_state_result_is_rejected_before_model_continuation`
  failed because a boolean memory value reached the next model turn.
- Verification passed:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml'
  -p iws-agent-advanced-tools -p iws-agent-core -p iws-system`
  (6 advanced-tools, 17 agent-core, and 6 System tests);
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' --workspace`
  (all root workspace test targets passed; doc-test targets had 0 tests); and
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' --all -- --check`.
  A PowerShell `ConvertFrom-Json` check passed for all 18 affected profile
  bindings. Existing unused-dependency warnings for `iws-system` and
  `iws-utility` remain. Tests used local scripted/temp fixtures; no live model,
  MCP server, persistent database, or SI corpus was used. Next globally ready
  P0 task: IWS-009.

- 2026-11-20 (IWS-050): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic supplement. Chose the explicit
  AGT-002 authority-injection evidence gap as a focused `IWS_Agent` follow-up;
  IWS-049 is complete and the globally next P0 item, IWS-009, is UI-only.
  Added a deterministic test to `control_loop.rs`: untrusted user text requests
  `run_in_terminal`, the scripted backend proposes it despite only `read_file`
  being manifested, and the Agent rejects it with `AGENT_TOOL_NOT_AUTHORIZED`.
  The model's available-tool list contains only the manifested tool, and a
  recording, deny-only provider verifies that no tool invocation occurs.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. No runtime authorization behavior, permissions,
  dependency manifest, lockfile, or kernel specification changed.
- Pre-change verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core`
  passed (17 unit tests; 0 failures; 0 doc-tests).
- Final verification: the same command passed (18 unit tests; 0 failures;
  0 doc-tests); `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. Tests used a temporary workspace
  and scripted/deny-only local fixtures; no real model, shell process, server,
  persistent database, or SI corpus was used.
- Next globally ready P0 task: IWS-009. Next ready agent-construction task:
  IWS-016. The direct tool-audit task IWS-017 remains dependent on IWS-015.

- 2026-11-19 (IWS-051, child of IWS-016): Re-read this worklist and its Log,
  IPP v0.3.0, Arsenal v0.0.2, Kernel instructions, the Agentic supplement,
  README, and relevant implementation-report context. The prior latest Log entry
  is dated 2026-11-20, later than this run's environment date; it was preserved
  unchanged, and this entry records the environment date.
- Split IWS-016 into IWS-051 through IWS-053. Confirmed System's activation gate
  rejected every non-satisfied obligation, even though the shared
  `iws_ipp::obligation::disposition_for` distinguishes mandatory conditional
  obligations from mandatory unsupported/conflicting obligations and permits
  non-mandatory recommendations. System composition now uses that disposition:
  mandatory conditional obligations remain inactive, mandatory unsupported or
  conflicting obligations return a distinct rejection, and optional unresolved
  obligations do not block activation. The check remains before storage opening,
  runtime construction, and listener binding.
- Changed files: `IWS_System/IWS_System_core/src/composition.rs` and
  `Auto_Work/Auto_work_log.md`. No IPP specification, supplement, dependency
  manifest, or lockfile changed.
- Pre-change baseline: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system` passed
  (6 unit tests; no failures; main and doc-test targets had 0 tests).
- Verification: the same command passed after the change (9 unit tests,
  including 3 new obligation-disposition cases; no failures; main and doc-test
  targets had 0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_System\IWS_System_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. Tests used local constructed
  obligation fixtures only; no database, listener, model, or external service
  was used.
- IWS-016 remains open for IWS-052 (supplement digest evidence) and IWS-053
  (manifest reference resolution). Next globally ready P0 task: IWS-009.
  Next ready agent-construction child: IWS-052 or IWS-053; IWS-017 remains
  dependent on IWS-015.

- 2026-11-19 (IWS-053): Re-read the worklist and Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and Agentic supplement. Confirmed
  `AgentManifest::validate` only checked reference strings for non-emptiness,
  System composition did not resolve prompt/schema/evaluation references, and
  checked-in profiles had no corresponding resources. No kernel specification
  or supplement was changed.
- Changed files: `IWS_System/IWS_System_core/Cargo.toml`,
  `Cargo.lock`, `IWS_System/IWS_System_core/src/composition.rs`,
  `IWS_System/IWS_System_core/src/facilitation.rs`,
  `IWS_System/runtime/profiles/resources/prompts/offline-assistant.md`,
  `IWS_System/runtime/profiles/resources/schemas/chat-response-v1.json`,
  `IWS_System/runtime/profiles/resources/evaluation/offline-fixture.md`, and
  `Auto_Work/Auto_work_log.md`. The System directly uses the already-locked
  `jsonschema` crate; the lockfile was updated offline with no new package
  version.
- `prepare` preflights every selected Agent manifest and its resources before
  opening the audit database; `construct` revalidates before model binding.
  References resolve only to bounded UTF-8/JSON resources under the manifest
  directory's `resources` folder. JSON Schemas are compiled, external schema
  references are rejected, and resource paths are confined to that folder.
  Profile initialization copies default resources without overwriting existing
  deployment files. The generated profile's `rust-tool://` schema references
  remain validated by the existing Agent runtime binding.
- Verification passed: `cargo test --offline --locked --manifest-path
  '.\Cargo.toml' -p iws-system -p iws-agent-core` (14 System and 18 Agent
  tests; no failures) and `cargo fmt --manifest-path
  '.\IWS_System\IWS_System_core\Cargo.toml' -- --check`. Regressions cover all
  four checked-in profiles, generated four-agent construction, unsupported and
  missing references in each resource category, invalid/external schemas,
  unsupported non-regression gates, and failure before database creation.
  Tests use temporary resources/databases and deterministic providers only.
- Limitations: the prompt resource is preflighted but prompt assembly still uses
  the manifest's `role`; completion schemas are compiled but not yet enforced
  on Agent output, and evaluation policy text is not executed. A selected
  non-regression gate is rejected until IWS-043 implements it. The existing
  unused-workspace-dependency warning for `iws-system` at root `Cargo.toml:66`
  remains. Next globally ready P0 task: IWS-009; next Agent construction child:
  IWS-052.

- 2026-11-20 (IWS-052; closes IWS-016): Re-read the worklist and its Log, IPP
  v0.3.0, Arsenal v0.0.2, Kernel instructions, and the Agentic supplement.
  Selected the next ready Agent-construction task. `verify_supplements` already
  checked optional SHA-256 pins but discarded the computed digest; it now returns
  verified supplement identity, version, declared path, and actual SHA-256.
  System composition passes that evidence to the IPP runtime snapshot, which
  records it at `payload.construction_evidence.supplements`. Missing pins are
  accepted and recorded; mismatched pins still reject construction before the
  audit database is opened. With IWS-051 and IWS-053 already complete, this also
  closes the IWS-016 parent.
- Changed files: `IWS_System/IWS_System_core/src/composition.rs`,
  `IWS_System/IWS_System_core/src/runtime_artifacts.rs`, and
  `Auto_Work/Auto_work_log.md`. No kernel specification, dependency manifest,
  or lockfile changed.
- Verification: `cargo test --locked --manifest-path '.\Cargo.toml'
  -p iws-system` passed (16 unit tests; 0 failures; main and doc-test targets
  had 0 tests). `cargo test --locked --manifest-path '.\Cargo.toml'
  --workspace` passed (98 unit/integration tests; 0 failures; 0 doc-tests).
  This includes the isolated `generated_four_agent_profile_constructs_and_invokes_each_channel_offline`
  smoke test, which uses a temporary directory/database and invokes all four
  channels through the deterministic offline profile. Both `cargo fmt
  --manifest-path '.\IWS_System\IWS_System_core\Cargo.toml' -- --check` and
  `cargo fmt --manifest-path '.\Cargo.toml' --all -- --check` passed. New
  temporary-file tests verify evidence for an omitted pin, acceptance of a
  matching case-insensitive pin, fail-closed mismatch rejection, and serialized
  snapshot fields. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. No live provider, MCP server,
  listener, or SI corpus was used. Next globally ready P0 task: IWS-009.

- 2026-11-20 (IWS-054): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic supplement. Selected a focused
  Agent workflow-state gap: after a successful call, `process_with_control`
  could reject malformed input before `run_bounded` reset the reused
  `TurnControl`, leaving `Completed` visible.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and `Auto_Work/Auto_work_log.md`.
  `TurnControl` now exposes crate-local admission/failure transitions, and
  `AgentObject` applies them around the full validation/execution path. Existing
  bounded-run outcomes remain authoritative for cancellation and escalation.
  No API/schema, dependency, lockfile, or kernel specification changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  early_input_failure_resets_reused_control_to_failed` failed as expected:
  the state was `Completed` instead of `Failed`.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (19 Agent core and 16 System tests; 0 failures; main
  and doc-test targets had 0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. No live provider, MCP server,
  listener, persistent database, or SI corpus was used. Next globally ready P0
  task remains IWS-009; IWS-017 remains blocked on IWS-015.

- 2026-11-21 (IWS-055): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic supplement. The globally next
  ready P0 item, IWS-009, is UI-only; Agent audit work IWS-017 remains blocked
  on IWS-015. Selected a small, unblocked Agent control-lifecycle gap: accepted
  but unconsumed steering could survive turn completion or early input failure,
  and `steer` accepted further text after a terminal state.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and `Auto_Work/Auto_work_log.md`.
  Bounded runs now publish their terminal state then clear queued steering;
  early pre-loop failures clear it as well. Terminal controls reject new
  steering with `AGENT_STEERING_NOT_ACTIVE`. Active-turn acceptance, the
  16-entry/8192-byte bounds, authorization, and result contracts are unchanged.
  No IPP specification, dependency manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core steering`
  failed both new regressions as expected: queued text survived normal terminal
  completion and the early-failure transition.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (21 Agent core and 16 System tests; 0 failures; main
  and doc-test targets had 0 tests). The terminal regression reuses a control
  for a second scripted tool turn and confirms the previous turn's steering is
  absent. `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. Tests used local scripted
  providers only; no live model, tool process, server, database, or SI corpus
  was used. Next globally ready P0 task: IWS-009. The next Agent audit task,
  IWS-017, remains dependent on IWS-015.

- 2026-11-21 (IWS-056): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic supplement. The globally next
  ready P0 item, IWS-009, is UI-only; selected a new focused Agent task after
  confirming the Agent-specific backlog entries were complete or blocked.
  `AgentRuntime::run_inner` validated initial prompt segments but did not check
  queued `TurnControl::steer` text before appending it as `TurnMessage::User`.
  It now requires `user_content` in the manifest whenever steering is pending
  and rejects undeclared steering with
  `AGENT_PROMPT_TRUST_CONTRACT_MISMATCH` before the next backend call. Declared
  steering remains a user message and the queue's existing limits and cleanup
  behavior are unchanged.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. No kernel specification, dependency manifest,
  or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  undeclared_steering_fails_before_the_next_backend_call` failed as expected:
  the call returned a model response instead of rejecting undeclared steering.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (23 Agent core and 16 System tests; 0 failures; main
  and doc-test targets had 0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. Tests used a temporary workspace
  and scripted local tools/backend only; no live model, shell process, server,
  persistent database, or SI corpus was used. Next globally ready P0 task:
  IWS-009; IWS-017 remains dependent on IWS-015.

- 2026-11-22 (IWS-057): Re-read this worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the Agentic supplement. The globally
  next ready P0 item, IWS-009, is UI-only; IWS-024's broader authenticated
  control registry remains dependent on system-level IWS-012, IWS-013, and
  IWS-019. Inspected the Agent entry points and confirmed cloned `TurnControl`
  values could be used concurrently: a second malformed `process_with_control`
  request reset the shared state and marked the first pending turn failed.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and `Auto_Work/Auto_work_log.md`.
  Added atomic per-control admission with an RAII release guard. Both public
  entry points reject overlap as `AGENT_TURN_ALREADY_ACTIVE` before resetting
  workflow state; the AgentObject route retains its admission through validation,
  execution, and cleanup, and sequential reuse remains supported. The worklist now
  records IWS-057 as a prerequisite of IWS-024.
- Pre-change reproduction: the new test
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  overlapping_control_use_is_rejected_without_failing_active_turn` failed as
  expected: overlap returned `AGENT_INPUT_MESSAGE_REQUIRED` rather than
  `AGENT_TURN_ALREADY_ACTIVE`.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (25 Agent core and 16 System tests; 41 total; 0 failures;
  doc-test targets had 0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. Tests used a local slow backend
  and scripted/offline fixtures only; no live model, tool process, listener,
  persistent database, or SI corpus was used. No dependency or kernel
  specification changed. Next globally ready P0 task: IWS-009; the Agent control
  registry (IWS-024) and tool audit (IWS-017) remain blocked on their listed
  dependencies.

- 2026-11-22 (IWS-058): Re-read the worklist and Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic and LLM supplements.
  `AgentRuntime::run_inner` already rejected a model response whose request ID
  differed from the active model request, but standalone `AgentObject` calls
  accepted and returned such a response. Added the same identity check to the
  standalone path before usage accounting or output construction.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs` and
  `Auto_Work/Auto_work_log.md`. No dependency manifest, lockfile, kernel
  specification, or supplement changed.
- Pre-change reproduction: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  standalone_agent_rejects_mismatched_response_identity` failed as expected:
  the Agent returned a result tagged with another turn's ID instead of rejecting
  it with `AGENT_RESPONSE_IDENTITY`.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (26 Agent core and 16 System tests; 42 total; 0 failures;
  doc-test targets had 0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. Tests used a deterministic local
  backend; no live provider, tool process, listener, database, or SI corpus was
  used.
- Next globally ready P0 task: IWS-009 (UI-only). The next unblocked
  Agent-stack candidate is IWS-034 (provider fault/capability fixtures);
  IWS-017 remains dependent on IWS-015, and IWS-024 remains dependent on
  IWS-012, IWS-013, and IWS-019.

- 2026-11-22 (IWS-034): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, the LLM supplement, README, and implementation
  report context. IWS-009 remains the globally next ready P0 task but is UI-only;
  selected IWS-034 as the unblocked Agent-stack item identified by the prior Log
  entry. The existing `iws-llm` baseline passed (5 tests).
- Changed files: `IWS_IPP/IWS_IPP_LLM_backend/src/lib.rs`,
  `IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. Default `complete_turn` now rejects tool
  declarations it cannot forward; deterministic backends reject unadvertised
  structured output. OpenAI-compatible responses preserve `Length` rather than
  schema-validating partial JSON, empty successful content fails explicitly, and
  HTTP 429 returns a distinct `RateLimited` fault mapped to `LLM_RATE_LIMITED`.
  The Agent omits tool declarations for backends that do not support tool calls
  and rejects unexpected tool-call results from them.
- Added deterministic local fixtures for malformed/empty/refused/truncated output
  across OpenAI-compatible and Anthropic decoding, structured-output behavior for
  all five provider kinds, duplicate tool-call IDs, native continuation replay,
  declared and streamed response-size limits, HTTP 429 without retry, and request
  timeout. Provider capability flags are asserted against those fixtures.
- The first combined run exposed that the offline text-only profile still sent
  tool declarations to its non-tool backend. Capability-aware Agent routing fixed
  this without weakening the backend's explicit rejection; the offline four-agent
  System regression now passes.
- Final verification: `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_IPP\IWS_IPP_LLM_backend\Cargo.toml'
  -- --check` and the corresponding Agent core formatting check passed.
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-llm
  -p iws-agent-core -p iws-system` passed (14 LLM, 28 Agent core, and 16 System
  tests; 58 total; 0 failures; doc-test targets had 0 tests). The existing
  unused-workspace-dependency warning for `iws-system` at root `Cargo.toml:66`
  remains. All HTTP tests use local mocks; no external provider or real
  credentials were used, only ephemeral local listeners and temporary data.
- No dependency manifest, lockfile, kernel specification, or supplement changed.
  Rate limits are distinct, but automatic retry/backoff, duplicate-attempt
  deduplication, and partial-transport/unknown-effect reconciliation remain
  unimplemented; this is not full LLM-006 conformance. Next globally ready P0
  task: IWS-009 (UI-only); IWS-017 remains dependent on IWS-015 and IWS-024
  remains dependent on IWS-012, IWS-013, and IWS-019. No unblocked Agent-core
  item remains in the current worklist.

- 2026-11-22 (IWS-059): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic supplement. IWS-034 is complete;
  the next globally ready P0 item, IWS-009, is UI-only, and IWS-024 remains
  blocked by System dependencies. A focused reproduction showed a pre-cancelled
  `TurnControl` stayed cancelled after its first run, rejecting its next
  sequential run with `AGENT_CANCELLED`; a late cancel after successful
  completion could similarly poison a later run.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and `Auto_Work/Auto_work_log.md`.
  Admission, cancellation, and terminal-state transitions now share a short
  synchronous gate. Cancellation is reset when the RAII admission guard exits,
  and `cancel()` ignores terminal controls. The regression preserves a
  pre-cancelled first turn, verifies sequential reuse, and verifies a late
  cancellation does not affect a subsequent turn; existing active cancellation
  and overlapping-use tests remain in the suite.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  cancellation_is_scoped_to_one_sequential_turn` failed as expected: the
  second invocation returned `AGENT_CANCELLED`.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (29 Agent core and 16 System tests; 45 total; 0 failures;
  main and doc-test targets had 0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:66` remains. Tests used deterministic local
  backends and temporary workspaces; no live provider, tool process, listener,
  database, or SI corpus was used. No dependency manifest, lockfile, kernel
  specification, or supplement changed.
- Next globally ready P0 task: IWS-009 (UI-only). The next Agent audit
  prerequisite is IWS-015; IWS-017 remains blocked on it, and IWS-024 remains
  blocked on IWS-012, IWS-013, and IWS-019. No unblocked Agent-core item remains.

- 2026-11-22 (IWS-060): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic supplement. The
  previous log showed no unblocked Agent-core item, so source inspection found a
  local control-contract gap: `steer` accepted text on a fresh nonterminal
  `Admitted` control even though no invocation had been admitted. Added an active
  admission check synchronized with terminal transitions. Active steering remains
  bounded, is treated as untrusted user content, and is delivered on the next
  model round; fresh/terminal calls now fail explicitly. Updated steering tests to
  acquire admission before exercising in-turn behavior.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. No dependency manifest, lockfile, kernel
  specification, or supplement changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  steering_is_rejected_before_turn_admission` failed as expected because
  `steer` returned success for the unadmitted control.
- Verification:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed.
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (30 Agent-core and 16 System tests; 46 total; 0
  failures; doc-test targets had 0 tests). The focused `control_loop::tests::`
  run passed (19 tests; 0 failures). The existing unused-workspace-dependency
  warning for `iws-system` at root `Cargo.toml:70` remains. Tests used local
  scripted backends and temporary fixtures only; no live provider or tool process
  was used.
- Next globally ready P0 task remains IWS-009 (UI-only). IWS-017 remains blocked
  on IWS-015, and IWS-024 remains blocked on IWS-012, IWS-013, and IWS-019. No
  unblocked Agent-core item remains.

- 2026-11-23 (IWS-061): Re-read the worklist and Log, the required IPP v0.3.0
  sections, Arsenal v0.0.2, Kernel instructions, and the Agentic supplement.
  Selected an Agent-local input-bound gap rather than the globally next
  UI-only IWS-009. `AgentObject` bounded history text to 65,536 UTF-8 bytes but
  copied the current user message without the same cap. Added the shared limit
  and typed `AGENT_INPUT_MESSAGE_LIMIT` check before adding current text to the
  prompt. Exact-limit messages and existing history behavior remain unchanged.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs` and
  `Auto_Work/Auto_work_log.md`. No kernel document, dependency manifest, or
  lockfile changed.
- Pre-change reproduction: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  standalone_agent_ -- --nocapture` failed as expected: the over-limit
  multibyte case returned `AGENT_TOKEN_BUDGET` instead of
  `AGENT_INPUT_MESSAGE_LIMIT`; 6 tests passed and 1 failed. The exact-limit case
  passed.
- Verification: the focused `standalone_agent_` run passed (7 tests, 0
  failures); `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (32 Agent-core and 17 System tests; 49 total; 0
  failures; doc-tests had 0 tests); `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends only; no live provider, tool process, listener, database, or SI
  corpus was used.
- Next globally ready P0 task remains IWS-009 (UI-only). IWS-017 remains blocked
  on IWS-015, and IWS-024 remains blocked on IWS-012, IWS-013, and IWS-019. No
  other unblocked Agent-core item is listed.

- 2026-11-23 (IWS-081): Re-read the worklist and its current status, the recent
  Log entries, IPP v0.3.0's guardrail/settlement/obligation sections, Arsenal
  v0.0.2, the Kernel instructions, the Agentic supplement, and root runbook/report
  context. The globally next P0, IWS-009, is UI-only; the broader capability
  binding task IWS-071 remains blocked. Added IWS-081 as an unblocked local
  prerequisite and linked it from IWS-071.
- `AgentRuntime::run_inner` previously captured `ToolProvider::is_enabled` once
  for the whole invocation. It now refreshes the allowlist and advertised tool
  schemas for each model round, then checks enablement before and after the
  authorization hook. Stale proposals fail with `AGENT_TOOL_NOT_AUTHORIZED`.
  The Grok required-completion gate is preserved across capability changes; if
  its required completion tool becomes unavailable, the run fails explicitly
  with `AGENT_REQUIRED_TOOL_UNAVAILABLE` instead of reporting success.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Four deterministic regressions cover tool
  disablement during model response, during authorization, after a tool call
  (including its removal from the next model offer), and loss of a required
  completion tool. No supplement, kernel specification, dependency manifest, or
  lockfile changed.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (36 Agent-core and 17 System tests; 53 total; 0
  failures; doc-test targets had 0 tests). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and temporary fixtures only; no live provider, tool process, listener,
  persistent database, or SI corpus was used.
- Limitation: the Agent rechecks at dispatch boundaries but does not own the
  provider's atomic capability state; providers must still enforce current
  permission inside invocation, and disabling a capability does not stop work
  that has already started. Next globally ready P0 task: IWS-009 (UI-only);
  IWS-071 remains blocked on IWS-017, IWS-069, and IWS-070 (IWS-017 depends on
  IWS-015).

- 2026-11-23 (IWS-082): Re-read the worklist, recent Log entries, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic and LLM
  supplements. Followed up IWS-081 after finding that `completion_tool_required`
  included `is_enabled` at turn admission. A Grok profile with a bound
  `task_complete` tool disabled before the first model round therefore lost its
  required completion gate; a scripted `memory_read` followed by ordinary
  assistant text reproduced a false successful result.
- Changed `completion_tool_required` to derive from the family policy, permitted
  mode, and manifest binding, independent of the current toggle. Dynamic
  enablement still filters each model-round offer and is checked before/after
  authorization; after tool use, an unavailable required completion tool fails
  with `AGENT_REQUIRED_TOOL_UNAVAILABLE`. A turn that uses no tools remains able
  to complete without the optional action.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Added deterministic regressions for disabled-at-
  start tool-using completion and tool-free completion. No supplement, kernel
  specification, dependency manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  initially_disabled_required_completion_tool_still_blocks_tool_using_completion`
  failed as expected: the runtime returned a successful `ModelResponse` instead
  of `AGENT_REQUIRED_TOOL_UNAVAILABLE`.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  completion_tool` passed (3 tests); the combined `iws-agent-core` and
  `iws-system` run passed (38 Agent-core and 17 System tests; 55 total; 0
  failures; main and doc-test targets had 0 tests). Agent-core formatting check
  passed. The existing unused-workspace-dependency warning for `iws-system` at
  root `Cargo.toml:70` remains. Agent regressions used local scripted
  backends/providers; no live provider, external tool server, or production data
  was used. Next globally ready P0 task is IWS-009 (UI-only); no other unblocked
  Agent-core task is listed, and IWS-017 remains blocked on IWS-015.

- 2026-11-23 (IWS-083): Re-read the worklist and its Log, the full IPP v0.3.0
  specification, Arsenal v0.0.2, Kernel instructions, and the applicable Agentic
  and LLM supplements. Selected this Agent-local reliability task over the
  globally earlier UI-only IWS-009. `AgentRuntime::run_inner` previously
  validated tool results and then called `Value::to_string()` before checking
  the 65,536-byte reinjection cap; an oversized invalid result therefore failed
  as `AGENT_TOOL_RESULT_SCHEMA` after unbounded serialization.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Added `CappedJsonWriter` and now serializes
  compact tool-result JSON into a bounded buffer before schema validation. An
  overflow returns `AGENT_TOOL_RESULT_LIMIT`, and the bounded encoding is reused
  for the next model round. Exact-limit results remain accepted. The provider's
  `Value` is already materialized before this boundary, so provider-side result
  allocation is not bounded by this change. No IPP specification, supplement,
  dependency manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  oversized_tool_result_is_rejected_before_schema_validation` failed as expected:
  the oversized result returned `AGENT_TOOL_RESULT_SCHEMA` instead of
  `AGENT_TOOL_RESULT_LIMIT`.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core` passed
  (41 unit tests; 0 failures; doc-test target had 0 tests). The regressions cover
  exact 65,536-byte encoding, one-byte overflow, bounded writer storage, and
  rejecting an oversized invalid result before schema validation or another
  model round. `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  providers/backends only; no live provider, external tool server, or production
  data was used. Next globally ready P0 task remains IWS-009 (UI-only); IWS-017
  remains blocked on IWS-015, and no other unblocked Agent-core item is listed.

- 2026-11-23 (IWS-084): Re-read this worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the Agentic supplement. IWS-009
  remains the globally next ready P0 task but is UI-only, so I selected a new
  Agent-local accounting gap. An initial hypothesis that an extreme
  `timeout_ms` panicked in `Instant` arithmetic was not reproduced on this
  Windows toolchain (`u64::MAX` completed); that candidate and its temporary
  test were discarded.
- `AgentRuntime::run_inner` and standalone `AgentObject` previously used
  saturating `u64` arithmetic. With `max_tokens = u64::MAX`, a provider report
  of `{input_tokens: u64::MAX, output_tokens: 1}` therefore appeared to equal
  the budget and could be accepted. Both paths now check per-direction
  accumulation and the aggregate total; overflow returns
  `AGENT_TOKEN_BUDGET`. Exact `u64::MAX` totals remain valid. Added regressions
  for aggregate overflow, cumulative input overflow across loop rounds, and the
  standalone exact-boundary case.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. No specification, supplement, dependency
  manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core overflow`
  failed all three new regressions: aggregate usage overflow was accepted by
  both entry paths, and cumulative input overflow was accepted by the loop.
- Verification: focused
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core token`
  passed (6 tests). Combined
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (44 Agent-core and 17 System tests; 61 total; no
  failures; main and doc-test targets had 0 tests). Agent-core formatting check
  passed. The existing unused-workspace-dependency warning for `iws-system` at
  root `Cargo.toml:70` remains. Tests used local scripted backends; no live
  provider, external tool server, or production data was used. Next globally
  ready P0 task remains IWS-009 (UI-only); IWS-017 remains blocked on IWS-015,
  and no other unblocked Agent-core task is listed.

- 2026-11-23 (IWS-085): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic and LLM supplements.
  The globally next P0 item, IWS-009, is UI-only, so selected a narrow Agent
  binding-boundary improvement. `ToolProvider` accepts arbitrary descriptor
  catalogs, while `AgentRuntime::validate` previously selected the first
  descriptor for each manifest tool ID. The standard `CompositeToolProvider`
  rejects its own duplicate IDs, but direct/custom providers could still expose
  ambiguous names and schemas.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Runtime validation now snapshots the descriptor
  slice and rejects multiple bindings for every manifest-bound tool ID with an
  explicit configuration error. The run path maps that rejection to
  `AGENT_TOOL_BINDING_INVALID` before model invocation. A custom-provider
  regression duplicates `memory_read` and verifies the backend is not called.
  No kernel specification, supplement, manifest, or dependency changed.
- Pre-change reproduction: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  duplicate_bound_tool_descriptors_fail_validation` failed as expected because
  validation accepted the duplicate binding.
- Verification: focused
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  duplicate_bound_tool_descriptors_fail_before_model_invocation` passed (1 test).
  Combined
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (45 Agent-core and 17 System tests; 62 total; no
  failures; main and doc-test targets had 0 tests). Agent-core formatting check
  passed. The existing unused-workspace-dependency warning for `iws-system` at
  root `Cargo.toml:70` remains. Tests used local scripted backends and a custom
  in-process provider only; no live provider, tool server, listener, database,
  or SI corpus was used. Next globally ready P0 task remains IWS-009 (UI-only);
  IWS-017 remains blocked on IWS-015, and IWS-071 remains blocked on its listed
  Arsenal and audit prerequisites.

- 2026-11-23 (IWS-086): Re-read the worklist and recent Log, the applicable IPP
  v0.3.0 guardrail/settlement/obligation sections, Arsenal v0.0.2, Kernel
  instructions, and the Agentic and LLM supplements. The globally next P0 item,
  IWS-009, remains UI-only; selected a distinct Agent-local boundary improvement.
  `AgentRuntime::run_inner` previously validated model-proposed argument values
  and formatted them into repetition signatures without an Agent-side byte bound.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Compact argument JSON is now encoded through a
  65,536-byte capped writer before schema validation or repeat-signature creation;
  oversized arguments fail with `AGENT_TOOL_ARGUMENTS_LIMIT`. Tests cover the
  exact encoded limit, one byte over, and rejection before schema validation or
  tool-provider invocation. No specification, supplement, manifest, or dependency
  changed.
- Pre-change reproduction: focused
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  oversized_tool_arguments_are_rejected_before_schema_validation_or_invocation`
  failed as expected: schema validation returned `AGENT_TOOL_ARGUMENTS` instead
  of an explicit size-limit result.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core` passed
  (47 tests; no failures; doc tests had 0 tests). Agent-core formatting check
  passed. The existing unused workspace dependency warning for `iws-system` at
  root `Cargo.toml:70` remains. Tests used local scripted model/tool providers;
  no live provider, tool server, listener, database, or SI corpus was used.
  Limitation: the selected backend may allocate the decoded argument value before
  the Agent boundary; this cap limits subsequent Agent serialization, validation,
  and dispatch work.
- Next globally ready P0 task remains IWS-009 (UI-only); IWS-017 remains blocked
  on IWS-015. IWS-071 remains blocked on its audit and Arsenal prerequisites.

- 2026-11-23 (IWS-087): Re-read the worklist and its recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, root runbook and Agent-library context.
  IWS-009 remains the next globally ready P0 but is UI-only; IWS-017 remains
  blocked on IWS-015. The Agentic completion contract and AGT-006/007 evidence
  informed this focused extension to IWS-082.
- `AgentRuntime::run_inner` previously left `completed` true after a later tool
  action followed a successful `task_complete`. A scripted Grok sequence
  `task_complete` -> `memory_read` -> assistant text reproduced false success.
  Each authorized tool invocation now clears the completion result before
  dispatch; a valid later `task_complete` result may set it again.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Added
  `action_after_task_completion_requires_a_new_completion`, which checks that
  later ordinary text cannot complete after another tool action. The existing
  `four_families_observe_tool_results_before_completing` regression verifies that
  completing after tool work remains supported.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  action_after_task_completion_requires_a_new_completion` failed as expected:
  the runtime returned a successful `ModelResponse` instead of reaching the
  completion gate.
- Verification: the focused regression passed after the fix. Combined
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (48 Agent-core and 17 System tests; 65 total; 0
  failures; main and doc-test targets had 0 tests). Agent-core formatting check
  passed. The existing unused-workspace-dependency warning for `iws-system` at
  root `Cargo.toml:70` remains. Tests used local scripted backends and tools;
  no live provider, tool server, database, or SI corpus was used. No kernel
  specification, supplement, manifest, or dependency changed.
- Next globally ready P0 task remains IWS-009 (UI-only); IWS-017 remains blocked
  on IWS-015. No further unblocked Agent-core item is currently listed.

- 2026-11-23 (IWS-088): Re-read the worklist and its recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic and LLM
  supplements. IWS-009 remains the next globally ready P0 but is UI-only, and
  remaining Agent integration work is dependency-gated. Rechecking
  `AgentRuntime::run_inner` found that a tool call on the final `max_steps`
  iteration was dispatched even though no model step remained to observe its
  result; the run then returned `AGENT_STEP_BUDGET`.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Non-empty tool-call batches on the final model
  step now fail with `AGENT_STEP_BUDGET` before provider invocation. Tool calls
  execute when a subsequent observation step remains; the model receives the
  result on that next round. Added boundary coverage for a one-step run, a
  two-step tool/result/completion run, and one-step text-only completion.
  No IPP specification, supplement, manifest, dependency, or lockfile changed.
- Pre-change reproduction: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  last_available_step_rejects_tool_calls_before_dispatch` failed as expected:
  the tool provider recorded an invocation before the run returned
  `AGENT_STEP_BUDGET`.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (50 Agent-core and 17 System tests; 67 total, no
  failures; main and doc-test targets had 0 tests). Agent-core formatting check
  passed. The existing unused-workspace-dependency warning for `iws-system` at
  root `Cargo.toml:70` remains. Tests used local scripted backends/providers
  and temporary fixtures only; no live provider, external tool server, database,
  or SI corpus was used.
- Next globally ready P0 task remains IWS-009 (UI-only); no other unblocked
  Agent-core task is currently listed. IWS-017 remains blocked on IWS-015.

- 2026-11-23 (IWS-089): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic and LLM supplements.
  IWS-009 remains the next globally ready P0 but is UI-only. Rechecking the
  Agent loop found that `call_id` was checked for emptiness/duplication but had
  no byte bound before being retained and echoed into a later model turn.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. AgentRuntime now accepts IDs up to 1,024 UTF-8
  bytes and returns `AGENT_TOOL_CALL_ID_LIMIT` for larger IDs before set
  insertion, schema validation, or tool invocation. Existing empty/duplicate-ID
  errors and tool permissions are unchanged. Regressions cover a 1,024-byte
  multibyte ID, a 1,025-byte ID rejected before provider invocation, and
  unchanged empty/duplicate-ID errors.
  No kernel specification, supplement, manifest, dependency, or lockfile changed.
- Pre-change reproduction: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  tool_call_id -- --nocapture` passed the exact-boundary case but failed the
  oversized-ID case: the Agent returned a successful model response after
  invoking the tool provider instead of returning a size-limit fault.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core` passed
  (54 unit tests; 0 failures; doc-test target had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and a recording deny-only provider; no live provider, tool server,
  database, or SI corpus was used. Next globally ready P0 task remains IWS-009
  (UI-only); IWS-017 remains blocked on IWS-015.

- 2026-11-23 (IWS-090): Re-read the worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic/LLM supplements.
  IWS-009 remains the next globally ready P0 but is UI-only. IWS-061 bounds
  user/history messages assembled by `AgentObject`; the public
  `AgentRuntime::run` path accepted an oversized initial `PromptSegment` when
  configured token budget allowed it. `run_inner` now applies the same
  65,536-byte UTF-8 cap before prompt-source processing/instruction insertion
  and returns `AGENT_INPUT_MESSAGE_LIMIT` before backend invocation.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Added deterministic exact-limit and one-byte-
  over multibyte regressions; the backend recorder confirms rejection happens
  before any model call.
- Pre-change reproduction: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_ -- --nocapture` passed the exact-boundary test but failed the
  oversized-input test: the scripted backend returned a successful response.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system` passed (56 Agent-core and 17 System tests; 73 total; no
  failures; main and doc-test targets had 0 tests). Agent-core formatting check
  passed. The existing unused-workspace-dependency warning for `iws-system` at
  root `Cargo.toml:70` remains. Tests used local scripted backends and
  temporary fixtures only; no live provider, tool server, database, or SI corpus
  was used. No kernel specification, supplement, manifest, dependency, or
  lockfile changed. Next globally ready P0 task remains IWS-009 (UI-only);
  IWS-017 remains blocked on IWS-015, and no other unblocked Agent-core task is
  currently listed.

- 2026-11-23 (IWS-091): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, the Agentic and LLM supplements, root README, and
  the Agent implementation-report context. IWS-009 remains the next globally
  ready P0 item but is UI-only; no other unblocked Agent-core task was listed.
  Source review confirmed that `ModelBackend` has no response-content byte
  guarantee. Although current HTTP adapters bound response bodies, the public
  Agent loop and standalone Object accepted arbitrary content from any backend;
  the loop could return it or retain it in a later model turn.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. Both Agent entry paths now reject content over
  65,536 UTF-8 bytes with `AGENT_RESPONSE_LIMIT` after response-identity
  validation and before usage accounting, tool dispatch, continuation, or
  output. The response cap aliases the existing prompt-message limit. Four local
  regressions cover exact-limit and one-byte-over multibyte content in the
  control loop and standalone Object; an oversized response proposing an
  authorized tool call is rejected without provider invocation. No specification,
  supplement, dependency manifest, or lockfile changed.
- Pre-change reproduction: `cargo test --locked --manifest-path '.\Cargo.toml'
  -p iws-agent-core` failed the two oversized-response regressions as expected;
  58 other tests passed. Exact-limit responses remained accepted.
- Verification: `cargo test --locked --manifest-path '.\Cargo.toml'
  -p iws-agent-core -p iws-system --quiet` passed (60 Agent-core and 17 System
  tests; 77 total, no failures). `cargo fmt --manifest-path
  '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check` passed. The existing
  unused-workspace-dependency warning for `iws-system` at root `Cargo.toml:70`
  remains. Tests used local scripted backends/providers only; no live provider,
  external tool server, database, or production data was used. The cap prevents
  oversized content from crossing the Agent boundary but cannot prevent a custom
  backend from allocating the response string first.
- Next globally ready P0 task remains IWS-009 (UI-only); IWS-017 remains blocked
  on IWS-015, and no other unblocked Agent-core task is currently listed.

- 2026-11-23 (IWS-092): Re-read the worklist and its recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, root runbook, and the applicable Agentic
  and LLM supplement requirements. IWS-009 remains the next globally ready P0
  but is UI-only; all listed Agent-core work was complete or dependency-gated.
  Rechecking `AgentRuntime::run_inner` found that response text was capped while
  provider-specific `TurnResponse.continuation` was copied into conversation
  state and re-serialized without an Agent-side byte limit.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. AgentRuntime now compact-JSON encodes continuation
  data through the capped writer with a 2 MiB limit, returning
  `AGENT_CONTINUATION_LIMIT` before tool dispatch or a later model round. Added
  exact-limit re-injection, one-byte-over rejection-before-tool-dispatch, and
  truncation/refusal-precedence regressions. No IPP specification, supplement,
  manifest, dependency, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path '.\Cargo.toml' -p iws-agent-core
  oversized_model_continuation_is_rejected_before_tool_dispatch -- --nocapture`
  failed as expected: the runtime returned a successful response after invoking
  the tool despite the oversized continuation.
- Verification:
  `cargo test --locked --manifest-path '.\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (63 Agent-core and 17 System tests; 80 total,
  no failures). Agent-core formatting check passed:
  `cargo fmt --manifest-path '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and tools only; no live provider, tool server, database, or SI corpus
  was used.
- Limitation: the backend/provider may allocate the decoded continuation before
  the Agent boundary; the 2 MiB cap limits subsequent Agent serialization and
  retention. Next globally ready P0 remains IWS-009 (UI-only); IWS-017 remains
  blocked on IWS-015, and no other unblocked Agent-core task is currently listed.

- 2026-11-23 (IWS-093): Re-read the worklist and its recent Log, IPP v0.3.0
  guardrail/settlement/construction/invariant sections and Appendix A, Arsenal
  v0.0.2, and the applicable Agentic and LLM supplements. The listed Agent-core
  tasks were complete, with IWS-009 still the next P0 but UI-only. Rechecking
  the Agent entry points found that request/invocation IDs and the selected
  correlation scope had no UTF-8 byte limit. Added 1,024-byte limits with
  `AGENT_REQUEST_ID_LIMIT` and `AGENT_SCOPE_ID_LIMIT`; `AgentObject` validates
  invocation IDs before constructing/cloning the model request, and runtime
  scope validation occurs before backend/tool use. The per-step model request ID
  adds at most 11 ASCII bytes after the bounded base ID.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. Exact-limit multibyte IDs remain accepted;
  one-byte-over request IDs and scopes fail before backend/tool invocation.
  No IPP specification, supplement, manifest, dependency, or lockfile changed.
- Pre-change reproduction: `cargo test --locked --manifest-path '.\Cargo.toml'
  -p iws-agent-core oversized -- --nocapture` failed the three new oversized-ID
  regressions as expected; the exact-boundary cases passed with
  `cargo test --locked --manifest-path '.\Cargo.toml' -p iws-agent-core
  byte_limit -- --nocapture`.
- Verification: `cargo test --locked --manifest-path '.\Cargo.toml'
  -p iws-agent-core -p iws-system --quiet` passed (69 Agent-core and 17 System
  tests; 86 total, no failures). Agent-core formatting check passed:
  `cargo fmt --manifest-path '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains.
- Limitation: the incoming `ObjectRequest` may already have allocated an
  oversized identifier before it reaches AgentObject; the new checks prevent
  further cloning, retention, or backend/tool use. Next globally ready P0 is
  IWS-009 (UI-only); IWS-017 remains blocked on IWS-015, with no remaining
  unchecked Agent-core task currently listed.

- 2026-11-23 (IWS-094): Re-read the worklist and its current status, recent Log,
  IPP v0.3.0, Arsenal v0.0.2, Kernel instructions, and applicable Agentic, LLM,
  and Flow Control supplements. IWS-009 remains the next globally ready P0 but
  is UI-only; previous Agent-core hardening tasks are complete. Rechecking
  direct `AgentRuntime::run` found that it bounded each prompt segment's text
  without bounding the number of segments. An arbitrary array of empty segments
  could therefore pass the byte check and be repeatedly cloned/serialized;
  `AgentObject` already caps history at 20 messages.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. Added shared 20-history/22-initial-segment
  limits; the runtime returns `AGENT_INPUT_MESSAGE_COUNT_LIMIT` before
  per-segment scanning or model-request cloning. Exactly 22 initial segments
  remain accepted, and the backend sees the extra runtime instruction as the
  23rd segment. A 23-segment request is rejected before backend invocation.
  No IPP specification, supplement, manifest, dependency, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path '.\Cargo.toml' -p iws-agent-core
  direct_runtime_rejects_too_many_prompt_segments_before_backend_call
  -- --nocapture` failed as expected: the runtime returned a successful
  `ModelResponse` for 23 empty prompt segments.
- Verification:
  `cargo test --locked --manifest-path '.\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (71 Agent-core and 17 System tests; 88 total,
  no failures; doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check` passed. The existing
  unused-workspace-dependency warning for `iws-system` at root `Cargo.toml:70`
  remains. Tests used local scripted backends only; no live provider, tool
  server, persistent database, or SI corpus was used.
- Limitation: the caller constructs `ModelRequest.messages` before passing it
  into AgentRuntime. The new cap prevents further iteration/cloning and backend
  use but cannot prevent the caller's initial allocation. Next globally ready
  P0 remains IWS-009 (UI-only); IWS-017 remains blocked on IWS-015, with no
  remaining unchecked Agent-core task currently listed.

- 2026-11-23 (IWS-095): Re-read the worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, Agentic and LLM supplements, README,
  and Agent implementation-report context. IWS-009 remains the next globally
  ready P0 but is UI-only. Source review found `AgentObject` cloned the trusted
  manifest role into the initial prompt without applying the 65,536-byte
  per-segment limit on its standalone backend path; a larger configured token
  budget allowed the oversized role to reach the backend.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs` and
  `Auto_Work/Auto_work_log.md`. `AgentObject` now checks the manifest role's
  UTF-8 byte length before cloning it into prompt assembly and returns
  `AGENT_INPUT_MESSAGE_LIMIT` when it exceeds the shared limit. Added regressions
  proving exactly 65,536 bytes remain accepted and 65,537 bytes fail before
  backend invocation. AgentRuntime's direct prompt-segment validation remains
  unchanged.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  manifest_role -- --nocapture` failed the oversized-role regression as expected:
  the standalone Agent invoked the backend and returned a successful response.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (73 Agent-core tests and 17 System tests; 90
  total, no failures; binary/doc-test targets had 0 tests). Agent-core formatting
  check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for `iws-system`
  at root `Cargo.toml:70` remains. Tests use a local scripted backend; no live
  provider or production data was used. No dependency manifest, lockfile, kernel
  specification, or supplement changed.
- Limitation: the manifest role is already allocated before `AgentObject`
  receives the manifest; this check prevents the extra prompt clone and backend
  forwarding, not the caller's initial allocation. Next globally ready P0 task:
  IWS-009 (UI-only). No unchecked Agent-core task remains listed; IWS-017
  remains blocked on IWS-015.

- 2026-11-23 (IWS-096): Re-read the worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic, LLM, and Flow Control
  supplements. IWS-009 remains the next globally ready P0 task but is UI-only;
  listed Agent-core hardening items were complete, while remaining Agent-related
  roadmap items are dependency-gated. Source review found that model-proposed
  `ToolCall.tool_id` values had no byte bound before descriptor matching, while
  tool-call, request, and scope identifiers already had limits.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Added a 1,024-byte UTF-8 limit for manifest-bound
  tool IDs and proposed tool IDs. Oversized configured bindings now fail
  `AgentRuntime::validate`; oversized model proposals return
  `AGENT_TOOL_ID_LIMIT` before descriptor matching or tool-provider invocation.
  A 1,024-byte multibyte tool ID remains usable. No specification, supplement,
  dependency manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  tool_id -- --nocapture` failed the oversized-proposal and oversized-binding
  regressions as expected; the exact-boundary case passed.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  --quiet` passed (76 unit tests; 0 failures; doc-test target had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and tool providers only; no live provider, tool server, database, or
  SI corpus was used.
- Limitation: the backend has already materialized the proposed ID before
  `AgentRuntime` receives it; the new bound prevents further descriptor matching
  work and provider dispatch, not the backend's initial allocation. Next globally
  ready P0 remains IWS-009 (UI-only); IWS-017 remains blocked on IWS-015.

- 2026-11-23 (IWS-097): Re-read this worklist and its Log, the applicable IPP
  v0.3.0 guardrail/settlement/construction/invariant sections and Appendix A,
  Arsenal v0.0.2, and the Agentic supplement. IWS-009 remains the first existing
  P0 to recheck (UI-only), and IWS-062 is the first new evidence task;
  no listed Agent-core task was unblocked. Source review found that `run_inner`
  materialized unbounded JSON vectors for the accumulated conversation and tool
  definitions before checking the token budget. Large configured step/token
  budgets did not provide an aggregate context limit.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. Tool definitions now stream through the capped
  writer with the existing 2 MiB Agent JSON limit before cloning into model
  offers. Conversation serialization is capped at 8 MiB before it is sent to a
  backend; both limits return `AGENT_MODEL_CONTEXT_LIMIT`. Allowed descriptors
  are retained by reference, and exact-limit inputs remain accepted. Added exact
  and over-limit regressions plus a local scripted test proving an oversized
  tool definition is rejected without a model invocation. The 8 MiB conversation
  ceiling preserves the existing 2 MiB continuation limit and one bounded tool
  batch. No kernel specification, supplement, manifest, dependency or lockfile
  changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  oversized_model_tool_definitions_fail_before_backend_invocation -- --nocapture`
  failed as expected: the runtime called the scripted backend and returned
  `Verified` for a tool definition over 2 MiB.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core model_
  -- --nocapture` passed (13 tests).
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (79 Agent-core and 17 System tests; 96 total).
  Agent-core formatting check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and providers only; no live provider, tool server, database, or SI
  corpus was used.
- Limitation: the Agent caps its subsequent serialized model context and stops
  before backend invocation; it cannot bound descriptor storage or result
  allocations already owned by a ToolProvider/backend. Next globally ready P0
  to recheck remains IWS-009 (UI-only); IWS-062 is the first new evidence task.
  IWS-017 remains blocked on IWS-015, with no unchecked Agent-core task
  currently listed.

- 2026-11-23 (IWS-098): Re-read the worklist and Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic supplement. IWS-009
  remains the next globally ready P0 but is UI-only; selected a focused Agent
  boundary gap after confirming IWS-093 is complete. `validate_agent_identifier`
  enforced only a maximum byte length, allowing empty request/invocation IDs
  and empty tool scopes. This could produce non-unique request identities or
  collapse stateful providers onto an empty session scope.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. AgentRuntime now rejects empty request IDs and
  scopes with `AGENT_REQUEST_ID_REQUIRED` and `AGENT_SCOPE_ID_REQUIRED`.
  AgentObject's standalone invocation and runtime correlation paths use these
  checks before backend invocation. Added four deterministic regressions for
  direct request ID/scope, standalone invocation ID, and runtime correlation ID.
  No kernel specification, supplement, dependency manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  empty_ -- --nocapture` failed all four new regressions: the runtime returned
  successful responses for empty request/scope values, and AgentObject reached
  the backend with empty invocation/correlation IDs.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (83 Agent-core and 17 System tests; 100 total,
  no failures; binary/doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and temporary fixtures only; no live provider, tool server, database,
  or SI corpus was used. Next globally ready P0 task remains IWS-009 (UI-only);
  IWS-017 remains blocked on IWS-015.

- 2026-11-23 (IWS-099): Re-read the worklist and Log, IPP v0.3.0 sections 5.5,
  5.8, 6.3, 8.2, 10, 11 and Appendix A, Arsenal v0.0.2, Kernel instructions,
  and the applicable Agentic supplement. The listed Agent-core boundary items
  through IWS-098 were complete. `AgentRuntime::run` did not bound direct
  `ModelRequest.model_id` or `response_schema`; the schema was neither size
  limited nor included in token-budget accounting before per-round request
  cloning. `AgentObject::new` also accepted model IDs over the runtime's
  1,024-byte identifier limit.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and
  `Auto_Work/Auto_work_log.md`. Runtime requests now reject empty model IDs with
  `AGENT_MODEL_ID_REQUIRED` and model IDs over 1,024 UTF-8 bytes with
  `AGENT_MODEL_ID_LIMIT`. AgentObject construction enforces the same length cap.
  Response schemas are compact-JSON capped at 2 MiB with
  `AGENT_MODEL_CONTEXT_LIMIT`, and their encoded bytes are included in the
  request token budget before backend invocation.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  model_id -- --nocapture` failed the three new empty/oversize rejection tests;
  exact-limit IDs passed.
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  response_schema -- --nocapture` failed the oversize and token-budget tests;
  the exact 2 MiB schema passed.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (91 Agent-core and 17 System tests; 108 total,
  no failures; binary/doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Fixtures used scripted local
  backends; no live provider, tool server, database, or SI corpus was used.
  The schema cap bounds Agent-side serialization and later processing; the
  caller has already allocated the `Value` before `AgentRuntime::run`.
  No kernel specification, supplement, dependency manifest, or lockfile changed.
  The first listed globally ready P0 remains IWS-009 (UI-only); IWS-017 remains
  blocked on IWS-015, with no unchecked Agent-core task currently listed.

- 2026-11-23 (IWS-100): Re-read the worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the Agentic supplement. All listed
  Agent-core hardening tasks through IWS-099 were complete. Source recheck found
  that public `AgentRuntime::run` validated tool bindings but skipped the shared
  `AgentManifest::validate` check; an unsupported IPP version reached a
  successful model response, while an invalid zero timeout could be reported
  as a timeout instead of a manifest error.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. `AgentRuntime::validate` now checks the manifest
  before tool bindings. Runtime admission validates the manifest before using
  its timeout, returns `AGENT_MANIFEST_INVALID`, and settles the control as
  failed; tool-binding errors remain `AGENT_TOOL_BINDING_INVALID` and continue
  through the bounded execution path.
- Pre-change reproduction:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_rejects_invalid_manifest_before_backend_call -- --nocapture`
  failed as expected: an invalid `ipp_version` produced a successful
  `ModelResponse`.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (92 Agent-core and 17 System tests; 109 total,
  no failures; binary/doc-test targets had 0 tests). Agent-core formatting check
  passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. Regressions cover invalid version, zero steps, zero timeout,
  validation API rejection, no backend call, and failed terminal state. The
  existing unused-workspace-dependency warning for `iws-system` at root
  `Cargo.toml:70` remains. Tests used local scripted backends only; no live
  provider, external tool server, database, or SI corpus was used. No kernel
  specification, supplement, manifest, dependency, or lockfile changed. Next
  globally ready P0 remains IWS-009 (UI-only); IWS-017 remains blocked on
  IWS-015, with no unchecked Agent-core hardening task currently listed.

- 2026-11-23 (Agent follow-up review): Re-read the worklist and latest Agent
  entries. No unchecked Agent-core item is currently unblocked; the global next
  P0 remains IWS-009 (UI-only), and IWS-017 depends on IWS-015. A candidate
  concern that `run_bounded` could overflow for a maximal timeout did not
  reproduce: a scripted `AgentRuntime` call with `timeout_ms = u64::MAX`
  completed and returned a response on this Windows runtime. The tentative test
  and task entry were removed; no IWS_Agent source or kernel specification
  changed.
- Verification:
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  unrepresentable_runtime_timeout_fails_without_backend_call -- --nocapture`
  exited 101 because the exploratory test expected `AGENT_TIMEOUT_LIMIT` but
  received a successful scripted `ModelResponse` (`request_id: "turn:1"`).
  Treat this as a disproven hypothesis, not a product-test pass. A TODO/FIXME
  search found no explicit placeholders under `IWS_Agent`. Next global P0 is
  IWS-009; no Agent change was made rather than bypassing gated or dependency-
  blocked work.

- 2026-11-23 (IWS-009): Re-read the worklist and recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and workspace README. The listed
  Agent-core work was complete or dependency-gated, so selected the first ready
  P0, IWS-009. Source review reproduced stale initialization/selection and
  send-completion races, plus clearing the active conversation before a
  replacement refresh had succeeded.
- Changed files: `IWS_UI/IWS_UI_system_front/src/App.tsx`,
  `IWS_UI/IWS_UI_system_front/src/App.test.tsx`,
  `IWS_UI/IWS_UI_system_front/package.json`,
  `IWS_UI/IWS_UI_system_front/package-lock.json`, and this worklist.
  Added exact-version `@testing-library/react` and `jsdom` dev dependencies for
  the focused DOM tests.
  Request generations and an active-session reference now guard message commits;
  refresh commits the session list and transcript only after both reads succeed.
  Send completion is scoped to its original request/session, and existing
  sessions remain selectable during a pending send. Unmount invalidates pending
  requests. Failed recovery leaves existing messages in place and surfaces the
  refresh error.
- Pre-change reproduction:
  `npm --prefix 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_system_front' test`
  exited 1: three new UI race/refresh tests failed, while the existing API tests
  and unmount smoke test passed.
- Verification:
  `npm --prefix 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_system_front' test -- --reporter=dot`
  passed (2 test files, 7 tests).
  `npm --prefix 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_system_front' run typecheck`
  passed.
  `npm --prefix 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_system_front' run build -- --outDir '..\runtime\browser-validation'`
  passed (`tsc -b` and Vite production build; 1,943 modules transformed).
  The isolated output and generated `tsconfig.tsbuildinfo` were removed; the
  existing `IWS_UI/runtime/browser` bundle was untouched. Tests used local
  deferred API mocks only. No kernel specification, supplement, runtime
  profile, provider, database, or SI corpus changed.
- Limitation: the UI still uses one global busy flag to prevent a second send;
  users can switch conversations during a pending send but cannot submit another
  message until it settles. Next ready P0 task: IWS-010.

- 2026-11-23 (IWS-101): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic supplement. IWS-009 is complete;
  the remaining listed Agent-core items are complete or dependency-gated.
  Selected a narrow direct-runtime contract gap: `AgentObject` already caps
  output tokens using `ModelBackend::max_output_tokens`, but public
  `AgentRuntime::run` did not apply that declared backend ceiling and accepted a
  zero output request.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and
  `Auto_Work/Auto_work_log.md`. `run_inner` now takes the minimum of the
  caller's output limit and backend-declared maximum before further request
  processing; the existing per-round token-budget cap still applies. Zero
  requested or effective limits fail with `AGENT_OUTPUT_BUDGET_INVALID`
  before backend invocation. Deterministic regressions verify zero caller and
  backend limits, reduction to a backend cap, and preservation of a lower caller
  limit. No supplement, kernel specification, profile, dependency, or lockfile
  changed.
- Pre-change reproduction: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_ -- --nocapture` ran 21 direct-runtime tests; the two new
  regressions failed as expected. A zero-limit request returned a successful
  scripted response, and a requested limit of 64 was forwarded despite the
  backend declaring a limit of 8.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (94 Agent-core and 17 System tests; 111 total,
  no failures; binary/doc-test targets had 0 tests). Agent-core formatting check
  passed: `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and temporary fixtures only; no live provider, tool server, database,
  or SI corpus was used. The declared backend ceiling is request metadata, not
  independent proof of provider behavior. Next globally ready P0: IWS-010;
  IWS-017 remains blocked on IWS-015, and no further unblocked Agent-core task
  remains.

- 2026-11-24 (IWS-010): Re-read the worklist and Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic supplement. IWS-009 is complete;
  selected the next ready P0 API-boundary task, which gates reliable use of
  runtime/session/message data by the Agent UI. Source review confirmed that
  successful responses were returned through generic casts and JSON parse
  failures became `null`.
- Changed files: `IWS_UI/IWS_UI_system_front/src/api.ts`,
  `IWS_UI/IWS_UI_system_front/src/api.test.ts`, and this worklist. Added explicit
  guards for runtime metadata, session summaries/lists, and chat messages/lists.
  Invalid JSON, null bodies, and wrong-shaped target responses now throw
  `ApiError` with `API_RESPONSE_INVALID`. Non-2xx errors use a validated error
  envelope and retain the server's code/message; void operations use a separate
  path so empty 204 responses remain successful. Other JSON endpoints retain
  their prior DTO typing and are outside this task's response-shape scope.
- Verification: `npm --prefix 'D:\20261016 Information Welfare
  System\IWS_UI\IWS_UI_system_front' test -- --reporter=dot` passed (2 test
  files, 12 tests). `npm --prefix 'D:\20261016 Information Welfare
  System\IWS_UI\IWS_UI_system_front' run typecheck` passed. Tests use mocked
  local fetch responses only; no provider, server, database, or production data
  was used. No kernel specification, supplement, dependency manifest, or
  lockfile changed. Next ready P0 task: IWS-011.

- 2026-11-24 (IWS-011): Re-read this worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, the Agentic and LLM supplements, README,
  and implementation-report context. IWS-010 was complete; chose the earlier
  ready main-list P0 profile-discovery task rather than IWS-012 concurrency or
  the later IWS-062 evidence task.
- Changed files: `IWS_System/IWS_System_core/src/composition.rs`,
  `IWS_System/IWS_System_core/src/application.rs`,
  `README.md`,
  `IWS_UI/IWS_UI_system_front/src/api.ts`,
  `IWS_UI/IWS_UI_system_front/src/api.test.ts`,
  `IWS_UI/IWS_UI_system_front/src/WorkspacePanels.tsx`,
  `IWS_UI/IWS_UI_system_front/src/WorkspacePanels.test.tsx`, and this worklist.
  Optional profile discovery now reports at most 64 diagnostics, using fixed
  reason codes and sanitized basename labels capped at 64 characters. It
  continues loading valid siblings, rejects duplicate IDs, distinguishes
  unavailable credentials from invalid configuration, and leaves the active
  profile's explicit construction failure behavior unchanged. The authenticated
  runtime response exposes these diagnostics, and Local profile settings shows
  a safe explanation without raw error strings, credential values, or full
  paths. Updated the root runbook accordingly.
- Verification: `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system` passed
  (21 tests); the isolated four-agent offline smoke passed (1 test).
  `cargo test --locked --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' --workspace` passed
  (192 tests across 34 targets; no failed targets). System crate and workspace
  formatting checks passed. `npm --prefix 'D:\20261016 Information Welfare
  System\IWS_UI\IWS_UI_system_front' test -- --reporter=dot` passed (3 files,
  14 tests), and the frontend typecheck passed. Tests used temporary files,
  databases, scripted builders and mocked fetch responses; no live provider,
  credential, or production profile data was used. No kernel specification,
  supplement, dependency manifest, or lockfile changed. Existing unused-
  dependency warnings for `iws-system` and `iws-utility` remain. Next ready P0
  task: IWS-012.

- 2026-11-24 (IWS-019): Re-read this worklist and its Log, IPP v0.3.0 sections
  5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, Arsenal v0.0.2, the Agentic
  supplement, Kernel instructions, README and implementation-report context.
  Confirmed that AgentObject's ordinary message object omitted terminal state,
  System retained only assistant text, and Agent faults lost their reason at the
  API boundary. Chose this ready P0 because the run explicitly targets IWS_Agent;
  IWS-012 is the earlier global P0 but lies outside that component scope.
- Changed files: `Cargo.lock`, `README.md`, `examples/agent.offline.json`,
  `examples/ipp.offline.json`, `IWS_Kernel/Agentic_package/src/workflow.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/{lib.rs,control_loop.rs}`,
  `IWS_Agent/IWS_IPP_Agent_chat_history/{Cargo.toml,src/lib.rs}`,
  `IWS_System/IWS_System_core/src/{application.rs,facilitation.rs}`,
  `IWS_System/IWS_System_utility/src/audit.rs`,
  `IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs`,
  `IWS_UI/IWS_UI_system_front/src/{api.ts,api.test.ts,App.tsx,App.test.tsx,styles.css}`,
  the four active `IWS_System/runtime/profiles/agent.*.json` manifests,
  `IWS_System/runtime/profiles/ipp.agents.json`,
  `IWS_System/runtime/profiles/resources/schemas/chat-response-v2.json`, and
  this worklist. Added shared version-1 terminal outcome types; AgentObject marks
  completed/escalated outputs; System stores status/reason metadata in a new
  additive SQLite schema-v3 table. The authenticated v2 message routes return
  validated envelopes and expose persisted outcomes; v1 strips the additive
  metadata to preserve its old shape. Updated example and active IPP profiles,
  manifest result-schema references and bundled response schema to
  `iws.chat.response.v2`. `Cargo.lock` records the new internal
  `iws-agent-history` -> `iws-agentic` dependency; no external dependency was
  added. No live provider, listener, production database or SI corpus was used.
- Verification:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' --all -- --check` passed.
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' --workspace --quiet`
  passed (all targets; no failures), including the isolated four-agent offline
  construction/invocation test. Frontend tests passed (`3` files, `17` tests):
  `npm --prefix 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_system_front' test -- --reporter=dot`.
  `npm --prefix 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_system_front' run typecheck`
  passed. The frontend production build passed with
  `npm --prefix 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_system_front' run build -- --outDir '..\runtime\outcome-validation-final-20261124'`;
  the isolated build output and `tsconfig.tsbuildinfo` were removed. A PowerShell
  JSON/contract check confirmed all four active channels and Agent manifests
  reference the v2 schema. Existing unused-workspace-dependency warnings for
  `iws-system` and `iws-utility` remain.
- Limitations: there is no active-turn cancellation registry or Stop UI yet
  (IWS-024/IWS-025); the envelope and reason mapping cover a cancelled outcome
  without claiming that the current UI can trigger one. IWS-020 remains GATED
  for the channel/profile history-sharing decision. Next globally ready P0:
  IWS-012; IWS-017 remains blocked on IWS-015, and no other unblocked
  Agent-specific task is listed.

- 2026-11-24 (IWS-102): Re-read the current worklist and To do List, recent Log
  entries, IPP v0.3.0, Arsenal v0.0.2, Kernel instructions, README,
  implementation-report context, and Agentic supplement. No unblocked
  Agent-specific task was listed after IWS-019, so added this focused follow-up
  rather than taking the global System task IWS-012. A custom stop hook could
  append `Continue` text as a `TurnMessage::User` without checking the
  `UserContent` trust declaration.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. Stop continuations now fail with
  `AGENT_PROMPT_TRUST_CONTRACT_MISMATCH` when `user_content` is not declared,
  before a further backend call. Added deterministic denied/allowed coverage;
  declared user content retains the existing continuation behavior.
- Pre-change reproduction: `cargo test --locked --offline --manifest-path
  '.\Cargo.toml' -p iws-agent-core
  stop_hook_user_message_requires_user_content_trust_declaration -- --nocapture`
  failed as expected: the undeclared profile made a second model call and
  returned successfully.
- Verification: `cargo test --locked --offline --manifest-path '.\Cargo.toml'
  -p iws-agent-core --quiet` passed (96 tests; no failures); Agent-core
  formatting check passed:
  `cargo fmt --manifest-path '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`.
  The only Cargo warning was the existing unused workspace dependency
  `iws-system`. No kernel specification, supplement, dependency, profile,
  provider, or lockfile changed.
- Next globally ready P0 remains IWS-012, outside the IWS_Agent scope.
  IWS-017 remains blocked on IWS-015; no further unblocked Agent-specific task
  is listed.

- 2026-11-24 (IWS-103): Re-read the current worklist and Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic supplement.
  The globally ready P0, IWS-012, is outside the requested Agent component;
  IWS-017 remains blocked on IWS-015. A focused lifecycle test exposed a
  cancellation race: `run_bounded` could poll the cancellation watcher as
  pending, then poll a ready future that synchronously requested cancellation
  and returned success. `cancel()` accepted the request while the state was
  still nonterminal, but `run_bounded` published `Completed`.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. Terminal result selection now checks the cancellation signal under
  the same transition lock used by `cancel()`, making cancellation and terminal
  publication linearizable. A cancellation accepted before settlement now
  returns `AGENT_CANCELLED` and leaves `WorkflowState::Cancelled`; cancellation
  after terminal settlement and sequential control reuse retain their existing
  behavior. No kernel specification, supplement, dependency, profile, or
  lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  cancellation_before_successful_terminal_commit_is_honored -- --nocapture`
  failed as expected: the test received `Ok(())` instead of cancellation.
- Verification: the focused regression passed (1 test). Combined
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (97 Agent-core and 23 System tests; no failures;
  doc-test targets had 0 tests). Agent-core formatting check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for `iws-system`
  at root `Cargo.toml:70` remains. Tests used local scripted fixtures only; no
  live provider, tool server, database, or SI corpus was used.
- Limitation: this linearizes local turn state only; it does not prove a remote
  model/provider or an already-started side effect stopped. IWS-024/IWS-025
  remain the gated system/UI work for exposing active-turn control.
- Next globally ready P0 task: IWS-012 (outside IWS_Agent). IWS-017 remains
  blocked on IWS-015; no further unblocked Agent-specific task is listed.

- 2026-11-24 (IWS-104): Re-read the worklist and recent Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic and LLM supplements.
  The globally ready P0, IWS-012, remains outside the IWS_Agent scope; IWS-017
  remains blocked on IWS-015. Source review found that `max_steps` is a `u32`
  with no upper validation bound. With `max_steps = u32::MAX`,
  `saturating_add` can leave an action count at the limit when another proposed
  action overflows it, allowing the `>` check to pass.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. Added `reserve_tool_action_batch` to convert and add the proposed
  batch size with checked arithmetic, rejecting overflow or a count above the
  configured limit with `AGENT_ACTION_BUDGET`. The Agent computes the reservation
  before validating individual calls and commits it after validation but before
  tool invocation; the exact configured limit remains accepted. No kernel
  specification, supplement, dependency manifest, or lockfile changed.
- Verification: `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (98 Agent-core and 23 System tests; 121 total;
  no failures; doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local arithmetic
  fixtures; no live provider, tool server, database, or SI corpus was used.
- Limitation: the overflow boundary requires a manifest with `max_steps` set to
  `u32::MAX`; lower configured maxima already reject a batch that exceeds their
  limit. Next globally ready P0 task: IWS-012 (outside IWS_Agent); IWS-017 remains
  blocked on IWS-015, with no further unblocked Agent-specific task listed.

- 2026-11-24 (IWS-105): Re-read the current worklist and Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the Agentic supplement. IWS-012
  remains the globally ready P0 outside the requested Agent scope, while
  IWS-017 remains blocked on IWS-015. Source review found that dropping an
  admitted Agent future releases `TurnAdmissionGuard` without settling a
  nonterminal state or clearing queued steering, allowing a reused control to
  expose stale state or consume abandoned steering.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and this worklist. Guard drop now
  commits `Failed`, or `Cancelled` if cancellation was accepted before
  settlement, while preserving already-terminal states. It clears pending
  steering and resets cancellation/admission state. The queue uses a short-held
  synchronous mutex to permit deterministic cleanup in `Drop`; early-failure
  cleanup is synchronous as well. No kernel specification, supplement,
  dependency, profile, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  dropping_admission_guard_settles_unfinished_turn_and_clears_steering -- --nocapture`
  failed as expected: dropping the guard left `WorkflowState::Interpreting`
  instead of settling as `Failed`.
- Verification: the focused regression passed (1 test). Combined
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (99 Agent-core and 23 System tests; no failures;
  doc-test targets had 0 tests). Agent-core formatting check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for `iws-system`
  at root `Cargo.toml:70` remains. Tests used local controls/backends only; no
  live provider, tool server, database, or SI corpus was used.
- Limitation: this fixes local turn settlement and steering retention only; it
  does not prove a remote model/provider or an already-started tool side effect
  stopped. IWS-024/IWS-025 remain the gated system/UI work for exposing active
  turn control. Next globally ready P0 task: IWS-012 (outside IWS_Agent);
  IWS-017 remains blocked on IWS-015, with no further unblocked Agent-specific
  task listed.

- 2026-11-24 (IWS-106): Re-read the current worklist and Log, IPP v0.3.0
  checklist sections, Arsenal v0.0.2, Kernel instructions, and the applicable
  Agentic supplement. IWS-012 remains the globally ready P0 outside the
  requested Agent scope; IWS-017 remains blocked on IWS-015. Source review found
  that `fail_if_unsettled` committed early validation failures as `Failed`
  without checking an accepted cancellation, unlike bounded settlement and
  admission-guard drop.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and this worklist. Failure settlement
  now atomically selects `Cancelled` or `Failed` under the lifecycle transition
  lock. AgentObject and AgentRuntime propagate `AGENT_CANCELLED` when cancellation
  wins; ordinary validation faults, already-terminal outcomes, and steering
  cleanup remain intact. Added regressions for pre-cancelled malformed Object
  input, invalid runtime manifests, and steering cleanup.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  accepted_cancellation -- --nocapture` failed both regressions as expected:
  malformed input returned `AGENT_INPUT_MESSAGE_REQUIRED` and invalid manifest
  returned `AGENT_MANIFEST_INVALID` instead of `AGENT_CANCELLED`.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (102 Agent-core and 23 System tests; no failures;
  doc-test targets had 0 tests). Agent-core formatting check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for `iws-system`
  remains. No kernel specification, supplement, dependency, profile, or lockfile
  changed. Tests used local scripted backends and controls only; no live provider,
  tool server, database, or SI corpus was used.
- Limitation: this preserves local cancellation outcomes for pre-loop failures;
  it does not remotely cancel an in-progress provider call or undo a started tool
  side effect. IWS-024/IWS-025 remain the gated system/UI work. Next globally
  ready P0 task is IWS-012 (outside IWS_Agent); IWS-017 remains blocked on
  IWS-015, with no further unblocked Agent-specific task listed.

- 2026-11-24 (IWS-107): Re-read the current worklist and Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic supplement.
  IWS-012 remains the globally ready P0 outside the requested Agent scope.
  Source review found that an asynchronous `before_tool` hook can accept
  `TurnControl::cancel()` after `run_bounded` polls its cancellation receiver;
  ready authorization/provider futures could then dispatch the tool before
  settlement observes the signal.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. Added action admission synchronized with cancellation under the
  lifecycle transition lock. The Agent checks after authorization and the live
  enablement check, before `invoke_in`; cancellation accepted before admission
  prevents dispatch. Added regressions for cancellation before the first tool
  and between two calls in one batch; the recording fixture confirms the first
  call reached the provider and the second was withheld. No IPP specification,
  supplement, dependency manifest, profile, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  cancellation_during_authorization_prevents_tool_dispatch -- --nocapture`
  failed as expected: the recording provider was invoked after its authorization
  hook accepted cancellation.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  cancellation_ -- --nocapture` passed (8 tests).
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (104 Agent-core and 23 System tests; 127 total;
  no failures).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` remains. Tests used local scripted backends and a recording
  provider only; no live model, external tool server, database, or SI corpus was
  used. The workspace root has no Git metadata; no rollback or commit was
  assumed.
- Limitation: cancellation and action admission are locally linearized. An
  action admitted before a later cancellation may still execute; cancellation
  does not undo an in-flight provider call or remote side effect. IWS-012 is the
  next globally ready P0 outside `IWS_Agent`; IWS-017 remains blocked on IWS-015,
  and no further unblocked Agent-specific task is listed.

- 2026-11-24 (IWS-108): Re-read the current worklist and Log, IPP v0.3.0
  guardrail, settlement, construction and invariant sections, Arsenal v0.0.2,
  the Agentic supplement, Kernel instructions, README and implementation-report
  context, and the Agent control loop. IWS-012 remains the next globally ready
  P0 outside `IWS_Agent`. Source review found that a ready tool invocation could
  accept cancellation and return within the same poll; the loop then started
  another model request before `run_bounded` could poll its cancellation watcher.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. Added `TurnControl::admit_model_request`, which checks cancellation
  and transitions to `Interpreting` under the lifecycle lock immediately before
  each backend request. A cancellation accepted first now prevents that request;
  a request admitted first remains in flight. No IPP specification, supplement,
  dependency, profile or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  '.\Cargo.toml' -p iws-agent-core
  cancellation_during_ready_tool_outcome_prevents_next_model_request -- --nocapture`
  failed as expected: the backend observed two requests instead of one after the
  tool provider accepted cancellation and returned immediately.
- Verification: the same focused test passed (1 test). Combined
  `cargo test --locked --offline --manifest-path '.\Cargo.toml'
  -p iws-agent-core -p iws-system --quiet`
  passed (105 Agent-core and 23 System tests; no failures; doc-test targets had
  0 tests). Agent-core formatting check passed:
  `cargo fmt --manifest-path '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`.
  The existing unused-workspace-dependency warning for `iws-system` remains.
  Tests used local scripted fixtures only; no live provider, external tool
  server, database, or SI corpus was used.
- Limitation: cancellation remains local. It does not stop a model request
  already admitted before the signal, undo a tool action already started, or
  prove remote work stopped. IWS-012 is still the next globally ready P0 outside
  `IWS_Agent`; IWS-017 remains blocked on IWS-015, with no further unblocked
  Agent-specific task listed.

- 2026-11-24 (IWS-109): Re-read the worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, Agentic and LLM supplements, README,
  implementation-report search results, and the AgentRuntime source/tests.
  IWS-012 remains the globally ready P0 outside `IWS_Agent`; the listed
  Agent-specific tasks were complete or dependency-gated. Source review showed
  direct `AgentRuntime::run` bounded `response_schema` but relied on custom
  `ModelBackend::complete_turn` implementations to honor the structured-output
  capability and validate their final response.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. AgentRuntime now rejects a requested schema when the backend does
  not advertise structured output (`LLM_INVALID_REQUEST`), before model
  invocation. No-tool responses are parsed with the strict JSON parser and
  checked against the requested schema before stop handling; malformed or
  mismatched content returns `LLM_OUTPUT_SCHEMA_MISMATCH`. Tool-call rounds
  remain valid continuations and are not checked as final output. No kernel
  specification, supplement, profile, dependency manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_rejects_ -- --nocapture` exited 101: the unsupported-backend,
  schema-mismatch, and duplicate-key regressions all returned success; 13 other
  selected tests passed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_ -- --nocapture` passed (26 tests).
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core`
  passed (110 unit tests; no failures; doc-tests had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused workspace dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. All new checks use scripted local
  backends; no live provider, tool server, database, or SI corpus was used.
- Limitation: the System-created `AgentObject` still sends `response_schema:
  None`; this task enforces only explicitly supplied `ModelRequest.response_schema`
  and does not wire the deployment manifest's separately preflighted
  `completion_contract` schema into the Agent runtime. Next globally ready P0:
  IWS-012 (outside `IWS_Agent`); IWS-017 remains blocked on IWS-015, with no
  remaining unblocked Agent-specific task listed.

- 2026-11-24 (IWS-110): Re-read the worklist and its recent Log, the required
  IPP v0.3.0 guardrail/settlement/recall/invariant/engineering/checklist sections,
  Arsenal v0.0.2, and the applicable Agentic and LLM supplements. The IWS-109
  note identified the preflighted completion schema as unused after resolution.
  Source review confirmed it describes the complete AgentObject response
  envelope (`message`, finish reason, usage, and outcome), not model-generated
  content; passing it as `ModelRequest.response_schema` would conflate those
  contracts. The IPP Executor already validates Object output against the
  selected channel's output schema, but construction did not ensure that schema
  matched the Agentic completion contract.
- Changed files: `IWS_System/IWS_System_core/src/facilitation.rs`,
  `IWS_System/IWS_System_core/src/composition.rs`, and this worklist. Manifest
  resource resolution now retains the validated completion schema through
  profile binding. Before environment/provider/tool binding, construction
  requires its assertions to match the channel output schema, allowing only
  root `$schema`/`title` metadata differences and the matching Draft 2020-12
  dialect. Valid-but-drifted schemas return the typed
  `AgentCompletionSchemaMismatch`, categorized as invalid configuration for
  managed model profiles. The schema is not passed to the model. No IPP
  specification, supplement, dependency manifest, or lockfile changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system
  -p iws-agent-core --quiet` passed (110 Agent-core and 24 System tests; no
  failures; doc-test targets had 0 tests). The System test constructs and
  invokes all four generated agents offline, then confirms a syntactically valid
  but mismatched completion schema is rejected. Focused helper tests cover
  metadata handling, dialect rejection, and boolean schemas.
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_System\IWS_System_core\Cargo.toml'
  -- --check` passed after formatting. The existing unused-workspace-dependency
  warning for `iws-system` at root `Cargo.toml:70` remains. No live provider,
  tool server, or external service was used.
- Limitation: this is a conservative structural assertion match, not a general
  JSON Schema equivalence/subset proof; differently expressed but equivalent
  schemas may be rejected. Next globally ready P0 remains IWS-012, outside the
  requested Agent scope; IWS-017 remains blocked on IWS-015, with no other
  unblocked Agent-specific task listed.

- 2026-11-24 (IWS-111): Re-read the current worklist and its Log, IPP v0.3.0
  construction, guardrail, structured contract and invariant sections, Arsenal
  v0.0.2, Kernel instructions, and the applicable Agentic and LLM supplements.
  No unblocked Agent-specific task remained after IWS-110; the next global P0,
  IWS-012, is outside the requested component. Source review found that direct
  `AgentRuntime::run` only compiled `ModelRequest.response_schema` while
  validating a final no-tool response. A malformed schema could therefore be
  sent to the backend and discovered after an earlier tool action.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. AgentRuntime now preflights the bounded response schema before
  backend capability checks, tool binding and model invocation. Schema compiler
  failures return `AGENT_RESPONSE_SCHEMA_INVALID`; data-validation failures for
  the null probe are ignored, so valid schemas that reject null remain supported.
  Final strict-JSON and payload validation still runs before stop handling. No
  kernel specification, supplement, dependency, profile or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_rejects_invalid_response_schema_before_backend_call -- --nocapture`
  failed as expected: a malformed schema reached the final-output validation
  path and returned `LLM_OUTPUT_SCHEMA_MISMATCH` instead of the explicit
  pre-dispatch schema fault.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_ -- --nocapture` passed (27 focused direct-runtime tests).
  Combined `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (111 Agent-core and 24 System tests; no
  failures; doc-test targets had 0 tests). Agent-core formatting check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for `iws-system`
  at root `Cargo.toml:70` remains. Tests used local scripted fixtures only; no
  live model, tool server, database, or SI corpus was used.
- Limitation: the System-created `AgentObject` still sets
  `ModelRequest.response_schema` to `None`, so this preflight applies to direct
  runtime callers that explicitly supply a schema. The separate completion
  envelope remains validated at System construction as recorded in IWS-110.
  Next globally ready P0: IWS-012 (outside `IWS_Agent`); IWS-017 remains blocked
  on IWS-015, with no other unblocked Agent-specific task listed.

- 2026-11-24 (IWS-112): Re-read the current worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic, LLM, and
  Flow Control supplements. The next global P0, IWS-012, remains outside the
  requested `IWS_Agent` scope. Source recheck found that direct AgentRuntime
  bounds prompt text/count but not `ToolResult.tool_id` or
  `RetrievedText.document_ref`; the OpenAI-compatible provider interpolates
  those values into message content. Large metadata could therefore bypass
  Agent prompt/token accounting and be cloned before the provider's request
  bound.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. AgentRuntime now serializes its fully assembled prompt segments
  through the existing capped JSON writer with an 8 MiB ceiling before backend
  invocation, then uses that encoded size in prompt-budget accounting. Added
  deterministic tests for exact-limit acceptance, oversized tool-result
  metadata rejection before backend invocation, and retrieved-text metadata
  consuming the input budget. No kernel specification, supplement, profile,
  dependency manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_rejects_oversized_prompt_source_metadata_before_backend_call
  -- --nocapture` failed as expected: the runtime returned a successful model
  response after forwarding an oversized source identifier.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_ -- --nocapture` passed (30 focused direct-runtime tests).
  Combined `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (114 Agent-core and 24 System tests; no
  failures; doc-test targets had 0 tests). Agent-core formatting check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and temporary workspaces only; no live provider, tool server,
  database, or SI corpus was used.
- Limitation: the request's `String` metadata is already allocated by the
  caller; this change bounds subsequent Agent encoding/budgeting and prevents
  oversized content from reaching the backend. Next globally ready P0:
  IWS-012 (outside `IWS_Agent`); IWS-017 remains blocked on IWS-015.

- 2026-11-24 (IWS-113): Re-read the worklist and recent Log, IPP v0.3.0
  guardrail, request-settlement, construction, invariant and Appendix A
  sections, Arsenal v0.0.2, Kernel instructions, and the applicable Agentic
  supplement. No unblocked Agent-specific roadmap item remained after IWS-112;
  the next global P0, IWS-012, is outside the requested component. A proposed
  `u64::MAX` timeout-overflow gap did not reproduce on Windows: the direct
  runtime completed and `Instant::checked_add` returned `Some` for tested
  `u64` millisecond values, so no timeout change was kept. Source review found
  the MCP provider parsed text before checking `max_result_bytes` and serialized
  structured values into a full `Vec` before applying the same limit.
- Changed files: `IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs` and this worklist.
  Oversized text is now rejected before strict JSON parsing. Structured results
  are measured with a non-buffering bounded writer, avoiding an extra unbounded
  serialized buffer; result-schema validation still follows the size check.
  The RMCP transport has already materialized the response before this adapter
  receives it, which remains outside this bound. No MCP server was launched.
  No IPP specification, supplement, dependency manifest, or lockfile changed.
- Verification: `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-mcp` passed
  (8 tests; no failures; doc-test target had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_mcp\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local fixtures only.
- Next globally ready P0 is IWS-012 (outside `IWS_Agent`); IWS-017 remains
  blocked on IWS-015, and no other unblocked Agent-specific task is listed.

- 2026-11-24 (IWS-114): Re-read the current worklist and recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and applicable Agentic/LLM supplements.
  The next globally ready P0, IWS-012, is outside the requested Agent component;
  IWS-017 remains blocked on IWS-015. Source review confirmed generic
  `ToolProvider` descriptors are not required to compile their schemas, while
  AgentRuntime validated a successful tool result against its schema only after
  `invoke_in` returned.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. AgentRuntime now size-checks each bound request and result schema
  (2 MiB maximum) with the capped JSON encoder, then preflights schema compilation
  before backend invocation. Data-validation failures for the null probe remain
  valid schemas; invalid/oversized bindings fail closed as
  `AGENT_TOOL_BINDING_INVALID`. Added regressions for invalid request/result
  schemas and oversized result schemas, asserting zero backend and tool calls.
  No IPP specification, supplement, dependency manifest, or lockfile changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  bound_tool_schema -- --nocapture` passed (2 focused tests).
  Combined `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system -p iws-agent-tools -p iws-agent-advanced-tools -p iws-agent-mcp
  --quiet` passed (168 unit tests, no failures; doc-test targets had 0 tests).
  Agent-core formatting check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  providers and temporary fixtures only; no live provider or MCP server was used.
- Next globally ready P0 remains IWS-012 (outside `IWS_Agent`); IWS-017 remains
  blocked on IWS-015, with no remaining unblocked Agent-specific task listed.

- 2026-11-24 (IWS-115): Re-read the worklist and recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic, LLM, and
  Flow Control supplements. IWS-012 remains the next globally ready P0 outside
  `IWS_Agent`; IWS-017 remains blocked on IWS-015. Source review found that
  AgentRuntime and standalone AgentObject clamp the requested per-call output
  limit but only reject reported usage when it exceeds the cumulative token
  budget. With cumulative budget headroom, an over-limit model response could
  complete or cause a tool call.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and this worklist. Both execution
  paths now validate reported output tokens against the final per-call limit
  before token accumulation, tool dispatch, or successful completion, returning
  the existing `AGENT_TOKEN_BUDGET` fault. No IPP specification, supplement,
  dependency manifest, or lockfile changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  reported_output_overrun -- --nocapture` failed as expected: the standalone
  path completed with 9,982 reported output tokens against a 9,981-token
  per-call limit. The focused
  `direct_runtime_rejects_reported_output_overrun_before_tool_dispatch` test
  also failed because the tool provider was invoked once (expected zero).
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  reported_output_overrun -- --nocapture` passed (2 focused tests).
  Combined `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (118 Agent-core and 24 System tests; no
  failures; doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and temporary fixtures only; no live provider or tool server was
  used.
- Limitation: when a provider omits usage, the existing conservative fallback
  charges the requested output ceiling; the Agent cannot independently verify
  actual provider billing or token consumption.
- Next globally ready P0 remains IWS-012 (outside `IWS_Agent`); IWS-017 remains
  blocked on IWS-015, with no remaining unblocked Agent-specific task listed.

- 2026-11-24 (IWS-116): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, the applicable Agentic supplement, root README,
  and the SI-tools context in the implementation report. IWS-012 remains the
  globally ready P0 outside `IWS_Agent`; the existing Agent-specific work was
  complete or dependency-gated. Source review found `ReadOnlySiTools::invoke`
  serialized full results into a `Vec` before applying `max_result_bytes`, and
  search retained all matching path/title values before checking the limit.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/lib.rs` and this
  worklist. Added a streaming JSON size counter with no encoded-output buffer.
  Search now measures each candidate match against the cumulative result budget
  before retaining it and only parses matching documents. Document reads cap
  bytes by the smaller of the existing 1 MiB document limit and result limit,
  then measure a borrowed response before constructing its JSON value. The
  shared provider boundary checks size before schema validation; descriptors
  disclose the configured result limit. Result schemas and successful shapes
  are unchanged. No IPP specification, supplement, profile, dependency
  manifest, or lockfile changed.
- Verification: `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools --quiet`
  passed (17 tests; no failures; doc-test target had 0 tests). Tests cover exact
  and one-byte-over read/search result sizes, stop-on-limit before a later
  invalid-UTF-8 document, and serializer early termination. Formatting passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check`. The existing unused-workspace-dependency warning for `iws-system`
  at root `Cargo.toml:70` remains. Tests used temporary corpora only; no live
  provider or real SI corpus was accessed.
- Limitation: each Markdown document is still read and parsed up to the existing
  1 MiB per-document cap before its parsed fields can be fully measured; the
  change bounds retained search results and encoded-output work, not parser
  allocations for one document. Next globally ready P0 remains IWS-012 (outside
  `IWS_Agent`); IWS-017 remains blocked on IWS-015, with no other unblocked
  Agent-specific task listed.

- 2026-11-24 (IWS-117): Re-read this worklist and its recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, the Agentic/LLM/Flow Control supplements,
  and root README. The next global P0, IWS-012, remains outside `IWS_Agent`;
  IWS-017 remains blocked on IWS-015. Source review found that standalone
  `AgentObject` budgeted only prompt text bytes, unlike the multi-turn loop, so
  empty/many history messages and provider-inserted source metadata could be
  undercharged.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  standalone_agent_counts_prompt_segments_against_token_budget -- --nocapture`
  failed as expected: with a 64-token budget the backend was called and the
  turn completed using fallback usage of 17 input plus 47 output tokens instead
  of rejecting the over-budget prompt before invocation.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, and this worklist. Both execution
  paths now use the same prompt budget estimate: UTF-8 content bytes, metadata
  prefixes/identifiers that tool and retrieved-text adapters include in content,
  and a four-token per-message framing allowance. The separate bounded
  serialization still enforces the 8 MiB prompt-context ceiling. Fallback usage
  uses the same estimate, and output tokens are reserved before model invocation.
  No IPP specification, supplement, manifest, dependency or lockfile changed.
- Design check: an initial attempt to use all serialized JSON envelope bytes as
  token usage caused three existing System tests to exhaust their 128-token
  fixture budgets. The final implementation keeps the serialized context cap
  separate from the prompt budget estimate; this preserves those System cases
  while accounting for message framing and interpolated source metadata.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (119 Agent-core and 24 System tests; no
  failures; doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends; no live provider, tool server, database, or external service was
  used.
- Limitation: the four-token per-message allowance is a heuristic, not a
  provider tokenizer or exact billing measure. Provider-reported usage remains
  authoritative when available; the fallback does not claim exact token counts.
  Next globally ready P0 remains IWS-012 (outside `IWS_Agent`); IWS-017 remains
  blocked on IWS-015, with no other unblocked Agent-specific task listed.

- 2026-11-24 (Agent scope recheck): Re-read the current To do List and Log,
  IPP v0.3.0, Arsenal v0.0.2, Kernel instructions, and the applicable Agentic,
  LLM, and Flow Control supplements. Rechecked the active AgentObject and
  AgentRuntime entry points and remaining Agent-owned task dependencies. IWS-117
  is complete; IWS-074 depends on unfinished IWS-062 and IWS-064, and the next
  global P0, IWS-012, is outside the requested `IWS_Agent` scope. No new
  reproducible Agent-local defect or unblocked Agent-only task was identified.
- Changed files: this worklist only. Added the current scope/dependency status;
  no source, profile, dependency, lockfile, or kernel specification changed.
- Verification: documentation-only update; no code tests were run. The review
  used existing source and task evidence; no live provider, tool server,
  database, or SI corpus was used.
- Next: resume Agent automation work only after IWS-062 and IWS-064 are
  complete; otherwise a broader workspace task requires a scope change.

- 2026-11-24 (IWS_Agent request recheck): Re-read the worklist, recent Log,
  IPP v0.3.0, Arsenal v0.0.2, Kernel instructions, and Agentic supplement.
  Rechecked the remaining Agent-owned task dependencies against the current
  list. IWS-017 is blocked by IWS-015; IWS-024 is blocked by IWS-012 and
  IWS-013; IWS-074 is blocked by IWS-062 and IWS-064. IWS-117 is already
  complete, and IWS-012 is outside the requested `IWS_Agent` boundary. No
  Agent-only code task was ready, so no source, profile, dependency, or kernel
  specification was changed.
- Changed files: `Auto_Work/Auto_work_log.md`. Updated the Agent scope status
  and recorded this recheck; no task status changed.
- Verification: documentation-only dependency/status check; no code tests were
  run. No provider, tool server, database, or SI corpus was used.
- Next: resume Agent work after its dependencies are complete, or take an
  explicitly broader System task if the requested scope changes.
- 2026-11-24 (IWS-118): Re-read this worklist and its recent Log, IPP v0.3.0
  construction, guardrail, engineering and implementation-checklist sections,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic/LLM/Flow
  Control supplements. IWS-117 was complete; Agent-owned IWS-017 remains
  blocked by IWS-015, and IWS-024 remains blocked by IWS-012/IWS-013. Reviewing
  the completed IWS-093 boundary found that `AgentRuntime` validated an
  invocation ID at 1,024 UTF-8 bytes but then appended `:{step}` without
  reapplying the limit to backend requests.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_accepts_agent_identifiers_at_byte_limit -- --nocapture`
  failed as expected: the exact-limit input became an oversized ID at the
  scripted backend boundary.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist/log. Per-round IDs retain the existing `base:step` form when it fits;
  otherwise the backend receives the already validated invocation ID. The
  scripted backend asserts the 1,024-byte limit, the exact-limit test completes
  two rounds, and a unit test protects ordinary suffix behavior. No IPP
  specification, supplement, dependency manifest, profile, or lockfile changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (120 Agent-core and 24 System tests; no
  failures; doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends and temporary fixtures only; no live provider, tool server, database,
  or SI corpus was used.
- Follow-up: IWS-119 replaces the long-ID fallback with distinct bounded model
  request IDs; this does not add per-round audit evidence. IWS-018 remains
  blocked by IWS-017; IWS-017 remains blocked by IWS-015. Next global P0,
  IWS-012, remains outside the requested Agent scope.
- 2026-11-24 (IWS-119): Re-read the current worklist and Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the Agentic, LLM and Flow Control
  supplements. Rechecked IWS-118's exact-limit multi-round path and reproduced
  that both backend requests received the same ID when the `:{step}` suffix
  could not fit.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/Cargo.toml`, `Cargo.lock`, and this worklist.
  Short IDs retain their existing `base:step` form. Long IDs now combine a
  bounded prefix, fixed-width round number, and SHA-256 digest of the complete
  invocation ID, keeping each backend-facing ID within 1,024 bytes and
  distinguishing IDs with the same retained prefix in deterministic tests.
  The Agent core now directly declares the already-locked workspace `sha2`
  dependency; no package version was added or upgraded. Response matching and
  the AgentObject output contract are unchanged. No IPP specification or
  supplement changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_accepts_agent_identifiers_at_byte_limit -- --nocapture`
  failed as expected: both round IDs were identical.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  direct_runtime_accepts_agent_identifiers_at_byte_limit -- --nocapture`
  passed. The combined
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (121 Agent-core and 24 System tests; no
  failures; doc-test targets had 0 tests). Agent-core formatting check passed:
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check`. The existing unused workspace dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  backends; no live provider, tool server, database, or SI corpus was used.
- Limitation: the fixed-size digest is collision-resistant, not mathematically
  injective. IWS-017 remains blocked by IWS-015; IWS-024 and IWS-074 remain
  blocked by their listed System/history prerequisites. No unblocked
  Agent-only task remains; next global P0, IWS-012, is outside this scope.

- 2026-11-25 (IWS-120): Re-read the worklist and recent Log, IPP v0.3.0
  guardrail, engineering and Agentic sections plus Appendix A, Arsenal v0.0.2,
  Kernel instructions, and the Agentic, LLM and Flow Control supplements.
  Reconfirmed that remaining Agent-only roadmap tasks are dependency-gated.
  Source review found that `AgentMode::Ask` and `AgentMode::Plan` used
  `ReplayPolicy::Idempotent` as their only tool safety filter, although an
  idempotent operation can still have side effects.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  ask_and_plan_reject_idempotent_tools_with_mutating_authority -- --nocapture`
  failed as expected: an idempotent `memory_write` descriptor retaining
  `session-or-workspace:explicit-grants` was offered and dispatched once in Ask
  mode.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs` and this
  worklist. Ask and Plan now require an idempotent replay policy and a recognized
  read-only authority scope (`read-only`, `read-only:<scope>`, or the existing
  `workspace_read` label); unknown/mutating scopes are withheld and rejected
  before provider invocation. Regressions cover both modes and preserve normal
  read-only tool use. The separate `u64::MAX` timeout probe was dropped because
  Windows accepted it and the scripted call completed without a panic. No
  manifest, profile, dependency, lockfile, or IPP specification changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (124 Agent-core and 24 System tests; no failures;
  doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` passed. The existing unused-workspace-dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used local scripted
  providers and fixtures only; no live provider, tool server, database, or SI
  corpus was used.
- Next: IWS-017 remains blocked by IWS-015; IWS-024 remains dependent on IWS-012
  and IWS-013; IWS-074 remains dependent on IWS-062 and IWS-064. The next global
  P0, IWS-012, remains outside this `IWS_Agent` request.

- 2026-11-25 (IWS-121): Re-read the worklist and Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, and the Agentic, LLM, and Flow Control
  supplements. The next global P0, IWS-012, remains outside `IWS_Agent`;
  IWS-017, IWS-024, and IWS-074 remain dependency-blocked. Source review found
  that workspace `Find` and `Search` stopped at 100 matches and returned a
  normal success object without indicating that later matches were omitted.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  the four active `IWS_System/runtime/profiles/agent.*.json` manifests, and this
  worklist/log. Both actions now return `ToolFault::LimitExceeded` upon finding
  a 101st match, while exactly 100 matches retain the prior output shape.
  Descriptions document the bound; these two tool contracts are version 3 and
  their four family profiles were updated. A deterministic temporary-workspace
  test covers exact and over-limit glob/regex results in Claude, Codex, Copilot,
  and Grok catalogs.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  workspace_search_reports_match_limit_without_partial_results -- --nocapture`
  failed as expected: the glob returned a successful 100-match result despite
  an additional matching file. The same test also covers regex-search overflow.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-system --quiet` passed (18 Agent-tools and 24 System tests; no
  failures; zero-test binary/doc targets passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` passed. A PowerShell `ConvertFrom-Json` check confirmed all eight
  affected bindings occur once at version 3. The existing unused workspace
  dependency warning for `iws-system` at root `Cargo.toml:70` remains.
- Limitation: this addresses silent match-count truncation; the existing behavior
  that skips files whose bounded text read fails remains unchanged. Tests use
  temporary files only; no shell, live provider, database, or corpus was used.
  No dependency manifest, lockfile, kernel specification, or supplement changed.
- Next: IWS-017 remains blocked by IWS-015; IWS-024 remains dependent on
  IWS-012/IWS-013; IWS-074 remains dependent on IWS-062/IWS-064. The next global
  P0, IWS-012, remains outside this `IWS_Agent` request.

- 2026-11-25 (IWS-122): Re-read the worklist and recent Log, IPP v0.3.0
  guardrail, settlement, construction, engineering and Appendix A sections,
  Arsenal v0.0.2, Kernel instructions, and the Agentic, LLM and Flow Control
  supplements. The earlier Agent-only tasks remained complete or dependency-
  gated. The IWS-121 limitation identified one independent follow-up: workspace
  `Search` silently ignored bounded UTF-8 read failures and could return a
  success that appeared complete.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  workspace_search_reports_files_skipped_by_bounded_utf8_read -- --nocapture`
  failed as expected: a valid match plus invalid-UTF-8 and oversized files
  returned no `skipped_file_count`.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  the four active `IWS_System/runtime/profiles/agent.*.json` profiles, and this
  worklist/log. Search now counts files rejected by its bounded UTF-8 read and
  returns the count in the required `skipped_file_count` field. Traversal errors
  and match-limit overflow remain explicit faults; `Find` is unchanged. The
  Search contract and active family bindings moved to version 4. No Cargo
  dependency manifest, lockfile, kernel specification, or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-system --quiet` passed (19 Agent-tools and 24 System tests; no
  failures; zero-test binary/doc targets passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` passed. A PowerShell `ConvertFrom-Json` check confirmed each of
  the four active family profiles has exactly one version-4 Search binding.
  The existing unused workspace dependency warning for `iws-system` at root
  `Cargo.toml:70` remains. Tests used temporary files only; no live provider,
  tool server, database, or user workspace was used.
- Limitation: `skipped_file_count` signals incompleteness but does not identify
  which paths or why each bounded read failed. Next: IWS-017 remains blocked by
  IWS-015; IWS-024 remains dependent on IWS-012/IWS-013; IWS-074 remains
  dependent on IWS-062/IWS-064. No unblocked Agent-only roadmap task remains;
  the next global P0, IWS-012, is outside this scope.

- 2026-11-25 (IWS-123): Re-read the worklist and recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic and LLM
  supplements. The Agent-only roadmap tasks were complete or dependency-gated.
  Rechecked the WorkspaceTools provider boundary and found request sizing used
  `request.to_string()` before the 64 KiB check, while result sizing used
  `serde_json::to_vec(&result)` before the same check. Both allocated the full
  encoded JSON before rejecting an oversized value.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs` and
  this worklist/log. Request and result checks now reuse the existing
  `serialized_json_size` capped writer, so serialization stops at the 64 KiB
  limit without a complete temporary `String`/`Vec`. Added exact/over-limit
  request and result boundary coverage. The exact-limit shell request proceeds
  through size/schema validation and is denied by the existing disabled-shell
  permission; an oversized request returns `LimitExceeded`. Exact-limit read
  output remains valid and one byte over returns `LimitExceeded`. Tool schemas,
  descriptor versions, profile bindings, dependencies and lockfile are
  unchanged; no IPP specification or supplement changed.
- Evidence: the issue was unnecessary full-buffer allocation, not an incorrect
  externally visible limit result, so no pre-change behavior test was expected
  to fail. The existing capped-writer regression verifies that serialization
  stops before later fields after the cap.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-system --quiet` passed (20 Agent-tools and 24 System tests; no
  failures; zero-test binary/doc targets passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` passed. The existing unused workspace dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. Tests used temporary files and
  local fixtures only; no shell command, provider, server, database, or user
  workspace was executed.
- Limitation: the capped writer bounds temporary serialization, not creation of
  the `serde_json::Value` by its caller. No unblocked Agent-only roadmap task
  remains; IWS-017, IWS-024, and IWS-074 retain their listed dependencies, and
  the next global P0, IWS-012, is outside this `IWS_Agent` scope.

- 2026-11-25 (IWS-124): Re-read the worklist and recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic, LLM, and
  Flow Control supplements. Reconfirmed that the remaining pre-existing
  Agent-only roadmap tasks are complete, blocked, or gated. Source review found
  that the public MCP provider's `invoke` path validated request schemas and
  forwarded arguments without a local serialized-size bound; AgentRuntime's
  existing 65,536-byte argument cap does not protect direct provider callers.
- Changed files: `IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs` and this worklist/log.
  MCP request arguments now use the existing bounded JSON writer with the
  AgentRuntime-compatible 65,536-byte cap before schema validation or dispatch.
  Exact-limit requests remain accepted; a one-byte-over request returns
  `ToolFault::LimitExceeded`. The request and result size paths share the writer;
  no tool schema, binding version, profile, dependency, lockfile, kernel
  specification, or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-mcp --quiet`
  passed (9 tests, no failures; zero-test targets passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_mcp\Cargo.toml'
  -- --check` passed. The existing unused workspace dependency warning for
  `iws-system` at root `Cargo.toml:70` remains. The regression uses local JSON
  fixtures; no MCP child, live provider, tool server, database, or SI corpus was
  used.
- Next: IWS-017 remains blocked by IWS-015; IWS-014 remains dependent on
  IWS-013; IWS-020 is gated on the history-sharing decision; IWS-024 and IWS-074
  retain their listed System dependencies. No unblocked Agent-only roadmap task
  remains, and the next global P0, IWS-012, is a System task outside this scope.

- 2026-11-25 (IWS-125): Re-read the current worklist, recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic and LLM
  supplements. The next global P0, IWS-012, is a System task outside this
  `IWS_Agent` request. Rechecking workspace tool enumeration found that List
  counted only visible results and Find/Search applied their 4,096-entry limit
  after `WalkDir::filter_entry`; arbitrarily many excluded names could therefore
  bypass the traversal bound.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  workspace_scans_count_filtered_entries_toward_traversal_limit -- --nocapture`
  exited 101 as expected: Claude `Glob` returned an empty success for 4,097
  blocked `.env-*` entries instead of `ToolFault::LimitExceeded`.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `IWS_Agent/IWS_IPP_Agent_basic_tools/Cargo.toml`, root `Cargo.toml`, the four
  active `IWS_System/runtime/profiles/agent.*.json` files, and this worklist/log.
  List now counts every directory entry before secret-name filtering. Find and
  Search share an explicit bounded traversal that counts entries before
  filtering, prunes blocked directories, and does not follow symlinks. Limit
  errors never return partial results. The List/Find/Search tool versions are
  now 3/4/5 in descriptors and active profile bindings. Removed the no-longer-
  used direct `walkdir` dependency and its unused root workspace declaration.
  No lockfile, kernel specification, or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-system --quiet` passed (22 Agent-tools and 24 System tests; no failures;
  zero-test targets passed). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` passed. PowerShell parsed all four active profile JSON files and
  confirmed their expected updated tool versions. The existing unused-workspace-
  dependency warning for `iws-system` remains; the new `walkdir` warning is gone.
  Tests use temporary local fixtures only; no provider, tool server, database,
  or SI corpus was used.
- Limitation/next: enumeration is bounded but is not a filesystem snapshot if
  workspace entries change during a scan. No unblocked Agent-only roadmap task
  remains; IWS-017, IWS-014, IWS-020, IWS-024, and IWS-074 retain their listed
  dependencies/gates, and global P0 IWS-012 remains outside this scope.

- 2026-11-25 (IWS-126): Re-read the worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic supplement.
  The existing Agent-only roadmap items remained complete, dependency-blocked,
  or gated. A source recheck of workspace Search found that it regex-matched
  complete lines but returned only the first 512 Unicode scalar values without
  disclosing truncation, so a match after the visible prefix could appear absent
  from the returned excerpt.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  all four active `IWS_System/runtime/profiles/agent.*.json` files, and this
  worklist/log. Each Search match now contains required `text_truncated`; the
  regex still checks the full line and the displayed prefix remains capped at
  512 characters. Updated the Search descriptor/result contract and all four
  active profile bindings from version 5 to 6. No dependency, lockfile, kernel
  specification, or supplement changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path '.\Cargo.toml'
  -p iws-agent-tools workspace_search_reports_truncated_line_excerpts
  -- --nocapture` failed as expected: a short-line result had no
  `text_truncated` value.
- Verification:
  `cargo test --locked --offline --manifest-path '.\Cargo.toml'
  -p iws-agent-tools workspace_search_reports_truncated_line_excerpts
  -- --nocapture` passed (1 focused test). The fixture verifies short, exact
  512-character multibyte, 513-character multibyte, and a match beyond the
  returned prefix across Claude, Codex, Copilot, and Grok catalogs.
  `cargo test --locked --offline --manifest-path '.\Cargo.toml'
  -p iws-agent-tools -p iws-system --quiet` passed (23 Agent-tools and 24
  System tests; no failures; binary/doc-test targets had 0 tests).
  `cargo fmt --manifest-path
  '.\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check` passed.
  PowerShell parsed all four active profile JSON files and verified their
  Search binding is version 6. The existing unused-workspace-dependency warning
  for `iws-system` at root `Cargo.toml:69` remains. Tests used temporary files
  only; no shell, live provider, network, database, or SI corpus was used.
- Limitation/next: the flag identifies partial excerpts but does not report the
  match offset; the returned text remains a prefix and may not show a late-line
  match. No unblocked Agent-only task remains; IWS-017, IWS-014, IWS-020,
  IWS-024, and IWS-074 retain their listed dependencies/gates, and global P0
  IWS-012 remains outside this scope. The existing
  `IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json` is a generated
  runtime snapshot written by System from the active descriptors; it was not
  regenerated because System startup is side-effecting. It may remain stale
  until the next runtime-artifact write.

- 2026-11-25 (IWS-127): Re-read the current worklist and Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the Agentic, LLM and Flow Control
  supplements. The earlier Agent-only tasks remained complete, dependency-
  blocked, or gated. The IWS-126 limitation was confirmed in source: Search
  returned the first 512 Unicode scalar values even when the regex matched
  later in the line, without reporting the match position.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  workspace_search_reports_match_offsets_and_bounded_excerpts -- --nocapture`
  failed as expected because `match_start` was absent from the returned result.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`, all
  four active `IWS_System/runtime/profiles/agent.*.json` profiles, and this
  worklist/log. Search now returns an excerpt positioned around the first match
  where possible, with zero-based Unicode-scalar `match_start`, `match_length`,
  and `text_start`; `text_truncated` is true if any line content is omitted.
  Matches longer than 512 characters show their start and retain the full
  `match_length`. Full-line regex matching, traversal/skipped-file behavior, and
  the 100-match/4,096-entry limits are unchanged. The Search descriptor and all
  four profile bindings moved from version 6 to 7. No IPP specification,
  supplement, dependency manifest, or lockfile changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  workspace_search_reports_match_offsets_and_bounded_excerpts -- --nocapture`
  passed (1 focused test, covering all four tool catalogs).
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-system --quiet` passed (23 Agent-tools and 24 System tests; no
  failures; zero-test targets passed). Agent-tools formatting passed with
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check`. PowerShell `ConvertFrom-Json` validation confirmed each active
  profile contains exactly one Search version-7 binding.
- Limitation: the generated
  `IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json` snapshot still
  reports Search version 2. It was not regenerated because System activation is
  side-effecting; the artifact remains stale until the next normal
  runtime-artifact write. Search still returns only the first regex match per
  matching line. No workspace shell action, live provider, tool server, database,
  or SI corpus was used. Next global P0 remains IWS-012, outside this
  `IWS_Agent` request; remaining Agent work retains the listed dependencies/gates.

- 2026-11-25 (IWS-128): Re-read this worklist and its Log, IPP v0.3.0,
  Arsenal v0.0.2, and the applicable Agentic and LLM supplements. The prior
  Agent-only tasks remained complete, dependency-blocked, or gated. Source review
  confirmed Search bounds individual files at 1 MiB and filesystem traversal at
  4,096 entries but had no cumulative read-byte limit, permitting a no-match
  search to read nearly 4 GiB.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  workspace_search_enforces_total_content_byte_limit_without_partial_results
  -- --nocapture` failed as expected: an over-budget search returned an empty
  success instead of `ToolFault::LimitExceeded`.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`, all
  four active `IWS_System/runtime/profiles/agent.*.json` profiles, and this
  worklist/log. Search now enforces a 16 MiB aggregate content-read budget,
  accounts for bytes read from invalid-UTF-8 files, retains skipped-file
  reporting for invalid/oversized files, and fails without returning partial
  results when the budget is exceeded. The Search descriptor and all four
  active profile bindings are version 8. No dependency, lockfile, IPP
  specification, or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-system --quiet` passed (24 Agent-tools and 24 System tests; no
  failures; zero-test targets passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` passed. PowerShell parsed all four active Agent profiles and
  confirmed their Search bindings are version 8. The existing unused-workspace-
  dependency warning for `iws-system` at root `Cargo.toml:69` remains.
- Limitation: the generated
  `IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json` snapshot still
  reports Search version 2. It was not regenerated because System activation
  writes runtime snapshots and is side-effecting; it remains stale until the
  next normal runtime-artifact write. Search still returns only the first
  regex match per matching line. No live provider, MCP server, database, or SI
  corpus was used. Next global P0 remains IWS-012, outside this `IWS_Agent`
  request; remaining Agent tasks retain their listed dependencies or gates.

- 2026-11-25 (IWS-129): Re-read this worklist and its Log, IPP v0.3.0, Arsenal
  v0.0.2, Kernel instructions, the applicable Agentic supplement, root README,
  and Agent implementation-report context. Existing Agent-only tasks were
  complete or dependency-blocked. Source review found that `bind_allowed_tools`
  collected discovered MCP tools into a name-keyed `HashMap`, silently
  overwriting duplicate server-advertised names before checking the approved
  schema. With a mismatched duplicate followed by one matching the approved
  schema, binding succeeded rather than rejecting ambiguous discovery.
- Changed files: `IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs` and this worklist/log.
  Binding now returns `McpConnectError::DuplicateRemoteToolName` on any duplicate
  discovered name before exposing allowlisted descriptors. Unique names,
  allowlist behavior, and schema-drift rejection are unchanged. This does not
  enable MCP deployment or change server configuration, allowlists, dependencies,
  lockfiles, or kernel specifications.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-mcp
  rejects_duplicate_server_tool_names_before_exposing_tools -- --nocapture`
  failed as expected because duplicate names were accepted.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-mcp --quiet`
  passed (10 tests; no failures; zero-test targets passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_mcp\Cargo.toml'
  -- --check` passed. The existing unused workspace dependency warning for
  `iws-system` at root `Cargo.toml:69` remains. Tests used local MCP `Tool`
  values only; no MCP server, provider, database, or SI corpus was used.
- Next: no unblocked Agent-only roadmap task remains. IWS-017, IWS-014,
  IWS-020, IWS-024, and IWS-074 retain their dependencies/gates; MCP deployment
  integration IWS-039 remains gated. The next global P0, IWS-012, is a System
  task outside this `IWS_Agent` request.

- 2026-11-25 (Agent-scope readiness recheck): Re-read the To do List and recent
  Log, IPP v0.3.0, Arsenal v0.0.2, Kernel instructions, and the applicable
  Agentic, LLM, and Flow Control supplements. Reconfirmed that IWS-117 through
  IWS-129 are complete and no unblocked Agent-only roadmap task is ready.
  IWS-017 remains blocked by IWS-015; IWS-014, IWS-020, IWS-024, and IWS-074
  retain their dependencies or design gates; IWS-039 remains gated. The next
  global P0, IWS-012, is System-owned and outside the requested `IWS_Agent`
  scope.
- No source change or test run was made: this recheck did not identify a new,
  evidence-backed Agent task that can be taken without bypassing a dependency
  or approval gate. Existing pending checkboxes are unchanged. Next: resume
  Agent work when the listed dependencies/decisions resolve or when a concrete
  Agent task is authorized.

- 2026-11-25 (Agent-scope readiness recheck): Re-read the current To do List,
  the recent Log, IPP v0.3.0, and Arsenal v0.0.2. The latest status still has no
  unblocked Agent-only roadmap item; IWS-017 depends on IWS-015, IWS-014 depends
  on IWS-013 and retains its lifecycle decision gate, and IWS-020, IWS-024, and
  IWS-074 retain their listed dependencies or gates. A targeted scan of Rust
  sources for `TODO`, `FIXME`, `XXX`, `todo!`, `unimplemented!`, and `panic!`
  found only two test assertions (`IWS_IPP_Agent_basic_tools/src/workspace.rs`
  and `IWS_IPP_Agent_core/src/control_loop.rs`), not an implementation stub.
- No source change or test run was made; no dependency or approval gate was
  bypassed, and no supplement was changed. The pending To do List statuses are
  unchanged. Next remains the listed Agent work when dependencies/decisions
  resolve; IWS-012 is System-owned and outside this request.

- 2026-11-25 (IWS-130): Re-read the worklist and recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, Agentic supplement, root README, and
  relevant implementation-report context. Rechecked the Agent backlog and its
  gates. Source review found `TurnEnvelope::new` used an empty default reason
  code for malformed failure outcomes and could return an envelope for which
  `is_valid()` was false.
- Changed files: `IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs`,
  `IWS_System/IWS_System_core/src/application.rs`,
  `IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs`, and this worklist/log.
  `TurnEnvelope::new` now returns an explicit construction error unless the
  envelope passes its validity contract. System rejects an invalid internal
  envelope before persisting the assistant message; the public serialized
  envelope fields are unchanged. No dependency, lockfile, kernel specification,
  or supplement changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-history
  turn_envelope_constructor_does_not_return_an_invalid_envelope -- --nocapture`
  failed as expected because construction returned an envelope rejected by its
  own validity check.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-history
  -p iws-system -p iws-system-utility -p iws-ui-connection --quiet` passed
  (3 Agent-history, 24 System, 7 System-utility, and 5 UI-connection tests;
  no failures; zero-test targets passed). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_chat_history\Cargo.toml'
  -- --check`, and the corresponding checks for `IWS_System\IWS_System_core`
  and `IWS_UI\IWS_UI_IPP_backend_connection` all passed. The existing unused
  workspace dependency warning for `iws-system` at root `Cargo.toml:69` remains.
- No live provider, MCP server, database, or SI corpus was used. Next Agent
  backlog work remains dependency-blocked or gated (including IWS-017 on IWS-015,
  IWS-014 on IWS-013, and IWS-020/IWS-024); this change did not bypass any gate.

- 2026-11-25 (IWS-037): Re-read the current worklist and recent Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, root README, and relevant implementation
  report sections. Selected the existing IWS-069 RapidOCR-only package scope.
- Changed files: `IWS_Aresenal/README.md`, `README.md`, and this worklist/log.
  The new inventory covers the active advanced-tools crate and RapidOCR while
  distinguishing code, methodology, formal instructions, System capability
  binding, and missing readiness/license/model evidence. No source runtime or
  kernel supplement was changed.
- Verification: documentation-only; no build/test was needed. Reviewed the
  referenced manifests, descriptors, composition, capability adapter, and
  RapidOCR tools/methodology/formal-instructions records. No generated OCR job
  contents were opened, and no package, provider, database, or model was run.
- Next: IWS-069 depends on the still-pending IWS-062; IWS-070 and IWS-071 remain
  pending. No unblocked Agent-core roadmap item was identified; IWS-017 remains
  blocked by IWS-015, IWS-014 by IWS-013, and IWS-020/IWS-024 by their listed
  dependencies. No approval or specification gate was bypassed.

- 2026-11-25 (IWS-131): Re-read the current To do List and recent Log, IPP
  v0.3.0, Arsenal v0.0.2, Kernel instructions, Agentic supplement, root README,
  and relevant implementation-report context. Rechecked the Agent backlog;
  remaining Agent items are dependency-blocked or gated. The recorded Search
  behavior returned only the first regex occurrence per line, so this run
  selected a bounded improvement without changing authority or IPP semantics.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  workspace_search_returns_each_match_on_a_line -- --nocapture` failed as
  expected because only one of two same-line matches was returned.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`, all
  four active `IWS_System/runtime/profiles/agent.*.json` profiles, and this
  worklist/log. Search now emits one result per non-overlapping regex match,
  including repeated matches on the same line. Existing result fields,
  bounded excerpts, Unicode-scalar offsets, and all-or-error behavior remain;
  the 100-result limit now counts occurrences. The Search descriptor and all
  four active profile bindings are version 9. No dependency, lockfile, kernel
  specification, or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools
  -p iws-system --quiet` passed (25 Agent-tools and 24 System tests; no
  failures; zero-test targets passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` passed. PowerShell `ConvertFrom-Json` confirmed exactly one
  version-9 Search binding in each of the four active profiles. The existing
  unused workspace dependency warning for `iws-system` at root `Cargo.toml:69`
  remains.
- Limitation: the generated
  `IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json` snapshot
  still reports Search version 2. It was not regenerated because normal System
  activation writes runtime snapshots; it remains stale until the next normal
  runtime-artifact write. No live provider, MCP server, database, or SI corpus
  was used. Next Agent work remains blocked/gated, including IWS-017 on IWS-015;
  IWS-012 is the next global P0 but is System-owned and outside this request.

- 2026-11-25 (Agent backlog recheck): Re-read the current worklist and recent
  Log, IPP v0.3.0 requirements relevant to the Agent, Arsenal v0.0.2, Kernel
  instructions, Agentic/LLM supplements, and root README. All remaining
  Agent-owned roadmap work is dependency-blocked or gated; IWS-012 and IWS-015
  are outside this IWS_Agent-focused request.
- Reviewed the current `TurnControl` lifecycle, AgentRuntime validation and
  dispatch path, and bounded workspace Search implementation. This limited
  source recheck did not establish a new reproducible defect, so no runtime
  code or kernel specification was changed and no roadmap item was marked done.
- The generated Agent tool-catalog snapshot remains Search version 2. It is
  System-written during runtime artifact generation and was not manually edited
  or refreshed through side-effecting startup. No provider, MCP server,
  database, SI corpus, or OCR tool was used.

- 2026-11-25 (Agent-scope readiness recheck): Re-read the current worklist and
  Log, full IPP v0.3.0 and Arsenal v0.0.2 specifications, Kernel instructions,
  applicable Agentic/LLM/Flow Control supplements, and README/implementation
  report context. Rechecked `TurnControl`/AgentRuntime and `AgentObject`,
  `AutomationStore`, history-envelope validation, and MCP tool binding. The
  remaining Agent-owned roadmap work is dependency-blocked or gated; no new
  independently actionable defect was established. Updated the current Agent
  scope status only; pending checkboxes remain unchanged. No runtime source,
  profile, generated snapshot, dependency, lockfile, or kernel specification
  changed, and no build/test was run because no code changed. Next: resume
  Agent work when dependencies/decisions resolve, or explicitly broaden scope
  to the System-owned prerequisites.

- 2026-11-25 (IWS-132): Re-read the current worklist and recent Log, IPP
  v0.3.0 guardrail/settlement/construction requirements, Arsenal v0.0.2,
  Kernel instructions, and the applicable Agentic, LLM, and Flow Control
  supplements. The Agent backlog was complete, dependency-blocked, or gated.
  Source review of `McpToolProvider::invoke` found that when structured content
  was absent, it selected the first text block and ignored any later response
  blocks, allowing a valid first JSON block to hide additional result content.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-mcp
  rejects_multiple_json_text_result_blocks_instead_of_dropping_content
  -- --nocapture` failed as expected: the first JSON object was accepted despite
  a second content block.
- Changed files: `IWS_Agent/IWS_IPP_Agent_mcp/src/lib.rs` and this
  worklist/log. The JSON-text fallback now accepts exactly one text block;
  empty, multiple-text, and mixed text/image content return
  `ToolFault::InvalidResult`. A single JSON text block remains accepted, and
  structured content remains the preferred, unchanged path. No tool schema,
  profile binding, descriptor version, dependency, lockfile, IPP specification,
  or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-mcp --quiet`
  passed (12 tests; no failures; zero-test targets passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_mcp\Cargo.toml'
  -- --check` passed. The existing unused workspace dependency warning for
  `iws-system` at root `Cargo.toml:69` remains.
- Limitation: this validates the JSON-text fallback, not RMCP transport-frame
  allocation limits. No MCP child, provider, database, or corpus was used.
  IWS-017 remains blocked by IWS-015; IWS-014, IWS-020, IWS-024, IWS-074, and
  IWS-039 remain dependency-blocked or gated; global P0 IWS-012 remains outside
  this IWS_Agent scope.

- 2026-11-26 (worklist reconciliation): Updated this file only. Aligned the
  current baseline and task owners with the guardrail extraction, Markdown
  instruction loading, browser turn controls, live backend catalog, and OCR
  representations. Kept partial acceptance criteria, dependencies, and approval
  gates open. Verification: read-only source and documentation checks; no build
  or runtime execution. Next System P0: IWS-012.

- 2026-11-26 (IWS-133): Operator request to improve the bounded shell capability //DeepSeek-V4-flash
  after an agent turn reported `tool action requires deployment permission or //DeepSeek-V4-flash
  human approval` and could not run the OCR engine. Source review found the //DeepSeek-V4-flash
  denial was the default `allow_shell = false` grant, and that the shell action //DeepSeek-V4-flash
  itself was all-or-error on output, fixed at a 30-second timeout, fixed to the //DeepSeek-V4-flash
  workspace root, and hard-coded to `pwsh`. //DeepSeek-V4-flash
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs` (request //DeepSeek-V4-flash
  `cwd`/`timeout_ms`; result `stdout_truncated`/`stderr_truncated`/`timed_out`/ //DeepSeek-V4-flash
  `duration_ms`; version 3; `pwsh`→`powershell.exe` fallback; wider but explicit //DeepSeek-V4-flash
  environment allowlist; confined cwd), the four //DeepSeek-V4-flash
  `IWS_System/runtime/profiles/agent.*.json` shell bindings, all six live //DeepSeek-V4-flash
  `IWS_System/runtime/profiles/deployment.*.toml` Copilot grants, and this //DeepSeek-V4-flash
  worklog. No kernel specification, dependency, lockfile, or `examples/` template //DeepSeek-V4-flash
  changed; generated `runtime/tool_catalogs.json` was not hand-edited. //DeepSeek-V4-flash
- Verification: //DeepSeek-V4-flash
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare //DeepSeek-V4-flash
  System\Cargo.toml' -p iws-agent-tools --quiet` passed (28 tests; zero //DeepSeek-V4-flash
  failures). `cargo fmt --manifest-path //DeepSeek-V4-flash
  '.\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check` passed. The //DeepSeek-V4-flash
  existing unused workspace dependency warning for `iws-system` at root //DeepSeek-V4-flash
  `Cargo.toml:69` remains. //DeepSeek-V4-flash
- Live image evidence (this run, not a replayed cache): ran the installed //DeepSeek-V4-flash
  RapidOCR 3.3.0 engine through the `pytorch_env` interpreter on //DeepSeek-V4-flash
  `Screenshot (101).png` (314,794 bytes, sha256 //DeepSeek-V4-flash
  `5ccb9bbace5641390207e7b21b486856ea289f121f6c03a589bc2b544d0630de`), elapsed //DeepSeek-V4-flash
  2,593 ms, 21 recognized lines, including `30.判断题（1分）` 0.9317 and //DeepSeek-V4-flash
  `香蕉与梨放在一起会变黑。` 0.9990 plus the `OA.正确`/`OB.错误` radio-glyph //DeepSeek-V4-flash
  fusion. This proves fresh pixels→text execution is now possible; it does not //DeepSeek-V4-flash
  change the arsenal adapter. //DeepSeek-V4-flash
- Limitation: the arsenal adapter `RapidOCR_source_tools/rapidocr_tool.py` pins //DeepSeek-V4-flash
  `PP-OCRv6_*` model filenames while the installed package bundles `PP-OCRv4`, //DeepSeek-V4-flash
  so the in-app OCR path still reports a missing-model prerequisite. That is a //DeepSeek-V4-flash
  separate provisioning gap from the shell gate. Unit tests deliberately do not //DeepSeek-V4-flash
  launch a real shell process; timeout/cwd/truncation behavior is covered by //DeepSeek-V4-flash
  schema and pure-function regressions. Only the live profiles' Copilot agent //DeepSeek-V4-flash
  holds a shell grant; the other families and both example templates remain //DeepSeek-V4-flash
  default-deny. Next: provision the pinned OCR models or relax the adapter //DeepSeek-V4-flash
  to the bundled model set, under an approved Arsenal task. //DeepSeek-V4-flash

- 2026-11-26 (IWS-133 restart verification): The operator asked to restart the //DeepSeek-V4-flash
  service and recheck, because a browser chat turn still received //DeepSeek-V4-flash
  `PermissionDenied`. The running process (PID 7756, started 12:15 AM as //DeepSeek-V4-flash
  `target\debug\iws-system.exe serve`) predated the grant edits and had loaded //DeepSeek-V4-flash
  `allow_shell = false`; grants are read at startup. The stale generated snapshot //DeepSeek-V4-flash
  was verified first: `copilot allow_shell=False`, shell descriptor `version=2`. //DeepSeek-V4-flash
- Action: stopped PID 7756 (required on Windows so the binary could be replaced), //DeepSeek-V4-flash
  rebuilt `iws-system` with the version-3 shell contract, and relaunched //DeepSeek-V4-flash
  `serve` on 127.0.0.1:8787 (new PID 37868). `GET /api/v1/health` returned //DeepSeek-V4-flash
  `{"status":"ready"}`. //DeepSeek-V4-flash
- Post-restart snapshot evidence: both regenerated catalogs now report //DeepSeek-V4-flash
  `copilot allow_shell=True` with `run_in_terminal version=3`; Claude, Codex, and //DeepSeek-V4-flash
  Grok remain `allow_shell=False`; `allow_write` stays false for all four. The //DeepSeek-V4-flash
  snapshot timestamp advanced (1795670158988 → 1795673327356). //DeepSeek-V4-flash
- Functional proof through the real Rust path: a temporary integration test //DeepSeek-V4-flash
  (`tests/temp_shell_live_check.rs`, run then deleted) executed actual local //DeepSeek-V4-flash
  processes via `WorkspaceTools` with `allow_shell = true` — echo returned //DeepSeek-V4-flash
  `exit_code=0` in 275 ms; `cwd="sub"` returned the confined subdirectory path; //DeepSeek-V4-flash
  `Write-Output ('x' * 40000)` returned `stdout_truncated=true` with a 16,382-char //DeepSeek-V4-flash
  prefix instead of failing; `timeout_ms=1500` on `Start-Sleep -Seconds 20` //DeepSeek-V4-flash
  returned `timed_out=true`, `exit_code=null` in 1.54 s; and the same call with //DeepSeek-V4-flash
  default permissions still returned `ToolFault::PermissionDenied`. The temporary //DeepSeek-V4-flash
  file was removed so the committed suite remains shell-free. //DeepSeek-V4-flash
- Limitation: the restarted server uses `deployment.offline.toml`, whose model is //DeepSeek-V4-flash
  `deterministic`; that mock backend does not emit tool calls, so a chat turn in //DeepSeek-V4-flash
  that profile still cannot exercise shell even though the gate is open. Shell is //DeepSeek-V4-flash
  reachable once a provider deployment (`deepseek`/`openai`/`anthropic`/`grok`/ //DeepSeek-V4-flash
  `custom`, all now carrying the Copilot grant) is selected and the service is //DeepSeek-V4-flash
  restarted with that profile. Browser approval mode still applies per call. //DeepSeek-V4-flash

- 2026-11-26 (IWS-143): Re-read the current worklist and Log, IPP v0.3.0,
  Arsenal v0.0.3 (the named file identifies its content as v0.0.2), Kernel
  instructions, and the applicable Agentic supplement. The worklist claimed
  Agent improvements through IWS-142 were logged, but a targeted search found
  no IWS-134 through IWS-142 entries; corrected the current scope status rather
  than treating that claim as evidence.
- Finding: `AgentObject::process_with_control_inner` added workbench context as
  a prompt segment without independently enforcing the 65,536-byte segment
  limit. The runtime path later rejected oversized segments, but the standalone
  path only enforced the larger aggregate context limit.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  standalone_agent_rejects_oversized_workbench_prompt_segment_before_backend_call
  -- --nocapture` failed as expected: a 65,537-byte workbench input reached the
  local mock backend and produced a completed response (65,776 reported input
  tokens).
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs` and this
  worklist/log. Raw workbench input is now checked before JSON encoding; the
  rendered segment and role are checked after injection, before either backend
  path. Regression tests reject both 65,537-byte raw input and a 65,536-byte
  input whose JSON framing exceeds the segment limit, without invoking the
  backend. No public contract, tool permission, dependency, lockfile, kernel
  specification, or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (134 Agent-core tests and 30 System tests; no
  failures). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` remains blocked by formatting differences in the unmodified
  `control_loop.rs`, `control_loop_tests.rs`, and `executor_guardrail.rs`; it
  reported no formatting diff in the changed `lib.rs`. Existing workspace
  dependency and unexpected-`openapi` cfg warnings remain.
- No live provider, MCP server, database, or SI corpus was used. Next global
  P0, IWS-012, remains System-owned; the other Agent roadmap tasks retain their
  dependencies and approval gates.

- 2026-11-26 (IWS-144): Re-read the current To do List and recent Log, IPP
  v0.3.0, the named Arsenal v0.0.3 file (whose body identifies itself as
  v0.0.2), Kernel instructions, the Agentic supplement, and relevant Agent
  sources. IWS-015 remains an `IWS_IPP` Executor task outside the requested
  `IWS_Agent` scope. Source review found that both standalone and multi-round
  Agent paths could report a blank final model response as completed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  blank_final -- --nocapture` failed both new regressions as expected: the
  standalone Object returned `message: ""` with `outcome.status=completed`, and
  `AgentRuntime::run` returned an empty `Stop` response.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs`,
  `control_loop.rs`, `control_loop_tests.rs`, `lib.rs`, and this worklist/log.
  A shared final-content guard now rejects empty or whitespace-only successful
  answers as `AGENT_RESPONSE_EMPTY`. Runtime enforcement occurs only after
  `StopDecision::Complete`, preserving blank tool-call rounds and blank
  intermediate responses that a completion gate/stop hook continues. The
  scripted backend fixture now requires a tool result only when prior
  conversation messages actually contain tool calls. No output schema, manifest,
  permission, dependency, lockfile, kernel specification, or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
  -p iws-system --quiet` passed (138 Agent-core and 30 System tests; no
  failures; zero-test targets passed). `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml'
  -- --check` remains blocked by pre-existing formatting differences in legacy
  `//DeepSeek-V4-flash` sections of `control_loop.rs`,
  `control_loop_tests.rs`, and `executor_guardrail.rs`; the newly added blocks
  are not in the reported formatting diff. Existing workspace dependency and
  unexpected-`openapi` cfg warnings remain.
- A speculative timeout-overflow issue was also checked with immediate and
  delayed local backends using `timeout_ms = u64::MAX`; both completed, so no
  timeout restriction was added. No live provider, MCP server, database, or SI
  corpus was used. IWS-012 remains the next global P0 outside `IWS_Agent`;
  remaining Agent roadmap tasks retain their dependencies and approval gates.

- 2026-11-26 (Agent scope recheck; no implementation selected): Re-read the
  current To do List and latest Log, IPP v0.3.0, Arsenal v0.0.3 (whose body
  identifies itself as v0.0.2), and Kernel instructions. Confirmed IWS-143 and
  IWS-144 are recorded complete; no unchecked Agent-owned task is ready without
  bypassing dependencies or decisions. IWS-017 is blocked by the IPP-owned
  IWS-015; IWS-018 and IWS-042 are downstream. IWS-014/IWS-024 await System
  concurrency/lifecycle work; IWS-020 retains its history-sharing gate;
  IWS-035/036 and IWS-038/039 require their stated approvals; IWS-069/070
  depend on System-owned IWS-062; and IWS-071 retains its listed prerequisites.
  The earlier global P0, IWS-012, is also System-owned and outside the requested
  component scope. No Agent source, profiles, dependencies, or kernel
  specifications changed. Changed file: this worklist/log only. Verification:
  read-only task/dependency review; no code tests were run because no
  implementation changed. Next: resume an Agent task after its listed
  prerequisites or approvals are resolved; do not bypass them.
- 2026-11-26 (IWS_Agent scope recheck; no implementation): Re-read the current
  worklist and latest Log, IPP v0.3.0, the requested Arsenal v0.0.3 file (whose
  body still identifies itself as v0.0.2), and Kernel instructions. Verified
  IWS-143/144 remain complete and no unchecked Agent-owned roadmap item is
  actionable without a dependency or approval gate. Reviewed
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`,
  `control_loop.rs`, `executor_guardrail.rs`, and `control_loop_tests.rs` for
  workbench prompt sizing and tool-mediated human-input output. Raw and rendered
  workbench segments remain bounded; human-input results are byte-bounded and
  schema-validated, with malformed/oversized regression tests. No distinct
  unblocked Agent defect was found, so no new roadmap item or source change was
  made. `git -C 'D:\20261016 Information Welfare System' status --short
  --branch` and `rev-parse --show-toplevel` both report that the project root is
  not a Git repository, consistent with the existing runbook. No tests/builds
  were run because this was a read-only review. Next: IWS-017 remains blocked by
  IPP-owned IWS-015; IWS-014, IWS-020, IWS-024 and other Agent integrations retain
  their listed dependencies or decisions. Global P0 IWS-012 remains
  System-owned and outside this request. Do not bypass those gates.
- 2026-11-26 (Agent execution-path recheck; no implementation): Re-read the
  current worklist and latest Log, IPP v0.3.0, the requested Arsenal v0.0.3 file
  (whose body identifies itself as v0.0.2), and the Agentic supplement. Confirmed
  no unchecked Agent-owned roadmap task is ready without bypassing a dependency
  or approval gate. Reviewed standalone AgentObject execution, multi-round
  runtime limits and terminal handling, and tool authorization. The selected
  workbench filename/catalog value is intentionally passed as untrusted prompt
  context but is not persisted in transcript history; tool exposure indicates
  availability, not input confidentiality. No new independent Agent defect or
  authorized source change was identified. No tests were run because this was a
  read-only review. IWS-015 remains IPP-owned and blocks IWS-017; global P0
  IWS-012 remains System-owned. Do not bypass those gates.

- 2026-11-26 (Agent worklist selection; no implementation): Re-read the current
  To Do List and latest Log, IPP v0.3.0, Arsenal v0.0.3 (whose body/version log
  identifies it as v0.0.2), Kernel instructions, and the Agentic supplement.
  Rechecked the pending Agent-owned entries and their dependencies, including
  IWS-028 (blocked by IWS-018/IWS-020), IWS-017 (blocked by IPP-owned IWS-015),
  IWS-024 (blocked by System-owned IWS-012/IWS-013), and the explicit gates on
  IWS-014, IWS-020, IWS-026, IWS-035/036, IWS-038/039, and IWS-071. No unchecked
  Agent-owned item is ready without bypassing a prerequisite or decision gate;
  the remaining ready work is outside the requested component boundary. No
  source or kernel file changed, and no supplement was modified. No tests were
  run because no implementation changed. Task checkboxes remain unchanged.
  Next: resume when the listed dependencies or approvals are resolved; do not
  bypass them.

- 2026-11-26 (IWS_Agent review; no implementation): Re-read this worklist and
  Log, IPP v0.3.0, Arsenal v0.0.3 (whose body identifies itself as v0.0.2),
  Kernel instructions, and the applicable Agentic supplement. Rechecked
  AgentRuntime dispatch and bounds, AgentObject prompt assembly, instruction
  loading, workspace tool descriptors, and MCP bindings. IWS-143 and IWS-144
  remain the latest traceable completed Agent improvements; no unchecked
  Agent-owned item is ready without bypassing a dependency or approval gate.
  The existing descriptor authority scopes do not distinguish shell execution
  from workspace writes, so a general Edit-mode capability filter would need a
  separate contract decision rather than a name-based patch. No reproducible
  defect within the current authorized scope was established. No To Do
  checkbox, source, profile, dependency, generated snapshot, or kernel
  specification changed; no tests/builds were run because this was a
  read-only review. Next: IWS-017 remains blocked by IWS-015, and IWS-012 is
  System-owned and outside this request. Do not bypass the listed gates.

- 2026-11-27 (IWS-145): Re-read this worklist and Log, IPP v0.3.0, the
  Arsenal v0.0.2 framework, Kernel instructions, and the Agentic, LLM, and Flow
  Control supplements. The To Do List is embedded in `Auto_work_log.md`; there
  is no separate To Do file. The latest logged Agent code entries before this
  run were IWS-143/144, while the current workspace tool source already declared
  Find v5, Search v10, and Shell v5. IWS-134 through IWS-142 have no corresponding
  Log entries, so their unlogged behavior is not treated as verified evidence.
- Finding: bounded Find results returned a `truncated` boolean but omitted the
  stop reason that Search already reports. Added required `stopped_because`
  values (`complete`, `matches`, `entries`, `bytes`) to Find output and its
  result schema. The descriptor is now v6, with the Claude `Glob`, Codex/Grok
  `search_files`, and Copilot `file_search` profile bindings updated to v6.
  Complete and match-limited results are validated against the new schema;
  malformed missing/unknown reasons are rejected. Search behavior, traversal,
  permissions, and result limits are unchanged. The generated
  `IWS_Agent/IWS_IPP_Agent_basic_tools/runtime/tool_catalogs.json` snapshot was
  not manually edited or refreshed through side-effecting startup.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `IWS_System/runtime/profiles/agent.claude.json`,
  `IWS_System/runtime/profiles/agent.codex.json`,
  `IWS_System/runtime/profiles/agent.copilot.json`,
  `IWS_System/runtime/profiles/agent.grok.json`, and this worklist/log. No
  dependency, lockfile, kernel specification, or supplement changed.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-tools workspace_search_reports_bounded_match_truncation -- --nocapture`
  failed as expected: the exact-limit Find response had
  `stopped_because = null` instead of `complete`.
- Verification:
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-tools -p iws-system --quiet`
  passed (37 Agent-tools and 36 System tests; no failures; zero-test targets
  passed). The System suite confirms the active profile bindings construct.
  A PowerShell `ConvertFrom-Json` check confirmed one v6 Find binding in each
  active family profile.
  `cargo fmt --manifest-path '.\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check`
  still exits nonzero because `workspace.rs` has numerous rustfmt differences
  across both changed and untouched sections, especially inline
  `//DeepSeek-V4-flash` comment placement. No whole-file reformat was applied.
  Existing Cargo warnings for unused workspace dependency `iws-system` and
  unexpected `cfg(openapi)` remain.
- Tests use temporary workspaces; existing Windows shell tests run bounded local
  processes in temporary directories. No live model/provider, MCP server,
  production database, or SI corpus was used. No other unlogged IWS-134 through
  IWS-142 behavior is claimed as verified. Next: no unchecked Agent-owned
  roadmap task is ready without a dependency or approval gate; IWS-017 remains
  blocked by IWS-015, and global P0 IWS-012 is System-owned and outside this
  `IWS_Agent` scope.

- 2026-11-27 (IWS-146): Re-read the current To Do List and latest Log, the
  relevant IPP v0.3.0 Executor/guardrail and implementation-checklist sections,
  and the requested Arsenal v0.0.3 file (whose body identifies itself as v0.0.2).
  Confirmed no new unchecked Agent-owned roadmap task is ready without bypassing
  a dependency or approval gate. Followed up IWS-145: Find's actual `bytes`
  stop reason had no end-to-end regression, even though its complete and
  match-limited cases were covered.
- Added `workspace_find_reports_serialized_match_byte_truncation` in
  `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`. Its 180-file temporary
  workspace reaches the serialized match-array byte budget before the 200-match
  cap; all four tool sets return schema-valid results with
  `truncated=true`, `stopped_because=bytes`, and serialized size within 64 KiB.
  Production behavior, tool/profile versions, generated snapshots, dependencies,
  kernel specifications, and supplements are unchanged.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`. The latter
  records the bounded Find/Search traversal and its explicit stop reasons.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools workspace_find_reports_serialized_match_byte_truncation -- --nocapture`
  passed (1 test; 37 filtered out).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools --quiet`
  passed (38 tests; no failures; zero-test targets passed). Cargo reports the
  existing unused workspace dependency warning for `iws-system`. No formatting
  check was run; the earlier Log entry documents pre-existing whole-file
  rustfmt differences in `workspace.rs`, and no whole-file reformat was applied.
  Tests use temporary workspaces; no live provider, MCP server, database, or SI
  corpus was used. Next: no unchecked Agent-owned roadmap task is ready without
  its listed prerequisites/decisions; IWS-017 remains blocked by IWS-015, and
  global P0 IWS-012 remains System-owned and outside this scope.

- 2026-11-27 (IWS-147): Re-read the current worklist and Log, IPP v0.3.0,
  Arsenal v0.0.2, Kernel instructions, and the applicable Agentic supplement.
  The roadmap's remaining Agent tasks were blocked or gated, so source review
  identified a separate local trust-boundary issue: `AgentKind::load_instructions`
  followed a fixed relative path and returned file content that the control loop
  labels `TrustedInstructions`, without checking whether a symlink resolved
  outside the selected workspace.
- `load_instructions` now canonicalizes the workspace and target, checks path
  containment before metadata inspection/open, and returns `PermissionDenied`
  for an external resolved target. Missing/non-file, nonempty UTF-8, and
  65,536-byte behavior remain explicit. Added a deterministic containment
  regression for canonical inside/outside paths; the existing disk-instruction
  test verifies normal in-workspace loading and prompt use. No authority,
  reload, profile, dependency, or kernel-specification behavior changed.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/instruction_pointer.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core -p iws-system --quiet`
  passed (139 Agent-core and 37 System tests; no failures).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core -p iws-system resolved_instruction_paths_must_remain_within_the_workspace -- --nocapture`
  passed (1 focused regression); the System test target had no matching test.
  `rustfmt --check 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\src\instruction_pointer.rs'`
  passed. Existing warnings remain for the unused workspace dependency
  `iws-system` and the history crate's unexpected `cfg(openapi)`.
- Limitation: Windows denied unprivileged symbolic-link creation in this
  environment, so the new regression passes canonical outside-root paths to the
  same containment check used after path resolution rather than creating an OS
  symlink. This does not claim race-free protection against a concurrent local
  filesystem replacement. No live model/provider or production corpus was
  accessed; System tests used isolated local fixtures. No unblocked Agent-owned
  roadmap task remains; IWS-017 is still blocked by IWS-015, and global P0
  IWS-012 remains System-owned and outside this scope.

- 2026-11-27 (IWS-148): Re-read the current worklist and latest Log, IPP v0.3.0
  guardrail/settlement/recall and engineering sections, Appendix A, the requested
  Arsenal v0.0.3 file (whose body identifies itself as v0.0.2), Kernel
  instructions, and the applicable Agentic supplement. No pending Agent-owned
  roadmap task became unblocked. Source review found that
  `WorkspaceTools::path(selector, creating=true)` used `Path::exists()`, which
  follows symlinks and reports a dangling link as absent. The `Write` action
  could then create a missing external target through that in-workspace link.
- Changed `WorkspaceTools::path` to use `symlink_metadata` for creation targets.
  Existing directory entries must canonicalize before containment; unresolved
  symlinks return `PermissionDenied`. Added
  `workspace_write_rejects_dangling_symlink_targets`, which also confirms an
  ordinary in-workspace overwrite still works. Tool schemas, versions, profiles,
  permissions, dependencies, and kernel specifications are unchanged.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools workspace_write_rejects_dangling_symlink_targets -- --nocapture`
  passed (1 test); the ordinary overwrite assertion ran, but Windows refused
  symlink creation with `ERROR_PRIVILEGE_NOT_HELD` (1314), so the dangling-link
  assertion was skipped. No privilege escalation was attempted.
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools --quiet`
  passed (39 tests; no failures; zero-test targets passed). Cargo reports the
  existing unused workspace dependency warning for `iws-system`.
- Limitation: the symlink-specific assertion did not execute on this Windows
  host; it is available on platforms that permit unprivileged symlink creation.
  This rejects a pre-existing dangling-link case but does not claim race-free
  protection against concurrent local filesystem replacement. No live model,
  provider, MCP server, database, or SI corpus was used. No supplement was
  modified. No unchecked Agent-owned roadmap task is ready without a listed
  dependency or approval; IWS-017 remains blocked by IWS-015, and global P0
  IWS-012 remains System-owned and outside this scope.

- 2026-11-27 (IWS-149): Re-read the current To Do List and Log, IPP v0.3.0,
  Arsenal framework (named v0.0.3 but internally versioned 0.0.2), Kernel
  instructions, and the applicable Agentic, LLM, and Flow Control supplements.
  The listed Agent work remained blocked or gated; current source review found
  that `TurnControl::run_bounded` drops the active work future on cancellation
  or timeout, while `WorkspaceTools::shell` spawned stdout/stderr reader tasks
  whose dropped Tokio join handles detach them. A descendant retaining an
  inherited pipe could therefore leave a reader task pending beyond the turn.
- Changed `workspace.rs` to keep both reader handles in `ShellCaptureTasks`,
  whose `Drop` aborts unfinished readers. Normal capture and current process
  timeout/side-effect semantics are unchanged. Added a deterministic Tokio
  regression that drops the guard and confirms both pending readers terminate.
  No tool schema/version, profile, dependency, lockfile, kernel specification,
  supplement, or process-side-effect guarantee changed.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools shell_capture_tasks_abort_readers_when_owner_is_dropped -- --nocapture`
  passed (1 test).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools --quiet`
  passed (40 tests; no failures; zero-test targets passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check`
  remains nonzero due formatting differences in untouched code around lines 2582
  and 2592 of `workspace.rs`; no whole-file formatting was applied. The existing
  unused workspace dependency warning for `iws-system` remains.
- Tests use local Tokio fixtures and temporary workspaces; no live provider,
  MCP server, database, or SI corpus was used. IWS-017 remains blocked by
  IWS-015, IWS-024 retains its System prerequisites, and global P0 IWS-012 is
  System-owned; no unchecked Agent-owned roadmap task is currently actionable.

- 2026-11-27 (IWS-150): Re-read the current worklist and latest Log, IPP v0.3.0,
  Arsenal v0.0.2 (the requested v0.0.3 file still identifies its body as
  v0.0.2), Kernel instructions, and the applicable Agentic, LLM, and Flow
  Control supplements. The remaining Agent-owned roadmap work is dependency-
  gated. Source review confirmed `load_instructions` already bounds disk reads
  to the 65,536-byte prompt limit plus one byte, but no direct test pinned the
  accepted/rejected file-size boundary.
- Added `disk_instruction_file_respects_prompt_byte_limit` to
  `IWS_Agent/IWS_IPP_Agent_core/src/instruction_pointer.rs`. An exact-limit
  multibyte UTF-8 file loads byte-for-byte; adding one ASCII byte returns
  `InvalidData`. No runtime behavior, prompt authority, size policy,
  dependencies, profiles, kernel specifications, or supplements changed.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/instruction_pointer.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (140 tests; no failures; zero-test targets passed).
  `rustfmt --check 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\src\instruction_pointer.rs'`
  passed. The existing unused workspace dependency warning for `iws-system`
  remains. The test uses a temporary workspace; no live model/provider, MCP
  server, production database, or SI corpus was accessed.
- Next: no unchecked Agent-owned roadmap task is actionable without bypassing
  a listed dependency or approval gate. IWS-017 remains blocked by IWS-015;
  global P0 IWS-012 is System-owned and outside this request.

- 2026-11-27 (IWS-151): Re-read the current worklist and Log, IPP v0.3.0
  sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, the requested Arsenal
  v0.0.3 file (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic supplement. No unchecked Agent-owned roadmap task
  became ready without bypassing a dependency or approval gate. Source review
  reproduced a cancellation gap left by IWS-149: the shell capture readers were
  aborted when an invocation was dropped, but Tokio's `kill_on_drop` only killed
  the shell process, allowing a Windows descendant to finish a delayed side
  effect.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools shell_cancellation_terminates_descendant_processes -- --nocapture`
  failed as expected because the child created `shell-descendant.done` after
  invocation cancellation.
- `WorkspaceTools::shell` now transfers child ownership to a supervised Tokio
  task and signals it when the invocation future is dropped. The supervisor
  uses the existing bounded process-tree termination while the shell is active,
  and cleans up descendants that hold inherited pipes if cancellation occurs
  during bounded output draining. `ShellCaptureTasks` still aborts readers on
  drop. Normal timeout handling and result schemas are unchanged; completed
  side effects are not undone.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`. No profile,
  tool schema/version, dependency, lockfile, kernel specification, or supplement
  changed.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools shell_cancellation_terminates_descendant_processes -- --nocapture`
  passed (1 test). The shell-focused command
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools shell_ -- --nocapture`
  passed (11 tests); the full-package command
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools --quiet`
  passed (41 tests, no failures).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml'
  -- --check` remains nonzero because of pre-existing formatting differences in
  `workspace_write_rejects_dangling_symlink_targets` around lines 2701 and 2711;
  no whole-file formatting was applied. An intermediate full-suite run using a
  pre-spawn absolute timeout deadline failed the existing timeout-descendant
  assertion; that timing experiment was removed to preserve prior timeout
  semantics, and the subsequent full suite passed.
- The regression uses a temporary workspace and a local Windows child process.
  No live model/provider, MCP server, production database, or SI corpus was
  accessed. Descendant cleanup is Windows-specific; non-Windows behavior still
  has only the existing direct-child termination boundary. No unchecked
  Agent-owned roadmap task is currently actionable; IWS-017 remains blocked by
  IWS-015, and global P0 IWS-012 remains System-owned and outside this scope.

- 2026-11-27 (IWS-152): Re-read the current worklist and Log, IPP v0.3.0
  sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, the requested Arsenal
  v0.0.3 file (whose body identifies itself as v0.0.2), Kernel instructions,
  and relevant Agentic supplement requirements. Remaining Agent-owned roadmap
  tasks are dependency-gated or require an unresolved decision. Source review
  found that cancelling `WorkspaceTools::invoke_in` released its borrowed file
  lock while the detached shell supervisor could still be terminating the
  process tree.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools shell_cancellation_terminates_descendant_processes -- --nocapture`
  failed at the new assertion because the workspace lock was already available
  while shell cleanup remained active.
- Shell calls now acquire an owned workspace lock and transfer it into
  `run_shell_process`; the detached supervisor retains it until its bounded
  cancellation/timeout cleanup returns. The cancellation regression confirms
  the shared lock remains held after caller cancellation while cleanup is active.
  Other tool contracts and normal shell results are unchanged.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`. No profile,
  schema/version, dependency, lockfile, kernel specification, or supplement
  changed.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools shell_cancellation_terminates_descendant_processes -- --nocapture`
  passed after the change (1 test; the pre-change assertion failed as expected).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools --quiet`
  passed (41 tests, no failures; zero-test targets passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check`
  remains nonzero only for pre-existing formatting differences in
  `workspace_write_rejects_dangling_symlink_targets` around lines 2715 and
  2725; no whole-file formatting was applied. The existing unused workspace
  dependency warning for `iws-system` remains.
- The regression uses a temporary workspace and local Windows child process;
  no live model/provider, MCP server, production database, or SI corpus was
  accessed. Non-Windows descendant termination remains limited to the existing
  direct-child behavior. No other unchecked Agent-owned roadmap task is ready
  without bypassing its dependencies or approval gate.

- 2026-11-27 (IWS-153): Re-read the current To Do List and Log, IPP v0.3.0
  guardrail, settlement, construction, invariant and Appendix A requirements,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic supplement. No unchecked Agent-owned roadmap task
  was ready without bypassing a dependency or approval gate. A fresh history
  boundary check found that `TurnEnvelope::is_valid` accepted empty or
  whitespace-only assistant content for `completed` and `escalated` outcomes,
  despite the Agent's final-content contract.
- `TurnEnvelope::is_valid` now rejects blank content for successful statuses;
  `TurnEnvelope::new` inherits the check. The new regression covers both
  success statuses, empty and whitespace-only content, direct envelope
  validation, and acceptance of nonempty content. Failure/error semantics are
  unchanged. No kernel specification, supplement, manifest, dependency, or
  lockfile changed.
- Changed files: `IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-history successful_turn_envelopes_reject_blank_content -- --nocapture`
  failed as expected: a blank `completed` envelope was returned successfully.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_chat_history\Cargo.toml' --quiet`
  passed (4 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_chat_history\Cargo.toml' -- --check`
  passed.
  The combined `iws-agent-history`/`iws-system` test command did not reach test
  execution because of existing unrelated compile errors in
  `IWS_Aresenal/news_monitor/_representations/src/lib.rs` (duplicate render
  function definitions and missing lifetime annotations). The focused history
  crate suite passes independently. Existing warnings for unused workspace
  dependency `iws-system` and unexpected `cfg(openapi)` remain.
- No live provider, MCP server, production database, or SI corpus was used.
  Next: no unchecked Agent-owned roadmap task is ready without its listed
  prerequisites or approvals; IWS-017 remains blocked by IWS-015, and global
  P0 IWS-012 remains System-owned and outside this request.

- 2026-11-27 (IWS-154): Re-read the current To Do List and Log, IPP v0.3.0
  operational guardrails, request settlement, construction protocol, invariants
  and Appendix A, the requested Arsenal v0.0.3 file (whose body identifies itself
  as v0.0.2), Kernel instructions, and the applicable Agentic supplement. The
  open evaluation task IWS-042 remains blocked by IWS-018, which depends on
  IWS-017; IWS-017 in turn remains blocked by IWS-015. No dependency was bypassed.
  Source review found that `AgentRuntime::run_inner` validated `response_schema`
  for every no-tool response before `completion_ready` or `LoopHooks::stop` could
  choose to continue, unlike tool-call rounds which already defer that validation.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core direct_runtime_defers_schema_validation_until_stop_hook_completes -- --nocapture`
  failed as expected with `LLM_OUTPUT_SCHEMA_MISMATCH` on a scripted
  schema-invalid intermediate response, before the stop hook could continue.
- Moved structured-response schema validation into the `StopDecision::Complete`
  branch. Added a deterministic regression in which the stop hook continues from
  a non-JSON intermediate message and the final schema-valid answer completes;
  existing final schema mismatch tests continue to enforce rejection. No provider,
  tool, permission, token-budget, dependency, manifest, profile, kernel spec, or
  supplement behavior changed.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (141 tests; no failures; zero-test targets passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The pre-change regression above failed with the expected fault.
  Cargo reports the existing unused workspace dependency warning for
  `iws-system`.
- The regression uses a scripted local backend; no live provider, MCP server,
  production database, or SI corpus was used. No kernel specification or
  supplement was changed. Next: IWS-042 remains blocked by IWS-018; IWS-018
  awaits IWS-017, which remains blocked by IWS-015. No other unchecked
  Agent-owned roadmap item is ready.

- 2026-11-27 (IWS-155): Re-read the current To Do List and Log, IPP v0.3.0,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic, LLM, and Flow Control supplements. IWS-154 moved
  final schema validation behind the Agent stop gate, but source review found
  `ProviderBackend::complete_turn` still rejected every schema-invalid no-tool
  response before the hook could choose to continue.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-llm complete_turn_defers_schema_validation_for_intermediate_responses -- --nocapture`
  failed as expected with `OutputSchemaMismatch` from the provider adapter.
- `complete_turn` now returns decoded no-tool responses without deciding they
  are final; the Agent completion gate owns final validation. One-shot
  `ProviderBackend::complete` retains final schema validation. Added local
  mock-provider coverage for intermediate responses across all provider profiles
  and for one-shot schema mismatch. No provider, credential, or live service was
  used.
- Changed files: `IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-llm -p iws-agent-core --quiet`
  passed (25 provider tests and 141 Agent-core tests; no failures; zero-test
  targets passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_IPP\IWS_IPP_LLM_backend\Cargo.toml' -- --check`
  and the corresponding Agent-core formatting check passed. The existing
  unused workspace dependency warning for `iws-system` remains.
- No kernel specification or supplement changed. IWS-042 remains blocked by
  IWS-018; IWS-018 awaits IWS-017, which remains blocked by IWS-015. No other
  unchecked Agent-owned roadmap task is ready.


- 2026-11-27 (IWS-156): Re-read the current To Do List and Log, IPP v0.3.0,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic, LLM, and Flow Control supplements. The remaining
  Agent-owned roadmap tasks are dependency-gated. Source review found
  `ToolRouting::invoke` returned after tool-result size/schema rejection without
  calling `TurnObserver::finished`; the System therefore treated a known
  rejection as interrupted during turn teardown.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core rejected_tool_results_report_failed_observer_completion -- --nocapture`
  failed as expected because `finished` was called zero times after the first
  rejected result.
- `ToolRouting` now reports one failed completion with an error-code-only
  summary when result serialization or result-schema validation fails. Successful
  results and tool-returned errors retain their existing reporting; cancellation
  while the tool is still running remains interrupted/unknown. Added regression
  coverage for schema-invalid and oversized results, including the bounded
  summary content. This volatile observer update does not satisfy IWS-017's
  durable audit requirement.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core rejected_tool_results_report_failed_observer_completion -- --nocapture`
  passed (1 test covering two rejection paths).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (142 tests; no failures; zero-test targets passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The existing unused workspace dependency warning for `iws-system`
  remains.
- A separate `u64::MAX`-millisecond timeout-overflow hypothesis was not
  reproduced on this Windows host; the configured duration was representable
  and completed without panic, so no timeout code was changed. No live provider,
  MCP server, production database, or SI corpus was used. No kernel specification
  or supplement was changed. IWS-017 remains blocked by IWS-015; global P0
  IWS-012 remains System-owned.

- 2026-11-27 (IWS-157): Re-read the current To Do List and Log, IPP v0.3.0,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic, LLM, and Flow Control supplements. The remaining
  Agent-owned roadmap tasks are dependency-gated. Source review found that the
  standalone `AgentObject` path called `ModelBackend::complete` inside
  `run_bounded` without `TurnControl::admit_model_request`, unlike the
  multi-round AgentRuntime path. A pending standalone model call therefore
  remained `Admitted`, and it lacked the existing atomic cancellation check at
  model-request admission.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core standalone_agent_enforces_execution_timeout_and_cancellation -- --nocapture`
  failed as expected: while the mock backend was pending, the control reported
  `Admitted` instead of `Interpreting`.
- `TurnControl::admit_model_request` is now crate-visible and is called
  immediately before standalone backend invocation. This reuses the existing
  transition gate to expose `Interpreting` and reject cancellation accepted
  before model-request admission. Added the in-flight state assertion and updated
  the overlapping-control regression to verify rejected admission preserves the
  active call's state. Cancellation after backend admission is still not a claim
  that a provider-side request or remote work has been undone.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, `Auto_Work/Auto_work_log.md`, and
  `Auto_Work/System_structure.md`. No profile, tool schema/version, dependency,
  lockfile, kernel specification, or supplement changed.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (142 tests; no failures; zero-test targets passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The existing unused workspace dependency warning for `iws-system`
  remains.
- The regression uses a local delayed backend; no live provider, MCP server,
  production database, or SI corpus was used. No kernel specification or
  supplement was changed. IWS-017 remains blocked by IWS-015; global P0 IWS-012
  remains System-owned. No other unchecked Agent-owned roadmap task became
  actionable.

- 2026-11-27 (IWS-158): Re-read the current To Do List and Log, IPP v0.3.0,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic supplement. The unchecked Agent-owned roadmap work
  remains dependency-gated: IWS-017 depends on IWS-015, IWS-024 depends on
  IWS-012/IWS-013, and IWS-020/IWS-026 retain their listed gates. Source review
  found the Agent request/scope validators rejected only exact-empty strings,
  while `AgentManifest::validate` and IPP `InvocationContext::validate` reject
  whitespace-only identities.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-core whitespace_only -- --nocapture`
  failed as expected (0 passed, 4 failed): direct AgentRuntime accepted blank
  request/scope IDs, and AgentObject accepted blank invocation/correlation IDs;
  each proceeded to a successful mock response.
- `validate_request_id` and `validate_scope` now use `trim().is_empty()` while
  retaining existing required-ID fault codes and maximum-byte checks. Added
  deterministic pre-backend regression tests for all four public-path cases;
  no provider, tool, or remote effect is invoked for blank IDs.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`, `Auto_Work/Auto_work_log.md`,
  and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-core --quiet`
  passed (146 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The existing unused workspace dependency warning for `iws-system`
  remains.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. No live provider, MCP server, production database, or SI corpus was
  used. Next: no unchecked Agent-owned roadmap task is ready without a listed
  dependency or approval; global P0 IWS-012 remains System-owned and outside
  this Agent-core task.

- 2026-11-27 (IWS-159): Re-read the current To Do List and Log, IPP v0.3.0,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic and LLM supplements. No unchecked Agent-owned
  roadmap task was ready: IWS-017 remains blocked by IWS-015; IWS-024 remains
  blocked by IWS-012/IWS-013; IWS-020 and IWS-026 retain their listed gates.
  Source review found that `validate_tool_call_batch` rejected exact-empty
  tool-call IDs but accepted whitespace-only values, allowing a blank
  correlation identity to reach tool execution and tool-result construction.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core whitespace_only_tool_call_id_is_rejected_before_provider_invocation -- --nocapture`
  failed as expected: the runtime accepted the whitespace-only ID and returned
  the later model response (`Verified`) instead of `AGENT_TOOL_CALL_ID`.
- `validate_tool_call_batch` now rejects whitespace-only IDs with
  `trim().is_empty()` and preserves `AGENT_TOOL_CALL_ID`, the 1,024-byte limit,
  and duplicate detection. Added a deterministic regression proving rejection
  before provider invocation and before another model round.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core whitespace_only_tool_call_id_is_rejected_before_provider_invocation -- --nocapture`
  passed (1 test).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (147 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The existing unused workspace dependency warning for `iws-system`
  remains.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. No live provider, MCP server, production database, or SI corpus was
  used. Next: no unchecked Agent-owned roadmap task is ready without a listed
  dependency or approval; IWS-017 remains blocked by IWS-015, and global P0
  IWS-012 remains System-owned and outside this Agent-core task.

- 2026-11-27 (IWS-160): Re-read the current To Do List and Log, IPP v0.3.0
  guardrail, settlement, construction, invariant and Appendix A sections,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic/LLM supplements. The remaining Agent-owned roadmap
  items are dependency-gated or require a decision. A focused history-boundary
  review found that `TurnEnvelope::new` accepted blank/oversized message IDs and
  messages that SQLite later rejected; derived `SessionId` deserialization also
  bypassed `SessionId::parse`, and `TurnEnvelope::is_valid` allowed mismatched
  failure text.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_chat_history\Cargo.toml' turn_envelope_rejects_blank_message_id -- --nocapture`
  failed as expected: a whitespace-only message ID produced a valid envelope.
- `SessionId` deserialization now validates through `parse` while retaining the
  valid JSON string shape. Envelopes reject invalid session/message IDs,
  oversized message content, timestamps that cannot be persisted by SQLite, and
  mismatched error/message content. Exact session/message/content/timestamp
  boundaries remain valid; the SQLite writer uses the shared message ID/content
  limits.
- Changed files: `IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs`,
  `IWS_System/IWS_System_utility/src/audit.rs`, `Auto_Work/Auto_work_log.md`,
  and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_chat_history\Cargo.toml' --quiet`
  passed (6 tests; no failures; zero-test target passed).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\IWS_System\IWS_System_utility\Cargo.toml' --quiet`
  passed (9 tests; no failures; zero-test target passed).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_IPP_backend_connection\Cargo.toml' --quiet`
  passed (6 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_chat_history\Cargo.toml' -- --check`
  and the corresponding `IWS_System_utility` formatting check passed.
  The existing unused workspace dependency warning for `iws-system` and
  unexpected `cfg(openapi)` warning remain.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used local fixtures; no live provider, MCP server, production
  database, or SI corpus was used. Next: no unchecked Agent-owned roadmap task
  is ready without a listed dependency or approval; IWS-017 remains blocked by
  IWS-015, and global P0 IWS-012 remains System-owned and outside this scope.

- 2026-11-27 (IWS-161): Re-read the current worklist and Log, IPP v0.3.0
  guardrail, settlement, construction, invariant and Appendix A sections,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic supplement. No other unchecked Agent-owned roadmap
  item was ready without bypassing a dependency or approval gate. Source review
  found that `load_turn_diagnostics` materialized every stored trace, although
  the browser loads at most 100 messages.
- Changed files: `IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs`,
  `IWS_System/IWS_System_utility/src/audit.rs`,
  `IWS_System/IWS_System_core/src/application.rs`,
  `IWS_UI/IWS_UI_IPP_backend_connection/src/lib.rs`,
  `IWS_UI/IWS_UI_system_front/src/api.ts`, `Auto_Work/Auto_work_log.md`,
  and `Auto_Work/System_structure.md`. The history contract and diagnostics
  endpoint now accept limits from 1 through 500; the browser passes its shared
  100-message page size. SQLite selects the newest requested diagnostics by
  timestamp and message sequence and returns them chronologically. Older rows
  remain stored; the endpoint does not currently expose a cursor for older pages.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-history -p iws-system-utility -p iws-ui-connection --quiet`
  passed (6 history, 10 utility, and 6 UI-connection tests; 22 total).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_chat_history\Cargo.toml' -- --check`,
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_System\IWS_System_utility\Cargo.toml' -- --check`,
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_System\IWS_System_core\Cargo.toml' -- --check`,
  and `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_IPP_backend_connection\Cargo.toml' -- --check`
  passed. `npm --prefix 'D:\20261016 Information Welfare System\IWS_UI\IWS_UI_system_front' test`
  passed (29 tests), and the corresponding `run typecheck` passed.
- A broader Cargo run including `-p iws-system` did not build because of
  unrelated errors in `IWS_System_core/src/capabilities.rs`: the imported
  `DASHBOARD_TOOL_ID` is absent from `iws_news_monitor::provider`, and
  `RecursiveAgentArsenalTools::new` is unavailable (the type exposes `open` and
  `with_workspace`). The focused packages above pass; no fix to these unrelated
  bindings was made. Existing workspace dependency and `cfg(openapi)` warnings
  remain. No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used local temporary databases and mocked/local code only; no
  live provider, MCP server, production database, or SI corpus was used.
- Next: no other unchecked Agent-owned task is ready without a listed dependency
  or approval. IWS-017 remains blocked by IWS-015; global P0 IWS-012 is
  System-owned and outside this Agent-focused iteration.

- 2026-11-27 (IWS-162): Re-read the current To Do List and Log; IPP v0.3.0
  sections 5.5, 5.8, 6.3, 8.2, 10, 11, and Appendix A; Arsenal v0.0.3 (whose
  body identifies itself as v0.0.2); Kernel instructions; and the Agentic, LLM,
  and Flow Control supplements. No existing unchecked Agent-owned roadmap item
  was unblocked without bypassing a dependency or approval gate. The timeout
  overflow hypothesis was already disproven in IWS-113 and the 2026-11-26
  execution-path review; a brief repeat with `u64::MAX` milliseconds also passed,
  so it was discarded without a timeout change.
- The 2026-11-26 review had recorded that workbench exposure means tool
  availability, not input confidentiality, but the trusted prompt still called
  the whole workbench "not exposed to agents" while selected input was passed
  separately as untrusted user content. A deterministic Agent-core regression
  captures this wording mismatch for the disabled-tool case.
- Agent prompt assembly now labels capability exposure at turn admission and
  explains that selected input is separate untrusted context, confers no tool
  authority, and does not imply a tool invocation. Tool calls remain restricted
  to current-round offers and authorization checks; input delivery is unchanged.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core disabled_workbench_tool_is_distinguished_from_untrusted_input -- --nocapture`
  failed at the expected missing capability/context distinction.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (148 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The focused
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system attached_workbench_reaches_the_model_but_not_the_transcript -- --nocapture`
  did not reach the test: `iws-system` still fails to compile on the unrelated
  missing `DASHBOARD_TOOL_ID` and `RecursiveAgentArsenalTools::new` errors
  recorded under IWS-161.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used local fixtures and mocked backends only; no live provider,
  MCP server, production database, or SI corpus was used. Next: no other
  unchecked Agent-owned item is ready without its listed dependency or approval;
  IWS-017 remains blocked by IWS-015, and IWS-012 remains System-owned.

- 2026-11-27 (IWS_Agent scope recheck; documentation only): Re-read the current
  worklist and latest Log, IPP v0.3.0, Arsenal v0.0.3 (whose body identifies
  itself as v0.0.2), Kernel instructions, and the applicable Agentic supplement.
  The remaining Agent-owned roadmap work is dependency-blocked or gated; IWS-017
  depends on IPP-owned IWS-015, IWS-024 depends on System-owned IWS-012/IWS-013,
  and IWS-039 still requires its deployment approval and other prerequisites.
- Source review confirmed that the MCP adapter checks text size before JSON
  parsing, but structured content is already decoded by RMCP before its bounded
  serialization-size check; Agent core then applies a stricter 65,536-byte tool
  result limit. This does not bound RMCP transport-frame allocation. Clarified
  this known integration boundary in IWS-039 and `System_structure.md`; no
  runtime behavior, dependency, profile, kernel specification, or supplement
  changed.
- No tests were run because this iteration changed documentation only. No MCP
  server, live provider, database, or corpus was used. Next: resume MCP
  integration only after IWS-017/IWS-023 and the listed deployment approval are
  resolved; do not bypass the existing gates.

- 2026-11-27 (IWS-024 readiness recheck; documentation only): Re-read the
  current To Do List and latest Log, IPP v0.3.0 sections 5.5, 5.8, 6.3, 8.2,
  10, 11 and Appendix A, the requested Arsenal v0.0.3 file (whose body
  identifies itself as v0.0.2), Kernel instructions, and the Agentic
  supplement. No unchecked Agent-owned roadmap task became actionable without
  bypassing a dependency or approval gate.
- Source review traced a pending steering edge case in IWS-024: while the
  final readiness/stop gate is awaiting completion, `TurnControl::steer` can
  accept input for an active nonterminal turn. If that gate then completes, the
  turn settles without another model round and clears the queued input. Updated
  the IWS-024 acceptance note and `System_structure.md`. This is a source-derived
  race to cover with a deterministic delayed-stop test after IWS-024's
  prerequisites are resolved, not a verified test reproduction.
- Changed files: `Auto_Work/Auto_work_log.md` (IWS-024 acceptance note and this
  entry) and `Auto_Work/System_structure.md`. No runtime code or supplement
  changed.
- Verification: re-read the changed documentation. No tests/builds were run
  because this iteration was documentation-only. No live provider, MCP server,
  database, or corpus was used.
- Next: no unchecked Agent-owned roadmap item is currently ready. Resume IWS-024
  after the open System prerequisites IWS-012/IWS-013 are resolved; IWS-019 and
  IWS-057 are already complete. IWS-017 remains blocked by IWS-015. Do not
  bypass these dependencies.

- 2026-11-27 (MCP timeout boundary; documentation only): Re-read the current
  worklist and latest Log, IPP v0.3.0 request settlement and guardrail
  requirements, Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel
  instructions, and the applicable Agentic and Flow Control supplements. No
  unchecked Agent-owned task became actionable: IWS-017 remains blocked by
  IWS-015, IWS-024 by IWS-012/IWS-013, and IWS-039 remains gated on deployment
  approval and prerequisites.
- Source review of `McpToolProvider::invoke` found that `call_timeout_ms` drops
  the local `call_tool_once` future and returns `ToolFault::LimitExceeded`.
  `Cargo.lock` pins RMCP 3.6.0, whose abandoned-request guard sends a best-effort
  `notifications/cancelled`; the provider does not await a remote terminal
  acknowledgment, and later calls are permitted. A timed-out side effect thus
  remains unknown. Clarified this boundary in IWS-039 and `System_structure.md`;
  this is source-derived, not a reproduced remote-server behavior.
- Changed files: `Auto_Work/Auto_work_log.md` and `Auto_Work/System_structure.md`.
  No runtime source, worklist checkbox, supplement, manifest, dependency, or
  lockfile changed. No tests were run because this iteration was documentation-
  only. No live MCP server, provider, database, or SI corpus was used.
- Next: resolve IWS-015 before IWS-017, and obtain the IWS-039 deployment
  approval before exercising or composing an MCP server. Do not infer remote
  termination or safe replay from a local timeout.

- 2026-11-28 (IWS-163): Re-read the current To Do List and Log, IPP v0.3.0
  sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, Arsenal v0.0.3 (whose
  body identifies itself as v0.0.2), Kernel instructions, and the Agentic,
  LLM, and Flow Control supplements. No other Agent-owned roadmap task was
  ready without bypassing dependencies or approval gates, so this iteration
  closed a separate local input-validation gap.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools workspace_tools_reject_whitespace_only_scope_before_write -- --nocapture`
  failed as expected: the write-enabled workspace provider accepted the
  whitespace-only scope and returned `Ok({"written_bytes":7})`.
- `WorkspaceTools::invoke_in` now rejects trimmed-empty scopes with its existing
  `ToolFault::LimitExceeded` before request serialization or tool execution. The
  regression confirms no file is created. Valid scopes and the 256-byte limit
  remain unchanged.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools --quiet`
  passed (42 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check`
  passed. The existing unused workspace dependency warning for `iws-system`
  remains.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used local temporary files only; no provider, MCP server,
  production database, or SI corpus was used. Next: no other Agent-owned task
  is ready without resolving its dependencies/decision gates; do not bypass
  IWS-015, IWS-012/IWS-013, or IWS-039's deployment approval.

- 2026-11-28 (IWS-164): Re-read the current worklist and its Log, IPP v0.3.0
  sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, Arsenal v0.0.3 (whose
  body identifies itself as v0.0.2), Kernel instructions, and the Agentic
  supplement. Rather than bypass IWS-024's System/API prerequisites, split its
  already-recorded local final-stop-gate steering race into this independent
  Agent-core task, dependent only on completed IWS-057 and IWS-060.
- Pre-change evidence: the existing `terminal_turn_discards_unconsumed_steering_and_rejects_late_updates` test passed while proving that `steer` could succeed during the stop hook and the successful turn then discarded the message. The new delayed-gate regression failed before the fix because the backend observed only one round after accepting steering.
- `TurnControl::complete_if_no_pending_steering` now serializes the empty-queue check and successful completion with the same steering/lifecycle lock order used by `steer`. Pending input causes a bounded follow-up round as untrusted user content and invalidates prior completion-tool state. If no round remains, the turn fails with `AGENT_STEP_BUDGET`; steering after completion is rejected.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`, `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`, `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core steering_ -- --nocapture` passed (5 tests).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet` passed (149 tests).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check` passed. Cargo emitted the existing unused `iws-system` workspace dependency warning.
- No kernel specification, supplement, manifest, dependency, or lockfile changed. Tests used deterministic local fixtures only; no live provider, MCP server, production database, or SI corpus was used. Next: IWS-017 remains blocked by IWS-015; IWS-024 remains blocked by IWS-012/IWS-013. Do not bypass these prerequisites.

- 2026-11-28 (IWS-165): Re-read the current worklist and latest Log, IPP v0.3.0
  guardrail, settlement, construction, invariant and Appendix A sections,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the Agentic, LLM and Flow Control supplements. Remaining Agent roadmap
  work is dependency-blocked or gated. A focused control review found that
  `cancel()` leaves an active turn nonterminal until settlement, while
  `steer()` did not check the accepted cancellation flag.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core steering_is_rejected_after_cancellation_is_accepted -- --nocapture`
  failed as expected because steering returned `Ok(())` after cancellation.
- `TurnControl::steer` now checks cancellation while holding the same lifecycle
  transition lock as `cancel()`, returning `AGENT_CANCELLED` before queueing.
  The new regression also confirms the queue remains empty; inactive/terminal
  controls retain their existing behavior.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (150 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The existing unused workspace dependency warning for `iws-system`
  remains.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used deterministic local fixtures only; no live provider, MCP
  server, production database, or SI corpus was used. No unchecked Agent-owned
  roadmap item is currently unblocked: IWS-017 remains blocked by IWS-015,
  IWS-024 by IWS-012/IWS-013, and IWS-014 remains gated on IWS-013. Do not
  bypass these prerequisites.

- 2026-11-28 (IWS-166): Re-read the current worklist and latest Log, IPP v0.3.0
  sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, Arsenal v0.0.3 (whose
  body identifies itself as v0.0.2), Kernel instructions, and the Agentic
  supplement. Source review of IWS-161's persisted diagnostics path found that
  SQLite writes serialized arbitrary JSON into an unbounded `Vec`, and reads
  materialized every selected BLOB without an individual byte check.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system-utility turn_diagnostics_ -- --nocapture`
  failed the two new cases: an oversized record was stored, and an oversized
  legacy BLOB was returned successfully.
- `TurnDiagnostics` now documents a 65,536-byte JSON limit. SQLite streams
  serialization through a capped writer before insertion, rejects blank or
  over-limit message IDs, and uses `length()` in the read query to fail
  oversized legacy rows before BLOB materialization/JSON decoding. The existing
  recent-page ordering and 1-500 row limit are unchanged. Oversized new
  snapshots fail best-effort persistence; the turn outcome is unaffected. The
  maximum theoretical page remains 32 MiB.
- Changed files: `IWS_Agent/IWS_IPP_Agent_chat_history/src/lib.rs`,
  `IWS_System/IWS_System_utility/src/audit.rs`, `Auto_Work/Auto_work_log.md`,
  and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-history -p iws-system-utility --quiet`
  passed (6 history tests and 12 utility tests; zero-test targets also passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_chat_history\Cargo.toml' -- --check`
  and the corresponding check for
  `IWS_System\IWS_System_utility\Cargo.toml` passed. Existing unused
  `iws-system` workspace dependency and unexpected `cfg(openapi)` warnings
  remain.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used temporary local databases only; no provider, MCP server,
  production database, or SI corpus was used. No other unchecked Agent-owned
  item is currently ready without a dependency or approval: IWS-017 remains
  blocked by IWS-015; IWS-024 by IWS-012/IWS-013; and IWS-014 by IWS-013.
  Do not bypass these prerequisites.

- 2026-11-28 (IWS-167): Re-read the current To Do List and latest Log, IPP
  v0.3.0, Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel
  instructions, and the applicable Agentic, LLM and Flow Control supplements.
  The remaining Agent roadmap items are dependency-blocked or gated; this
  iteration addressed an independent local workspace-tool cancellation gap.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools cancelled_filesystem_worker_keeps_workspace_lock_until_exit -- --nocapture`
  failed as expected: cancelling the awaiting future released the workspace
  lock while the `spawn_blocking` filesystem worker remained behind a test
  barrier.
- `run_locked_blocking` now moves an owned workspace mutex guard into the
  blocking closure. Cancelling its caller no longer permits another workspace
  or shell operation to overlap before the worker exits. The local filesystem
  operation can still finish after cancellation; this change preserves
  serialization and does not stop or roll back its side effects.
- Changed files: `IWS_Agent/IWS_IPP_Agent_basic_tools/src/workspace.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools cancelled_filesystem_worker_keeps_workspace_lock_until_exit -- --nocapture`
  passed (1 regression test).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_basic_tools\Cargo.toml' -- --check`
  passed, and
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-tools --quiet`
  passed (43 tests). The existing unused `iws-system` workspace dependency
  warning remains.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used temporary local workspace fixtures only; no live
  provider, MCP server, database, or SI corpus was used. Next: IWS-017 remains
  blocked by IWS-015; IWS-024 by IWS-012/IWS-013; and IWS-014 by IWS-013. Do
  not bypass these prerequisites.

- 2026-11-28 (IWS-168): Re-read the current To Do List and latest Log entries,
  IPP v0.3.0, Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel
  instructions, and the applicable Agentic, LLM and Flow Control supplements.
  No unchecked Agent-owned roadmap task became ready: IWS-017 remains blocked by
  IWS-015; IWS-024 by IWS-012/IWS-013; and IWS-014 by IWS-013. Source review
  found a follow-up to IWS-164: final response schema/content validation ran
  before the atomic final-stop-gate check for steering, so accepted steering
  could not recover from an invalid or blank intermediate response.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core steering_during_final_stop_gate_defers_intermediate_response_validation -- --nocapture`
  failed as expected with `LLM_OUTPUT_SCHEMA_MISMATCH` after steering was
  accepted during the paused stop gate.
- `complete_if_no_pending_steering` now checks cancellation/queued steering
  before final validation, validates outside the locks, and rechecks both under
  the same queue/lifecycle lock order before settling. Steering accepted during
  validation wins and triggers a bounded follow-up round. With no pending
  steering, invalid final output marks the turn failed before returning; valid
  output commits `Completed` only after validation. Added deterministic delayed
  stop coverage for schema-invalid and blank intermediate responses, plus a
  synchronized race proving steering arriving during validation remains queued
  and prevents completion.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core steering_during_final_stop_gate_defers_intermediate_response_validation -- --nocapture`
  passed (1 test covering both intermediate-content cases).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core steering_ -- --nocapture`
  passed (8 steering-related tests).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (152 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The existing unused `iws-system` workspace dependency warning
  remains.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used scripted local backends only; no live provider, MCP server,
  production database, or SI corpus was used. The existing Agent roadmap blockers
  remain; do not bypass their listed dependencies.

- 2026-11-28 (IWS-169): Re-read the current worklist and Log, IPP v0.3.0,
  Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel instructions,
  and the applicable Agentic supplement. The unchecked Agent roadmap work
  remains dependency-blocked or gated. Source review found that
  `AgentObject::process_with_control_inner` cloned an arbitrary caller-supplied
  JSON value under `reasoning_effort` before deserializing the fixed enum.
- `AgentObject` now parses the borrowed string directly against the five
  declared lowercase `ReasoningEffort` variants. Null remains omitted; invalid
  values retain `AGENT_REASONING_EFFORT_INVALID` and fail before backend use.
  This avoids an additional unbounded Agent-side allocation; the input `Value`
  has already been allocated by the caller.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`. No public
  contract, permission, dependency, lockfile, kernel specification, or supplement
  changed.
- The pre-change behavior test
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-core invocation_reasoning_effort_reaches_the_model_request -- --nocapture`
  passed (1 test); this was an allocation-boundary improvement, not a prior
  response/error mismatch. Added regressions for all five valid values, invalid
  JSON shapes/case, a 1 MiB invalid string, null omission, and rejection before
  backend invocation.
- Verification:
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-core reasoning_effort -- --nocapture`
  passed (4 tests).
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-core --quiet`
  passed (155 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path '.\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. The existing unused workspace dependency warning for `iws-system`
  remains.
- Tests use local values and a scripted backend only; no live provider, MCP
  server, production database, or SI corpus was used. Next: IWS-017 remains
  blocked by IWS-015; IWS-024 by IWS-012/IWS-013; and IWS-014 by IWS-013. Do
  not bypass these prerequisites.

- 2026-11-28 (IWS-015): Re-read the worklist and Log, IPP v0.3.0 guardrail,
  request-settlement, construction, engineering-dependency, and Appendix A
  requirements, Arsenal v0.0.3 (whose body identifies itself as v0.0.2), and
  Kernel instructions. IWS-012 remains System-owned and outside this Agent
  request; selected the unblocked Executor deadline task, which directly gates
  Agent invocation and IWS-017 audit work.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-ipp-runtime
  stalled_ -- --nocapture` failed all three new stalled-policy,
  pre-dispatch-audit, and dispatch cases at their external timeout, confirming
  those awaited stages were unbounded.
- Changed `IWS_IPP/IWS_IPP_runtime/src/executor.rs` to use one monotonic deadline
  across policy, Object, mandatory pre-dispatch audit, dispatch, and completion
  audit. Failure evidence is attempted for at most one second independently of
  that deadline; a new `FailureFinalizationTimeout` fault reports when it
  cannot be recorded. The System turn boundary maps that fault to
  `IPP_AUDIT_FINALIZATION_TIMEOUT`. Tests cover cumulative policy/Object time,
  stalled policy, pre-/post-dispatch audit, dispatch, denied policy, and stalled
  failure finalization. A timeout does not claim to undo a write or side effect
  already accepted by a backend.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-ipp-runtime
  --quiet` passed (13 tests; zero-test target passed).
  `cargo fmt --manifest-path
  'D:\20261016 Information Welfare System\IWS_IPP\IWS_IPP_runtime\Cargo.toml'
  -- --check` passed.
  `cargo check --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system` remains
  blocked by existing errors in `IWS_System/IWS_System_core/src/capabilities.rs`:
  unresolved `DASHBOARD_TOOL_ID` and nonexistent
  `RecursiveAgentArsenalTools::new()`. The new fault mapping produced no
  exhaustiveness error. System crate `cargo fmt --check` also reports an
  unrelated trailing blank line in `capabilities.rs`; that file was not changed.
  The existing workspace dependency and `openapi` cfg warnings remain.
- Changed files: `IWS_IPP/IWS_IPP_runtime/src/executor.rs`,
  `IWS_System/IWS_System_core/src/application.rs`,
  `Auto_Work/Auto_work_log.md`, and
  `Auto_Work/System_structure.md`. No specification, supplement, dependency,
  lockfile, provider, or production data changed. Next Agent-adjacent ready
  task: IWS-017 (IWS-008 and IWS-015 are complete); IWS-024 remains dependent
  on IWS-012/IWS-013, and IWS-014 remains gated on IWS-013.
- `/Auto_Work/` is intentionally ignored by `.gitignore`; the updated worklist
  and system structure remain local and are excluded from the versioned commit.

- 2026-11-28 (IWS-017): Re-read the current worklist and Log, IPP v0.3.0
  Sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, the Agentic supplement,
  Arsenal v0.0.3 (whose body still identifies itself as v0.0.2), Kernel
  instructions, and README. Confirmed IWS-008 and IWS-015 complete. The prior
  browser observer recorded volatile activity only; tool authorization and
  disposition were not in durable audit evidence.
- Added validated Agent-tool event/status contracts to the IPP audit port and
  appended their bounded JSON to the existing SQLite hash chain without schema
  migration. System composition injects the same audit store into each
  constructed AgentRuntime. Events link node, channel, invocation, session,
  tool-call, and tool identities; they omit prompts, arguments, results, and
  secrets. Allowed/denied/rejected decisions are recorded, and authorization
  plus the in-progress marker are durable before tool invocation. Audit-store
  failure returns `AGENT_TOOL_AUDIT_FAILED` before dispatch. A returned tool
  error or interrupted call is recorded as unknown; cancellation/timeout
  finalization is bounded to one second. These events do not claim to undo
  external side effects.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/lib.rs`,
  `IWS_IPP/IWS_IPP_runtime/src/ports.rs`,
  `IWS_System/IWS_System_core/src/application.rs`,
  `IWS_System/IWS_System_core/src/facilitation.rs`,
  `IWS_System/IWS_System_utility/src/audit.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-core -p iws-ipp-runtime -p iws-system-utility --quiet`
  passed (159 Agent-core tests, 13 IPP-runtime tests, and 14 System-utility
  tests; zero-test targets passed). Focused formatting checks for these crates,
  `rustfmt --edition 2024 --check` on the two changed System-core files, and
  `git diff --check` passed. Existing unused-workspace-dependency and
  unexpected-`cfg(openapi)` warnings remain.
  `cargo test --locked --offline --manifest-path '.\Cargo.toml' -p iws-agent-core -p iws-ipp-runtime -p iws-system-utility -p iws-system --quiet`
  remains blocked before System tests by existing `IWS_System/IWS_System_core/src/capabilities.rs`
  errors: unresolved `DASHBOARD_TOOL_ID` and nonexistent
  `RecursiveAgentArsenalTools::new()`. The System wiring therefore has no
  package-level test result in this run.
- No kernel specification, supplement, manifest, dependency, lockfile,
  provider, MCP server, production database, or SI corpus changed. Because
  `/Auto_Work/` is ignored, its requested worklist and structure updates are
  explicitly included with the source in version `v0.0.4`. Next Agent task:
  IWS-018 is now dependency-ready; IWS-012 remains System-owned, IWS-024 still
  depends on IWS-012/IWS-013, and IWS-014 remains gated on IWS-013.

- 2026-11-28 (IWS-018): Re-read the current To Do List and latest Log, IPP
  v0.3.0, Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel
  instructions, README, and the applicable LLM and Agentic supplements. IWS-017
  is complete, making this the next dependency-ready Agent task.
- Source review found that model responses carried the locally assigned request
  ID and optional usage, but the backend contract exposed no provider/API
  identity, and AgentRuntime aggregated reported or fallback usage without
  retaining per-round provenance. The audit port persisted tool events but no
  model-round evidence. Anthropic cache token counts also used saturating
  addition and silently treated malformed optional counts as zero.
- Added backend binding identity metadata and bounded model-round audit events.
  Each event records invocation/session/model-request identities, provider,
  model, API contract, reported and charged usage, provenance, cumulative
  totals, and an explicit provider/response/budget outcome. Unknown model
  revision and API version remain null. Events append to the existing SQLite
  hash chain before tool dispatch; a persistence failure prevents model-proposed
  actions. Prompts, outputs, continuations, credentials, and tool payloads are
  excluded. Provider cache-token parsing now rejects malformed and overflowing
  totals.
- Changed files: `IWS_IPP/IWS_IPP_LLM_backend/src/lib.rs`,
  `IWS_IPP/IWS_IPP_LLM_backend/src/providers.rs`,
  `IWS_IPP/IWS_IPP_runtime/src/ports.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `IWS_System/IWS_System_utility/src/audit.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-llm -p iws-agent-core -p iws-system-utility --quiet`
  passed (27 LLM, 161 Agent-core, and 15 System-utility tests; zero-test
  targets passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-llm -p iws-ipp-runtime -p iws-agent-core -p iws-system-utility -- --check`
  and `git diff --check` passed. Existing unused-workspace-dependency and
  unexpected `cfg(openapi)` warnings remain.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used local scripted backends and temporary SQLite databases;
  no live provider, MCP server, production database, or SI corpus was used.
  IWS-042 is now dependency-ready (IWS-018 and IWS-034 complete). IWS-020
  remains gated on IWS-013 and the channel/profile history-sharing decision;
  IWS-024 remains dependent on IWS-012/IWS-013.

- 2026-11-28 (IWS-042): Re-read the To Do List and latest Log, IPP v0.3.0
  Sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, Arsenal v0.0.3 (whose
  body identifies itself as v0.0.2), Kernel instructions, README,
  implementation report, and the applicable Agentic supplement. Confirmed
  IWS-018 and IWS-034 complete; selected this dependency-ready Agent task.
- Added `offline_agent_evaluation_v1.json` and a test runner for read-allowed/
  edit-denied, tool-error, contradictory-evidence, incomplete-task, and verified
  completion cases. Scripted local backends and temporary workspaces verify
  terminal outcomes, tool-result visibility, unchanged files, proposed versus
  dispatched calls, and reported input/output tokens against per-case budgets.
  The set is test-only; no answer-quality benchmark, provider call, or activation
  gate was added. IWS-043 remains a separate System-owned task.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `IWS_Agent/IWS_IPP_Agent_core/src/offline_agent_evaluation_v1.json`,
  `IWS_Agent/IWS_IPP_Agent_core/src/offline_evaluation_tests.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core offline_agent_evaluation_v1_covers_protocol_cases_within_bounds -- --nocapture`
  passed all five cases. Reported totals were 2/2 steps, 2/2 proposed calls,
  1 dispatched call, 40/65,536 tokens for edit denial; 2/2, 1/1, 1, 40/65,536
  for tool error; 2/2, 2/2, 2, 40/65,536 for contradictory evidence; 4/4,
  1/1, 1, 80/65,536 for incomplete Grok work; and 3/3, 2/2, 2, 60/65,536
  for verified completion. `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (162 tests). Crate formatting and `git diff --check` passed; the
  existing unused `iws-system` workspace-dependency warning remains.
- No kernel specification, supplement, runtime policy, manifest, dependency, or
  lockfile changed. No live model/provider, MCP server, production database, or
  SI corpus was used. Next dependency-ready task IWS-043 is System-owned;
  IWS-020/021 remain blocked by their listed dependencies and decision gates.

- 2026-11-28 (IWS-170): Re-read the current To Do List and latest Log, IPP
  v0.3.0, Arsenal v0.0.3 (whose body identifies itself as v0.0.2), Kernel
  instructions, README, implementation report, and the Agentic, LLM and Flow
  Control supplements. No unchecked Agent-owned roadmap item was ready without
  bypassing a dependency or approval gate; IWS-043 remains System-owned.
- A focused recheck of IWS-017/IWS-018 audit event IDs found that tool and
  model-round builders concatenated variable-length identity fields with NUL
  separators, although validators permit embedded NULs. Distinct invocation/
  correlation tuples could therefore produce the same encoded hash input.
- Pre-change reproduction:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core agent_audit_event_ids_distinguish_identity_field_boundaries -- --nocapture`
  failed as expected: the tool-event ID builder returned the same SHA-256 ID
  for distinct identity tuples.
- Both event-ID builders now prefix every identity string with its 8-byte
  big-endian length before hashing. The audit event schema and payload are
  unchanged. The regression checks both tool and model-round IDs.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core agent_audit_event_ids_distinguish_identity_field_boundaries -- --nocapture`
  passed (1 test).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (163 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  passed. `git diff --check` passed. The existing unused workspace dependency
  warning for `iws-system` remains.
- No kernel specification, supplement, manifest, dependency, or lockfile
  changed. Tests used local deterministic values only; no provider, MCP server,
  production database, or SI corpus was used. Next: IWS-043 remains
  System-owned; IWS-020/021 remain blocked by their listed dependencies and
  decisions. Do not bypass roadmap prerequisites.

- 2026-11-28 (IWS-012): Re-read the current worklist and Log, IPP v0.3.0
  Sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, Arsenal v0.0.3 (whose
  body identifies itself as v0.0.2), and Kernel instructions. Selected this
  globally ready P0 because configured admission is the prerequisite for the
  Agent active-turn registry (IWS-024). Source review found
  `max_concurrent_tasks` was validated in deployment settings but unused by
  application construction.
- `SystemApplication` now shares a Tokio semaphore across clones and model
  profiles. Composition configures it from the validated deployment limit.
  `try_acquire_owned` rejects rather than queues; all direct chat paths acquire
  before history/turn registration. Existing automation and capability run
  entry points share the same limit. The permit spans operation persistence and
  releases through RAII on success, failure, cancellation, or dropped request.
  Health/readiness, history reads, and cancellation/approval controls do not
  acquire permits. Saturation is exposed as HTTP 429 `UI_CAPACITY_EXCEEDED`
  with a retry message.
- Regression tests use a configured capacity of one: a second slow request is
  rejected without creating history or turn state; health/read calls remain
  responsive; permits are reusable after success, an actual model timeout, and
  cancellation. Cloned applications share the tested limit.
- Verification:
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-system
  application::tests:: -- --nocapture` passed (9 System application tests)
  after temporary local shims for two unrelated pre-existing
  `capabilities.rs` compilation errors; the shims were reverted, and that file
  has no final diff. Without the shims, the normal System test command remains
  blocked by unresolved `DASHBOARD_TOOL_ID` and the unavailable
  `RecursiveImprovementTools::new()`.
  `cargo test --locked --offline --manifest-path
  'D:\20261016 Information Welfare System\Cargo.toml' -p iws-ui-connection`
  passed (7 tests). Changed Rust files pass
  `rustfmt --edition 2024 --check`; `git diff --check` passed. Existing
  unused-workspace-dependency and `cfg(openapi)` warnings remain.
- Changed files: System application/composition, UI connection error mapping,
  this worklist, and `System_structure.md`. No specification, supplement,
  dependency, or lockfile changed. Tests used scripted local backends and
  temporary databases only; no live provider, MCP server, or production data
  was used. IWS-013 remains GATED on the explicit conflict-versus-bounded-queue
  decision; next eligible P0 is IWS-022. Commit message: `v0.0.8`.

- 2026-11-28 (IWS-171): Re-read the current worklist and latest Log, IPP v0.3.0
  Sections 5.5, 5.8, 6.3, 8.2, 10, 11 and Appendix A, Arsenal v0.0.3 (whose
  body identifies itself as v0.0.2), Kernel instructions, and README. No
  unblocked Agent-owned implementation task remained without bypassing a gate:
  IWS-014 and IWS-024 depend on the IWS-013 decision. Selected a focused
  regression for the existing tool-result trust gate instead.
- `validate_tool_bindings` already rejects bound tools when the manifest does
  not declare `tool_results` untrusted. Added a test that asserts the typed
  binding error, failed terminal state, and zero model/tool invocations. No
  runtime behavior or kernel specification changed.
- A candidate probe with `timeout_ms = u64::MAX` completed on this Windows/Tokio
  runtime and did not reproduce a deadline panic; no timeout change was made.
- Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
  `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
- Verification:
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core tool_bindings_require_untrusted_tool_results_before_execution -- --nocapture`
  passed (1 test).
  `cargo test --locked --offline --manifest-path 'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core --quiet`
  passed (164 tests; no failures; zero-test target passed).
  `cargo fmt --manifest-path 'D:\20261016 Information Welfare System\IWS_Agent\IWS_IPP_Agent_core\Cargo.toml' -- --check`
  and `git diff --check` passed. The existing unused workspace dependency
  warning for `iws-system` remains.
- Tests use local scripted backends only; no live provider, MCP server,
  production database, or SI corpus was used. No kernel specification,
  supplement, dependency, manifest, or lockfile changed. Next Agent-owned work
  remains gated or dependency-blocked by IWS-013 and IWS-026; do not bypass
  those decisions.

### Workspace integration and recovery (2026-11-28 to 2026-11-29)

- **Automations (IWS-062, IWS-074 to IWS-078 evidence):** Fixed System scheduler
  wiring and HTTP 409 mapping for overlapping runs. Kept Automations independent
  of Arsenal; an offline integration test completes with no Arsenal registry.
  The folder picker uses the configured agent workspace. Daily triggers reserve
  one run per automation per local date once capacity is available; an unrelated
  slow run does not serialize other admitted runs. The panel shows latest status,
  refreshes run history, and lets the user retry a failed load.
  Offline browser smoke: two manual runs created two chats in one project;
  two enabled daily definitions each ran once in separate projects, and a
  disabled definition did not run. See the [screenshot](../IWS_UI/screenshots/iws-automations.png).
- **History recovery and migration (IWS-062, IWS-064, IWS-065 evidence):** Missing
  chats were in the standard workspace database; the browser was attached to a
  temporary test profile. Backed up the source with SQLite, restored the standard
  profile, and migrated 10 sessions, 105 messages, 41 outcomes, 6 diagnostics,
  and 1 project. No saved automations were present in the workspace source, and
  test-profile data was not imported. The standard profile now uses `sessions.db`
  for transcripts, `project-<id>.db` for project membership, and
  `automation-<id>.db` for settings, claim state, and runs. Project and automation
  files live under `IWS_Agent/IWS_IPP_Agent_chat_history/projects_and_automations_history`.
  The previous shared database remains for recovery and migration markers; audit
  and preferences remain separate. Restart preserved the counts. Live disposable
  records created two distinct databases, both passed `PRAGMA quick_check`, and
  API deletion removed only the test files. Migration fixtures cover existing
  run links and project membership, moves, and non-resurrection after deletion.
- **DeepSeek and Arsenal (IWS-062, IWS-066 evidence):** The standard profile
  loaded the existing DeepSeek catalog and completed one authorized, synthetic
  `deepseek-flash` request through IPP. The private `.env.json` checksum was
  unchanged; the synthetic session was removed. All nine registered capabilities
  reported available at that checkpoint without changing agent-access switches.
  Knowledge Graph overview and search worked through IWS, and its browser view
  opened. The provider now opens its approved corpus read-only without requiring
  the SI workbench to start. Registry availability was not an execution test of
  each capability or a provider-wide guarantee.
- **IWS_SI reader and construction tools (related to IWS-036, IWS-037, IWS-062):** Added
  clickable search hits, rendered documents, same-corpus local-map navigation,
  and previous/next in book-index order. Browser smoke opened the CFA Level I
  Volume 1 index, followed an inline link, then paged forward and back. Moved the
  construction package from Arsenal to
  [IWS_SI construction tools](../IWS_SI/SI_construct_construction_tools/readme.md)
  and its verification control to IWS_SI Utilities; no corpus moved or changed.
  The browser verifier passed 5 of 6 converted corpora and reported the missing
  `benxi_104425.html` source asset for `_china-economic-structure`. Strict CLI
  verification still fails on missing source assets; obtain the original asset
  before retrying instead of weakening the check.
- **Verification and next checks:** `cargo test --workspace --locked --quiet`
  and `cargo build -p iws-system --release --locked --quiet` passed at the final
  storage checkpoint. `cargo test -p iws-agent-automations -p iws-system-utility
  --locked --quiet` passed (22 tests). At the reader checkpoint, the frontend
  `test` (32 tests) and `run build -- --logLevel warn` passed with npm's prefix
  `IWS_UI/IWS_UI_system_front`; the standalone construction crate passed 5 tests
  with `cargo test --offline --quiet --manifest-path
  IWS_SI/SI_construct_construction_tools/_tools/Cargo.toml`. These are historical
  checks, not reruns for this documentation update. Keep IWS-062/064 open for
  wider evidence and multi-writer/failure recovery, IWS-074 to IWS-077 open for
  their remaining acceptance criteria, and IWS-078 gated for broader trigger
  work. This entry does not authorize another live provider call, data migration,
  unattended workload, or kernel change.

  ### Agent provider panic containment (2026-11-29)

  - Re-read the current To do List and latest Log, IPP v0.3.0, and the specified
    Arsenal v0.0.3 file (whose document body identifies itself as v0.0.2). Chose
    the ready Agent-owned IWS-172 task; no IPP specification or supplement change
    was needed.
  - The runtime already caught unwinding panics while polling only the
    `ToolProvider::invoke_in` future and mapped them to
    `AGENT_TOOL_PROVIDER_PANICKED`. Strengthened the deterministic regression to
    override `invoke_in`, yield before panicking, return a distinct error from
    direct `invoke`, and assert failed settlement, exactly one
    `OutcomeUnknown` after `Started`, bounded observer/audit evidence without
    the panic payload, and no follow-up model round. The standard Rust panic hook
    still reports its diagnostic to stderr; no remote side-effect cancellation
    is implied.
  - Changed files: `IWS_Agent/IWS_IPP_Agent_core/src/control_loop_tests.rs`,
    `IWS_Agent/IWS_IPP_Agent_core/src/executor_guardrail.rs` (formatting only),
    `Auto_Work/Auto_work_log.md`, and `Auto_Work/System_structure.md`.
  - The root `.gitignore` excludes `Auto_Work/`; only the two requested Markdown
    files are included in this commit. No files under `Auto_Work/Assets` were staged.
  - Verification:
    `cargo test --locked --offline --manifest-path
    'D:\20261016 Information Welfare System\Cargo.toml' -p iws-agent-core
    panicking_tool_provider_records_unknown_outcome_and_returns_typed_fault
    -- --nocapture` passed (1 test); the complete `iws-agent-core` suite passed
    (165 tests). Crate formatting and `git diff --check` passed. The existing
    unused `iws-system` workspace-dependency warning remains.
  - No kernel specification, supplement, manifest, dependency, lockfile,
    provider configuration, or live service changed. Commit message: `v0.0.12`.
