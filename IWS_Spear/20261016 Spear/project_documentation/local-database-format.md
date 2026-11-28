# Local database format and how to query recorded files

## 1. Physical format and access tools

The proposed local store is **SQLite 3**, a binary relational database file,
conventionally named `data\spear.sqlite`. It is **not** CSV, JSON, Markdown or
an Excel workbook. The file starts with the SQLite format header; tables,
indexes and pages are managed by SQLite.

No production database or recorder is created by these documents.

To create/open a tutorial database:

1. Use SQLite 3.37+ (the schema uses `STRICT` tables) or a compatible tool.
2. In **DB Browser for SQLite**, choose **New Database** or **Open Database**.
3. Save/open your selected `.sqlite` file, then use **Execute SQL** for the DDL.
4. Use **Browse Data** or SQL `SELECT` queries to inspect rows.
5. If the `sqlite3` CLI is already installed, from the workspace root use
   `sqlite3.exe ".\data\spear.sqlite"` after creating the parent directory.
   CLI `.read "<actual-schema-file>"` reads a separately saved SQL file; these
   docs do not silently create one.
6. Do not import JSON by renaming it `.sqlite`. Parse source files into the
   documented columns, then insert with parameterized SQL.

SQLite can use journal/WAL companion files; use SQLite's backup facilities
rather than copying a live file without coordinating writes.

## 2. Minimal executable tutorial schema

This is a **three-table statistical tutorial subset** of the broader
[recording design](recorded-data.md), not a production catalog, event store,
rights gate or retention implementation.

```sql
-- recipe: sqlite-schema
PRAGMA foreign_keys = ON;

CREATE TABLE source_files (
    file_id INTEGER PRIMARY KEY,
    route_id TEXT NOT NULL,
    local_path TEXT NOT NULL UNIQUE,
    source_url TEXT NOT NULL,
    format TEXT NOT NULL CHECK (format IN ('json', 'csv', 'tsv', 'xlsx', 'other')),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    fetched_utc TEXT NOT NULL,
    published_utc TEXT
) STRICT;

CREATE TABLE measures (
    measure_id TEXT PRIMARY KEY,
    source_identity TEXT NOT NULL,
    title TEXT NOT NULL,
    unit TEXT NOT NULL,
    adjustment TEXT NOT NULL
) STRICT;

CREATE TABLE observation_versions (
    version_id INTEGER PRIMARY KEY,
    file_id INTEGER NOT NULL REFERENCES source_files(file_id),
    measure_id TEXT NOT NULL REFERENCES measures(measure_id),
    observation_key TEXT NOT NULL,
    geography_code TEXT NOT NULL,
    source_period TEXT NOT NULL,
    period_end TEXT NOT NULL,
    dimensions_json TEXT NOT NULL CHECK (json_valid(dimensions_json)),
    value_raw TEXT NOT NULL,
    value_numeric REAL,
    flags_json TEXT NOT NULL CHECK (json_valid(flags_json)),
    UNIQUE (file_id, measure_id, observation_key)
) STRICT;

CREATE INDEX observations_lookup
ON observation_versions(measure_id, observation_key, file_id);
```

`fetched_utc`/`published_utc`: canonical fixed-width ISO UTC instants, e.g.
`2026-10-14T19:00:00.000Z`; absent publication time remains SQL `NULL`.
`period_end`: ISO date, e.g. `2024-12-31`, **not a midnight event timestamp**.
Validate real dates and UTC formatting in the importer: SQLite TEXT alone
does not validate them.

`value_raw` preserves the provider's decimal text or missing marker.
`value_numeric` is a query convenience, nullable for missing/suppressed data.
SQLite REAL is binary floating point; retain original numeric text and use
decimal-aware calculations for exact money/precision-sensitive work.

`observation_key` must encode all identifying dimensions canonically, not only
date. `dimensions_json` keeps additional source codes. Do not rely on incidental
JSON key ordering for deduplication.

## 3. File-to-column mapping

| Source file | Measure / natural key | Local fields |
|---|---|---|
| BLS CPI JSON | `CUUR0000SA0` + year/period; source route identifies version of access | Geography `US_CITY_AVERAGE`, period `2024-M12`, end `2024-12-31`, raw `315.605`, unit in `measures`, original footnotes |
| QCEW CSV | Selected measure + area/ownership/industry/aggregation/size/year/quarter | Preserve `06000`; include all codes in key/dimensions; wages and employment are separate measures |
| OWID CSV | Chart/variable/entity code/year | Geography from `Code`, period from `Year`, raw measure; retain source metadata and units |
| BEA NIPA JSON | Dataset/table/line/frequency/period | Keep table/line key, `TimePeriod`, original value, unit/multiplier and notes |
| Authorized spreadsheet export | Actual indicator/dimensions/period | Record sheet/range/header transforms in provenance; never infer a universal provider schema |

Import raw files into `source_files` only when recording is approved. Compute
the actual SHA-256, preserve retrieval/publication time and avoid secret-bearing
URLs. Resolve/create measure metadata, parse records, then use a transaction
and parameterized inserts. GUI CSV import should go into a **staging table**;
validate types/codes/missing values before inserting normalized records.

These instructions do not implement a universal automatic JSON/CSV importer.

## 4. Synthetic example: two observed versions

The rows and hashes below are **synthetic tutorial data**, not archived CPI or
verified payload hashes. The route is explicitly `demo`; never pass it off as
actual source evidence. The first observation is later revised.

```sql
-- recipe: sqlite-demo
BEGIN;
INSERT INTO measures VALUES ('demo.index', 'DEMO01', 'Synthetic index', 'index', 'none');
INSERT INTO source_files VALUES
    (1, 'demo.manual', 'demo\capture-1.json', 'https://example.invalid/demo', 'json',
     'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
     '2026-10-01T00:00:00.000Z', NULL),
    (2, 'demo.manual', 'demo\capture-2.json', 'https://example.invalid/demo', 'json',
     'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',
     '2026-10-02T00:00:00.000Z', NULL);
INSERT INTO observation_versions VALUES
    (1, 1, 'demo.index', 'DEMO|2024-M12', 'DEMO', '2024-M12', '2024-12-31',
     '{}', '100.0', 100.0, '[]'),
    (2, 2, 'demo.index', 'DEMO|2024-M12', 'DEMO', '2024-M12', '2024-12-31',
     '{}', '101.0', 101.0, '[]');
COMMIT;
```

## 5. Queries: latest versus known-at-cutoff

Latest known observation by **measure, route and natural key**, not ingestion
time confused with the observation period:

```sql
-- recipe: sqlite-current
WITH ranked AS (
    SELECT o.*, f.route_id, f.fetched_utc,
           ROW_NUMBER() OVER (
               PARTITION BY o.measure_id, f.route_id, o.observation_key
               ORDER BY f.fetched_utc DESC, f.file_id DESC
           ) AS version_rank
    FROM observation_versions AS o
    JOIN source_files AS f ON f.file_id = o.file_id
)
SELECT measure_id, route_id, geography_code, source_period, value_raw, value_numeric
FROM ranked
WHERE version_rank = 1
ORDER BY measure_id, geography_code, period_end;
```

Expected tutorial result: **101.0**.

Known by a cutoff: filter ingestion time **before ranking**, so that later
revisions do not leak into the past.

```sql
-- recipe: sqlite-asof
WITH ranked AS (
    SELECT o.*, f.route_id,
           ROW_NUMBER() OVER (
               PARTITION BY o.measure_id, f.route_id, o.observation_key
               ORDER BY f.fetched_utc DESC, f.file_id DESC
           ) AS version_rank
    FROM observation_versions AS o
    JOIN source_files AS f ON f.file_id = o.file_id
    WHERE f.fetched_utc <= '2026-10-01T12:00:00.000Z'
)
SELECT measure_id, route_id, source_period, value_raw
FROM ranked
WHERE version_rank = 1;
```

Expected tutorial result: **100.0**. This answers "known to this collector",
not necessarily "published by the provider", unless reliable publication
vintages were supplied.

Avoid averaging all versions: that mixes old and revised observations.
Retention/history eligibility and rights require the additional recording
design, not merely these SELECT queries.

## 6. What has and has not been tested

Local validation can execute these SQL blocks using Node's built-in SQLite,
without installing a package or leaving a production database. Results are
recorded in the [implementation record](implementation-record.md).
The GUI instructions are not a claim that DB Browser or `sqlite3.exe` is
installed. No production ingestion, database or recorder has been deployed.
