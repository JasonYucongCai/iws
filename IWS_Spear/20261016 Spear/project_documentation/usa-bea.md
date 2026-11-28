# USA catalog: Bureau of Economic Analysis

Provider: `us.bea`. Data classes: historical and scheduled-release updated.
BEA does not provide continuous stock-market ticks.

Official references:

- [BEA data](https://www.bea.gov/data)
- [API registration](https://apps.bea.gov/api/signup/)
- [API user guide](https://apps.bea.gov/api/_pdf/bea_web_service_api_user_guide.pdf)
- [Interactive tables](https://apps.bea.gov/itable/)
- [Open-data information](https://www.bea.gov/open-data)

All entries: **reference-only / catalog-only**, research date 2026-10-14.
No current metadata or authenticated payload has been retrieved. Dataset names
below are discovery targets; availability and parameters must be verified.

**Practical instructions:** [BEA download, response fields and extraction](data-files-access-and-use.md#5-bea-nipa-keyed-json-access).
For interactive spreadsheet/CSV exports, see
[file-format recipes](file-format-recipes.md). These routes require different
parsers; do not use the BLS JSON extractor for BEA.

## 1. Separate API dataset families

| Family ID / API dataset | Entries to enumerate | Dimensions to discover | Format / route | Tool mapping |
|---|---|---|---|---|
| `us.bea.nipa` / `NIPA` | GDP components, income/outlays, saving, price tables; individual table/line | `TableName`, `Frequency`, `Year` | GET JSON/XML; separate table exports | HTTP + BEA wrapper parser -> SQL/time-series; retain units/notes |
| `us.bea.ni-underlying` / `NIUnderlyingDetail` | Detailed underlying NIPA tables | This family's table selector, frequency, year | GET JSON/XML; separate downloads where offered | Dedicated table parser; do not assume identical NIPA parameters |
| `us.bea.fixed-assets` / `FixedAssets` | Capital stocks, depreciation, investment by asset/industry | Table selector and year; confirm frequency support | GET JSON/XML; interactive/download products | HTTP or spreadsheet reader -> capital/investment analysis |
| `us.bea.regional` / `Regional` | State/county income, employment, GDP and other supported tables | `TableName`, `LineCode`, `GeoFIPS`, `Year` | GET JSON/XML; geographic exports | HTTP + geographic dictionaries -> regional SQL/GIS |
| `us.bea.gdp-industry` / `GDPbyIndustry` | Industry value added, gross output and related tables | `TableID`, `Industry`, `Frequency`, `Year`; verify required set | GET JSON/XML; separate exports | Industry dictionary + table parser -> industry panels |
| `us.bea.gdp-industry-underlying` / `UnderlyingGDPbyIndustry` | Detailed industry tables exposed by this family | Own table/industry/frequency/year metadata | GET JSON/XML if currently advertised | Dedicated parser; classification/vintage handling |
| `us.bea.input-output` / `InputOutput` | Supply/use and input-output tables by year | `TableID`, `Year`; inspect table dimensions | GET JSON/XML; matrix downloads where offered | HTTP/spreadsheet parser -> matrix/network analysis |
| `us.bea.ita` / `ITA` | International transactions by indicator and partner | `Indicator`, `AreaOrCountry`, `Frequency`, `Year`; validate combinations | GET JSON/XML; international tables | Dimension parser -> balance-of-payments analysis |
| `us.bea.iip` / `IIP` | International investment position components | Investment/component selectors, frequency, year from metadata | GET JSON/XML; exports | Dedicated parser; positions are not transaction flows |
| `us.bea.services-trade` / `IntlServTrade` | Services by partner, type, affiliation and direction | Service/direction/affiliation/partner/year; verify exact names | GET JSON/XML; exports | Service/partner dictionaries -> trade analysis |
| `us.bea.mne` / `MNE` | Direct investment and multinational activities | Direction/classification/country/industry/year and other metadata | GET JSON/XML; downloadable tables | Dedicated parser; preserve suppression and units |
| `us.bea.api-metadata` / `APIDatasetMetaData` | API metadata if currently listed | Discover its own parameters | Metadata API | Catalog discovery, not economic observations |

The hints above are not complete request schemas. Do not form arbitrary
Cartesian products of dimensions or reuse one family's parameters everywhere.

## 2. Common API mechanics

Endpoint: `https://apps.bea.gov/api/data/`.

- HTTP GET with configured `UserID` and `ResultFormat=JSON` or `XML`.
- Discover `GetDatasetList`, `GetParameterList`, `GetParameterValues`, and
  supported filtered-value methods according to the current guide.
- Request `GetData` with that dataset's validated parameters.
- Inspect `BEAAPI` and result/error wrappers; never assume every response
  contains the same observation structure.
- Preserve original `DataValue`, units, multipliers and notes where present.
  Strings, separators and suppression markers require explicit parsing.
- Obtain an API key; keep it out of committed files and shared request logs.
- Current published quotas and volume rules must be checked before batching.
  No limit or response behavior has been tested here.

Discovery templates, not executed:

```text
GET https://apps.bea.gov/api/data/
  ?UserID=<configured-key>&method=GetDatasetList&ResultFormat=JSON

GET https://apps.bea.gov/api/data/
  ?UserID=<configured-key>&method=GetParameterList
  &datasetname=NIPA&ResultFormat=JSON

GET https://apps.bea.gov/api/data/
  ?UserID=<configured-key>&method=GetParameterValues
  &datasetname=NIPA&ParameterName=TableName&ResultFormat=JSON
```

Line breaks are illustrative; clients must encode real requests.

## 3. Table-level example: `us.bea.nipa.t10101.api-json`

- Scope: specific table route.
- Canonical identity: `NIPA`, `T10101`, commonly titled "Percent Change From
  Preceding Period in Real Gross Domestic Product"; confirm via metadata.
- Coverage/domain: USA national economy.
- Classes: historical and scheduled-release updated.
- Website/documentation: official links above.
- Selection example: `TableName=T10101`, `Frequency=Q`, `Year=2024`.
- Access/format: BEA GET API, JSON; configured key required.
- Interpretation: GDP growth rates, not GDP levels; preserve each line's
  published meaning, units and notes.
- Tools: HTTP -> BEA-specific JSON parser -> SQL/time-series analysis.
- Revisions: preserve retrieval vintages; later releases can revise quarters.
- Rights: review terms and any third-party content before recording/sharing.
- Actual response, limits, latency, retention: not verified/not established.
- Verification/implementation: reference-only/catalog-only.

The same table's spreadsheet export needs its own route and parser.

## 4. Non-API routes

| Route | Website | Format/access | Tools and required evidence |
|---|---|---|---|
| `us.bea.<dataset>.interactive` | [Interactive tables](https://apps.bea.gov/itable/) | Browser-selected export; actual offered formats vary | Browser export + actual CSV/Excel parser; record filters, table and units |
| `us.bea.<dataset>.bulk` | [BEA data](https://www.bea.gov/data) and product download links | Product-specific text/spreadsheet files or archives where offered | HTTP download + member inventory + specific parser; exact URL, release and schema |
| `us.bea.<dataset>.publication` | Relevant official release page | HTML/PDF where offered | Reviewed extraction; not a substitute for a verified table API |

Do not advertise CSV/XLSX/PDF/ZIP as universally available for every table.
API, interactive and bulk routes can have different coverage and layouts.

## 5. Remaining work

Enumerate actual datasets, table/line identities, parameter dependencies,
frequencies, years, geographic/industry dictionaries, units and route samples.
No exhaustive BEA inventory has been collected.
