#!/usr/bin/env python3
"""Convert the official ICSC job classification materials to JSON.

Inputs stored in this folder:
  * ``icsc_job_classification.html`` - ICSC "Job Classification & Evaluation" page
    (Article 13, Master Standard / Tier I description, list of Tier II benchmarks).
  * ``icsc_classification_manual_introduction.pdf`` - introduction to the
    Classification Manual (Vol. II) describing the Master Standard and Tier II
    standards.
  * ``icsc_tier2_hrm.pdf`` - ICSC Tier II standard for Human Resources Management
    specialists. It illustrates the application of the ICSC Master Standard
    (six major factors, fifteen elements) to a specific field of work and
    provides grade level descriptions and factor-by-factor rating rationales.

Output: ``icsc_master_standard.json`` next to this script.

Required package: ``pypdf`` (available in the conda ``pytorch_env`` environment).
Usage:
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe convert_icsc.py
"""

from __future__ import annotations

import hashlib
import html as html_lib
import json
import re
from pathlib import Path

from pypdf import PdfReader

HERE = Path(__file__).resolve().parent
HTML_INPUT = HERE / "icsc_job_classification.html"
INTRO_INPUT = HERE / "icsc_classification_manual_introduction.pdf"
HRM_INPUT = HERE / "icsc_tier2_hrm.pdf"
OUTPUT = HERE / "icsc_master_standard.json"

PAGE_URL = "https://icsc.un.org/Home/JobClassification"
INTRO_URL = "https://icsc.un.org/Resources/HRPD/JobEvaluation/Introduction.pdf"
HRM_URL = "https://icsc.un.org/Resources/HRPD/JobEvaluation/HRM.pdf"


def sha256_of(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def strip_html(fragment: str) -> str:
    text = re.sub(r"<script\b.*?</script>", " ", fragment, flags=re.S | re.I)
    text = re.sub(r"<style\b.*?</style>", " ", text, flags=re.S | re.I)
    text = re.sub(r"<[^>]+>", " ", text)
    text = html_lib.unescape(text)
    text = text.replace("\xa0", " ")
    return re.sub(r"\s+", " ", text).strip()


def clean_text(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


# --------------------------------------------------------------------------- #
# Job Classification HTML page
# --------------------------------------------------------------------------- #
def parse_page(html: str) -> dict:
    page_text = strip_html(html)

    start = page_text.find("Article 13 of the statute")
    end_marker = "Benchmark jobs for professional and higher categories"
    end = page_text.find(end_marker)
    if start == -1:
        raise SystemExit("Could not find the Article 13 section in the ICSC page")
    framework_text = (
        page_text[start:end].strip() if end != -1 else page_text[start:].strip()
    )

    # Extract the Article 13 quote.
    art_match = re.search(
        r"Article 13 of the statute of the International Civil Service Commission "
        r"provides that:\s*\"(.*?)\"",
        framework_text,
        flags=re.IGNORECASE | re.S,
    )
    article_13 = art_match.group(1).strip() if art_match else None

    # Extract Tier II benchmark links.
    benchmarks: list[dict] = []
    seen_urls: set[str] = set()
    for m in re.finditer(
        r"<a\b[^>]*href=[\"']([^\"']+)[\"'][^>]*>(.*?)</a>",
        html,
        flags=re.S | re.I,
    ):
        href = m.group(1)
        if "JobEvaluation" not in href or ".pdf" not in href.lower():
            continue
        label = strip_html(m.group(2))
        if not label:
            continue
        url = (
            href
            if href.startswith("http")
            else ("https://icsc.un.org" + href if href.startswith("/") else href)
        )
        url_clean = url.split("?")[0]
        if url_clean in seen_urls:
            continue
        seen_urls.add(url_clean)
        benchmarks.append({"label": label, "url": url_clean})

    return {
        "framework_text": framework_text,
        "article_13": article_13,
        "benchmarks": benchmarks,
    }


# --------------------------------------------------------------------------- #
# PDF text helpers
# --------------------------------------------------------------------------- #
def read_pdf_pages(path: Path) -> list[str]:
    reader = PdfReader(str(path))
    pages = []
    for page in reader.pages:
        text = page.extract_text() or ""
        text = text.encode("utf-8", "replace").decode("utf-8")
        pages.append(text)
    return pages


def is_page_decoration(line: str) -> bool:
    if not line.strip():
        return True
    if re.fullmatch(r"[_\s\-–—]+", line):
        return True
    if line.startswith("ICSC Human resources management specialists"):
        return True
    if re.match(r"Job Classification Manual\s+Page\s+\d+\s+of\s+\d+", line):
        return True
    if line.strip() == "Vol. II":
        return True
    return False


# --------------------------------------------------------------------------- #
# Tier II HRM standard (illustrates the ICSC Master Standard)
# --------------------------------------------------------------------------- #
GRADE_RE = re.compile(r"^([PD]-\d+)\s+GRADE LEVEL$")
ALT_RE = re.compile(r"^Alternative\s+([A-Z])\s*[-–]\s*(.+)$")
SECTION_A_RE = re.compile(r"^A\.\s*Description of typical duties$", re.IGNORECASE)
SECTION_B_RE = re.compile(r"^B\.\s*Factor rating rationales$", re.IGNORECASE)
FACTOR_RE = re.compile(r"^(I|II|III|IV|V|VI)\.\s+([A-Z][A-Z /\-]+)$")
ELEMENT_RE = re.compile(r"^([HVD])\.\s+(.+)$")
SCOPE_RE = re.compile(r"^(Internal|External)$")


def parse_tier2(path: Path) -> dict:
    raw_lines: list[tuple[int, str]] = []
    for page_no, text in enumerate(read_pdf_pages(path), start=1):
        for raw_line in text.split("\n"):
            line = clean_text(raw_line)
            if is_page_decoration(line):
                continue
            raw_lines.append((page_no, line))

    grade_entries: list[dict] = []
    cur_grade: dict | None = None
    section: str | None = None
    cur_factor: dict | None = None
    cur_scope: str | None = None
    cur_rationale: dict | None = None
    buf: list[str] = []

    def flush() -> None:
        nonlocal buf
        if not buf:
            return
        text = clean_text(" ".join(buf))
        buf = []
        if not text or cur_grade is None:
            return
        if section == "title":
            cur_grade["_title_lines"].append(text)
        elif section == "duties":
            cur_grade["_duty_lines"].append(text)
        elif section == "rationales" and cur_rationale is not None:
            cur_rationale["_lines"].append(text)

    for page_no, line in raw_lines:
        m_grade = GRADE_RE.match(line)
        if m_grade:
            flush()
            if cur_grade is not None:
                grade_entries.append(cur_grade)
            cur_grade = {
                "grade": m_grade.group(1),
                "alternative": None,
                "title": None,
                "_title_lines": [],
                "_duty_lines": [],
                "typical_duties": None,
                "typical_duties_items": [],
                "factor_rationales": [],
                "source_pages": [page_no],
            }
            section = "title"
            cur_factor = None
            cur_scope = None
            cur_rationale = None
            continue

        if cur_grade is None:
            continue

        m_alt = ALT_RE.match(line)
        if m_alt and section == "title":
            flush()
            cur_grade["alternative"] = {
                "code": m_alt.group(1),
                "name": m_alt.group(2).strip(),
            }
            continue

        if SECTION_A_RE.match(line):
            flush()
            section = "duties"
            cur_rationale = None
            continue
        if SECTION_B_RE.match(line):
            flush()
            section = "rationales"
            cur_rationale = None
            continue

        if section == "rationales":
            m_scope = SCOPE_RE.match(line)
            if m_scope:
                flush()
                cur_scope = m_scope.group(1)
                cur_rationale = None
                continue

            m_factor = FACTOR_RE.match(line)
            if m_factor:
                flush()
                cur_factor = {
                    "roman": m_factor.group(1),
                    "name_upper": m_factor.group(2).strip(),
                }
                cur_scope = None
                cur_rationale = None
                continue

            m_element = ELEMENT_RE.match(line)
            if m_element and cur_factor is not None:
                # Avoid mistaking factor headings ("V. SUPERVISORY RESPONSIBILITY")
                # for elements: factor headings are uppercase and handled above,
                # and element titles are mixed case.
                elem_name = m_element.group(2).strip()
                if elem_name.isupper():
                    pass
                else:
                    flush()
                    cur_rationale = {
                        "factor_roman": cur_factor["roman"],
                        "factor_name": cur_factor["name_upper"],
                        "scope": cur_scope,
                        "element_code": m_element.group(1),
                        "element_name": elem_name,
                        "rationale": None,
                        "_lines": [],
                    }
                    cur_grade["factor_rationales"].append(cur_rationale)
                    continue

        # Content line for the current section.
        buf.append(line)

    flush()
    if cur_grade is not None:
        grade_entries.append(cur_grade)

    # Finalise grade entries.
    grades: list[dict] = []
    for g in grade_entries:
        title = clean_text(" ".join(g["_title_lines"])) or None
        duties_raw = clean_text(" ".join(g["_duty_lines"])) or None
        intro = None
        items: list[str] = []
        if duties_raw:
            if "•" in duties_raw:
                parts = [p.strip() for p in duties_raw.split("•")]
                intro = parts[0].strip() or None
                items = [clean_text(p) for p in parts[1:] if p.strip()]
            else:
                intro = duties_raw
        rationales = []
        for r in g["factor_rationales"]:
            rationales.append(
                {
                    "factor_roman": r["factor_roman"],
                    "factor_name": r["factor_name"].capitalize(),
                    "scope": r["scope"],
                    "element_code": r["element_code"],
                    "element_name": r["element_name"],
                    "rationale": clean_text(" ".join(r["_lines"])) or None,
                }
            )
        grades.append(
            {
                "grade": g["grade"],
                "alternative": g["alternative"],
                "title": title,
                "typical_duties_intro": intro,
                "typical_duties_items": items,
                "factor_rationales": rationales,
                "source_pages": g["source_pages"],
            }
        )

    # Build the canonical Master Standard factor / element structure from the
    # first grade entry (P-1), which contains the complete six-factor / fifteen-
    # element framework. Other grade entries may use slight wording variants
    # (e.g. "Practical experience" vs "Practical experience required").
    factors: list[dict] = []
    factor_index: dict[str, dict] = {}
    element_index: dict[tuple[str, str, str], dict] = {}
    if grades:
        for r in grades[0]["factor_rationales"]:
            key = r["factor_roman"]
            factor = factor_index.get(key)
            if factor is None:
                factor = {
                    "roman": r["factor_roman"],
                    "name": r["factor_name"],
                    "elements": [],
                }
                factor_index[key] = factor
                factors.append(factor)
            ekey = (key, r["scope"] or "", r["element_code"])
            if ekey not in element_index:
                element = {
                    "code": r["element_code"],
                    "name": r["element_name"],
                }
                if r["scope"]:
                    element["scope"] = r["scope"]
                element_index[ekey] = element
                factor["elements"].append(element)

    return {"grades": grades, "factors": factors}


def main() -> None:
    for p in (HTML_INPUT, INTRO_INPUT, HRM_INPUT):
        if not p.exists():
            raise SystemExit(f"Missing input file: {p}")

    page = parse_page(HTML_INPUT.read_bytes().decode("utf-8", errors="replace"))
    tier2 = parse_tier2(HRM_INPUT)

    intro_pages = read_pdf_pages(INTRO_INPUT)
    intro_text = clean_text(" ".join(intro_pages))

    result = {
        "standard": "UN ICSC Master Standard (Tier I) - ICSC job classification system",
        "authority": "International Civil Service Commission (ICSC)",
        "sources": [
            {
                "role": "ICSC Job Classification & Evaluation page",
                "file": HTML_INPUT.name,
                "url": PAGE_URL,
                "sha256": sha256_of(HTML_INPUT),
            },
            {
                "role": "Classification Manual (Vol. II) introduction",
                "file": INTRO_INPUT.name,
                "url": INTRO_URL,
                "sha256": sha256_of(INTRO_INPUT),
            },
            {
                "role": (
                    "Tier II standard (Human resources management specialists) "
                    "applying the Master Standard"
                ),
                "file": HRM_INPUT.name,
                "url": HRM_URL,
                "sha256": sha256_of(HRM_INPUT),
            },
        ],
        "generated_by": Path(__file__).name,
        "notes": (
            "The complete ICSC Master Standard (Classification Manual Volume I) is "
            "not posted publicly on icsc.un.org. The official public materials "
            "downloaded here are the ICSC Job Classification & Evaluation page, the "
            "Classification Manual introduction, and the published Tier II standard "
            "for Human Resources Management specialists, which explicitly applies "
            "the Master Standard (six major factors / 15 elements) and provides "
            "grade-level descriptions and factor-by-factor rating rationales."
        ),
        "framework": {
            "description": page["framework_text"],
            "article_13": page["article_13"],
            "master_standard": {
                "also_known_as": "Tier I",
                "promulgated": "July 1981",
                "method": "point-factor rating evaluation plan",
                "major_factors": 6,
                "elements": 15,
            },
            "tier_ii_benchmarks": page["benchmarks"],
        },
        "classification_manual_introduction": intro_text,
        "master_standard": {
            "factors": tier2["factors"],
            "factor_count": len(tier2["factors"]),
            "element_count": sum(len(f["elements"]) for f in tier2["factors"]),
        },
        "grade_levels": tier2["grades"],
    }

    OUTPUT.write_text(
        json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"Wrote {OUTPUT}")
    print("factors:", [(f["roman"], f["name"], len(f["elements"])) for f in tier2["factors"]])
    print("element count:", result["master_standard"]["element_count"])
    print(
        "grade levels:",
        [
            (g["grade"], g["alternative"]["code"] if g["alternative"] else None,
             len(g["factor_rationales"]))
            for g in tier2["grades"]
        ],
    )
    print("benchmarks:", [b["label"] for b in page["benchmarks"]])


if __name__ == "__main__":
    main()
