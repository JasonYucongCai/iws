# si_viewer — read-only PySide6 viewer for SI v4.0.0 corpora

A desktop viewer for clicking through and inspecting the corpora in
[`../SI_construct`](../SI_construct). Within IWS_SI, this folder is the only place for Python code.
The SI kernel itself is C++ ([`si_core`](../../IWS_Kernel/SI_protocol/si_core/README.md),
[`si_operation`](../../IWS_Kernel/SI_protocol/si_operation/README.md)).

The viewer opens every database with SQLite `mode=ro`, so it cannot change a corpus or the file
map. To create, classify, or edit documents, use `iws_si.exe`.

## Run

Requires Python 3.9+ with PySide6 (tested with PySide6 6.11 / Python 3.14).

```powershell
python IWS_SI\si_viewer\si_viewer.py                                   # opens the first corpus
python IWS_SI\si_viewer\si_viewer.py SI_construct/_CFA/L1_V1           # corpus key (or a folder / corpus.sqlite path)
python IWS_SI\si_viewer\si_viewer.py SI_construct/_CFA/L1_V1 <SI_ID>   # open one document
```

## What you can inspect

| Area | Content |
| --- | --- |
| Corpus tree | Every corpus in `runtime/si_file_map.sqlite`, plus any unregistered `corpus.sqlite` under `SI_construct/`. Corpora are grouped by folder and show their document counts. |
| Documents | The book index first, then its Subsection 1.5.1 Source Map order (indented by title depth), then the remaining documents by title. Type in the filter box to narrow by title or SI_ID. |
| Search | FTS5 search over `documents_fts` in the open corpus. Tick **all corpora** to search every corpus. Invalid FTS syntax falls back to a substring match. |
| Reader | Section list (1.1–1.10.2, 2, 3, 4, 5.1, 5.2) with empty sections greyed out. Choose one section or the whole document. A toggle shows the raw Markdown. |
| Links | Clicking `<SI_ID>.md` opens that document, in another corpus if needed. Asset and PDF links in 5.1 open externally, resolved against the corpus folder, its `assets_directory`, and then `IWS_SI/Assets`. Web links open in the browser. |
| Facsimiles (5.2) | The ZIP BLOB: `source_facsimiles.md`, rendered with its page images, plus each PNG at full size. |
| Record | All row fields (BLOB sizes only), `section_history` (for example, the pre-migration values of a restored Section 2), and `processing_runs`. |
| Corpus | `metadata` (protocol, migration, classification status) and counts: book indexes, facsimiles, pending 1.3, assets, inventory. |

| Shortcut | Action |
| --- | --- |
| Alt+Left / Alt+Right | Back / forward through followed links |
| Ctrl+Up / Ctrl+Down | Previous / next page in book order |
| Ctrl+Shift+C | Copy the current SI_ID |

## Files

| File | Content |
| --- | --- |
| `si_store.py` | Qt-free read-only data access: corpus discovery, document ordering, search, section Markdown, 5.2 ZIP decoding. The section table mirrors `section_specs()` in `si_core/src/protocol.cpp`. |
| `si_viewer.py` | PySide6 main window |
