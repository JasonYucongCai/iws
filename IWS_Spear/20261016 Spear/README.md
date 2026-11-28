# Spear

Spear maps data sources to the tools needed to acquire, parse, store, and
analyze them. It has USA and China catalogs and shared global sources.

Start with [project documentation](project_documentation/README.md).

**Current scope:** documentation plus three one-shot public sample connectors.
The connectors fetch BLS CPI 2024 JSON, California QCEW 2024 Q1 CSV, or OWID
life-expectancy CSV, validate the documented response shape, and save the
unchanged response with a SHA-256 provenance sidecar. There is no general
connector framework, analytical database, scheduler, or continuous recorder.

The catalog covers historical data, real-time/frequently updated data, and
the design for locally recorded data. Providers such as BEA and BLS are broken
down into dataset families and distinct access routes, rather than treated as
one dataset with one format.

## Data-to-source-to-tools map

This is a routing summary, not an exhaustive product inventory. The linked
catalogs document dataset IDs, fields, access parameters, formats, and rights.

| Data | Data sources | Acquisition and parsing tools | Analysis and storage tools |
|---|---|---|---|
| U.S. national and regional economy: GDP, GDP by industry, corporate profits, state GDP, and state personal income | [BEA home](https://www.bea.gov/), [BEA data](https://www.bea.gov/data), [GDP third estimate and related release](https://www.bea.gov/news/2026/gdp-third-estimate-industries-corporate-profits-state-gdp-and-state-personal-income-2nd); [BEA catalog](project_documentation/usa-bea.md) | HTTP client and BEA-specific JSON/XML parser for the API; browser export and a format-specific reader for interactive tables | SQL/time-series, industry-panel, and regional analysis; preserve units, line definitions, and release vintages |
| U.S. prices, employment, wages, labor force, and job openings | [BLS API](https://www.bls.gov/developers/), [BLS program files](https://download.bls.gov/pub/time.series/), [QCEW downloads](https://www.bls.gov/cew/downloadable-data-files.htm); [BLS catalog](project_documentation/usa-bls.md) | HTTP + BLS JSON parser; explicit TSV parser with program dictionaries; separate QCEW CSV parser | SQL/time-series and regional analysis; keep identifiers and disclosure flags as text |
| Other U.S. historical data: population, financial series and vintages, company filings, climate, energy, transport, and surveys | [Census](https://www.census.gov/data/developers/data-sets.html), [FRED/ALFRED](https://fred.stlouisfed.org/docs/api/fred/), [SEC](https://www.sec.gov/search-filings/edgar-application-programming-interfaces), [NOAA](https://www.ncei.noaa.gov/cdo-web/webservices/v2), [EIA](https://www.eia.gov/opendata/), [BTS](https://www.bts.gov/); [catalog](project_documentation/usa-historical.md) | Source-specific HTTP/API clients; JSON/CSV/file readers, dictionaries, and survey-format readers as required | SQL/time-series, GIS, filing, and weighted survey analysis; preserve vintage, units, and codebooks |
| China statistics, monetary/trade data, markets, surveys, and climate | [NBS](https://data.stats.gov.cn/), [PBOC](https://www.pbc.gov.cn/), [Customs statistics](http://stats.customs.gov.cn/); [China catalog](project_documentation/china.md) | Authorized portal exports or contracted APIs/files; inspect actual workbook/CSV/statistical-file format and use its matching parser | SQL/GIS, market, and survey analysis; use native classifications, dictionaries, weights, and approved access |
| Shared global indicators, trade, and surveys | [Our World in Data](https://ourworldindata.org/), [World Bank](https://datahelpdesk.worldbank.org/knowledgebase/topics/125589-developer-information), [IMF](https://data.imf.org/), [OECD](https://data-explorer.oecd.org/), [UN Comtrade](https://comtradeplus.un.org/); [global catalog](project_documentation/global.md) | HTTP/API clients with CSV, JSON, or SDMX parsers matched to each source; inspect metadata and pagination | SQL/time-series, trade, and survey analysis; preserve country codes, units, lineage, and versions |
| Commercial statistics, reports, and market insights | [Statista](https://www.statista.com/); [global catalog](project_documentation/global.md) | Authorized product export; use a CSV/XLSX reader only when that format is offered, or reviewed document extraction for permitted reports; no public API is assumed | Normalize with source, unit, period, and edition metadata; verify subscription, citation, and redistribution rights |
| Research and machine-learning benchmarks | [UCI](https://archive.ics.uci.edu/), [OpenML](https://www.openml.org/), [Hugging Face datasets](https://huggingface.co/datasets); [catalog](project_documentation/usa-historical.md) | Pin the dataset version/revision and use readers for the actual CSV, ARFF, Parquet, or media files | Reproducible ML/statistical analysis with documented features, targets, splits, and license |
| Frequently updated data: weather, markets, logistics, aviation, news, and statistical releases | [NWS API](https://www.weather.gov/documentation/services-web-api), authorized market and commercial providers, and [BEA](project_documentation/usa-bea.md)/[BLS](project_documentation/usa-bls.md) releases; [updated-source catalog](project_documentation/realtime.md) | Authorized polling, webhook, or stream client; source-specific JSON/GeoJSON/event parser; statistical releases use their own API or file parsers | Time-series, geospatial, or event analysis; track event/publication time, freshness, gaps, and recording rights |
| Permitted local captures and historical revisions | The approved upstream routes above; a local copy is not a new data source | Route-specific collector/importer, raw-file hash, provenance, and schema validation | SQLite is the proposed local relational store; Parquet is a proposed analytical format; PostgreSQL is a possible later multi-user store. See [recording design](project_documentation/recorded-data.md) and [database format](project_documentation/local-database-format.md) |

**Implementation status:** These tool mappings are documentation, not installed
integrations except for the three fixed public samples described above. Their
URLs and redirect hosts are pinned; callers cannot supply arbitrary URLs or
periods. Each fetch is a network request and writes a new capture under
`IWS_Spear/Spear/runtime/captures/<sample>/`. IWS exposes the connector through
the default-off `spear_catalog` capability; the workbench can still be run
directly. Agent fetch calls are non-idempotent and require the normal tool
authorization. No authenticated API, licensed feed, generic query, schedule,
forecast, or analytical database is included. BEA keyed API access remains
untested; Statista requires authorized access and export. See the
[implementation record](project_documentation/implementation-record.md).

Run the local parser and capture tests from the workspace root:

```powershell
cargo test --offline --manifest-path .\IWS_Spear\Spear\Cargo.toml
```

The tests use synthetic fixtures and do not fetch live data. Review source and
dataset terms before using or redistributing captured files.
