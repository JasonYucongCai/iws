# SI Protocol — Knowledge and Competency Standards

**Location:** `IWS_Kernel/SI_protocol/Standards`
**Documented:** 2026-12-29
**Purpose:** Official reference standards for classifying *knowledge complexity / proficiency* (not occupations or fields of study), together with the scripts that convert the downloaded official materials into machine-readable JSON.

All files created or modified for this task are inside `IWS_Kernel/SI_protocol/Standards`. No code outside this folder was changed.

---

## 1. Why these standards

The classification distinguishes different families of international standards:

| Family | What it classifies | Examples |
|---|---|---|
| Economic activities | What an organization does | ISIC (UN) |
| Education programmes / fields | What someone studied (level / field) | ISCED 2011, ISCED-F 2013, NCES CIP 2020 |
| Occupations | What kind of work someone performs | ISCO |
| Knowledge / competency frameworks | What someone must know and how well they must be able to apply it | **EQF, Bloom's Taxonomy, ESCO, UN ICSC Master Standard** |

For classifying **knowledge complexity / proficiency** (for AI agent instructions, benchmarks, and token-based "pay tie"), the fourth family is the relevant one. ISCED-F 2013 and NCES CIP 2020 are kept alongside them because they supply the **knowledge domain** (subject-matter) axis: ISCED-F 2013 is the international (UNESCO) field-of-education classification, while NCES CIP 2020 is the U.S. National Center for Education Statistics classification of instructional programs (fields of study), which provides detailed program definitions for U.S. postsecondary programmes.

> Knowledge difficulty is not the same as job seniority, educational attainment, or salary. A classification should keep the dimensions independent.

### 1.1 Recommended independent dimensions

| Dimension | What it measures | Suitable reference |
|---|---|---|
| Knowledge level | Depth and complexity | **EQF** |
| Cognitive difficulty | Intellectual operation required | **Bloom's Taxonomy** |
| Knowledge domain | Subject matter | **UNESCO ISCED-F 2013** / **NCES CIP 2020** (U.S.) |
| Competency | Ability to apply knowledge | **EQF / ESCO** |
| Job responsibility | Scope, judgment and accountability | **UN ICSC Master Standard** |
| Evaluation difficulty | How challenging a task is | Custom benchmark scale (to be defined) |

**Recommendation recorded from the design discussion:** rather than adopting an education classification directly, design a new *Knowledge Complexity Classification (KCC)* inspired by EQF and Bloom's Taxonomy. That gives a consistent scale for AI instructions (Category), task benchmarking (Benchmark), and computational pricing (Pay Tie).

### 1.2 Simplified eight-level knowledge scale (derived from EQF; **not** official EQF wording)

| Level | Knowledge complexity | Typical cognitive demand |
|---|---|---|
| 1 | Basic | Recognize |
| 2 | Elementary | Understand basic facts |
| 3 | Intermediate | Apply established procedures |
| 4 | Broad | Solve specific problems |
| 5 | Specialized | Solve abstract problems |
| 6 | Advanced | Analyze complex problems |
| 7 | Highly specialized | Research and integrate disciplines |
| 8 | Frontier | Create or redefine knowledge |

The official EQF evaluates three dimensions separately: **Knowledge**, **Skills**, and **Responsibility and autonomy** (see `EQF/eqf_levels.json`).

---

## 2. Folder layout

```
IWS_Kernel/SI_protocol/Standards/
├── Standards.md                          (this file)
├── ISCED-F 2013/
│   ├── international-standard-classification-of-education-...-2015-en.pdf   (source)
│   ├── convert_isced_f_2013.py
│   └── isced_f_2013.json
├── NCES CIP 2020/
│   ├── CIPCode2020.csv                                                        (source)
│   ├── Crosswalk2010to2020.csv                                                (source)
│   ├── 2020_CIP_Introduction.pdf                                              (source)
│   ├── CIP2020_SOC2018_Crosswalk.xlsx                                         (source)
│   ├── convert_nces_cip_2020.py
│   └── nces_cip_2020.json
├── EQF/
│   ├── eqf_description_eight_levels.html                                     (source)
│   ├── convert_eqf.py
│   └── eqf_levels.json
├── BloomsTaxonomy/
│   ├── blooms_taxonomy_vanderbilt_1956.pdf                                   (source)
│   ├── blooms_taxonomy_revised_utah.html                                     (source)
│   ├── convert_blooms_taxonomy.py
│   └── blooms_taxonomy.json
├── ESCO/
│   ├── esco_knowledge_api_raw.json                                           (raw API download)
│   ├── convert_esco.py
│   └── esco_knowledge_concepts.json
└── ICSC/
    ├── icsc_job_classification.html                                          (source)
    ├── icsc_classification_manual_introduction.pdf                           (source)
    ├── icsc_tier2_hrm.pdf                                                    (source)
    ├── convert_icsc.py
    └── icsc_master_standard.json
```

---

## 3. Downloaded official materials

All downloads were performed on **2026-12-29**. SHA-256 digests are in §8.

### 3.1 ISCED-F 2013 — `ISCED-F 2013/`

| File | Source |
|---|---|
| `international-standard-classification-of-education-fields-of-education-and-training-2013-detailed-field-descriptions-2015-en.pdf` | https://www.uis.unesco.org/sites/default/files/medias/fichiers/2025/04/international-standard-classification-of-education-fields-of-education-and-training-2013-detailed-field-descriptions-2015-en.pdf |

UNESCO Institute for Statistics (UIS), *ISCED-F 2013 — Detailed field descriptions* (2015 edition, 96 pages). Already present in the folder; used as the source for `isced_f_2013.json`.

### 3.2 European Qualifications Framework (EQF) — `EQF/`

| File | Source |
|---|---|
| `eqf_description_eight_levels.html` | https://europass.europa.eu/en/description-eight-eqf-levels |

Official European Union / Europass page *"Description of the eight EQF levels"*. Contains the eight level descriptors (Knowledge / Skills / Responsibility and autonomy) and the definitions of the three dimensions.

> The legal reference is the Council Recommendation of 22 May 2017 on the European Qualifications Framework for lifelong learning (CELEX:32017H0615(01)). During this run EUR-Lex returned HTTP 202 (empty body) to automated requests, so the official Europass page was used.

### 3.3 Bloom's Taxonomy — `BloomsTaxonomy/`

Bloom's Taxonomy has **no single official standards body**. Two authoritative institutional sources are stored:

| File | Source | Used for |
|---|---|---|
| `blooms_taxonomy_vanderbilt_1956.pdf` | https://cft.vanderbilt.edu/wp-content/uploads/sites/59/Blooms-Taxonomy.pdf | Original 1956 six-level taxonomy with representative verbs (Vanderbilt University Center for Teaching) |
| `blooms_taxonomy_revised_utah.html` | https://cte.utah.edu/instructor-education/Blooms-Taxonomy.php | Revised 2001 six-level taxonomy with descriptions, verbs, sample objectives, discussion questions, and the four knowledge types (University of Utah Center for Teaching Excellence) |

### 3.4 ESCO — `ESCO/`

| File | Source |
|---|---|
| `esco_knowledge_api_raw.json` | Official ESCO REST API — https://ec.europa.eu/esco/api (endpoint `/search`) |

The ESCO dataset download portal (https://esco.ec.europa.eu/en/use-esco/download) requires an e-mail registration, so the **official ESCO REST API** was used. The script enumerates all ESCO skills (`type=skill`, 13,485 skills at retrieval time) and keeps those whose skill type is **knowledge** (`http://data.europa.eu/esco/skill-type/knowledge`). All language labels returned by the API are preserved in each record.

### 3.5 UN ICSC Master Standard — `ICSC/`

| File | Source | Role |
|---|---|---|
| `icsc_job_classification.html` | https://icsc.un.org/Home/JobClassification | Official ICSC "Job Classification & Evaluation" page: Article 13 quote, Master Standard (Tier I) description, list of Tier II benchmarks |
| `icsc_classification_manual_introduction.pdf` | https://icsc.un.org/Resources/HRPD/JobEvaluation/Introduction.pdf | Introduction to the Classification Manual (Vol. II); describes Tier I / Tier II standards |
| `icsc_tier2_hrm.pdf` | https://icsc.un.org/Resources/HRPD/JobEvaluation/HRM.pdf | Tier II standard for Human Resources Management specialists, illustrating the Master Standard: six major factors / 15 elements, grade-level duties, factor-by-factor rating rationales |

> The complete ICSC Master Standard (Classification Manual Volume I) is **not publicly posted** on `icsc.un.org` (the e-Library requires sign-in and the Job Evaluation system `jce.unicsc.org` requires credentials). The official public materials above are used instead; the Tier II standard explicitly applies the Master Standard to a field of work.

### 3.6 NCES CIP 2020 — `NCES CIP 2020/`

| File | Source | Role |
|---|---|---|
| `CIPCode2020.csv` | https://nces.ed.gov/ipeds/cipcode/Files/CIPCode2020.csv | Complete CIP 2020 code list: 2-, 4- and 6-digit series with titles, definitions, action, text-change flag, cross-references and examples |
| `Crosswalk2010to2020.csv` | https://nces.ed.gov/ipeds/cipcode/Files/Crosswalk2010to2020.csv | Official CIP 2010 → CIP 2020 crosswalk |
| `2020_CIP_Introduction.pdf` | https://nces.ed.gov/ipeds/cipcode/Files/2020_CIP_Introduction.pdf | Official Introduction to CIP-2020: purpose and the three-level taxonomy (two-digit, four-digit, six-digit series) |
| `CIP2020_SOC2018_Crosswalk.xlsx` | https://nces.ed.gov/ipeds/cipcode/Files/CIP2020_SOC2018_Crosswalk.xlsx | Official CIP 2020 to SOC 2018 crosswalk |

The CIP User Website (https://nces.ed.gov/ipeds/cipcode/) publishes the 2020 edition electronically. The Classification of Instructional Programs (CIP) is the U.S. Department of Education's National Center for Education Statistics (NCES) classification of instructional programs (fields of study and program completions); it complements ISCED-F 2013 on the knowledge-domain axis for U.S. programmes.

---

## 4. Conversion scripts

Each folder contains one converter script that reads the downloaded material(s) in that folder and writes a JSON file in the same subfolder. All scripts run with the available conda environment `pytorch_env`.

| Folder | Script | Input(s) | Output | Third-party package |
|---|---|---|---|---|
| `ISCED-F 2013/` | `convert_isced_f_2013.py` | ISCED-F PDF | `isced_f_2013.json` | `pypdf` |
| `EQF/` | `convert_eqf.py` | `eqf_description_eight_levels.html` | `eqf_levels.json` | none (stdlib) |
| `BloomsTaxonomy/` | `convert_blooms_taxonomy.py` | Vanderbilt PDF + Utah HTML | `blooms_taxonomy.json` | `pypdf` |
| `ESCO/` | `convert_esco.py` | `esco_knowledge_api_raw.json` (or `--download` via ESCO API) | `esco_knowledge_concepts.json` | `requests` |
| `ICSC/` | `convert_icsc.py` | Job Classification HTML + Introduction PDF + Tier II HRM PDF | `icsc_master_standard.json` | `pypdf` |
| `NCES CIP 2020/` | `convert_nces_cip_2020.py` | `CIPCode2020.csv` + `Crosswalk2010to2020.csv` (+ recorded SHA-256 of the PDF/XLSX) | `nces_cip_2020.json` | none (stdlib) |

### 4.1 Run commands (PowerShell)

```powershell
$py = "C:\Users\xuanh\anaconda3\envs\pytorch_env\python.exe"

& $py "d:\20261016 Information Welfare System\IWS_Kernel\SI_protocol\Standards\ISCED-F 2013\convert_isced_f_2013.py"
& $py "d:\20261016 Information Welfare System\IWS_Kernel\SI_protocol\Standards\EQF\convert_eqf.py"
& $py "d:\20261016 Information Welfare System\IWS_Kernel\SI_protocol\Standards\BloomsTaxonomy\convert_blooms_taxonomy.py"
& $py "d:\20261016 Information Welfare System\IWS_Kernel\SI_protocol\Standards\ESCO\convert_esco.py"
& $py "d:\20261016 Information Welfare System\IWS_Kernel\SI_protocol\Standards\ICSC\convert_icsc.py"
& $py "d:\20261016 Information Welfare System\IWS_Kernel\SI_protocol\Standards\NCES CIP 2020\convert_nces_cip_2020.py"
```

To re-download the ESCO knowledge concepts from the official API before converting:

```powershell
& $py "d:\20261016 Information Welfare System\IWS_Kernel\SI_protocol\Standards\ESCO\convert_esco.py" --download
```

---

## 5. Output JSON summaries

### 5.1 `ISCED-F 2013/isced_f_2013.json`

Classification hierarchy and technical descriptions for ISCED-F 2013.

| Key | Content |
|---|---|
| `standard`, `title`, `authority`, `source` | Metadata (source URL, file name, SHA-256, page count) |
| `counts` | Counts (see below) |
| `broad_fields` | 12 broad fields (codes `00`–`10` + `99` Field unknown), labels, narrow field codes |
| `narrow_fields` | 58 narrow fields (codes ending `0` = not further defined, `9` = not elsewhere classified, `8` = interdisciplinary, etc.), labels, parent broad field, detailed field codes |
| `detailed_fields` | 149 detailed fields (4-digit codes) with label, parent broad/narrow fields, `description`, `classified_here` list, `inclusions`, `exclusions`, `also_classified_here`, `remarks`, `source_pages` |

**Counts**

- Broad fields: **12**
- Narrow fields: **58**
- Detailed fields: **149**
- Detailed fields with prose description: **92**
- "Programmes and qualifications with the following main content are classified here" items: **692**
- The remaining 57 detailed codes are `x x 0` (not further defined) and `x x 9` (not elsewhere classified) / `9999 Field unknown`, which have no prose description in the source PDF.

### 5.2 `EQF/eqf_levels.json`

| Key | Content |
|---|---|
| `standard`, `title`, `authority`, `source` | Metadata |
| `description` | Summary sentence from the official page |
| `descriptor_dimensions` | Definitions of **Knowledge**, **Skills**, **Responsibility and autonomy** |
| `levels` | 8 entries (`level` 1–8), each with `knowledge`, `skills`, `responsibility_and_autonomy` |

### 5.3 `BloomsTaxonomy/blooms_taxonomy.json`

| Key | Content |
|---|---|
| `standard`, `authority`, `sources`, `generated_by` | Metadata (both source files, URLs, SHA-256) |
| `original_1956` | 6 levels (Knowledge, Comprehension, Application, Analysis, Synthesis, Evaluation) with verb lists and summary |
| `revised_2001` | 6 levels (Remember, Understand, Apply, Analyze, Evaluate, Create), each with `description`, `verbs`, `sample_objectives`, `discussion_questions`; plus `knowledge_dimension` (Factual, Conceptual, Procedural, Metacognitive) |

Revised-level verb counts parsed: Remember 29, Understand 29, Apply 38, Analyze 24, Evaluate 29, Create 38.

### 5.4 `ESCO/esco_knowledge_concepts.json`

| Key | Content |
|---|---|
| `standard`, `selected_subset`, `authority`, `source` | Metadata (official ESCO API, raw file, SHA-256, retrieval timestamp) |
| `count` | Number of ESCO knowledge concepts |
| `reuse_level_counts` | Distribution across ESCO reuse levels (transversal / cross-sector / sector-specific / occupation-specific) |
| `concepts` | One entry per knowledge concept: `uri`, `esco_id`, `preferred_label`, `preferred_labels` (all languages), `class`, `skill_type` (`knowledge`), `reuse_level`, `broader_hierarchy_concepts`, `top_concept_in_scheme`, `in_scheme` |

**Counts at retrieval (2026-12-29):** 13,485 ESCO skills scanned → **2,903** knowledge concepts; reuse levels: **transversal 69, cross-sector 960, sector-specific 1,432, occupation-specific 442**.

> The ESCO portal displayed *ESCO v1.2.1 (last update 10/12/2025)* on 2026-12-29. The official ESCO dataset portal requires e-mail registration; the official REST API was used instead.

### 5.5 `ICSC/icsc_master_standard.json`

| Key | Content |
|---|---|
| `standard`, `authority`, `sources`, `notes` | Metadata and explanation of public-source limitation |
| `framework` | Official framing text, Article 13 quotation, Master Standard facts (Tier I, July 1981, point-factor rating plan, six major factors / 15 elements), and the list of Tier II benchmark standards |
| `classification_manual_introduction` | Text of the Classification Manual introduction |
| `master_standard` | `factors` — the canonical six factors and 15 elements; `factor_count` = 6, `element_count` = 15 |
| `grade_levels` | 10 grade-level entries from the HRM Tier II standard: P-1, P-2, P-3, P-4 (Alternative A / B), P-5 (A / B), D-1 (A / B), D-2 — each with `title`, `typical_duties_intro`, `typical_duties_items`, and `factor_rationales` |

**Master Standard factor / element structure extracted from the Tier II HRM standard (P-1 entry):**

| Factor | Elements |
|---|---|
| I. Professional knowledge | H. Theoretical knowledge; V. Practical experience; D. Language knowledge |
| II. Difficulty of work | H. Individual contribution; V. Complexity of work assigned |
| III. Independence of work | H. Guidelines; V. Supervisory controls |
| IV. Work relationships | Internal — H. Skill, V. Importance; External — H. Skill, V. Importance |
| V. Supervisory responsibility | H. Responsibility for support staff; V. Responsibility for Professional staff |
| VI. Impact of work | H. Effect on work; V. Consequences of errors |

**Total: 6 factors, 15 elements.**

> In the downloaded HRM Tier II PDF, **D-1 Alternative A** ends after Factor V; Factor VI (Impact of work) is absent from the source, so that entry has 13 rationales instead of 15. All other grade entries contain the full 15.

### 5.6 `NCES CIP 2020/nces_cip_2020.json`

| Key | Content |
|---|---|
| `standard`, `title`, `authority`, `source` | Metadata (CIP User Website, source files with URLs and SHA-256, retrieval date) |
| `notes` | Source-processing notes (see §6) |
| `counts` | Counts by level, action, cross-references, examples, crosswalk |
| `two_digit_series` | 50 two-digit series (incl. 2 `RESERVED`: 21, 55): `code`, `title`, `definition`, `action`, `text_change`, `four_digit_codes`, `six_digit_count` |
| `four_digit_series` | 473 four-digit series: `code`, `title`, `definition`, `action`, `text_change`, `two_digit_code`, `six_digit_codes` |
| `six_digit_series` | 2,325 six-digit series (specific instructional programs): `code`, `title`, `definition`, `action`, `text_change`, `two_digit_code`, `four_digit_code`, `cross_references` (list of `{code, title}`), `examples` (list of strings) |
| `crosswalk_2010_to_2020` | `description`, `count`, `entries` — 2,699 entries: `cip_2010`, `title_2010`, `action`, `text_change`, `cip_2020`, `title_2020` |

**Counts**

- Two-digit series: **50** (2 `RESERVED`; the CIP 2020 introduction states "There are 48 two-digit series"); by action: 47 "No substantive changes", 3 "New".
- Four-digit series: **473**; Deleted 5, Moved from 4, Moved to 4, New 81, No substantive changes 379.
- Six-digit series: **2,325**; Deleted 7, Moved from 145, Moved to 145, New 460, No substantive changes 1,568.
- Six-digit series with cross-references: **414**; with examples: **480**.
- Crosswalk 2010→2020 entries: **2,699**, of which **544** are new in 2020.

---

## 6. Source notes and limitations

1. **ISCED-F 2013** — The body of the PDF describes 92 detailed fields with prose descriptions; the full code list in Appendix II also includes "not further defined" (`x x 0`) and "not elsewhere classified" (`x x 9`) codes and `9999 Field unknown`, which have no description text. These are included in `detailed_fields` with `description: null`.
2. **EQF** — The official Europass page is an EU official website. The EUR-Lex PDF of the 2017 Council Recommendation was not retrievable by automated client (HTTP 202, empty body) at retrieval time; the legal reference is CELEX:32017H0615(01).
3. **Bloom's Taxonomy** — No single official standard body exists. Institutional sources (Vanderbilt 1956 summary; University of Utah 2001 revision) are used and recorded per source. Source typos are preserved (e.g. "core" for "score", "choose compare", "reproduce state" in the Vanderbilt PDF).
4. **ESCO** — The official dataset download portal requires an e-mail address; the public official ESCO REST API was used. Only skill type `knowledge` concepts are stored in the JSON; the raw API file preserves the full API records (all language labels, URIs, reuse level, broader hierarchy concepts).
5. **ICSC** — The full ICSC Master Standard (Classification Manual Volume I) is not publicly posted. The public official page, manual introduction, and the HRM Tier II standard are used. The Tier II standard is field-specific (Human Resources Management) and uses slight wording variants of the Master Standard element names across grades (preserved faithfully in `grade_levels`). The canonical factor/element list in `master_standard` is taken from the first complete grade entry (P-1).
6. **NCES CIP 2020** — The official NCES CIP User Website publishes the 2020 CIP electronically (no printed edition). The CSV stores codes inside Excel formula wrappers (`="01.0101"`), which the converter strips. Titles are published with a trailing full stop; the converter removes one trailing full stop for `title` and keeps the original string in `title_source`. Definitions and actions are verbatim apart from whitespace normalisation. Deleted and moved codes remain in the lists as published, identified by `action`. The two `RESERVED` series (21, 55) are included in the CSV and in the JSON. Cross-references and examples are parsed into structured lists (cross-references from the `code - title` pairs, examples by splitting the `- item` bullets).
7. **PDF text extraction artifacts** — Words may contain extra spaces or be hyphenated inconsistently where the source PDF text layer is imperfect (e.g. "t he", "applica tion"). The converters only normalise whitespace; they do not silently rewrite source wording.

---

## 7. Maintenance

- To refresh a framework, replace the source file in its folder (keep the same filename or update `INPUT` in the script), then re-run that folder's converter.
- For ESCO, run `convert_esco.py --download` to re-download from the official API before conversion.
- Each JSON records source hashes and (for ESCO) the retrieval timestamp.
- All commands assume the conda environment `pytorch_env` (Python with `pypdf` and `requests`).

---

## 8. Appendix — SHA-256 digests

### Downloaded source materials

```
ISCED-F 2013/international-standard-classification-of-education-fields-of-education-and-training-2013-detailed-field-descriptions-2015-en.pdf
  3f463bb91d7ae89f17f12fcbd53d7746db46c81c140e49183518b8d7804e8564
NCES CIP 2020/CIPCode2020.csv
  6cf0882c1f5beb94981d0a1a72285ab5cf633759f45433fb909afbfb6d6b2657
NCES CIP 2020/Crosswalk2010to2020.csv
  3aa75a01b38169b3093f17a15bc3e72d769192ef3fed8935b12215bc4ca087c7
NCES CIP 2020/2020_CIP_Introduction.pdf
  5e8eed04c647ff01aa1c51b4dd9d63d621b6e515947824a5a0c13548418f47d6
NCES CIP 2020/CIP2020_SOC2018_Crosswalk.xlsx
  ba3d59a191b9d977a5c457a66b9348c4f2f7963aafacf72c0b80113b46bf0ab8
EQF/eqf_description_eight_levels.html
  e706a6d6c322a346fcb340ee70435c91910c2ddffc533ee612e1cea715c3569d
BloomsTaxonomy/blooms_taxonomy_vanderbilt_1956.pdf
  ee79637d671af1c148ff8e4e86ca794826faafcbf788af90a5c6821b1579ab10
BloomsTaxonomy/blooms_taxonomy_revised_utah.html
  17030a12637cbc75213565e9d9c5a1f0c4924faec5bce25dfd8964f3d76dc0f6
ESCO/esco_knowledge_api_raw.json
  8c1c68d90a9454a50ee37e383b18f0122b6306121eabf838411e9231302e154d
ICSC/icsc_job_classification.html
  939ffb7cf109428208aeafa32efad0159383c66eae9a67a0ca3b199516666b66
ICSC/icsc_classification_manual_introduction.pdf
  5137170bafa54e74b805ce782d8cad5323cc01c19c06c9fa66b09a3f1c61735b
ICSC/icsc_tier2_hrm.pdf
  eb13283f05707abe177a15d0d93c3873ab1669d3ca4c85e2a21044f2a48186a4
```

### Generated outputs and scripts

```
ISCED-F 2013/isced_f_2013.json
  60258b62743b54b2183c0d21fbacb148832aaa6abe03a740e382eab9e53e1dc0
NCES CIP 2020/nces_cip_2020.json
  7eebf5be8050bc82ea0331021714e155e112fe09f88e8092906086fc61464af4
EQF/eqf_levels.json
  8992d9b81fdab7d027f2f38c0b33d20c303480b2c7ae77ae3472091f30bc01de
BloomsTaxonomy/blooms_taxonomy.json
  d85f2757cd5786dcc1bd8b5f7a475d21cf197b68c5f3be51d91b43333471f31f
ESCO/esco_knowledge_concepts.json
  f243ead501bf1d49cdca7f7143fbb4ff357173eaed4c38c2cd08f0a09642b31b
ICSC/icsc_master_standard.json
  59de71880f0cb9307e5f0e8fcc0a62d4dee275fed44630465dffa4c468163bdf
```
