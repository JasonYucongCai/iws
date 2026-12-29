# IWS_SI — Scientific Infrastructure data (SI v4.0.0)

This folder holds SI data plus a read-only viewer. The code is the C++ kernel component in
[`../IWS_Kernel/SI_protocol/si_core`](../IWS_Kernel/SI_protocol/si_core/README.md) and
[`../IWS_Kernel/SI_protocol/si_operation`](../IWS_Kernel/SI_protocol/si_operation/README.md).
The protocol is [`SI_V4.0.0_protocol.md`](../IWS_Kernel/SI_protocol/SI_V4.0.0_protocol.md).

| Path | Content |
| --- | --- |
| `SI_construct/**/corpus.sqlite` | SI v4.0.0 corpora (44 corpora, 28,984 documents) |
| `si_viewer/` | Read-only PySide6 viewer for clicking through the corpora: `python IWS_SI\si_viewer\si_viewer.py` ([README](si_viewer/README.md)). This is the only Python in IWS_SI. |
| `Assets/` | Source assets referenced by Subsection 5.1 (`../../Assets/_<corpus>/...`) and provenance JSON |
| `runtime/si_file_map.sqlite` | Corpus key → corpus path map, used by `iws_si --corpus KEY` |
| `runtime/migration_report_*.json`, `runtime/verify_report_*.json` | Migration and verification records |

## Origin

The corpora were migrated from the legacy SI v3.0.9 data in `assets\20261228 IWS_SI\SI_construct`
with `iws_si migrate-tree`, which leaves the source untouched. Each migrated document has:

- Subsection 1.3 (Scientific Classification) set to the **pending** value
  (`ISCED-F 2013: 9999`, all other fields `Not assessed`). Classification is a later, separate step;
  see the si_operation README.
- Subsections 1.3–1.9 renumbered as 1.4–1.10, with 1.10.1 = `SL_V4.0.0` and a 1.10.2 row that
  records the migration.
- Section 2 restored from the legacy `original_markdown` snapshot in 225 documents. Those are
  CFA/CFT documents whose stored Section 2 had been truncated by the legacy importer. The
  truncated values are kept in `section_history`.

Assets were copied from `assets\20261228 IWS_SI\Assets` without Python scripts, bytecode, or notebooks.
Those legacy tools remain in the archive.

## Check

```powershell
$si = "IWS_Kernel\SI_protocol\si_core\build\iws_si.exe"
& $si map-list
& $si verify --corpus SI_construct/_CFA/L1_V1 --full-integrity true
```

## Consumers

- IWS_System's `iws_si` capability ([`si_workbench.rs`](../IWS_System/IWS_System_core/src/si_workbench.rs)) runs the read-only kernel operations (`map-list`, `search`, `get`, `reader-page`, `info`, `verify`) through `iws_si.exe`. It stays unavailable until the kernel has been built with `IWS_Kernel\SI_protocol\si_core\build.ps1`. Set `IWS_SI_EXECUTABLE` to use a different build.
- The knowledge-graph Arsenal reads the v4 corpora directly: Subsection 1.4 is the abstract, 1.5 the outgoing local map, and 1.6 the incoming local map.
