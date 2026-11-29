# SI Markdown Extraction Methodology

## Procedure

1. Accept an explicit UTF-8 `.md` SI file path.
2. Derive its immutable `SI_ID` from the filename and compute a SHA-256 digest of the original Markdown bytes.
3. Parse Markdown headings and paragraphs with the shared SI parser, not ad-hoc heading regular expressions.
4. Map Abstract subsections to their v3.0.9 SQL labels, keeping `SI_Section_1_9_1` and `SI_Section_1_9_2` separate.
5. Preserve Sections 2, 3, 4 and Section 5.1 text; return facsimile image destinations separately.
6. Recognize legacy `# 4. Source Facsimiles` as Section 5. Never reinterpret that heading as Post Processing.
7. Leave absent content empty. Do not invent AI summaries, verification results, or source facts.

## Non-Mutation

This utility emits a structured extraction report only. It never writes to the Markdown source, SQLite database, image files, or model service.