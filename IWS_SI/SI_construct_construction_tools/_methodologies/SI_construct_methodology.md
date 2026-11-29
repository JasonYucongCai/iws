# SI Construct Methodology

## 1. Scope

Convert the GraphRAG projects listed in `source_plan.json` into independent
SL_V3.0.9 SI SQLite corpora. The plan has six entries. The repeated
`china-economic-structure` source is intentional and produces two distinct
corpus and Assets folders.

## 2. Source snapshot

For each project, retain the original data required to inspect or reproduce
the conversion:

- `nodes/`, including the original Markdown notes.
- Nested `supplement_nodes/` directories, including company or other
  supplementary Markdown notes that correspond to graph-only nodes.
- `graph_data/knowledge_graph.json`, the serialized typed graph.
- `assets/`, `data/`, and `supplement/` when present.
- `project.json`, `categories.json`, `arxiv_meta.json`, and source README or
  analysis files when present.

Preserve the complete `supplement/` subtree, including nested
`supplement_nodes/` Markdown, manifests, evidence, data, and supporting files.
The source project's root `_scratch/`, generated graph views/vector indexes,
run logs, and root `pipeline/` directory are not copied. Any scripts or cache
files present inside a supplement are inert source assets and are never
executed. No source file is modified. The copied files are SHA-256 inventoried
in each corpus's `source_inventory` table.

## 3. Record selection and provenance

Create one SI record for each distinct node ID in the union of
`graph_data/knowledge_graph.json.nodes`, `nodes/*.md`, and nested
`supplement_nodes/*.md`. The graph export is the source of typed edge metadata.
A matching Markdown note is included verbatim in Section 2; graph-only records
retain their verbatim JSON node record in Section 2 and are explicitly
identified as metadata-only. Note-only records are retained as isolated SI
entries. Duplicate node IDs or malformed graph edges are reported as
conversion errors rather than silently discarded.

`SI_ID` values follow the SL v3.0.9 filename-derived format. Their 32-character
hash prefix is deterministic from the source project, node ID, and original
node bytes. The original source Markdown, graph export, and copied asset
inventory are kept separately from generated SI text.

## 4. SI section mapping

| SI entry | Conversion |
| --- | --- |
| `SI_Section_1_1` | Source `entryname`, otherwise the source heading or node ID. |
| `SI_Section_1_2` | Keywords derived from the declared project, category, and source tags; all counts are labeled as metadata tokens, not corpus frequency. |
| `SI_Section_1_3` | Source graph description, otherwise the first source-note paragraph; missing descriptions are stated, not invented. |
| `SI_Section_1_4` | Outgoing local maps. Source files are listed as references; GraphRAG edges are placed under Content Map. |
| `SI_Section_1_5` | Incoming local maps, generated from the same directed edge inventory. |
| `SI_Section_1_6` | Source Markdown path, graph export, and relevant project metadata. |
| `SI_Section_1_7` | Node ID, category, source version/date, and available graph statistics. |
| `SI_Section_1_8` | SI document section outline. |
| `SI_Section_1_9_1` | `SL_V3.0.9`. |
| `SI_Section_1_9_2` | Source snapshot and conversion history. |
| `SI_Section_2` | Original GraphRAG note and raw graph node record, fenced verbatim; metadata-only records contain only the raw graph node. |
| `SI_Section_3` | Conversion provenance, match status, count discrepancies, and verification limits. |
| `SI_Section_4` | Empty. No AI post-processing is run by the converter. |
| `SI_Section_5_1` | Relative paths to the copied source note, graph export, and related source files. |
| `SI_Section_5_2` | Empty unless a source-page facsimile archive is explicitly provided. Ordinary source PDFs and data files remain in the matching Assets folder. |

Graph-export edges and source-note `Links` declarations are merged by
`(source, target, relation)`: graph-export edge IDs and metadata are retained,
and note-only declarations are added. Duplicate declarations are not counted
twice. Both endpoint maps retain each resolved directed edge, including its
relation label and available edge ID/weight. Missing endpoints remain explicit
unresolved references and never create placeholder documents.

## 5. Verification limits

The converter verifies structural SI schema, SQLite integrity, full-text index
counts, copied-file hashes, and local-map parseability. It does not certify the
truth of source facts, OCR quality, citations, or the semantic correctness of
GraphRAG relations. Source project counters are preserved in the manifest and
compared with the actual graph export and note inventory; discrepancies are
reported rather than reconciled by guessing.

On `--resume`, completed corpora are revalidated and retained. Existing Assets
files are reused only when their source size and SHA-256 match. A shorter
interrupted file is extended only when every existing byte is verified as an
exact source prefix; the completed file is then rehashed. Any other mismatch or
untracked file is a hard error and is not overwritten or deleted.
