# Spear project documentation

## Purpose

Document the correspondence between specific data products and their websites,
access methods, parameters, formats, acquisition tools, parsers, analysis
tools, and storage requirements.

Spear has USA and China editions, with shared global sources where coverage
and access rights permit.

## Documentation index

| Document | Contents |
|---|---|
| [Catalog format](catalog-format.md) | Hierarchy, required fields, entry template, format-to-tool mappings |
| [Data files: access and use](data-files-access-and-use.md) | Concrete URLs, file fields, PowerShell downloads/parsers and analytical use |
| [Other file formats and authorized exports](file-format-recipes.md) | Excel, ZIP, survey files, China/Statista exports, remaining API/file routes |
| [Local database format](local-database-format.md) | SQLite binary file, concrete SQL schema, import mapping and current/as-of queries |
| [USA: BEA](usa-bea.md) | Separate BEA families, metadata discovery, table example, API/export/download routes |
| [USA: BLS](usa-bls.md) | Separate programs, API JSON, TSV files, QCEW CSV, survey microdata |
| [USA: other historical sources](usa-historical.md) | Finance, surveys, climate, transportation, benchmark repositories |
| [China catalog](china.md) | Statistics, monetary/trade data, finance, surveys, climate |
| [Shared global catalog](global.md) | Our World in Data, Statista, World Bank, IMF, OECD and other sources |
| [Real-time and updated sources](realtime.md) | Stocks, weather, logistics, airlines, news, statistical releases |
| [Recorded-data design](recorded-data.md) | Proposed local database, revisions, retention and historical transition |
| [Implementation record](implementation-record.md) | Exactly what was created, verification and remaining work |

## Three data classes

| Class | Definition | Examples |
|---|---|---|
| Historical | Published past observations or a fixed dataset release | GDP tables, financial histories, survey waves, benchmark versions |
| Real-time / updated | A source publishes new observations or releases | Market feeds, weather observations, shipment events, monthly statistics |
| Recorded | A permitted local capture of an updated source | Locally retained weather alerts, licensed quotes, publication vintages |

Streaming, delayed, polled, and scheduled-release sources are not equivalent.
BEA/BLS releases are updated publications, not live stock feeds.

Recorded data retains its upstream identity when it becomes old enough for
historical queries. Age does not remove licensing or retention restrictions.

## Granularity and completeness

The required hierarchy is:

**Provider -> dataset family -> specific table/series/wave/product -> access route**

A provider entry alone is insufficient. The same table may be exposed through
JSON API, XML API, a spreadsheet export, and a bulk file, with different
parameters, schemas, coverage, and tools.

This is a **starter family-and-route catalog**, not an exhaustive enumeration
of every BEA table, BLS series, China indicator, or benchmark dataset.
The catalog format specifies how concrete entries must be added.

## Assumptions and evidence

- "oneworld data" is provisionally interpreted as **Our World in Data**.
- USA and China coverage is source-specific; shared sources do not
  automatically offer comparable datasets for both countries.
- Preserve original identifiers, native labels, units, methodologies,
  classifications and revision information.
- Research date: **2026-10-14**. Source details are reference-only unless
  explicitly marked otherwise.
- Direct official-page/API checks were blocked during earlier attempts.
  Follow-up requests returned BLS CPI JSON, QCEW CSV and OWID CSV. Census
  returned a missing-key page and BLS TSV returned 403. See the file guide
  for exact evidence. No authenticated or licensed feeds were tested.
- Recommended tools are mappings, not installed dependencies.
