# Catalog format

This document describes the **catalog record**, not the physical format of all
upstream databases. For actual payload fields, download/open commands, and
examples of using the files, start with [Data files: access and use](data-files-access-and-use.md).
For the local binary database format, SQL columns and queries, see
[SQLite format and querying](local-database-format.md).

## 1. Identity hierarchy

| Level | Example | Responsibility |
|---|---|---|
| Provider | BEA, BLS, NBS, Statista | Institution and official references |
| Dataset family | BEA NIPA, BLS CPI-U | Product scope and metadata discovery |
| Specific dataset | Table, series, indicator, survey wave, benchmark version | Canonical identity and analytical meaning |
| Access route | JSON API, TSV bulk files, spreadsheet export, licensed stream | Actual parameters, format, parser, credentials and rights |

Stable local identifiers can look like:

```text
us.bea.nipa
us.bea.nipa.t10101
us.bea.nipa.t10101.api-json
us.bea.nipa.t10101.interactive-export
us.bls.cu.cuur0000sa0.api-v2
us.bls.cu.bulk
cn.nbs.monthly
global.owid.grapher.<actual-chart-slug>.csv
local.recorded.<upstream-route-id>
```

Preserve canonical upstream IDs separately, including uppercase series codes.
Angle-bracket identifiers are placeholders, not enumerated datasets.

## 2. Required fields

| Fields | What must be documented |
|---|---|
| Identity | Local ID, provider, family, dataset, route, canonical upstream ID, scope |
| Description | Display/native name, domain, actual country/geographic/population coverage |
| Data class | Historical, updated and/or recorded |
| References | Official dataset website, access documentation, release calendar |
| Selection | Endpoint/template, request method, required/optional parameters, metadata discovery |
| Payload | Format, transport, compression, encoding, wrapper/columns, missing values |
| File recipe | Exact file/endpoint, output filename, download/open command, required companion files, extraction path and example use |
| Database layout | Physical storage type, table/record layout, keys, field types and query/import instructions; upstream versus local layout |
| Access | Credentials, cost/tier, limits, entitlements |
| Time | Observation frequency, cadence, latency, coverage, timezone/period semantics |
| Interpretation | Units, multiplier, price/base year, seasonal adjustment, classifications |
| Rights | Dataset-specific license, recording, redistribution, retention and jurisdiction |
| Tools | Acquisition, parsing, analysis and storage tools; recommended versus implemented |
| Lifecycle | Revisions, natural keys, history eligibility, deletion and gap handling |
| Evidence | Verification status, checked date, official reference or tested sample |
| Implementation | Catalog-only, sample-tested connector, operational, blocked; known limitations |

Unknown fields must be explicitly **not verified**, **not established**, or
**requires contract review**. A blank field does not mean unrestricted access.
Do not copy provider-wide assumptions to every dataset or route.

## 3. Copyable Markdown entry

```markdown
### <Stable ID> - <dataset and route name>

- Scope: family | table | series | survey wave | release | feed product.
- Provider / canonical identity:
- Edition / coverage / domain:
- Data class:
- Official dataset website:
- Official access documentation:
- Access method / endpoint:
- Parameters / metadata discovery:
- Format / transport / compression / encoding:
- Response shape / missing values:
- File download / authorized export steps / local filename:
- How to open and extract records:
- Required companion files / join keys:
- Minimal working use / expected output:
- Physical database format / local table mapping:
- Credentials / cost / limits:
- Frequency / cadence / latency / release calendar:
- Time coverage / timezone or period semantics:
- Units / scale / adjustment / classifications:
- License / recording rights / redistribution:
- Acquisition tools:
- Parsing tools:
- Analysis tools:
- Storage mapping:
- Revisions / retention / history rule:
- Verification status / checked date / evidence:
- Implementation status:
- Limitations / next verification step:
```

Compact catalog rows document families and route categories. Expand each
selected table/series/product into this full record before implementing it.
They are not executable connector configurations.

## 4. Actual format -> tool correspondence

| Actual route/format | Acquisition | Parsing | Analysis / storage | Pitfalls |
|---|---|---|---|---|
| JSON HTTP API | HTTP client | JSON decoder plus provider wrapper/schema checks | SQL, pandas, R; SQLite/PostgreSQL/Parquet | HTTP 200 may contain an error; values may be strings |
| XML HTTP API | HTTP client | Safe XML parser with namespaces/schema | Same normalized destination as JSON | Not interchangeable with a JSON parser |
| BLS TSV program files | Authorized HTTP download | TSV reader plus program series/code dictionaries | SQL joins, pandas/R, Parquet | Not generic CSV; metadata and observations differ |
| CSV | Download or authorized export | Dialect/encoding-aware CSV reader | SQL, spreadsheets, pandas/R | Footnotes, headers, suppression markers |
| XLS/XLSX | Authorized download | Excel reader for actual extension | Excel/Power Query, pandas/R, normalized SQL | Multi-sheet layouts and merged headers |
| ZIP | Download and member inventory | Extract, then parse each actual member format | Raw archive plus normalized tables | Packaging is not a data schema |
| Survey microdata | Approved download plus codebooks | SAS/Stata/SPSS or documented text readers | R survey tools, Stata/SAS, protected storage | Weights, imputations, join keys and privacy |
| Licensed stream | Entitled provider client | Contracted message decoder | Stream/time-series tools | Sequences, gaps, entitlements and retention |
| Manual export | Authorized browser export/import | Actual file-format parser | Spreadsheet/SQL | Not automatically an API |
| HTML/PDF publication | Authorized download/manual capture | Reviewed extraction with table validation | Verified tabular/text output | Human-readable reports are not stable table APIs |

Tool names are recommendations. Do not install every tool or force all formats
through a single generic parser.

## 5. Verification gates

- **Reference-only:** official starting points identified; no payload tested.
- **Documentation-checked:** current official mechanics/schema inspected directly.
- **Sample-tested:** permitted request/import succeeded; payload, units and
  missing-value behavior checked.
- **Operational:** connector, monitoring, rights, revisions and recovery tested.

Most source entries remain reference-only/catalog-only. BLS CPI JSON, QCEW
California quarterly CSV and OWID life-expectancy CSV have returned payloads;
their details and remaining validation limits are in the
[file guide](data-files-access-and-use.md). No operational connector exists.

Before promotion, enumerate actual identities and allowed selections, inspect
samples, verify formats and units, review rights, and test provider errors,
throttling, missing data, revised releases and schema changes. Retain evidence
without exposing credentials.

Completeness is measured by enumerated datasets and tested routes, not the
number of provider names.
