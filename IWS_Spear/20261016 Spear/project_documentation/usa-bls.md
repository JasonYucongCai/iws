# USA catalog: Bureau of Labor Statistics

Provider: `us.bls`. Programs are separate products, and a program code is not a
complete series ID. Published API time series are not respondent-level survey
microdata.

Official references:

- [Public API](https://www.bls.gov/developers/)
- [API v2 signature](https://www.bls.gov/developers/api_signature_v2.htm)
- [API features](https://www.bls.gov/bls/api_features.htm)
- [Flat-file layout](https://www.bls.gov/help/hlpforma.htm)
- [Program directories](https://download.bls.gov/pub/time.series/)
- [Data tools](https://www.bls.gov/data/)

Most entries: **reference-only / catalog-only**, research date 2026-10-14.
Follow-up GET requests returned CPI series `CUUR0000SA0` for 2024 and QCEW
California 2024 Q1 CSV. BLS TSV access returned 403 in this environment.
See [actual fields, download commands and parsing examples](data-files-access-and-use.md).
No production connector exists; other layouts, availability and limits remain
subject to verification.

## 1. Separate program families

| Family / code | Entries to enumerate | Official site / bulk route | Formats and tools |
|---|---|---|---|
| `us.bls.cpi-u` / `cu` | CPI-U item/area/adjustment/base series | [CPI](https://www.bls.gov/cpi/), [cu](https://download.bls.gov/pub/time.series/cu/) | API JSON for supported series; TSV observations/catalog/dictionaries |
| `us.bls.cpi-w` / `cw` | CPI-W series, distinct population definition | [CPI](https://www.bls.gov/cpi/), [cw](https://download.bls.gov/pub/time.series/cw/) | JSON or TSV; separate namespace/dictionaries |
| `us.bls.chained-cpi` / `su` | Chained CPI-U and revision states | [CPI](https://www.bls.gov/cpi/), [su](https://download.bls.gov/pub/time.series/su/) | JSON/TSV where supported; preliminary/final revisions |
| `us.bls.ppi-commodity` / `wp` | Commodity price aggregates/details | [PPI](https://www.bls.gov/ppi/), [wp](https://download.bls.gov/pub/time.series/wp/) | JSON/TSV + commodity dictionaries |
| `us.bls.ppi-industry` / `pc` | Industry/product price series | [PPI](https://www.bls.gov/ppi/), [pc](https://download.bls.gov/pub/time.series/pc/) | JSON/TSV + industry/product dictionaries, not commodity codes |
| `us.bls.ces-national` / `ce` | Payroll employment, hours, earnings by industry | [CES](https://www.bls.gov/ces/), [ce](https://download.bls.gov/pub/time.series/ce/) | JSON/TSV; industry/data-type joins and revision handling |
| `us.bls.ces-state-metro` / `sm` | State/metropolitan payroll series | [SAE](https://www.bls.gov/sae/), [sm](https://download.bls.gov/pub/time.series/sm/) | JSON/TSV + area/industry dictionaries |
| `us.bls.cps-series` / `ln` | Unemployment, participation, employment aggregates | [CPS](https://www.bls.gov/cps/), [ln](https://download.bls.gov/pub/time.series/ln/) | Published JSON/TSV aggregates, not microdata |
| `us.bls.laus` / `la` | Local labor force/employment/unemployment | [LAUS](https://www.bls.gov/lau/), [la](https://download.bls.gov/pub/time.series/la/) | JSON/TSV + area/measure codes; SQL/GIS |
| `us.bls.jolts` / `jt` | Openings, hires, quits, layoffs, separations | [JOLTS](https://www.bls.gov/jlt/), [jt](https://download.bls.gov/pub/time.series/jt/) | JSON/TSV; distinguish rates and levels |
| `us.bls.qcew` / `en` | Establishments, employment, wages by area/industry/ownership | [QCEW](https://www.bls.gov/cew/), [en](https://download.bls.gov/pub/time.series/en/) | Supported time series plus distinct CSV/open-data products below |
| `us.bls.eci` / `ci` | Compensation/wage/benefit indexes | [ECI](https://www.bls.gov/eci/), [ci](https://download.bls.gov/pub/time.series/ci/) | JSON/TSV where supported; component/index dictionaries |
| `us.bls.productivity` / `pr` | Major-sector productivity and costs | [Productivity](https://www.bls.gov/productivity/), [pr](https://download.bls.gov/pub/time.series/pr/) | JSON/TSV where supported; other productivity programs have other layouts |
| `us.bls.atus-series` / `tu` | Published time-use aggregates | [ATUS](https://www.bls.gov/tus/), [tu](https://download.bls.gov/pub/time.series/tu/) | Aggregate routes distinct from ATUS microdata |
| `us.bls.import-export-prices` / `ei` | International price indexes | [International prices](https://www.bls.gov/mxp/), [ei](https://download.bls.gov/pub/time.series/ei/) | JSON/TSV where supported; product/classification codes |

These are starter families, not all BLS programs or all series. Verify whether
the selected series is supported by the chosen API version.

## 2. Public API routes

| Route | Endpoint | Request / response |
|---|---|---|
| API v1 | `https://api.bls.gov/publicAPI/v1/timeseries/data/` | Single-series URL or multi-series POST per v1 docs; JSON |
| API v2 | `https://api.bls.gov/publicAPI/v2/timeseries/data/` | Single-series request or JSON POST; registration-dependent features |

Illustrative registered-v2 body, not executed:

```json
{
  "seriesid": ["CUUR0000SA0"],
  "startyear": "2023",
  "endyear": "2024",
  "registrationkey": "<configured-key>"
}
```

- `CUUR0000SA0` is CPI-U, US city average, all items, not seasonally adjusted.
  Its 2024 data returned successfully. The previous example incorrectly used
  `CUURR0000SA0`; that extra `R` returned an empty series and a warning despite
  top-level `REQUEST_SUCCEEDED`. Check messages and observations, not status alone.
- Typical wrapper: `status`, `responseTime`, `message`, `Results.series`.
  Inspect a real payload before fixing a schema.
- Preserve year, period, period name, original string value and footnotes.
- `M13`, when supplied, means annual average, not a thirteenth month.
  Other frequencies need their own period mappings.
- Optional catalog/calculation/annual-average features depend on supported
  version and registration.
- Basic and registered quotas differ; exact current series/year/day ceilings
  are **not verified here**. Consult official features before batching.
- HTTP 200 is insufficient: check provider status/messages and partial results.
- Latest retrieval is not proof of the vintage available at a past date.

Tools: HTTP client -> BLS-specific JSON/error/period parser -> SQL, R or
time-series analysis. API credentials must remain outside committed files.

## 3. TSV bulk routes require different parsing

Directory: `https://download.bls.gov/pub/time.series/<program>/`.

| File role | Common pattern | Parser / purpose |
|---|---|---|
| Observations | `<program>.data.*` | TSV; series/year/period/value/footnotes subject to program layout |
| Series catalog | `<program>.series` | TSV metadata; series ID -> program-specific dimensions/coverage |
| Code dictionaries | Program-specific area/item/industry/etc. files | TSV dictionary joins |
| Documentation/notes | Files and official documentation where offered | Interpret units, flags, methodology and discontinuities |

Tools: HTTP downloader -> explicit TSV reader + program dictionaries ->
SQL/pandas/R/Parquet. Preserve leading zeros. Do not assume identical filenames,
columns, partitions or classifications across programs.

Metadata rows are not observations. A generic comma-separated CSV reader is
not a valid replacement for a checked BLS TSV parser.

## 4. QCEW CSV/open-data routes

References: [Downloads](https://www.bls.gov/cew/downloadable-data-files.htm),
[open data](https://www.bls.gov/cew/about-data/open-data.htm).

Separate IDs:

- `us.bls.qcew.quarterly-csv`
- `us.bls.qcew.annual-csv`
- `us.bls.qcew.open-data-slice`

Select the actual year, quarter/annual product, area, industry, ownership and
aggregation level. Inspect each selected file's current layout and packaging.

Route pattern; California 2024 Q1 returned CSV successfully:

```text
https://data.bls.gov/cew/data/api/<year>/<quarter>/area/<area-code>.csv
```

Confirm route and valid quarter/annual values in the official guide.
This is not the publicAPI JSON endpoint.

Tools: HTTP/download -> QCEW CSV parser + dictionaries -> regional SQL/analysis.
Preserve suppression/disclosure flags; unavailable values are not zero.
The returned field layout is in the file guide. Limits and recording rights
have not been reviewed.

## 5. Survey microdata: separate datasets and tools

| Route ID | Official website | Selection / formats to inspect | Tool and analysis requirements |
|---|---|---|---|
| `us.bls.atus.microdata` | [ATUS files](https://www.bls.gov/tus/datafiles.htm) | Year; respondent/activity/roster/summary files, layouts/codebooks | Actual text/statistical-file readers; keys, weights, R/Stata/SAS |
| `us.bls.ce.microdata` | [Consumer Expenditure PUMD](https://www.bls.gov/cex/pumd.htm) | Interview versus Diary, year, file set; offered CSV/statistical formats by release | Consumer-unit/member/expenditure joins; weights and survey timing |
| `us.bls.nls.extract` | [NLS](https://www.bls.gov/nls/) | Cohort/wave/variables; authorized Investigator export | Export-layout parser; longitudinal keys; public/restricted boundaries |
| `us.census.cps.microdata` | [Census CPS datasets](https://www.census.gov/programs-surveys/cps/data/datasets.html) | Basic monthly versus ASEC/supplement, year/month/layout | Census-hosted download route; survey weights/privacy/codebooks |

BLS CPS aggregate series and Census CPS microdata are different routes.
Published aggregates cannot substitute for weighted respondent analysis.

## 6. Remaining work

Enumerate selected series IDs, titles, units, adjustments, coverage, dictionary
references, period encodings and release schedules. Sample each route.
For microdata, inventory members, codebooks, weights, joins and permitted uses.
No exhaustive BLS inventory or sample import has been completed.
