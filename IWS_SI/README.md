# IWS_SI

Self-contained Rust and SQLite Scientific Infrastructure data system. `SI_core` contains the system router and its file-map library; `SI_Utility_module` contains independent reader, verifier, extractor, and controlled-writer executables. `runtime/file_map_sql.sqlite` maps logical corpus and tool keys to paths; corpus databases can move without rebuilding an executable. No Python, LLM service, or separately installed SQLite library is required at runtime.

## Layout

```text
IWS_SI/
  build.ps1
  SI_core/
    src/                         Existing iws-si compatibility CLI and shared reader/storage
    system-core/                 iws-si-system-core file-map library
    system/                      iws-si-system persistent router
    methodologies/
  SI_Utility_module/
    core_basic_tools/            iws_si_core_basic.exe
    core_utility_tools/          iws_si_core_utility.exe
    extraction_tools/            iws_si_extraction.exe
    ai_adjustment_write_tools/   iws_si_ai_adjustment_write.exe
    *_methodologies/
    local_map_tools/             Existing read-only map utility
    source_image_tools/          Existing read-only image utility
  SI_construct_construction_tools/
    _tools/                      Root-workspace library and iws-si-construct CLI
    conversion_manifest.json     Input to the existing-corpus verifier
  runtime/
    bin/                         Installed executables
    file_map_sql.sqlite          Logical database/tool registry
    start-system.ps1
    build/                       Cargo target directory
  SI_database_sqlite_corpus_version/
    SI_CFA/<book>/corpus.sqlite
    SI_CFT/<book>/corpus.sqlite
  SI_database_md_version/        Original Markdown input snapshot
  Markdown_Examples.ipynb
```

The current SQL corpus tree contains 38 book databases: 33 CFA books/supplements and five CFT books. The previous `runtime/corpus.sqlite` catalog is retained for compatibility; the path router uses the separate `runtime/file_map_sql.sqlite`. The file map contains references to databases and tools, not copies of corpus content.

## Build

Use a Rust toolchain supporting edition 2024 and the Windows native build tools. The SI core and utility workspaces retain their lockfiles; `iws-si-construct` uses the repository root lockfile. SQLite is bundled into the executables.

From the repository directory in PowerShell:

```powershell
& './IWS_SI/build.ps1'
```

The script tests and builds the SI packages, installs seven executables in `runtime/bin` (including `iws-si-construct`), then initializes or updates `runtime/file_map_sql.sqlite`. It does not run corpus construction or verification, or move or rewrite any corpus database. Mapped database paths are preserved when the map is rebuilt, so independent moves are managed explicitly with `set-database`.

For a build without installing executables or updating the file map, run
`cargo build --locked --offline -p iws-si-construct` from the repository root.
The [construction CLI](SI_construct_construction_tools/_tools/README.md) is
operator-run, not a registered file-map tool. The IWS browser's SI verification
action links the same Rust library in-process and uses the existing conversion
manifest and data. It requires neither an installed CLI nor a crate-local
`target` directory and does not expose `build-all`.

## Run

The new runtime reads the current SQL file map instead of compiling corpus paths into an executable:

```powershell
$system = './IWS_SI/runtime/bin/iws-si-system.exe'
$map = './IWS_SI/runtime/file_map_sql.sqlite'
& $system --map $map databases
& $system --map $map tools
& $system --map $map set-database --key SI_CFA/L1_V1 --path 'D:/SI/Relocated/CFA_L1_V1/corpus.sqlite'
& $system --map $map call --tool core_basic --database-key SI_CFA/L1_V1 -- get --id 1b47dc34461af00ad5b623793b7b3f3b
```

The map uses logical keys like `SI_CFA/L1_V1`, independent of the current database path. `set-database` updates one path; the existing executable reads the new value on the next request, without a rebuild. If runtime and corpora move together, relative map entries keep working. `--map` or `IWS_SI_FILE_MAP` selects another map.

For a long-lived process, run `& $system --map $map serve`. It reads one JSON request per line and flushes one JSON response per line. Example request:

```json
{"request_id":"read-1","tool":"core_basic","database_key":"SI_CFA/L1_V1","args":["get","--id","1b47dc34461af00ad5b623793b7b3f3b"]}
```

Only registered tool keys are dispatched, and arguments are passed directly to the executable without a shell. `runtime/start-system.ps1` starts the service. Deploy `runtime/bin`, `runtime/file_map_sql.sqlite`, and whichever corpus/tool directories its map references; update map paths after moving individual files.

## Standalone Tools

```powershell
$reader = './IWS_SI/runtime/bin/iws_si_core_basic.exe'
$utility = './IWS_SI/runtime/bin/iws_si_core_utility.exe'
$writer = './IWS_SI/runtime/bin/iws_si_ai_adjustment_write.exe'
& $reader get --id 1b47dc34461af00ad5b623793b7b3f3b --database 'D:/SI/Relocated/CFA_L1_V1/corpus.sqlite'
& $reader search '"time value"' --database 'D:/SI/Relocated/CFA_L1_V1/corpus.sqlite'
& $reader extract-facsimiles --id 1b47dc34461af00ad5b623793b7b3f3b --output ./exported-entry --database 'D:/SI/Relocated/CFA_L1_V1/corpus.sqlite'
& $utility verify --database 'D:/SI/Relocated/CFA_L1_V1/corpus.sqlite'
& $writer append-run --id '<SI_ID>' --run-id review-2026-10-29 --from ./summary.md --database 'D:/SI/Relocated/CFA_L1_V1/corpus.sqlite'
& './IWS_SI/runtime/bin/iws_si_extraction.exe' markdown './SI_database_md_version/SI_CFA/L1_V1/<document>.md'
```

All database tools require an explicit path. The file map is used only by the system router to supply the current path. The reader returns the v3.0.9 SQL entry labels and Section 5.2 BLOB size; `extract-facsimiles` restores the Markdown and associated images to a new directory. The utility checks database schema, SQLite integrity, and FTS consistency. The extraction tool reads a Markdown file without mutation. The writer never calls a model; it writes supplied content transactionally and appends Section 4 processing runs.

## Storage

The `documents` table has the current SL v3.0.9 section fields:

- `id_i`: generated SQLite integer primary key.
- `SI_ID`: original complete filename stem, including its hash prefix, uniquely indexed.
- `SI_Section_1_1` through `SI_Section_1_8`: the eight Abstract subsections.
- `SI_Section_1_9_1` and `SI_Section_1_9_2`: separate Scientific Infrastructure version and document-change history.
- `SI_Section_2`: original source extraction, or Book Structure for a book index.
- `SI_Section_3`: extraction and verification details.
- `SI_Section_4`: actual summarized AI-generated content, retaining all processing runs.
- `SI_Section_5_1`: source references and page locations.
- `SI_Section_5_2`: a ZIP BLOB containing `source_facsimiles.md` and the referenced PNGs at their original relative image paths.

ZIP uses the standard stored method, since PNGs are already compressed. Each facsimile BLOB is independently readable without external image files. Legacy `# 4. Source Facsimiles` content maps to Section 5, not Post Processing. Absent Post Processing content remains empty. Legacy unsplit version logs are preserved as document-change history; a Scientific Infrastructure version is inferred only when explicitly present in that history.

Additional tables preserve original Markdown, SHA-256 checksums, supplemental files, source inventories, screenshot metadata, text-edit history, and individual processing runs. Referenced screenshots live in facsimile BLOBs; unreferenced screenshots are also retained as BLOBs so covers and other unused pages are not lost. Screenshots can occur in more than one document's self-contained facsimile archive, so database size exceeds the unique PNG input size.

## Manage Data

The legacy `iws-si.exe` compatibility CLI remains available for operations outside the new read-only tool and adjustment-writer split:

```powershell
$si = './IWS_SI/runtime/bin/iws-si.exe'
& $si create-corpus --key SI_CFT/My_Book --title 'My Book'
& $si add --corpus SI_CFT/My_Book --file '<full-SI-filename>.md'
& $si set --id '<SI_ID>' --section SI_Section_1_3 --from './abstract.md'
& $si append-run --id '<SI_ID>' --run-id 'review-2026-10-28' --from './summary.md'
& $si history --id '<SI_ID>'
& $si export --id '<SI_ID>' --output './IWS_SI/runtime/exports/document'
& $si export --id '<SI_ID>' --output './IWS_SI/runtime/exports/original' --original
```

`add` requires the existing SI filename convention and reads any referenced page images beside the document. SI IDs are immutable and globally unique. Adding a document updates its book and the catalog in one attached-database transaction; asset conflicts roll back the addition. A corpus may have one book index.

`set` accepts only known text sections and records the previous value. It cannot replace Section 4: `append-run` appends the actual summary, keeps earlier summaries, and rejects duplicate run IDs. Facsimile BLOBs and original migration snapshots are not overwritten by text edits. Deleting source records and replacing facsimiles are intentionally not exposed.

`export` in the legacy `iws-si.exe` compatibility CLI requires a new destination directory. The new core-basic tool extracts one entry's facsimiles and the system service resolves moved corpus paths from the current file map. A single-document export does not export its linked SI neighbors or original PDFs.

## Migration and Compatibility

The existing `SI_core/iws-si` CLI and `runtime/corpus.sqlite` are retained for compatibility. New system operations should use `iws-si-system` and `file_map_sql.sqlite`. Rebuilding executables does not copy, move, or re-import databases. `file_map_sql.sqlite` stores paths and logical IDs only; corpus files remain independently movable.

Database integrity is distinct from semantic verification. A successful SQLite/FTS check does not certify OCR, mathematical equations, source editions, or AI summaries. Tools preserve unknown or empty sections and do not invent review results.