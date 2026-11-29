# SI AI Adjustment Write Methodology

## Explicit Input

1. Require an explicit corpus database path, SI ID, target section, and content file. Never infer the write destination from a working directory or search result.
2. Resolve a full SI_ID or a unique prefix of at least eight characters within that database.
3. Keep SI_ID, the hash-derived filename index, database row identity, `SI_Section_1_9_1`, and the facsimile BLOB immutable through this writer.
4. Permit text updates only to the allowlisted v3.0.9 text entries. Record the previous value in `section_history` in the same SQLite transaction.
5. Treat Section 4 specially: append a real processing-run ID and summary to `processing_runs`, preserve prior summaries, and reject duplicate run IDs. Do not provide a replace operation for Section 4.
6. Make each write transactional. A failed operation must leave both the section and its history unchanged.
7. Do not call an AI model. The user or a separate authorized AI caller supplies the finished text file explicitly.

## Review Boundary

This utility can preserve change history; it cannot certify that an AI-generated adjustment is true, source-supported, or correctly reviewed. Such claims belong in the supplied content and verification record, not in the tool's success response.