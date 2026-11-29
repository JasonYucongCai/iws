local_map_arsenal.md

# 1. Abstract

## 1.1. Title

Local Map Reading Arsenal  
Scientific Infrastructure Utilities - CFA Corpus - Local Maps

## 1.2. Keywords

Primary keywords: `(local maps, 1)`, `(Rust, 1)`, `(directed graph, 1)`, `(Arsenal, 1)`.

Additional keywords: `(provenance, 1)`, `(read-only, 1)`.

## 1.3. Abstract

Combine a Rust map reader with a documented interpretation methodology to acquire and interpret CFA document relationships without modifying the knowledge base. Support both legacy unsplit maps and SL v3.0.8 Source/Content maps.

## 1.4. Outgoing Local Map

### 1.4.1. Source Map

None recorded.

### 1.4.2. Content Map

- [Tool setup and commands](local_map_tools/README.md).
- [Map interpretation methodology](local_map_methodologies/reading.md).
- [Associated-image arsenal](source_image_arsenal.md).

## 1.5. Incoming Local Map

### 1.5.1. Source Map

- [SL v3.0.8](../Assets/SL_V3.0.8_protocol.md): document, map, and Rust requirements.
- [Arsenal framework](../Arsenal/Arsenal_V0.0.2_framework.md): tools, methodologies, and formal instructions.

### 1.5.2. Content Map

None recorded.

## 1.6. References

- [SL v3.0.8](../Assets/SL_V3.0.8_protocol.md), Sections 2.2, 5.1, and 5.2.
- [Arsenal framework](../Arsenal/Arsenal_V0.0.2_framework.md), Section 3.
- [Implementation and verification record](README.md).

## 1.7. Key Data and Mathematical Equations

- **D1. Input:** corpus root and an unambiguous document selector.
- **D2. Output:** JSON declarations or a graph; no corpus writes.
- **D3. Depth:** one, two, or three declaration-following hops.
- **D4. Direction:** outgoing in A names B as target; incoming in A names B as source.

## 1.8. Table of Contents

- [1. Abstract](#1-abstract)
- [2. Formal Instructions](#2-formal-instructions)
- [3. Verification and Boundaries](#3-verification-and-boundaries)

## 1.9. Version Log

### 1.9.1. Scientific Infrastructure Version

SL_V3.0.8

### 1.9.2. Document Versions and Changes

| Version | Date | Changes |
| --- | --- | --- |
| 0.1.0 | 2026-10-17 | Initial read-only Rust map arsenal and compatibility methodology. |

# 2. Formal Instructions

1. Acquire the task's starting document and corpus scope. Resolve ambiguity with a root-relative path rather than choosing a filename arbitrarily.
2. Build or use the executable following the tool setup guide. Invoke the read operation before drawing conclusions about the document's relationships.
3. Interpret each declaration using the methodology. Retain direction, Source/Content/unspecified kind, declaring document, source line, and original destination as evidence.
4. When neighborhood context is needed, request a graph with an explicit depth, direction, and kind filter. Keep legacy unspecified entries visible unless intentionally excluding them.
5. Report unresolved links and limitations with the result. A graph connection is not proof of a conceptual dependency or a parent/child relationship.
6. For page-level evidence, hand the selected document to the associated-image arsenal. Return grounded relationships and references within the Information Process Protocol's acquisition, interpretation, and application stages.

# 3. Verification and Boundaries

Use tests and the read-only corpus scan documented in the tool guide. Construction was explicitly requested; when the protocol's second-confirmation prompt was presented, the response instructed autonomous execution. No map migration, link repair, inferred backlink write, database construction, Lean integration, or financial-content certification is included.