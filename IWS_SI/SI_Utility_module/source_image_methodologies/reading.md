reading.md

# 1. Abstract

## 1.1. Title

Associated Image Acquisition and Visual Reading  
Associated Source Image Reading Arsenal - Methodology

## 1.2. Keywords

Primary keywords: `(images, 1)`, `(source pages, 1)`, `(visual evidence, 1)`, `(provenance, 1)`.

Additional keywords: `(PDF page, 1)`, `(printed page, 1)`.

## 1.3. Abstract

Use explicitly associated page images as source evidence without confusing successful decoding with semantic verification. Preserve reference context, page order, and uncertainty during visual reading.

## 1.4. Outgoing Local Map

### 1.4.1. Source Map

None recorded.

### 1.4.2. Content Map

- [Map-reading methodology](../local_map_methodologies/reading.md).

## 1.5. Incoming Local Map

### 1.5.1. Source Map

- [SL v3.0.8](../../Assets/SL_V3.0.8_protocol.md): Section 2.4 source facsimiles.
- [Arsenal framework](../../Arsenal/Arsenal_V0.0.2_framework.md): methodologies combine knowledge and data.

### 1.5.2. Content Map

- [Associated Source Image Reading Arsenal](../source_image_arsenal.md).

## 1.6. References

- [Tool behavior and setup](../source_image_tools/README.md).
- [Verification record](../README.md).

## 1.7. Key Data and Mathematical Equations

- **D1. Observed corpus:** 16,080 image references and 9,963 unique linked images decoded successfully on 2026-10-17.
- **D2. Sample:** the Implied Return and Growth document links to PDF page 159, whose rendered printed label is 149.
- **D3. Evidence scope:** image readability and visual interpretation are separate checks.

## 1.8. Table of Contents

- [1. Abstract](#1-abstract)
- [2. Reading Procedure](#2-reading-procedure)
- [3. Acceptance Criteria](#3-acceptance-criteria)

## 1.9. Version Log

### 1.9.1. Scientific Infrastructure Version

SL_V3.0.8

### 1.9.2. Document Versions and Changes

| Version | Date | Changes |
| --- | --- | --- |
| 0.1.0 | 2026-10-17 | Initial source-image reading methodology and measured corpus baseline. |

# 2. Reading Procedure

1. Identify the document and acquire its ordered Markdown image references. Source Facsimiles normally point to the adjacent source_pages folder. Do not invent associations for a document with no image links.
2. Preserve each occurrence's destination, alt text, source line, and reference context. Duplicate page references are not automatically errors; page coverage can overlap between sections.
3. Require successful local resolution and pixel decoding before visual inspection. Treat a missing, corrupt, oversized, remote, or outside-root target as an explicit limitation, not as evidence of a blank page.
4. Inspect the actual image through a viewer or vision-capable agent. Metadata and a base64 string displayed as terminal text are not a substitute for viewing pixels. Keep the original resolution available for equations, superscripts, and small tables.
5. Use the document's source citation for PDF page indexing and the rendered page for any printed label. Neither the image filename nor alt text independently proves bibliographic identity. A physical PDF page and its printed label need not be equal.
6. Read only the content relevant to the request while preserving source context. One page can contain the end of one topic and the beginning of another. Compare equation symbols, signs, table columns, and captions directly when checking Markdown transcription.
7. Record which images were actually inspected and any uncertainty or unreadable details. Do not report OCR output, inferred financial conclusions, or corpus-wide semantic verification when only decoding or a sample visual review was performed.

# 3. Acceptance Criteria

Every reported visual observation traces to an inspected associated image; page references and order are retained; decode failures are visible; original source files are untouched; and reports distinguish technical readability from semantic interpretation. A scan's coverage is the set of linked images, not all PNG files stored in the corpus.