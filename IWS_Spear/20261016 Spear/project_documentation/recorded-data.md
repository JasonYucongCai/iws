# Recorded data: local database design

**Design only:** no database, DDL migration, ingestion service, scheduler or
retention process has been created.

A local recorded dataset is a materialization of its upstream route, not a new
provider. Becoming historical does not erase source provenance or restrictions.

For the physical `.sqlite` format, executable tutorial DDL, file-to-column
mapping and SQL queries, see [Local database format](local-database-format.md).
That tutorial schema is a minimal subset, not an implemented recorder or the
complete logical model below.

## 1. Proposed storage mapping

| Component | Tool | Purpose |
|---|---|---|
| Local catalog, status and normalized versions | SQLite | Initial persistent local database |
| Larger analytical partitions if needed | Parquet | Efficient historical scans with schema manifests |
| Original payloads where permitted | Protected files + database manifest | Raw response/file, hash, format and provenance |
| Later shared deployment only if needed | PostgreSQL | Concurrent/multi-user workloads |

These are recommendations, not installed components. Backups/exports have the
same rights restrictions as ingestion.

## 2. Logical tables to implement

| Table | Identity / key fields | Responsibility |
|---|---|---|
| `providers` | ID, native/display name, official site | Institution identity |
| `datasets` | ID, provider/family, canonical table/series/product/version, coverage | Concrete datasets distinguished from family placeholders |
| `routes` | ID, dataset, method, schema/format, auth reference, cadence, rights policy | Separate API/export/stream paths |
| `ingestion_runs` | ID, route, sanitized selection, start/end UTC, status/error, cursor | Auditable collection and visible failures |
| `raw_payloads` | ID, run, location, SHA-256, MIME/encoding, fetched time, release if known | Original evidence subject to retention |
| `observation_versions` | ID, dataset/route, natural key, dimensions/period, value/unit/flags, vintage, ingestion, payload | Append observations and revisions |
| `event_versions` | ID, route/dataset, event ID/key, event time, update/cancel reference, ingestion, payload | Non-scalar weather/logistics/news/flight events |
| `rights_policies` | Versioned approvals, effective dates, access, retention, deletion, redistribution/jurisdiction | Gate persistence and use |
| `checkpoints` | Route/selection, cursor/watermark, completeness, updated UTC | Restart/gap recovery without false completeness |

This is a logical schema, not executable SQL. Use typed schema-specific fields
where appropriate; not every record can be modeled as one numeric value.

## 3. Time, deduplication and revisions

- Natural keys include dataset, measure, dimensions, period/event ID and
  relevant frequency/adjustment/classification.
- Preserve provider event/period time, publication/vintage if supplied, and
  collector ingestion time separately.
- Ingestion time is not event time or a historical publication date.
- Preserve date-only/monthly/quarterly periods without inventing timezones.
- Keep raw values, missing/suppressed markers, notes and quality flags.
- Identical repeated captures must not duplicate normalized versions.
- Changed values/notes create a new version rather than overwrite history.
- Current views select latest known versions; as-of views exclude later
  corrections to avoid look-ahead bias.
- Event updates/cancellations remain explicit; disappearance upstream is not
  automatic deletion of a permitted historical copy.
- A payload hash alone is not an observation's business key.

## 4. Transition from recorded to historical

Proposed route-specific eligibility:

```text
historical_eligible =
  recording_is_approved
  AND retention_allows_this_copy
  AND relevant_event_or_period_has_ended
  AND configured_history_cutoff_is_satisfied
```

No universal cutoff is selected. Exchange ticks, monthly statistics, weather
alerts and shipment events need different semantics. A view/tag can classify
the same retained row as historical without destructive moves or changing its
provider identity. Late arrivals and revisions remain supported by policy.

This transition is specified, not operating.

## 5. Collection lifecycle

1. Verify a concrete route and approve collection/recording/retention.
2. Request or consume data within entitlements.
3. Check transport and provider-level errors; report failures explicitly.
4. Record gaps and ingestion status.
5. Preserve permitted raw evidence and its hash.
6. Parse actual schema, units, flags, dimensions and time semantics.
7. Persist manifests, versions and checkpoints transactionally.
8. Expose current, historical-eligible and as-of queries.
9. Apply access, retention, deletion and backup rules.

Never advance checkpoints past failed parsing. Partial batches must expose
incomplete ranges. Throttling is not an empty successful import.

## 6. Future acceptance tests

| Case | Required result |
|---|---|
| Same capture twice | No duplicate normalized version |
| Revised value/footnote | Old version retained; current/as-of queries correct |
| Event time differs from ingestion | Both preserved; policy uses documented time |
| HTTP 200 with provider error | Failed run, explicit error, no success-shaped fallback |
| Parse/schema failure | No false complete range or checkpoint advance |
| Suppressed/missing value | Original marker preserved, not zero |
| Expired alert disappears upstream | Permitted retained history and provenance remain |
| Stream disconnect/cursor gap | Gap visible and recovery attempted where supported |
| Recording not approved | Explicit block before persistence |
| Retention expires | Policy-consistent deletion including affected backups |
| History boundary | Just-before and at-cutoff behavior tested exactly |
| Database restart | Persisted records/checkpoints survive |

No recorder tests have run because no implementation exists.
