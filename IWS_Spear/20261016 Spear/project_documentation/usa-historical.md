# USA: other historical sources

All entries: **reference-only / catalog-only**, research date 2026-10-14.
Verify the specific product's formats, rights, schema and release before use.

For JSON extraction paths, Census key requirements, downloads, survey files,
archives and benchmark use, see [file recipes](file-format-recipes.md) and
[the concrete data-file guide](data-files-access-and-use.md).

## Statistical, financial, survey, climate and transport entries

| Family / ID | Official route | Concrete identity / format | Tool mapping and cautions |
|---|---|---|---|
| FRED / `us.fred.series` | [FRED API](https://fred.stlouisfed.org/docs/api/fred/) | Series/date/aggregation selections; keyed API, supported output per endpoint | HTTP + series metadata parser -> SQL/time-series; source licenses vary |
| ALFRED / `us.alfred.vintages` | [ALFRED](https://alfred.stlouisfed.org/), FRED API above | Series plus vintage/real-time dimensions | Vintage-aware parser; not all series have equivalent vintage coverage |
| Census ACS / `us.census.acs` | [Census APIs](https://www.census.gov/data/developers/data-sets.html) | Year, 1-/5-year product, detailed/subject/profile, variables/geography; JSON table arrays | Header/dictionary parser -> SQL/GIS; estimates and margins of error |
| Census decennial / `us.census.decennial` | [Census APIs](https://www.census.gov/data/developers/data-sets.html) | Census year/product/variables/geography | Product-specific endpoint; disclosure/methodology differences from ACS |
| Census business statistics / `us.census.economic` | [Census APIs](https://www.census.gov/data/developers/data-sets.html) | Named census/survey, year, industry/geography; API or separate files | Actual API/CSV reader; industry versions and suppression |
| CPS microdata / `us.census.cps` | [CPS datasets](https://www.census.gov/programs-surveys/cps/data/datasets.html) | Basic monthly/ASEC/supplement; release-specific files/codebooks | Survey-file readers, weights and privacy; not BLS aggregate JSON |
| SIPP / `us.census.sipp` | [SIPP datasets](https://www.census.gov/programs-surveys/sipp/data/datasets.html) | Panel/year/wave and public-use files | Statistical/layout reader; longitudinal person/household keys and weights |
| SCF / `us.fed.scf` | [Survey of Consumer Finances](https://www.federalreserve.gov/econres/scfindex.htm) | Year/full or summary release; actual formats by release | Survey readers; weights and multiple imputations |
| SEC submissions / `us.sec.submissions` | [EDGAR APIs](https://www.sec.gov/search-filings/edgar-application-programming-interfaces) | CIK/filing accession; JSON metadata, original filings separate | Identified HTTP client; filing parser; fair access, not stock prices |
| SEC company facts / `us.sec.companyfacts` | [EDGAR APIs](https://www.sec.gov/search-filings/edgar-application-programming-interfaces) | CIK/taxonomy/fact/unit/period/accession; JSON, bulk separate | Taxonomy/unit/period parser; restatements and duplicate facts |
| NOAA CDO / `us.noaa.cdo` | [CDO API](https://www.ncei.noaa.gov/cdo-web/webservices/v2) | Dataset/station/type/dates; token-based JSON | Station/unit/quality parser -> climate SQL/GIS; other NOAA products differ |
| BTS on-time performance / `us.bts.ontime` | [TranStats](https://www.transtats.bts.gov/) | Month/carrier/airport/columns; authorized table/file export | Actual CSV/archive reader -> airline delay analysis; not live flight status |
| BTS freight / `us.bts.freight` | [BTS](https://www.bts.gov/) | Named product/release/geography/mode; specific downloads | Product parser; aggregates are not shipment tracking |
| EIA / `us.eia.series` | [EIA Open Data](https://www.eia.gov/opendata/) | Versioned route/frequency/facets/dates/measures; keyed API | Facet/unit-aware parser; dataset-specific schema and downloads |

FRED/ALFRED and primary BEA/BLS routes are not interchangeable without
documenting source lineage, transformations, licensing and vintage differences.

## Benchmark repositories

Repositories are not single benchmark datasets or blanket licenses.

| Repository / ID | Official reference | Required concrete entry | Format/tool correspondence |
|---|---|---|---|
| UCI / `global.uci` | [UCI](https://archive.ics.uci.edu/) | Dataset ID/name, release, task, files, license, features/target | Actual CSV/text/archive/etc. reader + ML tools |
| OpenML / `global.openml` | [OpenML](https://www.openml.org/), [docs](https://docs.openml.org/) | Dataset ID/version, task ID and evaluation splits | Metadata API plus actual data format, often ARFF; compatible readers |
| Hugging Face / `global.huggingface.datasets` | [Hub](https://huggingface.co/datasets), [docs](https://huggingface.co/docs/datasets/) | Repository/revision/configuration/split/card/license | Actual Parquet/JSON/media reader; do not assume tabular CSV |

Pin versions and splits; record preprocessing to prevent drift and leakage.
These shared repositories support either edition only where relevant.

## Expansion

Expand each selected table, fact/filing, survey wave, station product, transport
release or benchmark version using the [catalog format](catalog-format.md).
No full product enumeration or sample import has been performed.
