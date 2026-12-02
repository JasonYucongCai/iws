# SI Construct Construction Tools

This IWS_SI package converts GraphRAG database exports into
SL_V3.0.9 SI SQLite corpora. The current source plan contains six entries,
including two independent outputs for the intentionally repeated
`china-economic-structure` source. Each entry produces a `corpus.sqlite`
under `IWS_SI\SI_construct` and a copied source snapshot under
`IWS_SI\Assets`; `conversion_manifest.json` records the build results.

## Requirements

- Rust toolchain supporting edition 2024.
- The IWS workspace containing the SI core, local-map tools, and IPP basic
  tools used by the standalone Rust CLI.
- Read access to the GraphRAG database root specified in
  `_methodologies/source_plan.json`.

The existing CLI is built by the root Cargo workspace and installed by the
[SI build script](../build.ps1). IWS calls the linked verifier in-process;
the workbench does not run the conversion command or need the CLI installed.

## Quick start

Run from the IWS workspace root in PowerShell:

```powershell
cargo run --locked --offline -p iws-si-construct -- build-all `
  --database-root 'D:\path\to\GraphRAG\database' `
  --workspace-root . `
  --resume

cargo run --locked --offline -p iws-si-construct -- verify-all `
  --workspace-root .
```

`--resume` verifies and retains completed outputs; mismatched or untracked
files stop the build without being overwritten or deleted. See the tool
documentation for the full command reference.

## Documentation

- [Formal conversion instructions](SI_construct_arsenal.md)
- [Rust tool documentation](_tools/README.md)
- [Conversion methodology](_methodologies/SI_construct_methodology.md)
- [Conversion and build log](project_readme.md)
- [Current conversion manifest](conversion_manifest.json)

## Scope and limits

This package converts existing GraphRAG exports and copies source assets; it
does not port or run upstream GraphRAG Python applications. Source projects
are treated as read-only, and the conversion does not modify the SI core or
runtime.
