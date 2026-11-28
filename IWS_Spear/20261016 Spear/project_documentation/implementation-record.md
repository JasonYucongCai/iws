# Implementation record

Date: 2026-11-27.

## Created deliverables

- Root [README](../README.md).
- [Documentation index](README.md).
- [Catalog hierarchy, fields and entry format](catalog-format.md).
- Separate [BEA](usa-bea.md) and [BLS](usa-bls.md) catalogs.
- [Other USA historical sources and benchmarks](usa-historical.md).
- [China sources](china.md).
- [Shared global sources](global.md), including Our World in Data and Statista.
- [Real-time/updated sources](realtime.md).
- [Local recorded-data design](recorded-data.md).
- This implementation record.
- [Data-file access and usage cookbook](data-files-access-and-use.md).
- [Other format and authorized-export recipes](file-format-recipes.md).
- [Physical SQLite format, tutorial schema and queries](local-database-format.md).

The documents map data families and access routes to acquisition, parsing,
analysis and storage tools. They explicitly distinguish API JSON/XML, BLS TSV,
QCEW CSV, spreadsheet exports, survey microdata and contracted feeds.

## Actual status

| Surface | Status |
|---|---|
| Markdown catalog and project documentation | Created and locally validated |
| Exhaustive BEA table/line/parameter inventory | Not collected |
| Exhaustive BLS series/code dictionary inventory | Not collected |
| Exhaustive China indicator/product inventory | Not collected |
| Concrete global dataset/version inventory | Starter routes only |
| Executable machine-readable catalog | Not implemented; the connector accepts only three fixed sample IDs |
| Frontend/backend application | Connected to the IWS System capability and Spear workbench |
| API/export/feed connectors | Fixed one-shot BLS CPI 2024, California QCEW 2024 Q1, and OWID life-expectancy samples |
| Credentials/subscriptions | None configured |
| Local database/migrations | No analytical database; unchanged raw captures and JSON provenance sidecars are saved under `Spear/runtime/captures/` |
| Live polling/streaming/recording | One-shot fetch only; no scheduler or continuous process |
| History transition/retention | Design only |
| Connector tests | Synthetic parser, request-boundary, and capture tests; no live fetch in the test suite |

## Research evidence and limitations

- Earlier workspace listings returned no entries.
- Earlier web research provided provider information and BEA family references.
- Direct official-page/API retrieval was denied; some additional web research
  failed with gateway errors.
- Follow-up public GET checks returned BLS CPI 2024 JSON, California QCEW
  2024 Q1 CSV and OWID life-expectancy CSV. Actual layouts are documented.
- Corrected the CPI ID from `CUURR0000SA0` to `CUUR0000SA0`; the wrong ID
  returned a warning and empty data despite a success status.
- OWID's country query did not restrict the returned CSV; examples filter
  USA/China explicitly after download.
- Census without a key returned missing-key HTML; BLS TSV returned 403.
- No authenticated API response or licensed feed was tested. Most catalog
  entries remain reference-only; public examples have the limited evidence
  described above.
- Parameter hints, formats, program codes, example identities and endpoint
  patterns need current official metadata/sample verification.
- Official links are starting points, not evidence of a tested connection.

## Local validation

The IWS Spear connector is implemented in `IWS_Spear/Spear/src/lib.rs`. Its
three fixed dataset IDs cannot override the source URL or period. HTTPS
redirects are limited to the source's documented hosts, response bodies are
capped at 5 MiB, parsers validate the returned dataset, and captures use
create-new semantics with a SHA-256 sidecar. Agent invocation is marked
non-idempotent because it performs a network request and writes a capture.

The Rust fixture checks passed for the BLS monthly CPI contract, the selected
QCEW aggregate row, OWID country-code filtering, arbitrary-URL rejection, and
raw-capture/provenance writing. These tests do not contact upstream services.

Passed follow-up validation:

- All fourteen Markdown files are saved and nonempty; relative links and
  referenced heading anchors resolve.
- Executed the documented PowerShell recipes for BLS CPI, QCEW and OWID.
  CPI returned twelve distinct 2024 months with January 308.417 and December
  315.605. The QCEW mean matched 18,023,912.333... within 0.01.
  OWID filtering retained only USA/China (204 records in the retrieved file).
- Parsed all eight documented PowerShell blocks for syntax.
- Executed the tutorial SQL in Node 24.16.0 built-in SQLite: two revisions
  persisted in the in-memory test, current value 101, as-of value 100;
  duplicate, foreign-key and invalid-JSON constraints rejected bad inserts.
- Temporary downloaded validation files were removed. No production database
  was created.

The first cookbook validation harness had a variable-name collision with the
BLS example; isolating its source-text variable fixed the harness, after which
all three recipes passed. This was not a provider or recipe failure.

BEA/Census keyed recipes, blocked BLS TSV access, GUI steps, survey readers and
contracted feeds have not been executed. Documentation examples are not
production connectors.

External access was checked only for the named routes above, not every source.

## Next implementation steps

1. Choose concrete tables/series/releases/products and permitted routes.
2. Enumerate metadata and expand full route records.
3. Review rights and configure secrets outside documentation/source.
4. Implement route-specific connectors/parsers.
5. Implement persistent storage, provenance, revisions and recovery.
6. Test actual payloads, failures, duplicates, revisions and exact
   history/retention boundaries.
7. Promote only evidenced routes to sample-tested or operational.

Completed documentation is not represented as completed software.
