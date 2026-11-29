source_image_arsenal.md

# 1. Abstract

## 1.1. Title

Associated Source Image Reading Arsenal  
Scientific Infrastructure Utilities - CFA Corpus - Source Facsimiles

## 1.2. Keywords

Primary keywords: `(source facsimiles, 1)`, `(Rust, 1)`, `(images, 1)`, `(Arsenal, 1)`.

Additional keywords: `(page provenance, 1)`, `(visual reading, 1)`.

## 1.3. Abstract

Combine Rust image discovery and pixel decoding with a visual-reading methodology. Resolve images explicitly linked by each Markdown document, preserve their order and reference context, and provide validated local files or original image payloads to a person or vision-capable agent.

## 1.4. Outgoing Local Map

### 1.4.1. Source Map

None recorded.

### 1.4.2. Content Map

- [Tool setup and commands](source_image_tools/README.md).
- [Image-reading methodology](source_image_methodologies/reading.md).
- [Local-map arsenal](local_map_arsenal.md).

## 1.5. Incoming Local Map

### 1.5.1. Source Map

- [SL v3.0.8](../Assets/SL_V3.0.8_protocol.md): source facsimiles and Rust requirements.
- [Arsenal framework](../Arsenal/Arsenal_V0.0.2_framework.md): tool and methodology composition.

### 1.5.2. Content Map

None recorded.

## 1.6. References

- [SL v3.0.8](../Assets/SL_V3.0.8_protocol.md), Section 2.4.
- [Arsenal framework](../Arsenal/Arsenal_V0.0.2_framework.md), Section 3.
- [Implementation and verification record](README.md).

## 1.7. Key Data and Mathematical Equations

- **D1. Input:** document selector and optional one-based image occurrence index.
- **D2. Output:** ordered references, local resolution, decoded image metadata, and optional original image data URI.
- **D3. Interpretation:** a person or vision-capable consumer reads visual content; the Rust tool does not perform OCR.
- **D4. Source integrity:** original images are never rewritten or silently resized.

## 1.8. Table of Contents

- [1. Abstract](#1-abstract)
- [2. Formal Instructions](#2-formal-instructions)
- [3. Verification and Boundaries](#3-verification-and-boundaries)

## 1.9. Version Log

### 1.9.1. Scientific Infrastructure Version

SL_V3.0.8

### 1.9.2. Document Versions and Changes

| Version | Date | Changes |
| --- | --- | --- |
| 0.1.0 | 2026-10-17 | Initial Rust image discovery, decoding, viewing, and visual-reading methodology. |

# 2. Formal Instructions

1. Acquire the selected document directly or from the map arsenal. Set the same corpus root for both arsenals.
2. List its image references before selecting a page. Use explicit Markdown associations, not a guessed neighboring image or a directory-wide filename match.
3. Decode the required images using the tool guide. Preserve Markdown order, one-based occurrence index, alt text, source line, and preceding reference context.
4. For local human inspection, explicitly request opening the selected image in the configured viewer. For an agent with an image-file viewing capability, pass the resolved local image path; for a vision endpoint accepting image payloads, request the selected image's data URI and pass it as image input, not merely as text.
5. Apply the image methodology to inspect the rendered page. Distinguish PDF page indexing from printed page labels. Compare the relevant passage, tables, diagrams, and mathematical layout with the Markdown when the task requires it.
6. Return only observations supported by inspected content. Report decoding failures and visual uncertainty. Keep visual interpretation separate from the tool's technical readability checks within the Information Process Protocol.

# 3. Verification and Boundaries

The corpus scan decodes every unique linked image once. The verification record distinguishes this technical check from a bounded visual inspection of one sample. No OCR, automatic financial interpretation, image modification, remote fetching, document conversion, or certification of every page's semantic content is included. Default-viewer invocation requires a working desktop image association.