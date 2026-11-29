# SI Runtime System Methodology

## Components

- `iws-si-system-core` owns file-map schema, dynamic path resolution, safe registered-tool dispatch, and the JSON-lines service protocol.
- `iws-si-system` owns CLI setup, administration, direct calls, and persistent `serve` mode.
- `iws_si_core_basic.exe` reads one v3.0.9 corpus from a required database path.
- `iws_si_core_utility.exe` performs read-only metadata and integrity checks on one required database path.
- `iws_si_extraction.exe` extracts v3.0.9 logical entries from an explicit Markdown path without modifying it.
- `iws_si_ai_adjustment_write.exe` applies explicit section updates and append-only processing summaries to one supplied database path.

## File Map

1. Keep `file_map_sql.sqlite` outside individual corpus databases. Its `database_map` rows identify logical keys such as `SI_CFA/L1_V1`; its `tool_map` rows identify allowlisted executable paths and whether a database path is passed.
2. Store relative paths relative to the file map's directory when possible. This allows runtime and corpus trees to move together.
3. If one database moves independently, call `set-database` with the same logical key and its new path. No executable rebuild is required.
4. The service opens the map for every request. It does not cache database paths across requests, so map updates take effect on the next request in an existing `serve` process.
5. Unknown tool keys, missing databases, ambiguous keys, unsupported schemas, and invalid requests fail explicitly.

## Persistent Protocol

`iws-si-system serve` reads one JSON request per input line and writes exactly one JSON response per request, flushing each response. A caller can keep the process alive and reuse it across requests. The system launches only registered executables; it does not interpret tool arguments as shell commands.

Example request:

```json
{"request_id":"read-1","tool":"core_basic","database_key":"SI_CFA/L1_V1","args":["get","--id","1b47dc34461af00ad5b623793b7b3f3b"]}
```

## Trust and Mutation Boundaries

`file_map_sql.sqlite` selects paths but does not embed corpus data. Basic read, core utility, and extraction tools are read-only. Only the separately registered AI-adjustment writer accepts mutation requests; it requires an explicit corpus key/path, uses transactional writes, records prior values, and appends Section 4 run history. The system does not call an AI model.