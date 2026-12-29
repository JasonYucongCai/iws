SI_V4.0.0_protocol.md

# 1. Abstract

## 1.1. Title

Scientific Infrastructure Protocol (SI v4.0.0)

## 1.2. Keywords

Primary keywords: `(Scientific Infrastructure, 1)`, `(protocol, 1)`, `(filename, 1)`, `(Markdown, 1)`, `(LaTeX, 1)`, `(source facsimiles, 1)`, `(data structure, 1)`, `(level 1 tree, 1)`, `(tools, 1)`, `(Rust, 1)`.

Additional keywords: `(local graph, 1)`, `(Lean 4, 1)`, `(SQL, 1)`, `(SQLite, 1)`, `(database, 1)`.

## 1.3. Scientific Classification

- ISCED-F 2013: `0322`
- NCES CIP 2020: `11.0401`
- Knowledge level: `4`
- Cognitive difficulty: `Apply`
- Competency: Structure and validate an SI document in Markdown or SQLite.
- Job responsibility: Not applicable

## 1.4. Abstract

This protocol specifies the filename-derived index, Section 1 structure and scientific classification, text-format requirements, source facsimiles, extraction and verification records, post-processing history, the special case of a textbook level 1 tree structure, and construction procedures for Scientific Infrastructure documents, including the protocol itself. SQLite is the preferred storage method alongside Markdown files; a section-to-entry map preserves the logical document structure and content. It also describes tools whose construction requires an explicit, double-confirmed user request, with Rust as the implementation language and potential Lean 4 integration.

This is a precise, brief, and programmatic specification for Scientific Infrastructure documents stored as Markdown files or SQLite entries.

## 1.5. Outgoing Local Map

### 1.5.1. Source Map

None recorded.

### 1.5.2. Content Map

## 1.6. Incoming Local Map

### 1.6.1. Source Map

- [SI_V3.0.0_protocol.md](SI_V3.0.0_protocol.md): original requirements.
- [SI_v3.0.2_protocol.md](SI_v3.0.2_protocol.md): earlier revision.
- [SI_v3.0.3_protocol.md](SI_v3.0.3_protocol.md): earlier revision.
- [SL_v3.0.4_protocol.md](SL_v3.0.4_protocol.md): earlier revision.
- [SL_V3.0.6_protocol.md](SL_V3.0.6_protocol.md): earlier revision.
- [SL_V3.0.7_protocol.md](SL_V3.0.7_protocol.md): earlier revision.
- [SI_V3.0.9_protocol.md](SI_protocol_history/SI_V3.0.9_protocol.md): previous revision.
- [SI_V4.0.0_update_log.md](SI_protocol_history/SI_V4.0.0_update_log.md): instructions for this revision.
- [Standards.md](Standards/Standards.md): scientific classification references.

### 1.6.2. Content Map

## 1.7. References

- The author's instructions for revisions 3.0.2, 3.0.3, 3.0.4, 3.0.5, 3.0.6, 3.0.7, 3.0.8, and 3.0.9.
- [SI_V4.0.0_update_log.md](SI_protocol_history/SI_V4.0.0_update_log.md).
- [Standards.md](Standards/Standards.md).
- [SI_V3.0.9_protocol.md](SI_protocol_history/SI_V3.0.9_protocol.md).
- [SI_V3.0.9_update_log.md](SI_protocol_history/SI_V3.0.9_update_log.md).
- [SI_V3.0.0_protocol.md](SI_V3.0.0_protocol.md).
- [SI_v3.0.2_protocol.md](SI_v3.0.2_protocol.md).
- [SI_v3.0.3_protocol.md](SI_v3.0.3_protocol.md).
- [SL_v3.0.4_protocol.md](SL_v3.0.4_protocol.md).
- [SL_V3.0.6_protocol.md](SL_V3.0.6_protocol.md).
- [SL_V3.0.7_protocol.md](SL_V3.0.7_protocol.md).
- [CFA note: Implied Return and Growth](SI_CFA/L1_V1/1b47dc34461af00ad5b623793b7b3f3b-ISBN9798895590133-4-3-2026-10-16-16-17-28-52552-finance-FN-implied-return-and-g-7735341176.md): source-facsimile display example.
- Scientific Infrastructure paper under development in `D:\Deepin\E-Researches\Third Generation AI\Paper 03 Scientific Infrastructure`.

## 1.8. Key Data and Mathematical Equations

- **D1. Hash marker length:** $32$ characters.
- **D2. Primary keyword limit:** $10$ keywords.
- **D3. Additional keyword limit:** $15$ keywords.
- **D4. Timestamp precision suffix:** $5$ digits after the seconds field.
- **D5. Random-number length:** $10$ digits.

## 1.9. Table of Contents

- [1. Abstract](#1-abstract)
  - [1.1. Title](#11-title)
  - [1.2. Keywords](#12-keywords)
  - [1.3. Scientific Classification](#13-scientific-classification)
  - [1.4. Abstract](#14-abstract)
  - [1.5. Outgoing Local Map](#15-outgoing-local-map)
    - [1.5.1. Source Map](#151-source-map)
    - [1.5.2. Content Map](#152-content-map)
  - [1.6. Incoming Local Map](#16-incoming-local-map)
    - [1.6.1. Source Map](#161-source-map)
    - [1.6.2. Content Map](#162-content-map)
  - [1.7. References](#17-references)
  - [1.8. Key Data and Mathematical Equations](#18-key-data-and-mathematical-equations)
  - [1.9. Table of Contents](#19-table-of-contents)
  - [1.10. Version Log](#110-version-log)
    - [1.10.1. Scientific Infrastructure Version](#1101-scientific-infrastructure-version)
    - [1.10.2. Document Versions and Changes](#1102-document-versions-and-changes)
- [2. Protocol Requirements](#2-protocol-requirements)
  - [2.1. File Naming](#21-file-naming)
    - [2.1.1 hash-32 regulation](#211-hash-32-regulation)
  - [2.2. Section 1 Structure](#22-section-1-structure)
    - [2.2.1 1.1 Title Entries](#221-11-title-entries)
    - [2.2.2 1.2 Keywords Entries](#222-12-keywords-entries)
    - [2.2.3 1.3 Scientific Classification Entries](#223-13-scientific-classification-entries)
    - [2.2.4 1.4 Abstract Entries](#224-14-abstract-entries)
    - [2.2.5 1.5 Outgoing Local Map Entries](#225-15-outgoing-local-map-entries)
    - [2.2.6 1.6 Incoming Local Map Entries](#226-16-incoming-local-map-entries)
    - [2.2.7 1.7 References Entries](#227-17-references-entries)
    - [2.2.8 1.8 Key Data and Mathematical Equations Entries](#228-18-key-data-and-mathematical-equations-entries)
    - [2.2.9 1.9 Table of Contents Entries](#229-19-table-of-contents-entries)
    - [2.2.10 1.10 Version Log Entries](#2210-110-version-log-entries)
    - [2.2.11 IF CASE == Textbooks](#2211-if-case--textbooks)
  - [2.3. Text and Equations](#23-text-and-equations)
  - [2.4. Source Facsimiles Section](#24-source-facsimiles-section)
    - [2.4.1 Source Facsimiles](#241-source-facsimiles)
    - [2.4.2 Source Pages for Textbooks, PDFs, and Other Sources when using the Markdown File](#242-source-pages-for-textbooks-pdfs-and-other-sources-when-using-the-markdown-file)
    - [2.4.3 Source Pages for Textbooks, PDFs, and Other Sources when using the SQL Database](#243-source-pages-for-textbooks-pdfs-and-other-sources-when-using-the-sql-database)
  - [2.5. Extraction and Verification](#25-extraction-and-verification)
  - [2.6. Post Processing Section](#26-post-processing-section)
- [3. Data Structure](#3-data-structure)
  - [3.1. Special Case: Level 1 Tree Structure](#31-special-case-level-1-tree-structure)
    - [3.1.1 Filename Fields for Special File](#311-filename-fields-for-special-file)
    - [3.1.2 IF CASE == Textbook](#312-if-case--textbook)
  - [3.2. SQL Database Implementation](#32-sql-database-implementation)
- [4. Construction Procedure](#4-construction-procedure)
  - [4.1. General Steps](#41-general-steps)
    - [4.1.1. Review the Source and Plan the Structure](#411-review-the-source-and-plan-the-structure)
    - [4.1.2. Prepare the Source Reference](#412-prepare-the-source-reference)
    - [4.1.3. Create the Documents (Section 1 Structure; Subsections 1.1 and 1.7)](#413-create-the-documents-section-1-structure-subsections-11-and-17)
    - [4.1.4. Populate the Documents (Source Content; Subsections 1.2, 1.3, 1.4, 1.8, 1.9, and 1.10)](#414-populate-the-documents-source-content-subsections-12-13-14-18-19-and-110)
    - [4.1.5. Establish the Local Maps (Subsections 1.5 and 1.6)](#415-establish-the-local-maps-subsections-15-and-16)
    - [4.1.6. Verify and Validate the Documents](#416-verify-and-validate-the-documents)
- [5. Tools](#5-tools)
  - [5.1. Utility Tools](#51-utility-tools)
  - [5.2. Local Graph Construction](#52-local-graph-construction)
  - [5.3. Lean 4 Support](#53-lean-4-support)

## 1.10. Version Log

### 1.10.1. Scientific Infrastructure Version

SL_V4.0.0

### 1.10.2. Document Versions and Changes

| Version | Date | Changes |
| --- | --- | --- |
| 3.0.0 | Not recorded | Original draft. |
| 3.0.1 | 2026-10-16 | Corrected grammar, formatting, and subsection numbering. |
| 3.0.2 | 2026-10-16 | Expanded the naming and formatting rules. |
| 3.0.3 | 2026-10-16 | Applied the Section 1 structure to the protocol itself and removed unrequested conventions, implementation rules, and unrelated examples. |
| 3.0.4 | 2026-10-16 | Added Section 2.4 for PNG source facsimiles, with a page number and reference before each image and sequential page display. |
| 3.0.5 | 2026-10-16 | Added Section 3.1 for an optional textbook level 1 tree file listing all associated Markdown files, with the specified category and sub-index markers. |
| 3.0.6 | 2026-10-17 | Added source-structure local-map rules in Section 2.2.1; divided Sections 2.4 and 3.1 into explicit subsections and extended source-page coverage beyond textbooks; added Section 4 with dependency-aware, non-fixed-order construction activities and conditional branches for source review, source references, file creation, content population, local maps, and validation; updated the table of contents. |
| 3.0.7 | 2026-10-17 | Labeled independent requirements in Sections 2.3 and 2.4 while retaining unnumbered conditional bullets in Section 2.2.1; gave Section 4.1 steps and activities fully qualified hierarchical identifiers, corrected nesting, and clarified content-file and optional-index initialization; added Section 5 for explicitly requested, double-confirmed Rust tool construction, utility tools, local-map-derived level 1-3 tree graphs, and potential Lean 4 integration; distinguished the content title from the first-line filename and added the textbook title hierarchy on the second line of the title entry; updated document metadata and contents. |
| 3.0.8 | 2026-10-17 | Added Sections 2.2.2-2.2.4 to separate the Scientific Infrastructure version from document versions and changes, and to divide both local maps into Source Map and Content Map entries; applied these entries to this document and updated metadata and contents. |
| 3.0.9 | 2026-10-28 | Added Sections 2.5 and 2.6 for content Sections 3 (Extraction and Verification) and 4 (Post Processing); added Section 3.2 for preferred per-book SQLite storage, filename-derived indexes, and the section-to-entry map; separated Markdown and SQL source-facsimile rules, including integrated BLOB storage in content Section 5; updated metadata, contents, and storage-dependent construction activities. |
| 4.0.0 | 2026-12-29 | Added Scientific Classification in Subsection 1.3 (Section 2.2.3). Renumbered the former Subsections 1.3-1.9 as 1.4-1.10 and updated the SQLite map, construction steps, and cross-references. |


# 2. Protocol Requirements

## 2.1. File Naming

```text
<hash-32>-<unique-sku>-<date-stamp>-<category-description>-<sub-index>-<random-number>.md
```

Angle brackets identify placeholders, not literal filename characters.

In SQLite storage, the filename without the `.md` extension is the document's `SI_ID` index, as specified in Section 3.2. The filename convention remains applicable even when no separate Markdown file is created.

| Component | Requirement |
| --- | --- |
| `hash-32` | A 32-character hash used as a version marker and for database searches. It replaces the former `<hash>(<version>)` prefix. |
| `unique-sku` | A unique source identifier: `ISBNxxxxxxx...`, `Arxivxxx_xxx...`, or `doixxx_xxx...`, as applicable. Append section, subsection, and subsubsection numbers in that order when available, separated by hyphens. |
| `date-stamp` | `YYYY-MM-DD-HH-mm-ss-xxxxx`: year, month, day, hour, minute, second, and five digits of precision following the seconds. |
| `category-description` | A short category label, such as `finance-FN`, or a label from arXiv, bioRxiv, or a library classification. |
| `sub-index` | A short subordinate label using the same approach as the category description. |
| `random-number` | A random number represented by exactly 10 digits. |

### 2.1.1 hash-32 regulation 

- The hash-32 value will be created at 4.1.1.3 during the document processing stage, ensuring a unique and consistent identifier for each file.
- At the moment, once the hash-32 value is generated, it will be used as the unique identifier for the file and should not be altered. It currently served as a database reference for tracking and retrieval purposes. Any changes to the file content should result in a new hash-32 value, but currently will not be used to change the file name for the sake of traceability.

## 2.2. Section 1 Structure

Place the filename without the hash prefix on the document's first line. Begin Section 1 with `# 1. Abstract` and include the following subsections:

| Subsection | Heading | Content |
| --- | --- | --- |
| 1.1 | Title | The actual appropriate title of the content. |
| 1.2 | Keywords | Keywords stored as `(keyword, count)` pairs. |
| 1.3 | Scientific Classification | Knowledge domain, knowledge level, cognitive difficulty, competency, and job responsibility. |
| 1.4 | Abstract | A summary of the document. |
| 1.5 | Outgoing Local Map | Documents to which this document points, divided into Source Map (1.5.1) and Content Map (1.5.2). |
| 1.6 | Incoming Local Map | Documents that point to this document, divided into Source Map (1.6.1) and Content Map (1.6.2). |
| 1.7 | References | The document's references. |
| 1.8 | Key Data and Mathematical Equations | The document's key data and equations, numbered or labeled and written in LaTeX where possible. |
| 1.9 | Table of Contents | The document's sections and subsections. |
| 1.10 | Version Log | The Scientific Infrastructure version (1.10.1) and the document's versions and changes (1.10.2). |


### 2.2.1 1.1 Title Entries
- The first line is the title, subtitle, subsubtitles (if avaible), from the content 
- The second line is the structure title of the source file. 

### 2.2.2 1.2 Keywords Entries

- Maintain no more than 10 primary keywords and up to 15 additional keywords. 
- A new keyword may replace an additional keyword with the smallest count. 
- When an additional keyword's count exceeds that of a primary keyword, it may replace that primary keyword.

### 2.2.3 1.3 Scientific Classification Entries

For each SI document, including a level 1 tree index, record the following fields as `- Field: value` lines in Subsection 1.3. Use the JSON files relative to [Standards](Standards/Standards.md). Preserve codes as text, including leading zeros and the CIP decimal point.

| Field | Value | Reference |
| --- | --- | --- |
| ISCED-F 2013 | Primary knowledge domain: UNESCO four-digit detailed field code. Use `9999` only when the field is unknown. | `ISCED-F 2013/isced_f_2013.json` (`detailed_fields[].code`) |
| NCES CIP 2020 | Corresponding U.S. instructional program: current six-digit code (`NN.NNNN`). Select by program definition, not by converting the ISCED-F code. | `NCES CIP 2020/nces_cip_2020.json` (`six_digit_series[].code`, `action`) |
| Knowledge level | Depth and complexity of the knowledge required, using the EQF knowledge descriptor for level 1-8. | `EQF/eqf_levels.json` (`levels[].knowledge`) |
| Cognitive difficulty | Required operation in revised Bloom's Taxonomy: `Remember`, `Understand`, `Apply`, `Analyze`, `Evaluate`, or `Create`. | `BloomsTaxonomy/blooms_taxonomy.json` (`revised_2001.levels[].level`) |
| Competency | State what the user must be able to do, guided by EQF skills descriptors. Where relevant, cite the ESCO knowledge concept URI, not a proficiency score. | `EQF/eqf_levels.json` (`levels[].skills`), `ESCO/esco_knowledge_concepts.json` (`concepts[].uri`) |
| Job responsibility | For a defined role, describe scope, judgment, and accountability using the UN ICSC Master Standard factors. The local HRM examples are not a general grading scale. | `ICSC/icsc_master_standard.json` (`master_standard.factors`) |

Assess the dimensions independently. For fields other than ISCED-F, use `Not applicable` when no corresponding program, task, or role applies and `Not assessed` when evidence is insufficient. Evaluation difficulty is specific to a benchmark task, not an EQF level; no separate scale is defined here.

### 2.2.4 1.4 Abstract Entries

- The abstract should provide a concise summary of the document's content, objectives, and key findings.
- The abstract should be written in a clear and concise manner, avoiding unnecessary details and focusing on the main points of the document.

### 2.2.5 1.5 Outgoing Local Map Entries

- 2.2.5.1 Subsection 1.5.1 (Source Map) records how the Markdown file was constructed from the source files. It is usually first populated during construction.
- 2.2.5.2 Subsection 1.5.2 (Content Map) may contain no entries by default and may be filled later.

### 2.2.6 1.6 Incoming Local Map Entries

- 2.2.6.1 Subsection 1.6.1 (Source Map) records how the Markdown file was constructed from the source files. It is usually first populated during construction.
- 2.2.6.2 Subsection 1.6.2 (Content Map) may contain no entries by default and may be filled later.

### 2.2.7 1.7 References Entries

- The References section should list all sources cited in the document, including books, articles, websites, and other relevant materials.

### 2.2.8 1.8 Key Data and Mathematical Equations Entries

- The Key Data and Mathematical Equations section should list all important data points, variables, and mathematical equations used in the document.

### 2.2.9 1.9 Table of Contents Entries

- The Table of Contents section should provide a structured overview of the document's sections and subsections, allowing readers to quickly navigate to specific parts of the document.

### 2.2.10 1.10 Version Log Entries

- 2.2.10.1 Subsection 1.10.1 records the Scientific Infrastructure version in the form `SL_Vx.x.x`.
- 2.2.10.2 Subsection 1.10.2 records the document's versions and changes.


### 2.2.11 IF CASE == Textbooks

- In Subsection 1.1 (Title), include `Book title - Section title - Subsection title - Subsubsection title` on the second line of the title entry, omitting unavailable hierarchy levels.
- For textbooks, PDFs, and other sources, the Incoming Local Map should first include the md file for the upper level section and sub section Markdown files of the source. The `CD_level_1_tree_reference`-`index_0` should always be included in the Incoming Local Map. If it's the uppermost section, include the `CD_level_1_tree_reference`-`index_0` and the previous section's Markdown file.
- For textbooks, PDFs, and other sources, the Outgoing Local Map should first include the md file for the lower level section and lower section of the source. If it's the end of the source, include the next section's Markdown file. If it's the last section, include the `CD_level_1_tree_reference`-`index_0`.
- Additional approporate Incoming Local Map entries and Outgoing Local Map entries may be included as needed to accurately reflect the relationships between the current document and other relevant documents.


## 2.3. Text and Equations

- 2.3.1 Use SQLite entries as the preferred storage method according to Section 3.2. Markdown files with the `.md` extension remain supported. Preserve the logical document structure and Markdown content in either storage method.
- 2.3.2 Automatically save text as UTF-8 characters.
- 2.3.3 Use LaTeX code for special characters and mathematical equations within Markdown: `$...$` for inline mathematics and `$$...$$` for display mathematics.
- 2.3.4 Number or label the key data and equations in Subsection 1.8, using LaTeX where possible.

## 2.4. Source Facsimiles Section

### 2.4.1 Source Facsimiles
- 2.4.1.1 A Source Facsimiles section may be added as content Section 5 at the end of an SI document to include the original source content. If included, this section should be noted in Subsection 1.7 (References).
- 2.4.1.2 Screenshots are an integrated part of the SI document structure. Use the built-in screenshot tool to prepare them; their storage follows the selected Markdown or SQLite method below.

### 2.4.2 Source Pages for Textbooks, PDFs, and Other Sources when using the Markdown File
- 2.4.2.1 For textbooks, PDFs, and other sources, a `source_pages/` folder should be created alongside the Markdown files to store PNG screenshots of the textbook or PDF pages involved in the section.
- 2.4.2.2 Display the relevant PNG pages in the Markdown document using Markdown image links to the files in `source_pages/`.
- 2.4.2.3 Place the page number and a reference to the source immediately before each displayed page.
- 2.4.2.4 Display and reference the pages sequentially, in their order in the source textbook or PDF.

### 2.4.3 Source Pages for Textbooks, PDFs, and Other Sources when using the SQL Database

- 2.4.3.1 Content Subsection 5.1 of Source Facsimiles records the relative address of the source reference file and the relevant page-number ranges. Store it as `SI_Section_5_1`.
- 2.4.3.2 Content Subsection 5.2 contains a BLOB combining a special `source_facsimiles.md` file with its corresponding PNG screenshots. Store it as `SI_Section_5_2` in the same SQLite database, rather than keeping the screenshots as separate external assets. This subsection may be empty.
- 2.4.3.3 The `source_facsimiles.md` file retains the Markdown page-display text, including the page number and source reference immediately before each image, in source order. For example:

```markdown
**PDF page 336.** Source: [2027_CFA_L1_V1_Quantitative_Methods.pdf](../../2027_CFA_LV1/2027_CFA_L1_V1_Quantitative_Methods.pdf#page=336).

![Source PDF page 336](source_pages/p0336.png)
```

- 2.4.3.4 Preserve the relative image paths within the BLOB's combined Markdown and PNG content so the page-display text refers to the included screenshots.

## 2.5. Extraction and Verification

- 2.5.1 Section 3 of an SI document is `Extraction and Verification`. It contains the extraction and verification details for the source facsimiles; it is distinct from Section 2, which contains the original extracted source content.
- 2.5.2 Record how the content was extracted from the source facsimiles and identify the source pages or passages involved.
- 2.5.3 Record how the extracted content was checked against those facsimiles and the results of that verification, including any discrepancies, corrections, or unresolved extraction issues.

## 2.6. Post Processing Section

- 2.6.1 Section 4 of an SI document is `Post Processing`. It contains the summarized AI-generated content produced during each processing run, separate from the original source extraction in Section 2 and the extraction and verification details in Section 3.
- 2.6.2 Retain the actual summaries generated during each run, not merely a statement that processing occurred.
- 2.6.3 Keep each run's summarized content distinguishable and preserve the summaries from previous runs rather than replacing them with the latest output. Together, these entries provide the history of previously processed information.


# 3. Data Structure

The content-section numbers below describe the structure of stored SI documents; they do not renumber this protocol's own Data Structure, Construction Procedure, or Tools sections. In SQLite mode, requirements referring to Markdown documents or files apply to logical SI records, and filename-based links and indexes identify their corresponding `SI_ID` values without requiring separate `.md` files.

## 3.1. Special Case: Level 1 Tree Structure


### 3.1.1 Filename Fields for Special File

Use the following filename fields for this special file:

| Field | Required Value |
| --- | --- |
| `category-description` | `CD_level_1_tree_reference` |
| `sub-index` | `index_0` |


### 3.1.2 IF CASE == Textbook 
- For a textbook, a special Markdown file may be created as a level 1 tree structure. This file lists all Markdown files associated with that textbook. 
- The section 2 of this special Markdown file should be the Book Structure, listing all associated Markdown files with their corresponding section, subsection, and subsubsection titles if available.
- Usually the Level 1 Tree structure are in correspondence with the textbook's table of content. 

## 3.2. SQL Database Implementation

- 3.2.1 Use an SQL library with SQLite as the preferred storage method in place of separate Markdown files. Maintain one `corpus.sqlite` database for each major book, rather than a single database for all books or thousands of small `.md` files.
- 3.2.2 Storage and access change, but the logical SI document structure and content remain intact: Section 1 is Abstract, Section 2 is Source Extraction, Section 3 is Extraction and Verification, Section 4 is Post Processing, and Section 5 is Source Facsimiles when included. For a level 1 tree index, Section 2 remains Book Structure as specified in Section 3.1.2.
- 3.2.3 Let `id_i` be the database ID automatically generated by the SQL library. Keep it distinct from `SI_ID`, the filename-derived document index in the form `<hash-32>-<unique-sku>-<date-stamp>-<category-description>-<sub-index>-<random-number>`.
- 3.2.4 Store each subsection of Abstract as its own addressable entry. Store Sections 2, 3, and 4 as their own Markdown-style entries. The entry numbers below identify the mapping, not additional automatically generated database IDs.

Apply this map to version 4.0.0 records only. In version 3.0.9, `SI_Section_1_3` contains the abstract. When converting a record, map the existing Section 1 entries by heading, not by position, and populate Scientific Classification separately.

| Entry | SQL Label | Content |
| --- | --- | --- |
| 0 | `id_i` | Database ID automatically generated by the SQL library. |
| 1 | `SI_ID` | Filename-derived document index, without the `.md` extension. |
| 2 | `SI_Section_1_1` | Title. |
| 3 | `SI_Section_1_2` | Keywords. |
| 4 | `SI_Section_1_3` | Scientific Classification, as specified in Section 2.2.3. |
| 5 | `SI_Section_1_4` | Abstract. |
| 6 | `SI_Section_1_5` | Outgoing Local Map, including Source Map and Content Map. |
| 7 | `SI_Section_1_6` | Incoming Local Map, including Source Map and Content Map. |
| 8 | `SI_Section_1_7` | References. |
| 9 | `SI_Section_1_8` | Key Data and Mathematical Equations. |
| 10 | `SI_Section_1_9` | Table of Contents. |
| 11 | `SI_Section_1_10_1` | Version Log, Scientific Infrastructure Version |
| 12 | `SI_Section_1_10_2` | Version Log, including document versions and changes. |
| 13 | `SI_Section_2` | Section 2 Source Extraction, with Markdown-style content; for textbooks, the original extraction. For a level 1 tree index, Book Structure. |
| 14 | `SI_Section_3` | Section 3 Extraction and Verification. |
| 15 | `SI_Section_4` | Section 4 Post Processing, retaining summarized AI-generated content from each run. |
| 16 | `SI_Section_5_1` | IF CASE == Textbook: Source Facsimiles Subsection 5.1, containing the relative source-file address and page-number ranges. |
| 17 | `SI_Section_5_2` | IF CASE == Textbook: Source Facsimiles Subsection 5.2, containing the combined `source_facsimiles.md` and PNG screenshots as a BLOB; may be empty. |

- 3.2.5 For PDFs and other sources using SQL source facsimiles, use the same `SI_Section_5_1` and `SI_Section_5_2` entries according to Section 2.4.3.


# 4. Construction Procedure
(This section should in principle include only the steps, but not the requirements, but do not change any code yet because of this stentence.)

## 4.1. General Steps

The numbered steps organize general activities, not a fixed sequential order. Apply conditional branches only when their stated case is triggered. Follow dependencies, such as reviewing the source before creating documents and preparing page images before inserting image links, and revisit activities when corrections are needed. Select SQLite storage under Section 3.2 by preference, or Markdown files when that storage method is used.

### 4.1.1. Review the Source and Plan the Structure

- 4.1.1.1 Identify the source material (textbook, PDF, or other sources).
- 4.1.1.2 Verify the available source identifier and edition information. Record missing or uncertain information rather than inventing an ISBN, DOI, or arXiv identifier.
- 4.1.1.3 Briefly review the source's structure and content before creating SI documents to ensure that all relevant sections, subsections, and subsubsections, are captured.
  - 4.1.1.3.1 (IF CASE == Textbook) Use the textbook's table of contents to identify sections, subsections, and subsubsections. Follow the source's natural depth; not every topic requires an independent Markdown file.
  - 4.1.1.3.2 If a subsection or subsubsection is unavailable or unsuitable as an independent file, retain the relevant content in the higher-level section's file. Preserve source coverage and reflect the grouping in the book index when one is used.

### 4.1.2. Prepare the Source Reference

- 4.1.2.1 Consider if the Source Facsimiles Section is needed for the current document.
  - 4.1.2.1.1 (IF CASE == Source Facsimiles) Prepare the PNG page images and source-page references before inserting image links, following Section 2.4.
    - 4.1.2.1.1.1 For Markdown storage, store the page images in `source_pages/` alongside the associated Markdown files. For SQLite storage, prepare the integrated BLOB described in Section 2.4.3. Include all source pages, including covers, front matter, and back matter.
    - 4.1.2.1.1.2 Keep source-page numbering consistent so each document can display its relevant pages in source order.

### 4.1.3. Create the Documents (Section 1 Structure; Subsections 1.1 and 1.7)

- 4.1.3.1 Create the planned content records in the book's `corpus.sqlite` using the map in Section 3.2, or create Markdown files when that storage method is used. Apply the filename-derived index conventions in Section 2.1 in either case.
- 4.1.3.2 Initialize Section 1 of each content file according to Section 2.2 and populate Subsections 1.1 (Title) and 1.7 (References).
- 4.1.3.3 (IF CASE == Textbook AND level 1 tree index is used) Create the Data Structure documents in the selected storage method.
  - 4.1.3.3.1 Create the special index in Section 3.1 using `CD_level_1_tree_reference` and `index_0` as the category-description and sub-index fields, respectively.
  - 4.1.3.3.2 Initialize Section 1 of the index according to Section 2.2 and populate Subsections 1.1 (Title) and 1.7 (References).
  - 4.1.3.3.3 In Section 2 of the index, provide the Book Structure. List and link every associated content Markdown file with its available section, subsection, and subsubsection titles and hierarchy, in table-of-contents order. Do not list the index as its own content entry.

### 4.1.4. Populate the Documents (Source Content; Subsections 1.2, 1.3, 1.4, 1.8, 1.9, and 1.10)

- 4.1.4.1 Populate content Section 2 with the appropriate source extraction and complete Subsections 1.2 (Keywords), 1.3 (Scientific Classification), 1.4 (Abstract), 1.9 (Table of Contents), and 1.10 (Version Log). For a level 1 tree index, retain Book Structure in Section 2.
- 4.1.4.2 Populate Subsection 1.8 with the appropriate key data and equations, following Section 2.3.
- 4.1.4.3 (IF CASE == Source Facsimiles) Add Source Facsimiles as content Section 5 at the end of the document and note it in Subsection 1.7 (References).
  - 4.1.4.3.1 Display only the pages relevant to that document, sequentially, with the page number and source reference immediately before each image.
  - 4.1.4.3.2 (IF CASE == Markdown storage) Link the corresponding source-page PNG files from `source_pages/`.
  - 4.1.4.3.3 (IF CASE == SQLite storage) Populate `SI_Section_5_1` and, when included, the `SI_Section_5_2` BLOB according to Section 2.4.3.
- 4.1.4.4 Populate content Section 3 with extraction and verification details for the source facsimiles according to Section 2.5.
- 4.1.4.5 Populate content Section 4 with the current run's summarized AI-generated content, preserving the summaries from previous runs according to Section 2.6.

### 4.1.5. Establish the Local Maps (Subsections 1.5 and 1.6)

- 4.1.5.1 In Subsection 1.5 (Outgoing Local Map), link to the documents that the current document points to, as specified in Section 2.2.
- 4.1.5.2 In Subsection 1.6 (Incoming Local Map), link to the documents that point to the current document, as specified in Section 2.2.
- 4.1.5.3 (IF CASE == Textbook) Add the source-structure links specified in Section 2.2.11.
- 4.1.5.4 Add other relevant document links to the appropriate local map as needed.

### 4.1.6. Verify and Validate the Documents

- 4.1.6.1 Verify that the content, key data, equations, and references in each SI document correspond to the source material.
- 4.1.6.2 Validate filenames or `SI_ID` indexes, Section 1 fields, text and equation formatting, and local maps against Sections 2.1, 2.2, and 2.3. Check classification values against the references in Section 2.2.3 and local document links against the intended files or SQL records.
- 4.1.6.3 (IF CASE == Source Facsimiles) Check the linked images, page numbers, source references, and page order against the source and Section 2.4.
- 4.1.6.4 (IF CASE == Textbook) Check the document hierarchy against the textbook's table of contents. When a level 1 tree index is used, check its entries against the associated Markdown files and Section 3.1.
- 4.1.6.5 Correct any errors found and repeat the affected checks.
- 4.1.6.6 Verify content Sections 3 and 4 against Sections 2.5 and 2.6. For SQLite storage, also validate the section-to-entry mapping in Section 3.2 and the source-reference and BLOB entries against Section 2.4.3.


# 5. Tools

Construct tools only when the user specifically requests their construction and explicitly double-confirms that request in the prompt. Describing tools in this protocol does not authorize their construction. Implement any authorized tools in Rust.

## 5.1. Utility Tools

- 5.1.1 Provide search tools for SI documents and their entries in SQLite or Markdown storage.
- 5.1.2 Provide tools for changing document entries, including local-map entries.

## 5.2. Local Graph Construction

- 5.2.1 Construct the local graph from the SI documents' Outgoing Local Maps (Subsection 1.5) and Incoming Local Maps (Subsection 1.6), whether stored as SQLite entries or Markdown files. Represent documents as nodes and source-to-target links as directed edges.
- 5.2.2 From these local maps, construct level 1, level 2, and level 3 tree graphs.

## 5.3. Lean 4 Support

- 5.3.1 Potential integration: Rust tools may interface with Lean 4 for automated proof support and proof checking.