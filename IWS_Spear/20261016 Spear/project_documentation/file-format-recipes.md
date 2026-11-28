# Other file formats: access, opening and analytical use

Use [concrete public recipes](data-files-access-and-use.md) for BLS CPI, QCEW,
OWID, BEA keyed instructions and BLS TSV. This guide covers remaining format
families and sources without pretending every provider exposes the same files.

## 1. Authorized export workflow: NBS, PBOC, Statista and portals

1. Open the official product page linked in the relevant catalog.
2. Sign in/register or obtain permission if required.
3. Select the concrete indicator/table/statistic, time range, geography,
   industry and measure. Record the original identifiers and selection.
4. Use the provider's offered **Download/Export** action. No universal button
   label, file extension or API is promised.
5. Save the original file in a new capture directory; retain the publication
   date, retrieval UTC, source URL, license, unit/base year and notes.
6. Inspect the actual extension and content. A saved HTML login page is not an
   Excel file merely because it is named `.xlsx`.
7. Open with the matching tool below; identify actual table headers and notes.
8. Normalize only the analytical table, with an explicit mapping. Keep the raw
   file and accompanying codebook/metadata where permitted.

Source-specific selections:

| Source | Select / preserve | Access and actual format boundary |
|---|---|---|
| NBS | Native indicator/code, period, region, units, cumulative versus single-period measure | [National Data](https://data.stats.gov.cn/); inspect offered export; no supported API established |
| PBOC | Named release, instrument/measure, units, publication versus observation date | [PBOC](https://www.pbc.gov.cn/); actual publication/download file |
| China Customs | HS version/code, reporter/partner/flow, quantity/value units, period | [Statistics portal](http://stats.customs.gov.cn/); permitted query/export |
| Statista | Statistic/report/product ID, original source, unit, scenario/edition, rights | [Statista](https://www.statista.com/); entitled export, not an assumed open API |
| BEA interactive | Table, lines, frequency, years, unit, notes | [Interactive tables](https://apps.bea.gov/itable/); actual export differs from API |
| BTS | Exact table, reporting month, fields, carrier/airport | [TranStats](https://www.transtats.bts.gov/); authorized downloadable table/archive |

If only PDF/HTML is available, label the route accordingly. Extract manually or
with reviewed tools and reconcile totals/cell counts against the publication.
Do not document it as an automated CSV route.

## 2. CSV and Excel workbook formats

### CSV

A CSV is delimited **text**, not a binary database. Document encoding,
delimiter, header rows, quoted fields and missing-value markers.

- Excel: **Data -> From Text/CSV**; choose encoding/delimiter and make identifier
  columns Text. Keep dates/periods and suppressed values from auto-conversion.
- PowerShell: `Import-Csv -LiteralPath '<actual-file>.csv' -Encoding UTF8`
  when UTF-8 is established. Do not use UTF-8 blindly for a legacy encoded file.
- Quote-aware parsers are necessary: commas inside quoted descriptions are
  not extra columns.

### XLSX versus XLS

`.xlsx` is an Office Open XML workbook, normally ZIP-packaged XML with sheets;
`.xls` is a legacy binary workbook. Neither is parsed by `Import-Csv`.

1. Open in Excel/LibreOffice; inspect every relevant sheet.
2. Identify title/notes rows separately from data headers.
3. Record which sheet/table/range contains the dataset.
4. Copy/transform the selected table, preserving units and notes, and export an
   approved UTF-8 CSV for simple tools. Keep the original workbook unchanged.
5. Record transformations: renamed columns, unpivoted periods, removed title
   rows, missing markers and scaling.

Normalized statistical CSV example (synthetic, not NBS data):

```csv
dataset_id,indicator_code,geography_code,period,value_raw,value_numeric,unit,adjustment
demo.statistics,DEMO01,DEMO_REGION,2024-Q1,100.0,100.0,index,not_applicable
```

This is a local schema, not a claim about an NBS/Statista workbook.
Do not compare indicators until units, base year, adjustment and methodologies
are compatible. Do not sum cumulative year-to-date measures as monthly totals.

## 3. ZIP archives

ZIP is a container, not the dataset format.

```powershell
# local paths must point to an authorized, inspected archive
Expand-Archive -LiteralPath '.\data\manual\<capture>\source.zip' -DestinationPath '.\data\manual\<capture>\extracted'
Get-ChildItem -LiteralPath '.\data\manual\<capture>\extracted' -Recurse -File
```

Replace `<capture>` before execution. Inventory members, data dictionaries,
release notes and checksums. Extract only trusted archives; review member paths
and size before unpacking. Parse each member with its actual layout, not the
outer archive's extension. Join related files through documented keys.

## 4. Surveys: ATUS, CE, CPS, SCF, CFPS, CHARLS, WVS and DHS

Access steps: use each catalog's official survey page, obtain the permitted
release, download its data files **and codebooks**, and record wave/version.
Never treat a published aggregate table as respondent microdata.

| Actual file | Open with | Required format documentation |
|---|---|---|
| `.dta` | Stata; R `haven::read_dta` if haven is already available | Variable labels, missing categories, identifiers and weights |
| `.sav` | SPSS; R `haven::read_sav` if available | Labels/user-missing values, coding conventions |
| `.sas7bdat` / SAS transport | SAS or compatible reader | File type, encoding, formats/catalogs and layout |
| Fixed-width text | Official layout/import program; explicit column widths | No delimiter assumed; widths, types and missing codes |
| CSV/tabular text | Matching CSV/TSV parser | Survey dictionary, code lists and exact release fields |

Example R usage for an authorized Stata-format release (requires R and haven;
not installed or executed by this project):

```r
survey_data <- haven::read_dta("D:\\authorized\\actual-release.dta")
names(survey_data)
str(survey_data)
```

Replace the filename with an actual permitted file, not an invented CFPS path.
Select real variables from that release's codebook. Preserve special missing
codes and variable labels.

For analysis, join household/person/activity/module files by documented keys
and check expected one-to-one/one-to-many cardinality. Use survey weights,
strata, clusters and replicate weights where prescribed. SCF multiple
imputations and complex survey designs require their official procedures;
an unweighted average is not a population estimate.

## 5. Other HTTP JSON formats are not BLS JSON

| Source / route | Access | Where observations typically live / how to use |
|---|---|---|
| FRED observations | [FRED API](https://fred.stlouisfed.org/docs/api/fred/); configured key, series/date selection | `observations[]` with date/value and real-time fields; retain `"."` missing markers and units |
| ALFRED/vintage route | FRED methods with documented real-time/vintage selection | Keep vintage dimensions; latest data alone cannot reconstruct past availability |
| Census ACS | [Census APIs](https://www.census.gov/data/developers/data-sets.html); choose year/product/variables/geography and configured key | JSON array of arrays; first row contains column names; estimates and margins of error are separate variables |
| SEC submissions | [EDGAR APIs](https://www.sec.gov/search-filings/edgar-application-programming-interfaces); company CIK and identified User-Agent | `filings.recent` contains parallel column arrays; validate lengths; older filing files may be separate |
| SEC company facts | Same official guide; CIK/taxonomy/fact/unit | Nested `facts -> taxonomy -> fact -> units -> unit[]`; preserve accession/period/form and restatements |
| NOAA CDO | [CDO API](https://www.ncei.noaa.gov/cdo-web/webservices/v2); configured token, dataset/station/type/dates | `results[]` plus pagination metadata; date/datatype/station/attributes/value; actual units per product |
| EIA | [EIA Open Data](https://www.eia.gov/opendata/); configured key, documented route/facets | Versioned `response.data` where supported; parse dimensions and units, not a BLS wrapper |
| NWS observations/alerts | [NWS API](https://www.weather.gov/documentation/services-web-api); identified client | GeoJSON feature/properties or collection; measurements include value/unit/quality, alerts have lifecycle |
| World Bank indicators | [API documentation](https://datahelpdesk.worldbank.org/knowledgebase/topics/125589-developer-information) | Typical JSON metadata + records arrays; handle pagination, nullable values and source metadata |
| OECD/IMF SDMX product | Catalog official guide for actual supported product | Structure-driven dimensions/attributes; use the data-structure definition, not positional guesses |

These extraction paths are reference instructions unless the concrete route
was tested in the [public guide](data-files-access-and-use.md).
Save the original response first, inspect keys, validate provider errors and
schema, then normalize. Complete pagination; first page is not the full data.

### Census request: key now required in the observed route

The example without a key redirected to missing-key HTML on 2026-10-14.
Register through the official Census site and configure `CENSUS_API_KEY`.

```powershell
if ([string]::IsNullOrWhiteSpace($env:CENSUS_API_KEY)) { throw 'Configure CENSUS_API_KEY first.' }
$key = [uri]::EscapeDataString($env:CENSUS_API_KEY)
$url = "https://api.census.gov/data/2023/acs/acs5?get=NAME,B01003_001E,B01003_001M&for=state:06&key=$key"
$table = Invoke-RestMethod -Uri $url
if ($table -is [string] -or $table.Count -lt 2 -or $table[0][0] -ne 'NAME') {
    throw 'Expected Census JSON table, not an error or login page.'
}
$header = $table[0]
for ($i = 1; $i -lt $table.Count; $i++) {
    if ($table[$i].Count -ne $header.Count) { throw 'Census row/header lengths differ.' }
    $row = [ordered]@{}
    for ($j = 0; $j -lt $header.Count; $j++) { $row[$header[$j]] = $table[$i][$j] }
    [pscustomobject]$row
}
```

Authenticated execution is not tested. `B01003_001E` is an estimate and
`B01003_001M` its margin of error; consult current variables metadata and
special-value definitions before numeric analysis.

## 6. Benchmarks, weather grids and licensed feeds

- **Benchmarks:** choose exact dataset/version/task/split/license, download its
  actual files and data card, identify target/features and train/test splits.
  ARFF, Parquet, images and audio need their corresponding readers. Do not
  assume all repositories return CSV. Fit preprocessing on training data only.
- **Climate grids:** choose the authorized station/grid product and inspect
  its real format. If it is NetCDF/GRIB, use a compatible scientific reader and
  preserve coordinates, units, missing flags and forecast/observation times.
  This does not assert that every CMA/NOAA product has that format.
- **Licensed market/news/flight/logistics feeds:** obtain the actual contract,
  endpoint/protocol, SDK/schema, account scope and recording rights.
  No public universal endpoint or downloadable file is established for these
  catalog placeholders. Use provided schema samples to test decoding,
  sequences, timestamps, updates/cancellations and gaps before collection.

Where no permitted sample or product contract exists, the exact format remains
**unknown**. It is better to document that boundary than publish fabricated
file names, field lists or access instructions.
