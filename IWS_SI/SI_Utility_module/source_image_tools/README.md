# Source Image Tools

Rust package `si-source-image`; executable in [src/main.rs](src/main.rs). See [formal instructions](../source_image_arsenal.md) and [methodology](../source_image_methodologies/reading.md).

## Environment and Installation

- Verified on Windows with Rust 1.99.0, `x86_64-pc-windows-msvc`; requires the MSVC C++ build tools and Windows SDK to build.
- Install Rust with official rustup if absent. No Python, conda environment, OCR executable, credentials, or image-processing service is required.
- Dependencies: `anyhow`, `clap`, `serde`, `serde_json`, sibling `si-local-map`, `base64`, `image` with PNG/JPEG/GIF/WebP decoders, and `open`; `tempfile` for tests. See [Cargo.lock](../Cargo.lock) for exact versions.
- The sibling local-map package is required: build from the complete workspace, not an isolated copy of this folder. Cargo downloads dependencies on first build; runtime does not fetch remote images.

Run directly from this folder:

```powershell
cargo build --release --locked
cargo test --locked
..\target\release\si-source-image.exe --help
..\target\release\si-source-image.exe list 1b47dc34461af00ad5b623793b7b3f3b
..\target\release\si-source-image.exe read 1b47dc34461af00ad5b623793b7b3f3b --index 1
..\target\release\si-source-image.exe read 1b47dc34461af00ad5b623793b7b3f3b --index 1 --open
..\target\release\si-source-image.exe read 1b47dc34461af00ad5b623793b7b3f3b --index 1 --base64
..\target\release\si-source-image.exe scan
```

Equivalent source invocation: `cargo run --release --locked -- read 1b47dc34461af00ad5b623793b7b3f3b --index 1`.

## Commands and Contract

- `list DOCUMENT`: enumerate all Markdown image references in document order without decoding pixels. Each entry includes a one-based index, alt text, original destination, Markdown line, preceding non-image paragraph when available, and resolution status.
- `read DOCUMENT`: decode all linked images in order. `--index N` selects one image occurrence. Image failures are retained individually in JSON and cause a nonzero exit status.
- `read DOCUMENT --index N --base64`: additionally return a MIME-prefixed data URI containing the original bytes, not a re-encoded image. This payload can be handed to a vision-capable consumer supporting image input. Plain terminal JSON does not itself display an image.
- `read DOCUMENT --index N --open`: decode successfully, then launch the configured default image viewer. Requires a desktop session, a usable file association, and an installed viewer. This intentional UI side effect is never enabled by default.
- `scan`: enumerate all Markdown references, resolve local images, and decode each unique local image once. Report document/reference/unique/decode counts and failures. It does not validate unlinked images.
- Global `--root PATH`: change the corpus root. Default discovery and document selectors match the local-map tool.

Image identity comes from the Markdown destination, not matching filenames or scanning neighboring folders. Inline and reference-style Markdown images are supported anywhere in the document, including Source Facsimiles. HTML images, PDF attachments, CSS backgrounds, and image-looking text in code fences are not interpreted. External URLs and paths outside the corpus are not loaded. No OCR is performed.

The decoder sniffs content rather than trusting the file extension, checks dimensions, and loads actual pixels. Supported formats: PNG, JPEG, GIF, and WebP. For animated formats the reported raster is the decoder's initial image, not all animation frames. Reported metadata includes width, height, color type, MIME type, original byte length, and decoded byte length. PNG remains the protocol's source-page format.

Resource limits per image: 64 MiB input, 50 million pixels, width/height no greater than 20,000, and a 256 MiB decoder allocation budget. A rejected image is reported, never silently downscaled. These bounds limit normal decoder work; they are not a process-isolation sandbox for hostile files.

Original Markdown order and duplicate references are preserved by `list` and `read`. A preceding paragraph is provenance context, not a parsed or verified citation. PDF page numbers and printed page labels can differ. Successful pixel decoding is not semantic reading or mathematical verification: a person or vision-capable agent must inspect the rendered page. No text transcription, figure description, or financial conclusion is fabricated by the Rust tool.