use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use clap::{Parser, Subcommand};
use image::{ImageFormat, ImageReader, Limits};
use serde::Serialize;
use si_local_map::{Corpus, ImageLink, Target, TargetStatus, default_root};
use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PIXELS: u64 = 50_000_000;

#[derive(Parser)]
#[command(
    version,
    about = "Decode and view images linked by Scientific Infrastructure Markdown"
)]
struct Arguments {
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List references in Markdown order without loading pixels.
    List { document: String },
    /// Decode linked images; optionally return original bytes or open one page.
    Read {
        document: String,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        index: Option<u32>,
        #[arg(long, requires = "index")]
        base64: bool,
        #[arg(long, requires = "index")]
        open: bool,
    },
    /// Decode each unique linked image once across the corpus.
    Scan,
}

#[derive(Serialize)]
struct Pixels {
    format: String,
    mime_type: String,
    width: u32,
    height: u32,
    color: String,
    file_bytes: usize,
    decoded_bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    data_uri: Option<String>,
}

#[derive(Serialize)]
struct ImageResult {
    index: usize,
    #[serde(flatten)]
    reference: ImageLink,
    target: Target,
    pixels: Option<Pixels>,
    error: Option<String>,
}

fn decode(path: &Path, include_base64: bool) -> Result<Pixels> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_FILE_BYTES,
        "Image exceeds the 64 MiB file limit"
    );
    let format = image::guess_format(&bytes).context("Unrecognized image bytes")?;
    ensure!(
        matches!(
            format,
            ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP
        ),
        "Unsupported image format: {format:?}"
    );
    let dimensions = ImageReader::with_format(Cursor::new(&bytes), format).into_dimensions()?;
    ensure!(
        u64::from(dimensions.0) * u64::from(dimensions.1) <= MAX_PIXELS,
        "Image exceeds the 50 million pixel limit"
    );
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
    reader.limits(limits);
    let decoded = reader.decode().context("Image pixel decoding failed")?;
    let mime_type = format.to_mime_type().to_owned();
    Ok(Pixels {
        format: format!("{format:?}").to_ascii_lowercase(),
        width: decoded.width(),
        height: decoded.height(),
        color: format!("{:?}", decoded.color()),
        file_bytes: bytes.len(),
        decoded_bytes: decoded.as_bytes().len(),
        data_uri: include_base64
            .then(|| format!("data:{mime_type};base64,{}", STANDARD.encode(&bytes))),
        mime_type,
    })
}

fn read_images(
    corpus: &Corpus,
    document_path: &Path,
    index: Option<u32>,
    include_base64: bool,
    load_pixels: bool,
) -> Result<Vec<ImageResult>> {
    let document = corpus.read(document_path)?;
    if let Some(index) = index {
        ensure!(
            index as usize <= document.images.len(),
            "Image index {index} is out of range ({} images)",
            document.images.len()
        );
    }
    let mut results = Vec::new();
    for (offset, reference) in document.images.into_iter().enumerate() {
        if index.is_some_and(|index| index as usize != offset + 1) {
            continue;
        }
        let target = corpus.resolve(document_path, &reference.href);
        let mut result = ImageResult {
            index: offset + 1,
            reference,
            target,
            pixels: None,
            error: None,
        };
        if load_pixels {
            if result.target.status == TargetStatus::Local {
                let image_path = corpus.root.join(result.target.path.as_ref().unwrap());
                match decode(&image_path, include_base64) {
                    Ok(pixels) => result.pixels = Some(pixels),
                    Err(error) => result.error = Some(format!("{error:#}")),
                }
            } else {
                result.error = Some(format!("Image not loaded: {:?}", result.target.status));
            }
        }
        results.push(result);
    }
    Ok(results)
}

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let corpus = Corpus::new(match arguments.root {
        Some(root) => root,
        None => default_root()?,
    })?;
    match arguments.command {
        Command::List { document } => {
            let path = corpus.find(&document)?;
            let images = read_images(&corpus, &path, None, false, false)?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({ "document": corpus.relative(&path), "images": images })
                )?
            );
        }
        Command::Read {
            document,
            index,
            base64,
            open,
        } => {
            let path = corpus.find(&document)?;
            let images = read_images(&corpus, &path, index, base64, true)?;
            let failed = images.iter().any(|image| image.error.is_some());
            if open && !failed {
                let image = images.first().context("Document has no linked images")?;
                open::that_detached(corpus.root.join(image.target.path.as_ref().unwrap()))
                    .context("Cannot launch the default image viewer")?;
            }
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({ "document": corpus.relative(&path), "images": images })
                )?
            );
            if failed {
                bail!("One or more linked images could not be decoded; see JSON errors");
            }
        }
        Command::Scan => {
            let files = corpus.files()?;
            let mut unique = BTreeSet::new();
            let mut references = 0;
            let mut decoded = 0;
            let mut failures = Vec::new();
            for path in &files {
                for reference in corpus.read(path)?.images {
                    references += 1;
                    let target = corpus.resolve(path, &reference.href);
                    if target.status != TargetStatus::Local {
                        failures.push(serde_json::json!({ "document": corpus.relative(path), "reference": reference, "target": target }));
                        continue;
                    }
                    let image_path = target.path.as_ref().unwrap();
                    if !unique.insert(image_path.clone()) {
                        continue;
                    }
                    match decode(&corpus.root.join(image_path), false) {
                        Ok(_) => decoded += 1,
                        Err(error) => failures.push(serde_json::json!({ "path": image_path, "error": format!("{error:#}") })),
                    }
                }
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "documents": files.len(), "image_references": references,
                    "unique_local_images": unique.len(), "decoded_images": decoded, "failures": failures,
                }))?
            );
            if !failures.is_empty() {
                bail!("Image scan found {} failures", failures.len());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_reads_real_pixels_and_base64_preserves_original_bytes() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("page.png");
        image::RgbImage::from_pixel(4, 3, image::Rgb([255, 0, 0])).save(&path)?;
        let result = decode(&path, true)?;
        assert_eq!(
            (result.width, result.height, result.decoded_bytes),
            (4, 3, 36)
        );
        let data_uri = result.data_uri.unwrap();
        assert!(data_uri.starts_with("data:image/png;base64,"));
        assert_eq!(
            STANDARD.decode(data_uri.split_once(',').unwrap().1)?,
            std::fs::read(path)?
        );
        Ok(())
    }

    #[test]
    fn corrupt_images_missing_images_and_bad_indexes_are_explicit() -> Result<()> {
        let directory = tempfile::tempdir()?;
        std::fs::write(directory.path().join("bad.png"), b"not an image")?;
        std::fs::write(
            directory.path().join("book.md"),
            "![bad](bad.png)\n\n![missing](missing.png)",
        )?;
        let corpus = Corpus::new(directory.path())?;
        let path = corpus.find("book.md")?;
        let results = read_images(&corpus, &path, None, false, true)?;
        assert!(results.iter().all(|result| result.error.is_some()));
        assert_eq!(results[1].target.status, TargetStatus::Missing);
        assert!(read_images(&corpus, &path, Some(3), false, true).is_err());
        assert!(
            Arguments::try_parse_from(["si-source-image", "read", "book.md", "--open"]).is_err()
        );
        Ok(())
    }

    #[test]
    fn truncated_png_is_rejected_even_with_an_intact_header() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("truncated.png");
        image::RgbImage::new(20, 20).save(&path)?;
        let mut bytes = std::fs::read(&path)?;
        bytes.truncate(40);
        std::fs::write(&path, bytes)?;
        assert!(decode(&path, false).is_err());
        Ok(())
    }
}
