# SI v3.0.9 Entry Reading Methodology

## Purpose

Read one `corpus.sqlite` file by its explicit path. This tool does not discover a catalog, assume a fixed database location, or modify corpus content.

## Entry Contract

1. Open only the supplied `--database` path and require schema version `1` with protocol `SL_V3.0.9`.
2. Resolve a full `SI_ID` or a unique prefix of at least eight characters inside that database.
3. Return `id_i`, `SI_ID`, source path, and the section entries `SI_Section_1_1` through `SI_Section_1_9_2`, `SI_Section_2` through `SI_Section_4`, and `SI_Section_5_1`. Report `SI_Section_5_2` as a byte count; it is a BLOB, not text.
4. Search the database's FTS5 index and retain SI IDs with result titles and excerpts.
5. To display source pages, ask the tool to extract the ZIP BLOB to a new caller-selected directory. Preserve `source_facsimiles.md` and embedded relative PNG paths; do not silently flatten or rename page files.
6. Treat empty entries as empty. In particular, an empty Section 4 is not an implicit AI summary.

## Safety and Limits

- The database argument is mandatory and is not inferred from the executable location.
- Entry and section commands are read-only.
- Facsimile extraction writes only to the explicitly selected new output directory.
- The tool makes no claim that extracted text, OCR, equations, or source citations are semantically correct.