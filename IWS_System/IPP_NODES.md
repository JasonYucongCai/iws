# IWS IPP node map

An `ipp.node.json` declares channel, schema, policy, and edge capability
contracts. It does not contain a provider binding, credential, on/off preference,
or a concrete external route. Construction matches the exact node and channel
IDs and creates the `RuntimeNode` with an Object, policy, audit store, and timeout.
The Executor handles integrity, policy, auditing, and dispatch. The Object calls
only its bound implementation. These local service nodes declare no internal
routes unless their composition explicitly supplies them. The v0.3.1 `$schema`
identifier points to the repository specification; the validator compiles its
embedded JSON Schema locally, with no network retrieval. A matched v0.3.0
URI/version pair is accepted for legacy declarations only.

| Node | Source declaration | Bound Object and entry point |
| --- | --- | --- |
| Agent profiles | [Agent declaration](../IWS_Agent/IWS_IPP_and_Agent_instructions/ipp.node.json) | [System construction](IWS_System_core/src/facilitation.rs) expands the template into the four family channels, then binds `AgentObject` and the channel policy. Existing deployment files remain valid. |
| LLM backend | [LLM declaration](../IWS_IPP/IWS_IPP_LLM_backend/ipp.node.json) | [Buffered node](../IWS_IPP/IWS_IPP_LLM_backend/src/ipp_node.rs) binds a named model and caller-supplied policy; checks request/result correlation. Existing Agent provider-native turns and continuations still use `ModelBackend` directly. |
| Basic tools | [Basic-tool declaration](../IWS_Agent/IWS_IPP_Agent_basic_tools/ipp.node.json) | [BasicToolNode](../IWS_Agent/IWS_IPP_Agent_basic_tools/src/ipp_node.rs) constructs a channel with its own schemas and Object/Executor pair for each tool descriptor. Agent confirmation, mode, budget, and permissions still apply. The adapter does not read a scope from tool arguments. |
| Automations | [Automation declaration](../IWS_Agent/IWS_IPP_Agent_Automations/ipp.node.json) | [Catalog Object](../IWS_Agent/IWS_IPP_Agent_Automations/src/ipp_node.rs) backs the existing list endpoint. Schedule, start, edit, and cancellation remain System and store operations; the catalog cannot perform them. |
| System | [System declaration](ipp.node.json) | [Status Object](IWS_System_core/src/ipp_node.rs) adds capability node status to runtime information. Changing exposure remains a System control action. |
| Spear | [Spear declaration](../IWS_Spear/ipp.node.json) | System binds the catalog and, when available, the existing Spear provider. The catalog works without a live provider. |
| SI | [Workbench declaration](../IWS_SI/ipp.node.json) | [SI bridge](IWS_System_core/src/si_workbench.rs) runs read-only operations (catalog, search, read, reader page, inspect, verify) through the C++ SI v4.0.0 kernel `iws_si` (`IWS_Kernel/SI_protocol/si_core` and `si_operation`) against `IWS_SI/runtime/si_file_map.sqlite`. The capability is unavailable until the kernel is built. Corpus construction and migration are kernel CLI operations and are not routed through the workbench. |
| Arsenal | [Coordinator](../IWS_Aresenal/IWS_Arsenal_IPP_coordination/src/lib.rs) and each integrated package's `_shared_system_and_IPP/ipp.node.json` | [System's capability adapter](IWS_System_core/src/capabilities.rs) binds the existing OCR, knowledge graph, medical image, multi-agent construct, news monitor, and recursive improvement providers. Each binding has a separate Object instance and Executor. |
| Skill | [Skill declaration](../IWS_Aresenal/skill_arsenal/_shared_system_and_IPP/ipp.node.json) | The operator can stage a local Markdown file or a commit-pinned public GitHub `SKILL.md`. Draft methodologies are never executed or activated. |

## Exposure and guardrails

- **Registered** means System recognizes a declaration. **Available** means
  construction found and bound its implementation. **Enabled** means a bound
  node also passes the operator's persisted exposure preference. Missing
  preferences default to off. Unbound entries cannot be enabled.
- System persists an accepted preference change before updating its in-memory
  gate. Both workbench and Agent calls pass through the same capability
  Executor. It reads the exposure flag immediately before Object admission.
  Disabling rejects subsequent calls; it does not cancel already admitted work
  or undo effects. Agent tool discovery is a hint, not authorization.
- A provider action must be registered for that capability and pass its request
  and result contracts. Workbench commands are not Agent tool IDs. Turning a
  switch on does not add a tool permission, perform a call, or install a route.
- Module-local entry points, such as a package's independent CLI, are separate
  from System exposure. Constructor-bound basic tool and Arsenal calls made
  by an Agent Object continue that Object's incidence and inherit its remaining
  deadline before entering the target Executor. Direct workbench requests start
  their own incidence. This map does not claim graph mutation, delegated budget
  and revocation enforcement, or migration of native provider dialogue.
- The Arsenal inventory scans real folders. Its [ready map](../IWS_Aresenal/IWS_Arsenal_IPP_coordination/ready.json)
  describes known bindings, not authority to load newly discovered code. SI
  Construct verification stays in the IWS_SI tab and out of the Arsenal list.

## Incidence evidence

Chat turn diagnostics include an optional trace allocated by the Executor and
shared across its internal routes. The `IPP_Incidence` dialog shows the
Constructor-installed graph separately from observed invocation events. A root
with no installed edges is not a failed route. Old chat records remain readable
without an incidence; missing evidence is not replaced with invented IDs.
System reserves new root numbers in the profile's SQLite audit database before
the Object runs and records the number in new audit events. This keeps numbers
distinct across restarts of that database; it is not distributed allocation.
Bounded snapshots and no automatic reconciliation of detached work remain
limitations. This is not the versioned, ancestry-filtered
`IPP_executor_graph` control interface.

## Package maintenance

New System integrations need a real provider, a local declaration, an explicit
ID and binding in the registry, and offline acceptance tests for enabled, denied,
malformed, and unavailable requests. A directory placeholder is not a node.
Several Arsenal projects have independent Git roots. Update their declarations
in those repositories along with any System reference; a parent-only commit
does not carry their files. No such packages are auto-discovered or activated
by creating a JSON file.