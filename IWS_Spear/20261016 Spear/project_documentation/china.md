# China catalog

Coverage: primarily mainland China, with product-specific scope.
All entries: **reference-only / catalog-only**, research date 2026-10-14.
No payload, authorized feed, survey download or license has been tested.

Public visibility is not permission to scrape, redistribute, or store data
indefinitely. Native definitions and identifiers must be preserved.

For step-by-step authorized exports, workbook opening, CSV normalization,
survey-file usage and required metadata, see
[file-format recipes](file-format-recipes.md). Exact product formats remain
unknown until a permitted export is inspected; they are not assumed to be CSV.

## Historical and scheduled-release sources

| Family / ID | Official website | Entries to enumerate | Access, format and tools | Boundary |
|---|---|---|---|---|
| NBS annual / `cn.nbs.annual` | [National Data](https://data.stats.gov.cn/), [NBS](https://www.stats.gov.cn/) | National indicator/table/year/units/classification | Portal/export where offered; actual spreadsheet/text parser | No stable public production API established here |
| NBS monthly / `cn.nbs.monthly` | [National Data](https://data.stats.gov.cn/) | Separate CPI/PPI/output/retail and other indicators | Authorized portal/publication import; schema per indicator | Monthly publications are not continuous real-time feeds |
| NBS quarterly GDP / `cn.nbs.quarterly-gdp` | [NBS](https://www.stats.gov.cn/) | Measure/quarter/price basis/industry/geography | Actual table/export reader | Growth rates and levels; current and constant prices differ |
| NBS regional / `cn.nbs.regional` | [National Data](https://data.stats.gov.cn/) | Province/city/indicator/year/administrative code | Export + geographic dictionaries | Coverage and revisions vary |
| NBS censuses / `cn.nbs.census` | [NBS](https://www.stats.gov.cn/) | Named population/economic census/table/release | Publication/download; reviewed extraction if needed | Published tables do not imply public microdata |
| PBOC monetary / `cn.pboc.monetary` | [PBOC](https://www.pbc.gov.cn/) | Named money/financing/balance-sheet release | Product-specific publications/downloads | No centralized public API promised |
| PBOC operations / `cn.pboc.operations` | [PBOC](https://www.pbc.gov.cn/) | Policy operation/instrument/date/amount/rate | Release-based table/publication import | Not live FX quotes |
| Customs trade / `cn.customs.trade` | [Customs](http://www.customs.gov.cn/), [statistics](http://stats.customs.gov.cn/) | Period/HS version/partner/flow/commodity/units | Authorized query/export, dictionaries and file reader | Classification/valuation/access to verify |
| SSE historical / `cn.sse.historical` | [SSE products](https://english.sse.com.cn/markets/dataservice/products/) | Product/instrument/date/adjustment/corporate actions | Licensed files/API per agreement | Public tables differ from contracted datasets |
| SZSE historical / `cn.szse.historical` | [SZSE](https://www.szse.cn/) | Product/instrument/session/date/adjustment | Authorized product/file interface | No universal public quote API assumed |
| CSMAR / `cn.csmar` | [CSMAR](https://www.csmar.com/) | Licensed module/table/variables/date range | Entitled platform/export and actual parser | Module rights and redistribution restrictions |
| Wind / `cn.wind` | [Wind](https://www.wind.com.cn/) | Licensed product/fields/instrument universe | Contracted terminal/API/export | API/Python/Excel access requires actual entitlement |
| CFPS / `cn.cfps` | [CFPS](https://www.isss.pku.edu.cn/cfps/) | Wave/public or restricted release/person-household files | Approved download + codebook/statistical reader | Weights, longitudinal keys and agreement |
| CHARLS / `cn.charls` | [CHARLS](https://charls.pku.edu.cn/) | Wave/module/respondent-household keys | Authorized download + actual survey reader | Health/privacy and license review |
| CMA historical / `cn.cma.historical` | [CMA data](https://data.cma.cn/) | Product/station or grid/time/resolution/quality | Authorized product-specific service/files | Registration, commercial and recording rights vary |

## Source-to-tool rules

- NBS/PBOC: approved export/import with the actual parser. Do not treat
  undocumented internal website endpoints as supported production APIs.
- Customs: preserve HS version, valuation and quantity units.
- Market vendors: contracted client/parser, exchange calendars, instrument
  dictionaries, adjustments and corporate actions.
- CFPS/CHARLS: statistical readers, codebooks, weights and R/Stata/SAS survey
  tools; aggregates are not interchangeable with microdata.
- CMA: product-specific unit/quality/grid/time parser.
- SQLite/Parquet/PostgreSQL are possible storage tools, not implemented here.

## Updated and recorded data

See [updated sources](realtime.md) for market, weather, logistics, airline and
news routes. Historical access does not automatically authorize streaming.

See [recorded-data design](recorded-data.md) for local copies. Review contracts,
personal information, cross-border storage and retention before ingestion.

## Remaining work

Enumerate actual indicator dictionaries, product entitlements, selection
metadata, survey members and schemas using the [entry template](catalog-format.md).
No exhaustive China inventory exists yet.
