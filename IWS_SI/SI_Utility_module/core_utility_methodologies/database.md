# SI Database Utility Methodology

## Scope

This utility inspects and verifies one explicitly supplied `corpus.sqlite`. It is read-only and does not consult the file map or modify database content.

## Verification

1. Require metadata `schema_version = 1` and `protocol = SL_V3.0.9`.
2. Run SQLite `quick_check` and `foreign_key_check`.
3. Confirm the document table contains the v3.0.9 section entries, including separate `SI_Section_1_9_1`, `SI_Section_1_9_2`, and BLOB `SI_Section_5_2`.
4. Compare document rows with FTS5 rows and verify indexed titles match `SI_Section_1_1`.
5. Report structural/database integrity only. Do not describe an integrity pass as verification of source semantics, OCR, equation transcription, or bibliographic facts.

## Path Contract

The caller supplies `--database PATH` on every invocation. Paths can be changed independently of the executable; consumers such as the system service obtain the current path from `file_map_sql.sqlite`.