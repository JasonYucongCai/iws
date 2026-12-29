# si_operation — SI v4.0.0 operations (C++)

`si_operation` is the operation layer of the SI kernel component. It ports the functionality
of the legacy `SI_Utility_module` (read, search, edit, local maps, Markdown import/export,
facsimiles, verification) to C++ on top of [`../si_core`](../si_core/README.md).
`si::operation::register_all(registry)` adds every operation to the `iws_si` registry. The build runs through `..\si_core\build.ps1`. `-Test` runs the Python suite in
[`../si_tests`](../si_tests/README.md) (`test_operations.py` covers these operations).

## Layout

| Path | Content |
| --- | --- |
| `include/si/operation/document_store.hpp` | Load, insert, and update documents; every section write is recorded in `section_history` |
| `include/si/operation/markdown.hpp` | Render SI v4.0.0 Markdown from a document and parse it back into section columns |
| `include/si/operation/local_map.hpp` | Parse and extend Subsections 1.5 / 1.6, and build local-map graphs |
| `src/read_operations.cpp` | `info`, `list`, `get`, `section`, `search`, `classification`, `local-map`, `reader-page`, `graph`, `parse-si-id`, `new-si-id`, `parse-markdown`, `export-markdown`, `extract-facsimiles` |
| `src/write_operations.cpp` | `create-corpus`, `create-document`, `set-section`, `set-classification`, `append-run`, `set-facsimiles`, `add-local-map-entry`, `import-markdown` |
| `src/verify_operation.cpp` | `verify` |

The rules follow the protocol:

- Section 4 is append-only (`append-run`).
- Subsection 5.2 is a stored-zip BLOB (`set-facsimiles`, `extract-facsimiles`).
- Subsection 1.10.1 must stay `SL_V4.0.0`.
- Any Subsection 1.3 write is validated against the Standards.

`reader-page` returns one document as Markdown, plus its previous and next documents in book-index order and its resolvable 1.5/1.6 local-map links. The IWS_System SI workbench reader uses it.

## Scientific classification (Subsection 1.3)

All migrated documents carry the pending classification. To find and classify them:

```powershell
$si = "IWS_Kernel\SI_protocol\si_core\build\iws_si.exe"
& $si classification --corpus SI_construct/_CFA/L1_V1                    # pending / classified counts
& $si list --corpus SI_construct/_CFA/L1_V1 --limit 100 --offset 0
& $si get --corpus SI_construct/_CFA/L1_V1 --si-id <SI_ID> --sections 1.1,1.2,1.4,2
& $si set-classification --corpus SI_construct/_CFA/L1_V1 --si-id <SI_ID> `
    --isced-f-2013 0412 --nces-cip-2020 52.0801 --knowledge-level 6 `
    --cognitive-difficulty Apply --competency "..." --job-responsibility "..."
```

`set-section --section 1.3 --value TEXT` accepts the same six-line Markdown form. Invalid codes
are rejected, for example an ISCED-F code missing from `isced_f_2013.json`, a non-current CIP 2020
code, an EQF level outside 1–8, or a non-Bloom level. ESCO URIs outside the local subset produce a
warning.
