# SI Construct Tools

## Requirements

- Rust toolchain supporting edition 2024.
- The existing `IWS_SI\SI_core` crate and `IWS_SI\SI_Utility_module\local_map_tools` crate.
- For operator-run conversion only: read access to a GraphRAG database root
  and write access to the IWS workspace. Verification only reads existing data.
- No Python, network service, model, or external SQLite installation is used.

The tool reuses the `iws-si` SQLite schema and document parser. Local-map
validation reuses the IWS `si-local-map` parser. The crate is a member of the
repository Cargo workspace and uses its lockfile and target directory by
default. [The SI build script](../../build.ps1) installs the existing CLI in
the SI runtime directory without registering it in the file map. IWS links the
library for read-only verification and never needs to launch this CLI.

## Build and test

From the workspace root:

```powershell
cargo fmt --manifest-path .\IWS_SI\SI_construct_construction_tools\_tools\Cargo.toml -- --check
cargo test --locked --offline -p iws-si-construct
```

## Convert the six planned entries

```powershell
cargo run --locked --offline -p iws-si-construct -- build-all `
  --database-root 'D:\Deepin\Programming\20260720 GraphRAG\database' `
  --workspace-root 'D:\20261016 Information Welfare System' `
  --resume
```

The command reads `_methodologies\source_plan.json`, copies the source
snapshots into six folders under `IWS_SI\Assets`, and creates one
`corpus.sqlite` per planned folder under `IWS_SI\SI_construct`. It refuses to
overwrite any existing per-project destination. Add `--resume` to verify and
retain completed corpora while continuing an empty or partially populated
Assets folder. Existing files are reused only when their size and SHA-256 match
the source. A shorter interrupted file is extended only after the existing
bytes are verified as an exact source prefix; the completed file is then
rehashed. Mismatches and untracked files stop the build without overwriting or
deleting them. The repeated
`china-economic-structure` entry intentionally creates a second independent
snapshot named `_china-economic-structure_2`.

The combined report is written to
`IWS_SI\SI_construct_construction_tools\conversion_manifest.json`; each corpus folder also
receives its own `conversion_manifest.json`. Run `verify-all` to check the
SQLite integrity, SI protocol/schema, FTS row counts, source inventory, and
local-map declarations without modifying the corpora.

```powershell
cargo run --locked --offline -p iws-si-construct -- verify-all `
  --workspace-root 'D:\20261016 Information Welfare System'
```
