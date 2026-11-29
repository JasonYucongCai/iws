# IWS SI Construct Construction Tools

Rust-first conversion of the requested GraphRAG database projects into
independent SL_V3.0.9 SI SQLite corpora. The source projects are copied into
matching `IWS_SI\Assets` snapshots; the original GraphRAG directories are
read-only.

## Deliverable scope

This deliverable comprehensively converts the six requested GraphRAG database
exports—including the union of graph nodes, core and supplemental Markdown
notes, typed relationships, and the required original-file snapshots—into SI
corpora. It also packages a standalone Rust conversion tool, SI methodology,
IWS representation, and formal arsenal instructions. It does **not** port,
rewrite, or integrate the upstream GraphRAG Python pipeline applications; the
source projects remain read-only and their Python code is not executed.

## Required documents and source scope

- Read first: `IWS_Kernel\IPP_specification\IPP_v0.3.0_Specification.md`.
- Read first: `IWS_Kernel\Arsenal_framework\Arsenal_V0.0.3_framework.md`.
- The second file's path says 0.0.3, but its internal title and latest version
  log say `Arsenal_V0.0.2_framework.md` / 0.0.2. The file was not modified;
  its tools/methodologies/arsenal/representations separation is followed.
- The IPP v0.3.0 JSON architecture is normative. This conversion produces SI
  data; it does not register a new IWS Agent runtime capability.

## Six independent conversions

All six source entries were accessible under
`D:\Deepin\Programming\20260720 GraphRAG\database`. The
`china-economic-structure` entry was repeated in the request and is processed
twice as two independent snapshots, rather than silently deduplicated.

| Entry | Source folder | SI database folder | Original-files folder |
| --- | --- | --- | --- |
| 1 | `calabiyau3fold` | `IWS_SI\SI_construct\_calabiyau3fold` | `IWS_SI\Assets\_calabiyau3fold` |
| 2 | `china_job_application` | `IWS_SI\SI_construct\_china_job_application` | `IWS_SI\Assets\_china_job_application` |
| 3 | `china-economic-structure` | `IWS_SI\SI_construct\_china-economic-structure` | `IWS_SI\Assets\_china-economic-structure` |
| 4 | `china-economic-structure` (repeated request entry) | `IWS_SI\SI_construct\_china-economic-structure_2` | `IWS_SI\Assets\_china-economic-structure_2` |
| 5 | `isic-rev5` | `IWS_SI\SI_construct\_isic-rev5` | `IWS_SI\Assets\_isic-rev5` |
| 6 | `multi-agent-network` | `IWS_SI\SI_construct\_multi-agent-network` | `IWS_SI\Assets\_multi-agent-network` |

## Conversion method

The Rust tool reuses the existing `iws-si` document parser, SQLite schema, and
the IWS local-map parser. It creates one SI document for every distinct node ID
in the union of the GraphRAG JSON export, `nodes/*.md`, and nested
`supplement_nodes/*.md` notes. Graph-only nodes retain their original JSON
records and are marked metadata-only; source-note links and JSON graph edges
are merged without double-counting matching `(source, target, relation)`
triples.

The source snapshots include `nodes`, `graph_data\knowledge_graph.json`,
`assets`, `data`, and `supplement` when present, plus project/category metadata
and README/analysis files when present. Generated graph views, vector indexes,
the source project's root scratch/pipeline directories, and run logs are not
copied. Supplement files are preserved as inert source assets and never
executed. Every copied file is SHA-256 inventoried in the corresponding
database. The tool does not call a model, write to the source directories, or
fabricate summaries, verification results, ISBNs, page numbers, or missing
edges.

The current source metadata is inconsistent with its exports in some projects:

| Source | `project.json` nodes/edges | Graph JSON nodes/edges | Markdown notes (including supplements) | Graph-only nodes |
| --- | ---: | ---: | ---: | ---: |
| `calabiyau3fold` | 203 / 448 | 226 / 479 | 203 | 23 |
| `china_job_application` | 200 / 320 | 200 / 320 | 200 | 0 |
| `china-economic-structure` | 1,972 / 3,942 | 10,255 / 10,262 | 10,232 | 23 |
| `isic-rev5` | 831 / 1,660 | 831 / 830 | 831 | 0 |
| `multi-agent-network` | 141 / 334 | 141 / 334 | 141 | 0 |

The actual Graph JSON and note inventory are both retained and their
discrepancies are recorded in the conversion manifest. Source-note local maps
may add directed relationship declarations that are absent from the serialized
edge list; the final SI link count is reported after merging.

## Build results

The six corpus databases were built with Rust and use the existing
`iws-si` schema. The matching Assets folders contain the source snapshots
listed in `source_inventory`; the two economic-structure rows are independent
copies of the repeated input entry.

| Corpus folder | SI documents | Graph nodes / edges | Merged, resolved edges | Markdown notes | Asset files | Asset bytes | Database bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `_calabiyau3fold` | 226 | 226 / 479 | 479 | 203 | 369 | 102,947,988 | 4,583,424 |
| `_china_job_application` | 200 | 200 / 320 | 320 | 200 | 205 | 400,213 | 3,923,968 |
| `_china-economic-structure` | 10,255 | 10,255 / 10,262 | 12,233 | 10,232 | 11,651 | 29,584,466 | 190,177,280 |
| `_china-economic-structure_2` | 10,255 | 10,255 / 10,262 | 12,233 | 10,232 | 11,651 | 29,584,466 | 190,418,944 |
| `_isic-rev5` | 831 | 831 / 830 | 1,660 | 831 | 844 | 6,405,601 | 16,461,824 |
| `_multi-agent-network` | 141 | 141 / 334 | 334 | 141 | 194 | 166,372,879 | 3,170,304 |

All directed edges resolve to SI records; the converter created no placeholder
nodes. The economic-structure source has 23 graph-only records after including
the 8,260 nested `supplement_nodes/*.md` notes.

## Validation log

- Required IPP and Arsenal documents read before implementation.
- Source paths and all six target destinations were checked. The repeated
  economic-structure source was processed as two independent outputs.
- `cargo fmt --manifest-path .\IWS_SI\SI_construct_construction_tools\_tools\Cargo.toml -- --check`:
  passed.
- `cargo check --offline --manifest-path .\IWS_SI\SI_construct_construction_tools\_tools\Cargo.toml --all-targets`:
  passed.
- `cargo clippy --offline --manifest-path .\IWS_SI\SI_construct_construction_tools\_tools\Cargo.toml --all-targets -- -D warnings`:
  passed.
- `node --check .\IWS_SI\SI_construct_construction_tools\_representations\app.js`: passed.
- Initial Rust unit tests: 4 passed before the resume extension. The added
  prefix-append case was compile-checked but not separately executed; the
  interrupted graph JSON was already byte-identical to its source, so no
  append was needed in the completed run.
- `iws-si-construct build-all --resume`: completed all six planned entries.
  Existing corpus databases were retained, matching source files were
  revalidated, and the interrupted graph export was confirmed byte-identical
  to its source. The earlier 33,594,193-byte figure was the whole
  `graph_data` directory, not the `knowledge_graph.json` file.
- `iws-si-construct verify-all`: passed for all six corpora, checking SI
  protocol/schema, SQLite integrity, FTS/document counts, SI section round
  trips, reciprocal local maps, and every copied file's size and SHA-256.
- The first CLI build was deleted by System Watcher as
  `PDM:Trojan.Win32.Generic`. No bypass or retry was attempted before security
  review. The revised CLI was run only after security tooling cleared that
  exact artifact.
