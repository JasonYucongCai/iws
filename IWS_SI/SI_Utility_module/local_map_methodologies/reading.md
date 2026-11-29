reading.md

# 1. Abstract

## 1.1. Title

Local Map Acquisition and Interpretation  
Local Map Reading Arsenal - Methodology

## 1.2. Keywords

Primary keywords: `(local map, 1)`, `(direction, 1)`, `(provenance, 1)`, `(compatibility, 1)`.

Additional keywords: `(graph, 1)`, `(CFA, 1)`.

## 1.3. Abstract

Interpret declared local maps while preserving historical layout, relationship direction, and evidence. This methodology supplies knowledge and instructions, not executable functions or copied source data.

## 1.4. Outgoing Local Map

### 1.4.1. Source Map

None recorded.

### 1.4.2. Content Map

- [Companion image methodology](../source_image_methodologies/reading.md).

## 1.5. Incoming Local Map

### 1.5.1. Source Map

- [SL v3.0.8](../../Assets/SL_V3.0.8_protocol.md): Sections 2.2 and 5.2.
- [Arsenal framework](../../Arsenal/Arsenal_V0.0.2_framework.md): methodologies combine knowledge and data.

### 1.5.2. Content Map

- [Local Map Reading Arsenal](../local_map_arsenal.md).

## 1.6. References

- [Tool behavior and setup](../local_map_tools/README.md).
- [Verification record](../README.md).

## 1.7. Key Data and Mathematical Equations

- **D1. Observed corpus:** 6,182 Markdown documents and 34,433 declared local-map links on 2026-10-17.
- **D2. Legacy compatibility:** all observed corpus declarations lack separate Source/Content subheadings and are therefore unspecified.
- **D3. Evidence:** original destination, declaring file, map direction, category, and Markdown line.

## 1.8. Table of Contents

- [1. Abstract](#1-abstract)
- [2. Interpretation Procedure](#2-interpretation-procedure)
- [3. Acceptance Criteria](#3-acceptance-criteria)

## 1.9. Version Log

### 1.9.1. Scientific Infrastructure Version

SL_V3.0.8

### 1.9.2. Document Versions and Changes

| Version | Date | Changes |
| --- | --- | --- |
| 0.1.0 | 2026-10-17 | Initial map-reading methodology and measured corpus baseline. |

# 2. Interpretation Procedure

1. Identify the selected Markdown document using a unique selector. Treat its first title line as its content title, not its filename or second-line source hierarchy.
2. Acquire only declared links inside Outgoing Local Map and Incoming Local Map. Do not treat References, Table of Contents, examples, or image destinations as map edges.
3. Preserve Source Map and Content Map categories when explicitly present. Mark unsplit legacy entries unspecified; their likely source-structural origin is not enough to relabel them.
4. Translate outgoing entries to declaring-document-to-target edges and incoming entries to named-source-to-declaring-document edges. Retain both declarations as evidence when they describe the same edge.
5. Resolve targets relative to the declaring file. Keep fragments as evidence without claiming the fragment exists. Report external, missing, unsupported, and outside-root targets rather than silently following them.
6. For a requested neighborhood, follow the chosen declarations breadth first to the requested hop limit. Keep cycles as graph relationships while visiting each node once. A book index may make most of a book reachable in two hops; graph depth is not textbook section depth.
7. Ground the answer in returned paths and declaration evidence. Do not infer reciprocal completeness, conceptual causality, or a strict hierarchy. Request image evidence separately when the task depends on source-page content.

# 3. Acceptance Criteria

The same input yields deterministic ordering; map direction and category are retained; no non-map links become edges; invalid local destinations are visible; selectors are unambiguous; and no source document is changed. Counts are observations at the recorded date, not invariants imposed on future corpora.