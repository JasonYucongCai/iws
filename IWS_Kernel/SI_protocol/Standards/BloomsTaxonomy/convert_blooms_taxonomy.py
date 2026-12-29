#!/usr/bin/env python3
"""Convert the Bloom's Taxonomy source documents to JSON.

Inputs stored in this folder:
  * ``blooms_taxonomy_vanderbilt_1956.pdf``  - original (1956) six-level taxonomy
    with representative verbs (Vanderbilt University Center for Teaching PDF).
  * ``blooms_taxonomy_revised_utah.html``    - revised (2001) six-level taxonomy
    with descriptions, verbs, sample objectives and discussion questions
    (University of Utah Center for Teaching Excellence).

Output: ``blooms_taxonomy.json`` next to this script.

Required package: ``pypdf`` for the PDF source.
Usage:
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe convert_blooms_taxonomy.py
"""

from __future__ import annotations

import hashlib
import html as html_lib
import json
import re
from pathlib import Path

from pypdf import PdfReader

HERE = Path(__file__).resolve().parent
PDF_INPUT = HERE / "blooms_taxonomy_vanderbilt_1956.pdf"
HTML_INPUT = HERE / "blooms_taxonomy_revised_utah.html"
OUTPUT = HERE / "blooms_taxonomy.json"

PDF_URL = "https://cft.vanderbilt.edu/wp-content/uploads/sites/59/Blooms-Taxonomy.pdf"
HTML_URL = "https://cte.utah.edu/instructor-education/Blooms-Taxonomy.php"

ORIGINAL_LEVELS = [
    "Knowledge",
    "Comprehension",
    "Application",
    "Analysis",
    "Synthesis",
    "Evaluation",
]
REVISED_LEVELS = [
    "Remember",
    "Understand",
    "Apply",
    "Analyze",
    "Evaluate",
    "Create",
]


def sha256_of(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def strip_tags(fragment: str) -> str:
    text = re.sub(r"<[^>]+>", " ", fragment)
    text = html_lib.unescape(text)
    text = text.replace("\xa0", " ")
    return re.sub(r"\s+", " ", text).strip()


def split_verbs(text: str) -> list[str]:
    verbs = []
    for part in re.split(r"\s*,\s*", text):
        verb = part.strip().strip(".").strip()
        if verb:
            verbs.append(verb)
    return verbs


# --------------------------------------------------------------------------- #
# Original 1956 taxonomy (Vanderbilt PDF)
# --------------------------------------------------------------------------- #
def parse_original(path: Path) -> dict:
    reader = PdfReader(str(path))
    raw_text = " ".join((page.extract_text() or "") for page in reader.pages)
    text = re.sub(r"\s+", " ", raw_text).strip()

    levels: list[dict] = []
    for idx, name in enumerate(ORIGINAL_LEVELS):
        rank = idx + 1
        if idx + 1 < len(ORIGINAL_LEVELS):
            nxt_rank = rank + 1
            nxt_name = ORIGINAL_LEVELS[idx + 1]
            pattern = (
                rf"(?:^|\s){rank}\.\s*{name}\s*:\s*(.*?)"
                rf"(?=\s+{nxt_rank}\.\s*{nxt_name}\s*:)"
            )
        else:
            pattern = rf"(?:^|\s){rank}\.\s*{name}\s*:\s*(.*?)\.(?=\s|$)"
        m = re.search(pattern, text, flags=re.DOTALL | re.IGNORECASE)
        if not m:
            raise SystemExit(f"Could not find original Bloom level {rank} ({name})")
        verbs_text = m.group(1).strip().rstrip(",").strip()
        levels.append(
            {
                "rank": rank,
                "level": name,
                "verbs": split_verbs(verbs_text),
                "verbs_raw": verbs_text,
            }
        )

    if len(levels) != 6:
        raise SystemExit(f"Expected 6 original Bloom levels, parsed {len(levels)}")
    levels.sort(key=lambda lv: lv["rank"])

    intro_match = re.search(
        r"(Bloom found that.*?listed here\.)", text, flags=re.IGNORECASE
    )
    return {
        "levels": levels,
        "summary": intro_match.group(1).strip() if intro_match else None,
    }


# --------------------------------------------------------------------------- #
# Revised 2001 taxonomy (University of Utah HTML table)
# --------------------------------------------------------------------------- #
def parse_revised(path: Path) -> dict:
    html = path.read_bytes().decode("utf-8", errors="replace")

    tables = re.findall(
        r"<table\b[^>]*>.*?</table>", html, flags=re.DOTALL | re.IGNORECASE
    )
    table = next((t for t in tables if "Remember" in t and "Verbs" in t), None)
    if table is None:
        raise SystemExit("Could not find the Bloom's Revised Taxonomy table")

    rows = re.findall(
        r"<tr\b[^>]*>(.*?)</tr>", table, flags=re.DOTALL | re.IGNORECASE
    )
    levels: list[dict] = []
    for row in rows:
        cells = re.findall(
            r"<t[dh]\b[^>]*>(.*?)</t[dh]>", row, flags=re.DOTALL | re.IGNORECASE
        )
        if len(cells) != 3:
            continue
        cell_texts = [strip_tags(c) for c in cells]
        if cell_texts[0].strip().lower() == "level":
            continue  # header row

        # --- level cell: paragraphs (first = level name, rest = description)
        level_paras = [
            strip_tags(p)
            for p in re.findall(
                r"<p\b[^>]*>(.*?)</p>", cells[0], flags=re.DOTALL | re.IGNORECASE
            )
        ]
        if not level_paras:
            continue
        level_name = level_paras[0].strip()
        description = " ".join(p for p in level_paras[1:] if p).strip()

        # --- verbs + sample objectives cell
        verb_paras = [
            strip_tags(p)
            for p in re.findall(
                r"<p\b[^>]*>(.*?)</p>", cells[1], flags=re.DOTALL | re.IGNORECASE
            )
        ]
        verbs_text = " ".join(p for p in verb_paras if p).strip()
        sample_objectives = [
            strip_tags(li)
            for li in re.findall(
                r"<li\b[^>]*>(.*?)</li>", cells[1], flags=re.DOTALL | re.IGNORECASE
            )
        ]

        # --- discussion questions cell
        questions = [
            strip_tags(li)
            for li in re.findall(
                r"<li\b[^>]*>(.*?)</li>", cells[2], flags=re.DOTALL | re.IGNORECASE
            )
        ]

        levels.append(
            {
                "level": level_name,
                "rank": len(levels) + 1,
                "description": description,
                "verbs": split_verbs(verbs_text),
                "verbs_raw": verbs_text,
                "sample_objectives": sample_objectives,
                "discussion_questions": questions,
            }
        )

    if len(levels) != 6:
        raise SystemExit(
            f"Expected 6 revised Bloom levels, parsed {len(levels)}: "
            f"{[lv['level'] for lv in levels]}"
        )

    page_text = strip_tags(html)
    knowledge_types: list[dict] = []
    kt_match = re.search(
        r"four types of knowledge,\s*Factual Knowledge of (.*?),\s*"
        r"Conceptual Knowledge of (.*?),\s*"
        r"Procedural Knowledge of (.*?),\s*and\s*"
        r"Metacognitive Knowledge of (.*?)\.",
        page_text,
        flags=re.IGNORECASE,
    )
    if kt_match:
        for name, desc in zip(
            ["Factual", "Conceptual", "Procedural", "Metacognitive"],
            kt_match.groups(),
        ):
            knowledge_types.append(
                {"type": name, "description": desc.strip().rstrip(".")}
            )

    intro_match = re.search(
        r"(Benjamin Bloom led a team of researchers.*?skills\.)", page_text
    )
    return {
        "levels": levels,
        "knowledge_dimension": knowledge_types,
        "summary": intro_match.group(1).strip() if intro_match else None,
    }


def main() -> None:
    if not PDF_INPUT.exists():
        raise SystemExit(f"Missing input: {PDF_INPUT}")
    if not HTML_INPUT.exists():
        raise SystemExit(f"Missing input: {HTML_INPUT}")

    original = parse_original(PDF_INPUT)
    revised = parse_revised(HTML_INPUT)

    # Sanity check: the revised taxonomy must contain the six canonical verbs.
    revised_names = [lv["level"] for lv in revised["levels"]]
    missing = [n for n in REVISED_LEVELS if n not in revised_names]
    if missing:
        raise SystemExit(f"Revised taxonomy missing levels {missing}: {revised_names}")

    result = {
        "standard": "Bloom's Taxonomy (cognitive domain)",
        "authority": (
            "No official standards body. Original: Bloom et al. (1956). "
            "Revision: Anderson & Krathwohl (2001)."
        ),
        "sources": {
            "original_1956": {
                "file": PDF_INPUT.name,
                "url": PDF_URL,
                "sha256": sha256_of(PDF_INPUT),
                "institution": "Vanderbilt University Center for Teaching",
            },
            "revised_2001": {
                "file": HTML_INPUT.name,
                "url": HTML_URL,
                "sha256": sha256_of(HTML_INPUT),
                "institution": "University of Utah Center for Teaching Excellence",
            },
        },
        "generated_by": Path(__file__).name,
        "original_1956": original,
        "revised_2001": revised,
    }

    OUTPUT.write_text(
        json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"Wrote {OUTPUT}")
    print("original_1956:", [(lv["rank"], lv["level"]) for lv in original["levels"]])
    print(
        "revised_2001:",
        [(lv["rank"], lv["level"], len(lv["verbs"])) for lv in revised["levels"]],
    )
    print("knowledge_dimension:", revised["knowledge_dimension"])


if __name__ == "__main__":
    main()
