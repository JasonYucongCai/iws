# Data files: how to obtain, open and use them

## 1. What "database format" means here

There are three different formats, which must not be confused:

1. **Provider delivery:** JSON/XML response, CSV/TSV, workbook, survey files,
   archive or contracted messages. A website's internal database is usually
   not exposed; we document the deliverable, not invent its storage engine.
2. **Local raw file:** the original permitted response/export saved without
   changing its contents, plus selection, retrieval time and a content hash.
3. **Local analytical database:** SQLite rows with explicit types and keys, or
   other approved analytical storage. See [SQLite schema](local-database-format.md).

The examples below are manual PowerShell workflows, **not an installed Spear
connector**. Run from the workspace root on Windows. Do not use `-Verbose` or
share request URLs containing keys. Review recording/retention rights first.

## 2. Setup: a new capture directory

Each run uses a new directory so that later data revisions do not overwrite
the earlier raw capture.

```powershell
# recipe: setup
$ErrorActionPreference = 'Stop'
$capture = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ') + '-' + [guid]::NewGuid().ToString('N')
$work = Join-Path (Get-Location) "data\manual\$capture"
New-Item -ItemType Directory -Path $work | Out-Null
$culture = [System.Globalization.CultureInfo]::InvariantCulture
```

The following three public recipes share `$work` and `$culture`. `curl.exe`
is used to save original response bytes. It exits unsuccessfully on HTTP
errors; provider-level errors still need separate checks.

### BLS CPI JSON

**Dataset:** CPI-U, all items, US city average, not seasonally adjusted.
**Series:** `CUUR0000SA0`. **Requested period:** January-December 2024.
**Delivery:** JSON object; no ZIP or spreadsheet. Basic request has no key.
Registered/multi-series access has separate features and limits.

Observed response layout:

```text
status: string
message: array of strings
Results.series[]:
  seriesID: string
  data[]:
    year: string, e.g. "2024"
    period: string, e.g. "M12"
    periodName: string, e.g. "December"
    value: numeric text, e.g. "315.605"
    footnotes: array of objects, possibly empty objects
```

Access, save, open, normalize and inspect:

```powershell
# recipe: bls-cpi
$url = 'https://api.bls.gov/publicAPI/v2/timeseries/data/CUUR0000SA0?startyear=2024&endyear=2024'
$file = Join-Path $work 'bls-cpi-2024.json'
curl.exe --fail --silent --show-error --location --max-time 90 $url --output $file
if ($LASTEXITCODE -ne 0) { throw "BLS download failed: curl exit $LASTEXITCODE" }
$doc = Get-Content -LiteralPath $file -Raw -Encoding UTF8 | ConvertFrom-Json
if ($doc.status -ne 'REQUEST_SUCCEEDED' -or @($doc.message).Count -gt 0) {
    throw "BLS returned an error or warning: $($doc.message -join '; ')"
}
$series = @($doc.Results.series | Where-Object { $_.seriesID -eq 'CUUR0000SA0' })
if ($series.Count -ne 1 -or @($series[0].data).Count -eq 0) {
    throw 'BLS did not return the requested nonempty series.'
}
$rows = @(
    foreach ($record in $series[0].data) {
        if ($record.year -ne '2024') { throw 'BLS returned an unexpected year.' }
        if ($record.period -eq 'M13') {
            Write-Warning 'Annual average excluded from this monthly-only example.'
            continue
        }
        if ($record.period -notmatch '^M(0[1-9]|1[0-2])$') {
            throw "Unexpected monthly period: $($record.period)"
        }
        $number = [decimal]::Parse($record.value, $culture)
        [pscustomobject]@{
            series_id = $series[0].seriesID
            period = "$($record.year)-$($record.period)"
            year = [int]$record.year
            month = [int]$record.period.Substring(1)
            value_raw = $record.value
            value_numeric = $number
            unit = 'index, 1982-1984=100'
            footnotes_json = ConvertTo-Json -InputObject @($record.footnotes) -Compress -Depth 10
        }
    }
)
if ($rows.Count -ne 12 -or @($rows.period | Select-Object -Unique).Count -ne 12) {
    throw 'Expected twelve distinct monthly CPI observations for 2024.'
}
$rows = @($rows | Sort-Object year, month)
$rows | Export-Csv -LiteralPath (Join-Path $work 'bls-cpi-2024-normalized.csv') -NoTypeInformation -Encoding UTF8
$rows | Select-Object period, value_raw, unit
Get-FileHash -LiteralPath $file -Algorithm SHA256
```

Observed January value: **308.417**; December: **315.605**. These are CPI index
levels, not inflation percentages. Year-on-year inflation needs the same month
of the previous year: `100 * (index_t / index_t_minus_12 - 1)`. Do not call the
January-to-December change "annual inflation".

The old ID with an extra `R` returned `REQUEST_SUCCEEDED` with a "Series does
not exist" message and no data. This is why the example checks all three.

### BLS QCEW quarterly CSV

**Dataset:** California, 2024 Q1, all returned ownership/industry aggregates.
**Route:** `https://data.bls.gov/cew/data/api/2024/1/area/06000.csv`.
**Delivery:** UTF-compatible comma-delimited text with quoted headers/codes.
`06000` must stay a string; it is not the integer 6000.

Selected observed columns:

| Column | Logical type | Meaning / usage |
|---|---|---|
| `area_fips`, `own_code`, `industry_code`, `agglvl_code`, `size_code` | Text identifiers | Composite dimensions; retain leading zeros and dictionaries |
| `year`, `qtr` | Integer/text period | Quarterly product, not an event timestamp |
| `disclosure_code` | Text flag | Apply disclosure interpretation before numeric analysis |
| `qtrly_estabs` | Integer text | Establishments, not people |
| `month1_emplvl` ... `month3_emplvl` | Integer text | Three monthly employment observations; do not sum them as headcount |
| `total_qtrly_wages` | Integer text | Quarterly wages; not monthly wage or average weekly wage |
| `avg_wkly_wage` | Numeric text | Published weekly wage measure |
| `lq_*`, `oty_*` | Product-specific measures/flags | Location quotients and over-the-year measures; consult layout |

Download/open/use the California all-ownership total only:

```powershell
# recipe: qcew
$url = 'https://data.bls.gov/cew/data/api/2024/1/area/06000.csv'
$file = Join-Path $work 'qcew-ca-2024-q1.csv'
curl.exe --fail --silent --show-error --location --max-time 90 $url --output $file
if ($LASTEXITCODE -ne 0) { throw "QCEW download failed: curl exit $LASTEXITCODE" }
$records = @(Import-Csv -LiteralPath $file -Encoding UTF8)
if ($records.Count -eq 0) { throw 'QCEW returned no CSV records.' }
foreach ($column in @('area_fips', 'own_code', 'industry_code', 'agglvl_code', 'size_code',
                      'year', 'qtr', 'disclosure_code', 'month1_emplvl', 'month2_emplvl', 'month3_emplvl')) {
    if ($column -notin $records[0].PSObject.Properties.Name) { throw "Missing QCEW column: $column" }
}
$total = @($records | Where-Object {
    $_.area_fips -eq '06000' -and $_.own_code -eq '0' -and
    $_.industry_code -eq '10' -and $_.agglvl_code -eq '50' -and
    $_.size_code -eq '0' -and $_.year -eq '2024' -and $_.qtr -eq '1'
})
if ($total.Count -ne 1) { throw 'Expected exactly one California total row.' }
if ($total[0].disclosure_code.Trim() -ne '') { throw 'Total row requires disclosure review.' }
$meanEmployment = ([decimal]::Parse($total[0].month1_emplvl, $culture) +
    [decimal]::Parse($total[0].month2_emplvl, $culture) +
    [decimal]::Parse($total[0].month3_emplvl, $culture)) / 3
[pscustomobject]@{
    area = $total[0].area_fips
    period = '2024-Q1'
    average_monthly_employment = $meanEmployment
    calculation = 'arithmetic mean of three published monthly employment values'
}
Get-FileHash -LiteralPath $file -Algorithm SHA256
```

The returned total had employment **18,001,362**, **18,017,514** and
**18,052,861**. Mean: **18,023,912.333...**. This is a tutorial-derived mean,
not a new published BLS estimate. Never sum overlapping total, industry and
ownership rows: that double-counts observations.

## 4. Our World in Data CSV

**Dataset:** Grapher `life-expectancy`. **Delivery:** CSV, not JSON.
Observed header: `Entity,Code,Year,Life expectancy`.
`Year` is an annual period; `Life expectancy` is a numeric measure in years.
Metadata and original-source terms must accompany substantive use.

The request with `country=USA~CHN` still returned Afghanistan rows. Download the
CSV and explicitly select `Code`, rather than assume website query parameters
filter an export.

```powershell
# recipe: owid
$url = 'https://ourworldindata.org/grapher/life-expectancy.csv'
$file = Join-Path $work 'owid-life-expectancy.csv'
curl.exe --fail --silent --show-error --location --max-time 90 $url --output $file
if ($LASTEXITCODE -ne 0) { throw "OWID download failed: curl exit $LASTEXITCODE" }
$records = @(Import-Csv -LiteralPath $file -Encoding UTF8)
if ($records.Count -eq 0) { throw 'OWID returned no records.' }
foreach ($column in @('Entity', 'Code', 'Year', 'Life expectancy')) {
    if ($column -notin $records[0].PSObject.Properties.Name) { throw "Missing OWID column: $column" }
}
$selected = @($records | Where-Object { $_.Code -in @('USA', 'CHN') })
foreach ($code in @('USA', 'CHN')) {
    if (@($selected | Where-Object Code -eq $code).Count -eq 0) { throw "No records for $code" }
}
$selected | Export-Csv -LiteralPath (Join-Path $work 'owid-life-expectancy-usa-china.csv') -NoTypeInformation -Encoding UTF8
$latest = foreach ($code in @('USA', 'CHN')) {
    $row = $selected | Where-Object Code -eq $code | Sort-Object { [int]$_.Year } | Select-Object -Last 1
    [pscustomobject]@{
        country = $code
        year = [int]$row.Year
        life_expectancy_years = [decimal]::Parse($row.'Life expectancy', $culture)
    }
}
$latest
Get-FileHash -LiteralPath $file -Algorithm SHA256
```

Before comparing the latest values, verify both rows refer to the same year,
methodology, coverage and whether observations/estimates/projections differ.
Use the CSV in Excel via **Data -> From Text/CSV**, or the normalized SQLite
mapping in the database guide. A column containing spaces must be addressed
with its complete name, as the recipe demonstrates.

## 5. BEA NIPA keyed JSON access

No key is configured and this recipe has **not** been authenticated/tested.
Register at [BEA](https://apps.bea.gov/api/signup/) and configure
`BEA_API_KEY` locally, without committing or printing it.

After running setup:

```powershell
# recipe: bea-keyed
if ([string]::IsNullOrWhiteSpace($env:BEA_API_KEY)) { throw 'Configure BEA_API_KEY first.' }
$key = [uri]::EscapeDataString($env:BEA_API_KEY)
$endpoint = 'https://apps.bea.gov/api/data/'
$discovery = Invoke-RestMethod -Uri "$endpoint`?UserID=$key&method=GetParameterValues&datasetname=NIPA&ParameterName=TableName&ResultFormat=JSON"
if ($discovery.BEAAPI.Error -or $discovery.BEAAPI.Results.Error) { throw 'BEA table discovery returned an error.' }
if (-not $discovery.BEAAPI.Results.ParamValue) { throw 'BEA did not return table metadata; inspect current documentation.' }
$discovery.BEAAPI.Results.ParamValue | Select-Object -First 5
$response = Invoke-WebRequest -Uri "$endpoint`?UserID=$key&method=GetData&datasetname=NIPA&TableName=T10101&Frequency=Q&Year=2024&ResultFormat=JSON"
$doc = $response.Content | ConvertFrom-Json
if ($doc.BEAAPI.Error -or $doc.BEAAPI.Results.Error) { throw 'BEA GetData returned an error.' }
$rows = @($doc.BEAAPI.Results.Data)
if ($rows.Count -eq 0 -or $null -eq $rows[0]) { throw 'BEA returned no table rows.' }
$file = Join-Path $work 'bea-nipa-t10101-2024.json'
[System.IO.File]::WriteAllBytes($file, $response.RawContentStream.ToArray())
$rows | Select-Object TableName, LineNumber, LineDescription, TimePeriod, DataValue, CL_UNIT, UNIT_MULT
Get-FileHash -LiteralPath $file -Algorithm SHA256
```

Expected NIPA record fields to inspect: table, line number/description,
`TimePeriod`, original `DataValue`, unit/multiplier and notes. Preserve the
whole response: a simplified CSV loses wrapper metadata unless recorded
separately. Field availability and discovery schema need real verification.

Use a table/line/time key, not time alone: many rows share a quarter.
`T10101` is a growth-rate table; do not reinterpret its rows as dollar GDP.
For XML delivery, use an XML parser and its actual schema, not this JSON path.
Do not include secret-bearing exception/request text in shared reports.

## 6. BLS TSV files: opening a permitted download

Example download target:
`https://download.bls.gov/pub/time.series/cu/cu.data.1.AllItems`.
Companions include the `cu.series` catalog and required area/item/seasonal and
footnote dictionaries from the same official directory. Their current
availability/layouts must be checked. Access returned **403 here**; do not
bypass that restriction. Use an authorized alternative export where available.

Once permitted files are downloaded to `$work`:

```powershell
# recipe: bls-tsv-local
$file = Join-Path $work 'cu.data.1.AllItems'
$records = @(Import-Csv -LiteralPath $file -Delimiter "`t" -Encoding UTF8)
if ($records.Count -eq 0) { throw 'BLS TSV contains no records.' }
$names = @($records[0].PSObject.Properties.Name | ForEach-Object { $_.Trim() })
foreach ($column in @('series_id', 'year', 'period', 'value')) {
    if ($column -notin $names) { throw "Unexpected TSV layout; missing $column" }
}
$rows = foreach ($record in $records) {
    $clean = [ordered]@{}
    foreach ($property in $record.PSObject.Properties) {
        $clean[$property.Name.Trim()] = ([string]$property.Value).Trim()
    }
    [pscustomobject]$clean
}
$rows | Where-Object series_id -eq 'CUUR0000SA0' |
    Select-Object series_id, year, period, value, footnote_codes
```

Tabs separate fields; padding can exist around headers and values. Treat
identifiers and flags as text. Decode series dimensions by joining `series_id`
to `cu.series`, then its codes to the relevant dictionaries. Do not strip
meaningful spaces from descriptive free text indiscriminately.

For Excel: **Data -> From Text/CSV**, choose **Tab**, then set ID/period/code
columns to **Text** before loading. Do not double-click and let Excel discard
leading zeros.

## 7. Evidence and boundaries

On 2026-10-14:

| Request | Result |
|---|---|
| Correct CPI series GET, year 2024 | Twelve monthly observations returned |
| Old typo series GET | Success status but warning and empty data |
| QCEW California 2024 Q1 CSV | Actual header and aggregate records returned |
| OWID life-expectancy CSV | Actual CSV returned; country query did not restrict it |
| Census ACS request without a key | Redirected to missing-key HTML, not JSON data |
| BLS TSV and developer page | 403 |
| BEA guide | PDF available, but no authenticated data query |

Network availability is not license approval or an operational connector.
All three public download/parse/export recipes were executed successfully.
The OWID local filter retained 204 USA/China records, with latest year 2023
for both countries in that retrieved file. Downloaded validation files were
temporary and removed; no source database or recorder was deployed.
Credential-gated and unavailable-source recipes were not executed.
Local recipe/SQL validation is recorded in the
[implementation record](implementation-record.md).
