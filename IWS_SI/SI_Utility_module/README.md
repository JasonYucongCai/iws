# Scientific Infrastructure Utilities

Rust utilities for reading SI documents, associated images, local maps, and SQLite corpus entries. Existing `local_map_tools` and `source_image_tools` remain read-only Markdown helpers. The new core tools read explicit v3.0.9 SQLite paths and are independently dispatched by [the SI system runtime](../SI_core/methodologies/system_architecture.md).

| Tool family | Instructions | Executables | Methodology |
| --- | --- | --- | --- |
| Local maps | [Local Map Arsenal](local_map_arsenal.md) | [local_map_tools](local_map_tools/README.md) | [Reading methodology](local_map_methodologies/reading.md) |
| Associated images | [Source Image Arsenal](source_image_arsenal.md) | [source_image_tools](source_image_tools/README.md) | [Reading methodology](source_image_methodologies/reading.md) |
| Core basic | [Reader README](core_basic_tools/README.md) | `iws_si_core_basic.exe` | [Entry reading](core_basic_methodologies/reading.md) |
| Core utility | [Utility README](core_utility_tools/README.md) | `iws_si_core_utility.exe` | [Database verification](core_utility_methodologies/database.md) |
| Markdown extraction | [Extractor README](extraction_tools/README.md) | `iws_si_extraction.exe` | [Markdown extraction](extraction_methodologies/markdown.md) |
| AI adjustment write | [Writer README](ai_adjustment_write_tools/README.md) | `iws_si_ai_adjustment_write.exe` | [Controlled writing](ai_adjustment_write_methodologies/writing.md) |

## Build

Build the new utilities from the IWS_SI root with `../build.ps1`. To build the pre-existing Markdown map/image tools by themselves, run from this directory:

```powershell
cargo build --workspace --release --locked
cargo test --workspace --locked
```

Requires Rust with the MSVC linker and Windows SDK on Windows; no Python or conda environment is used. First build downloads crates; subsequent builds may add `--offline`. [Cargo.lock](Cargo.lock) pins the resolved dependencies. The existing map/image utilities need no corpus migration; the SQLite tools require an explicit `corpus.sqlite` path in SL v3.0.9 format.

## Use

Run from this directory:

```powershell
.\target\release\si-local-map.exe read 1b47dc34461af00ad5b623793b7b3f3b
.\target\release\si-local-map.exe graph 1b47dc34461af00ad5b623793b7b3f3b --depth 2 --direction both
.\target\release\si-source-image.exe list 1b47dc34461af00ad5b623793b7b3f3b
.\target\release\si-source-image.exe read 1b47dc34461af00ad5b623793b7b3f3b --index 1
.\target\release\si-source-image.exe read 1b47dc34461af00ad5b623793b7b3f3b --index 1 --open
```

Both tools accept an absolute corpus root with `--root`. By default they discover `Assets/SI_CFA` by walking upward from the working directory, then the executable's directory. Document selectors accept a root-relative path, an absolute path inside the root, a unique filename, or an exact unique 32-character filename hash. Ambiguous selectors fail.

Successful commands emit JSON to stdout. Errors go to stderr and produce a nonzero exit status. Scan commands print their structured failure report before returning a failure status. Reports are not saved automatically. Tools never rewrite Markdown or page images; only the explicitly requested `--open` action launches a viewer.

## Verification: 2026-10-17

- Windows, Rust 1.99.0, host `x86_64-pc-windows-msvc`; release executables built successfully.
- 11 Rust tests passed: map layouts and boundaries, formatted titles, ordered images, selectors, path confinement, graph direction/depth/cycles, real pixel decoding, base64 round trip, and corrupt/truncated image errors.
- Map scan: 6,182 Markdown files, 34,433 map entries, all local targets valid. Every current entry is legacy `unspecified`, not automatically relabeled as Source or Content.
- Image scan: 16,080 image references, 9,963 unique linked images, all fully decoded, zero failures. This covers linked images, not every unreferenced file in `source_pages/`.
- Real three-hop traversal: 181 nodes, 527 directed edges, zero unresolved targets; the maximum discovered distance was two because of index links.
- The example image decoded to 816 by 1,044 RGB pixels. Visual inspection confirmed PDF page 159 bears printed page 149.
- Full-corpus decoding checks readability, not semantic accuracy, OCR accuracy, completeness of source extraction, or correctness of financial equations. The default-viewer launch is optional and was not exercised in the unattended verification.

Repeat full read-only scans from this directory:

```powershell
.\target\release\si-local-map.exe scan
.\target\release\si-source-image.exe scan
```