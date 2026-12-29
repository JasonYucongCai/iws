# si_core — SI v4.0.0 kernel component (C++)

`si_core` hosts the backend of the Scientific Infrastructure (SI): corpus storage, the
v4.0.0 schema, SI_ID handling, Subsection 1.3 classification validation against
[`../Standards`](../Standards/Standards.md), the SI file map, the legacy migration, the
operation registry, and the `iws_si` command-line / JSON-lines service. The operations
themselves (read, write, verify, Markdown, local maps) live in
[`../si_operation`](../si_operation/README.md).
The specification is [`../SI_V4.0.0_protocol.md`](../SI_V4.0.0_protocol.md).

Only C++20 and the Windows SDK are used: SQLite (with FTS5) is the system `winsqlite3`, and
hashing/randomness use `bcrypt`.

## Build and test

```powershell
cd IWS_Kernel\SI_protocol\si_core
.\build.ps1            # Release build -> build\iws_si.exe, si_core.lib, si_operation.lib
.\build.ps1 -Test      # build, then run the Python suite in ..\si_tests against build\iws_si.exe
.\build.ps1 -Clean     # remove build\
```

`build.ps1` locates MSVC through `vswhere` and compiles with
`/std:c++20 /W4 /WX /permissive-`. `-Test` sets `IWS_SI_EXECUTABLE` and `IWS_SI_STANDARDS`
(`..\Standards`) and runs [`../si_tests`](../si_tests/README.md) with Python (`IWS_SI_PYTHON`, else
`python`/`python3`/`py` on PATH, else a user Anaconda/Miniconda).

## Layout

| Path | Content |
| --- | --- |
| `include/si/core/sqlite.hpp`, `src/sqlite.cpp` | RAII SQLite database, statements, transactions |
| `json`, `text`, `crypto`, `zip` | JSON values, UTF-8/path helpers, SHA-256 and random IDs, stored-zip BLOBs |
| `protocol` | Section table (1.1 … 5.2), SI_ID parsing and generation |
| `standards`, `classification` | Standards loader; Subsection 1.3 parsing, formatting, validation |
| `schema` | v4 `corpus.sqlite` schema (documents, FTS5, history, runs, assets) |
| `file_map` | `IWS_SI\runtime\si_file_map.sqlite`: corpus key → corpus path and document count (refreshed after every write to a registered corpus) |
| `registry`, `service` | Operation registry, target resolution, JSON-lines service |
| `migrate` | SI v3.0.9 (`SL_V3.0.x`) → v4.0.0 corpus conversion |
| `app/main.cpp` | `iws_si` CLI |

Tests are not C++: they live in [`../si_tests`](../si_tests/README.md) as Python `unittest`
suites that drive `iws_si.exe`.

## Command line

```powershell
$si = "IWS_Kernel\SI_protocol\si_core\build\iws_si.exe"
& $si operations                                          # every operation with its arguments
& $si info --corpus SI_construct/_CFA/L1_V1               # corpus key from the file map
& $si get --database IWS_SI\SI_construct\_CFA\L1_V1\corpus.sqlite --si-id 1a2b3c4d --sections 1.1,1.3
& $si verify --corpus SI_construct/_multi-agent-network --full-integrity true
```

Arguments are `--name value` (dashes become underscores) or `--args-json '{...}'`. Every
call prints `{"ok": true, "operation", "result"}` or `{"ok": false, "error"}`.
An SI_ID argument accepts the full SI_ID, the `.md` file name, or a unique prefix of at least 8
characters.

Global options: `--map PATH` (or `IWS_SI_FILE_MAP`; default: the nearest `IWS_SI\runtime\si_file_map.sqlite`
above the current directory) and `--standards DIR` (or `IWS_SI_STANDARDS`; default: the nearest
`IWS_Kernel\SI_protocol\Standards` above the executable).

### Service

`iws_si serve [--allow-write]` reads one JSON request per line on stdin and writes one response per line:

```json
{"request_id": 1, "operation": "search", "corpus": "SI_construct/_CFA/L1_V1", "args": {"query": "duration"}}
```

Mutating operations are rejected unless the service was started with `--allow-write`.

## Migration from the legacy SI

```powershell
& $si migrate-tree --source-root "assets\20261228 IWS_SI\SI_construct" --target-root IWS_SI\SI_construct `
    --report IWS_SI\runtime\migration_report.json
& $si migrate --source OLD\corpus.sqlite --target NEW\corpus.sqlite --corpus-key SI_construct/_x
```

The source is attached read-only and the target is written as `corpus.sqlite.partial`, then renamed
after all checks pass. Existing targets are never overwritten. Per document:

- Section 1 columns are mapped by their legacy heading names (from `original_markdown`), then
  renumbered: 1.3–1.9 → 1.4–1.10. Subsection 1.3 becomes the pending classification
  (`ISCED-F 2013: 9999`, all other fields `Not assessed`).
- The local maps get 1.5.x / 1.6.x sub-headings, the Table of Contents is renumbered,
  1.10.1 becomes `SL_V4.0.0`, and a 1.10.2 row records the migration.
- Legacy importers truncated Section 2 at setext-style lines (`$$` followed by `=`). When the
  stored Section 2 is a strict fragment of the `original_markdown` snapshot, the snapshot body is
  restored. The legacy value is kept in `section_history`, and the 1.10.2 row says so.
- Sections 2–5, BLOBs, assets, preserved files, source inventory, processing runs, and section
  history are copied unchanged. The checks cover row counts, unchanged columns, byte-identical
  BLOBs, `integrity_check`, and the FTS5 integrity check.
