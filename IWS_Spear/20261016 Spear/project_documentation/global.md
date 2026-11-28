# Shared global catalog

All entries: **reference-only / catalog-only**, research date 2026-10-14.
Coverage, schemas, paid access and recording rights have not been tested.

Exception: the OWID `life-expectancy` CSV returned successfully during a
follow-up check. Its actual columns, download/filter recipe and evidence are in
[the data-file guide](data-files-access-and-use.md#4-our-world-in-data-csv).
The country query did not restrict the returned file to USA/China; filter
the downloaded records explicitly. Other routes remain reference-only.

## Our World in Data

Provider: `global.owid`.
References: [OWID](https://ourworldindata.org/),
[downloads](https://ourworldindata.org/how-to-download-data),
[Grapher](https://ourworldindata.org/grapher).

| Route | Concrete identity | Format/access | Tools / caveats |
|---|---|---|---|
| `global.owid.grapher.<slug>.csv` | Actual chart slug, variables/entities/time selection | Chart download/documented CSV route | CSV parser; actual columns, entities and units to inspect |
| `global.owid.grapher.<slug>.metadata` | Same chart and retrieval/version | Metadata JSON where documented/available | Metadata parser; descriptions, source and transformations |
| `global.owid.repository.<dataset>` | Repository/path/pinned revision | Dataset-specific maintained files | Actual file reader, not universal OWID schema |
| `global.owid.upstream.<source>` | Original provider/dataset/version | Original source's independent route | Separate source record; transformed data is not the original series |

Reference templates, not executed:

```text
https://ourworldindata.org/grapher/<actual-chart-slug>.csv
https://ourworldindata.org/grapher/<actual-chart-slug>.metadata.json
```

Confirm current documentation and query behavior before use. Preserve units,
entity codes, dates, source lineage and transformations. Do not apply OWID's
general content license blindly to third-party underlying datasets.

## Statista

Provider: `global.statista`.
References: [Statista](https://www.statista.com/),
[accounts](https://www.statista.com/accounts/).

| Route | Concrete identity | Access/format to establish | Tools / restrictions |
|---|---|---|---|
| `global.statista.statistic.<id>` | Statistic/country/period/unit/original source | Authorized export; offered spreadsheet/image/document varies | Spreadsheet parser only if tabular export exists; citation/redistribution review |
| `global.statista.report.<id>` | Report/edition/tables/publication date | Authorized download; actual document format | Reviewed permitted extraction; no clean CSV promise |
| `global.statista.insights.<product>` | Product/geography/measure/scenario/version | Entitled platform export | Product-specific parser; projections differ from observations |
| `global.statista.delivery.<contract>` | Actual contracted feed and permitted uses | API/feed only if offered and contracted; no public endpoint established | Contract-specific client and protected storage |

No paywall bypass, scraping assumption, blanket automated access, or blanket
redistribution right. A PDF/image is not a spreadsheet dataset.

## Other global datasets

| Family / ID | Official route | Identity / formats | Tools / cautions |
|---|---|---|---|
| World Bank / `global.worldbank.wdi` | [Indicators API](https://datahelpdesk.worldbank.org/knowledgebase/topics/125589-developer-information) | Indicator/source/country/dates; API JSON/XML and downloads per route | Metadata-aware HTTP/CSV parser; units and pagination |
| IMF / `global.imf` | [IMF Data](https://data.imf.org/) | Named database/dimensions/release/portal version | Product-specific portal/download/API; SDMX only where supported |
| OECD / `global.oecd` | [Data Explorer](https://data-explorer.oecd.org/), [SDMX API](https://sdmx.oecd.org/public/rest/v1/) | Dataflow/version/structure/dimension keys | SDMX/CSV structure-aware reader; negotiate supported formats |
| UN Comtrade / `global.uncomtrade` | [Portal](https://comtradeplus.un.org/), [API](https://comtradeapi.un.org/) | Reporter/partner/period/flow/classification/tier | Authorized JSON/CSV reader and trade dictionaries; limits |
| WVS / `global.wvs` | [World Values Survey](https://www.worldvaluessurvey.org/) | Wave/country/version/variables/weights | Approved files/codebooks; actual statistical reader |
| DHS / `global.dhs` | [DHS data](https://dhsprogram.com/data/) | Country/survey/recode/release/approved project | Registered files/layouts; survey weights and privacy |
| Benchmarks / `global.benchmarks` | [Benchmark entries](usa-historical.md) | Dataset/version/task/splits/license | Actual format reader and reproducible ML evaluation |

Shared does not mean every source has a comparable USA and China dataset.
Select actual chart IDs, statistic IDs, dataflows, waves and benchmark versions,
then expand the [full record](catalog-format.md).
