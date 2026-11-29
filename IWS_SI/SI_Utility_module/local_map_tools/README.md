# Local Map Tools

Rust package `si-local-map`; shared parser and path resolver in [src/lib.rs](src/lib.rs), executable in [src/main.rs](src/main.rs). See [formal instructions](../local_map_arsenal.md) and [methodology](../local_map_methodologies/reading.md).

## Environment and Installation

- Verified on Windows with Rust 1.99.0, `x86_64-pc-windows-msvc`.
- Install Rust through the official rustup installer if absent. On Windows, install Visual Studio Build Tools with the Desktop development with C++ workload and a Windows SDK. No elevation is attempted by these tools.
- Dependencies: `anyhow`, `clap`, `pulldown-cmark`, `percent-encoding`, `serde`, `serde_json`, and `walkdir`; `tempfile` for tests. Exact versions are in [the workspace lockfile](../Cargo.lock).
- No conda environment, Python packages, API credentials, database, network service, or environment variables are required at runtime. Cargo needs registry access for the initial build.

Run directly from this folder:

```powershell
cargo build --release --locked
cargo test --locked
..\target\release\si-local-map.exe --help
..\target\release\si-local-map.exe read 1b47dc34461af00ad5b623793b7b3f3b
..\target\release\si-local-map.exe graph 1b47dc34461af00ad5b623793b7b3f3b --depth 3 --direction both
..\target\release\si-local-map.exe scan
```

Equivalent source invocation: `cargo run --release --locked -- read 1b47dc34461af00ad5b623793b7b3f3b`.

## Commands and Contract

- `read DOCUMENT`: JSON containing document path, first title line, map declarations, resolved targets, source line numbers, and image-reference count.
- `graph DOCUMENT --depth 1|2|3 --direction outgoing|incoming|both --kind all|source|content|unspecified`: breadth-first, cycle-safe neighborhood. Defaults: depth one, outgoing declarations, all kinds. Nodes include minimum discovery depth. Edges retain all observed declarations as evidence, including kind, direction, document, line, and original destination.
- `scan`: read all Markdown files and validate map destinations; summarize counts and enumerate invalid local targets. A failed local destination produces a nonzero exit status.
- Global `--root PATH`: select a different corpus root. Paths in JSON are relative to that root with forward slashes.

Only links inside numbered Sections 1.4 and 1.5 are map entries. Recognized H3 Source/Content subheadings classify entries; older unsplit entries remain `unspecified`. Empty maps are valid. Markdown inline and reference-style links are supported; examples in fenced code, references outside the maps, and the table of contents do not become edges. The parser uses CommonMark events, not line-based link regular expressions. HTML links are not interpreted.

An outgoing declaration in A targeting B means A to B. An incoming declaration in A naming B means B to A. Identical source/target pairs are coalesced while retaining separate declaration evidence; reciprocal map declarations do not create duplicate edges. Traversal follows the chosen declarations; it does not search the entire corpus for undeclared backlinks or invent reciprocal declarations.

The result is a bounded local graph with discovery levels, not a claim that the source forms a strict tree or that a hop equals a textbook hierarchy level. Cycles, index backlinks, and nonreciprocal declarations are preserved. This reader does not validate reciprocal-map completeness or exact fragment anchors.

Targets have status `local`, `missing`, `external`, `anchor`, `outside_root`, or `unsupported`. Percent-encoded UTF-8 local paths and fragments are separated correctly. Existing targets must canonicalize inside the corpus. URI destinations are not fetched; absolute link destinations and local queries are not followed. A missing target reports `missing` even if its unresolved spelling contains parent traversal. Directory symlinks are not traversed during scans.

Runtime reads require UTF-8 Markdown and filesystem read permissions. No document writes occur. An unresolvable root, malformed UTF-8, ambiguous selector, or unreadable directory fails explicitly. Graphs report invalid declarations under `unresolved` rather than aborting the entire graph.