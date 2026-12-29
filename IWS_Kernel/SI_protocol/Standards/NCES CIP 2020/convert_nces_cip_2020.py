#!/usr/bin/env python3
"""Convert the official NCES CIP 2020 materials into JSON.

Inputs stored in this folder (all downloaded from the NCES CIP User Website):
  * ``CIPCode2020.csv``             - complete CIP 2020 code list with titles,
    definitions, actions, cross-references and examples (primary source).
  * ``Crosswalk2010to2020.csv``     - official CIP 2010 -> CIP 2020 crosswalk.
  * ``2020_CIP_Introduction.pdf``   - official Introduction to the 2020 CIP
    (structure: two-digit / four-digit / six-digit series).
  * ``CIP2020_SOC2018_Crosswalk.xlsx`` - CIP 2020 to SOC 2018 crosswalk.

Output: ``nces_cip_2020.json`` next to this script.

Standard library only (the PDF/XLSX files are recorded as sources via their
SHA-256; their contents are not re-parsed here).

Usage:
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe convert_nces_cip_2020.py
"""

from __future__ import annotations

import csv
import hashlib
import io
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
CODE_CSV = HERE / "CIPCode2020.csv"
CROSSWALK_CSV = HERE / "Crosswalk2010to2020.csv"
INTRO_PDF = HERE / "2020_CIP_Introduction.pdf"
SOC_XLSX = HERE / "CIP2020_SOC2018_Crosswalk.xlsx"
OUTPUT = HERE / "nces_cip_2020.json"

BASE_URL = "https://nces.ed.gov/ipeds/cipcode/Files/"
FILE_URLS = {
    "CIPCode2020.csv": BASE_URL + "CIPCode2020.csv",
    "Crosswalk2010to2020.csv": BASE_URL + "Crosswalk2010to2020.csv",
    "2020_CIP_Introduction.pdf": BASE_URL + "2020_CIP_Introduction.pdf",
    "CIP2020_SOC2018_Crosswalk.xlsx": BASE_URL + "CIP2020_SOC2018_Crosswalk.xlsx",
}
RETRIEVED = "2026-12-29"

CODE_RE = re.compile(r"^\d{2}(?:\.\d{2}(?:\d{2})?)?$")
CROSSREF_RE = re.compile(r"(\d{2}\.\d{4})\s*[-\u2013]\s*(.*?)(?=,\s*\d{2}\.\d{4}\s*[-\u2013]|$)")


def sha256_of(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def clean(text: str | None) -> str:
    """Collapse whitespace (the source CSV contains double spaces)."""
    return re.sub(r"\s+", " ", (text or "")).strip()


def unbounded_formula(value: str | None) -> str:
    """Strip the Excel ``="..."`` wrapper used by the NCES CSV exports."""
    s = (value or "").strip()
    if s.startswith('="') and s.endswith('"'):
        s = s[2:-1]
    return s.strip()


def strip_trailing_period(title: str) -> str:
    """CIP titles are published with a trailing full stop; drop one trailing '.'."""
    return title[:-1] if title.endswith(".") else title


def read_csv_dicts(path: Path) -> list[dict]:
    raw = path.read_bytes().decode("utf-8-sig")
    reader = csv.reader(io.StringIO(raw))
    rows = list(reader)
    if not rows:
        raise SystemExit(f"Empty CSV: {path}")
    header = [h.lstrip("\ufeff").strip() for h in rows[0]]
    return [dict(zip(header, r)) for r in rows[1:] if any(c.strip() for c in r)]


def parse_cross_references(value: str) -> list[dict]:
    """Parse ``14.0301 - Agricultural Engineering.`` style strings into objects."""
    if not value:
        return []
    refs: list[dict] = []
    for m in CROSSREF_RE.finditer(value):
        code = m.group(1).strip()
        title = strip_trailing_period(clean(m.group(2)))
        if code:
            refs.append({"code": code, "title": title})
    return refs


def parse_examples(value: str) -> list[str]:
    """Parse ``Examples: - A, - B`` into ['A', 'B']."""
    if not value:
        return []
    body = re.sub(r"^Examples:\s*", "", value.strip())
    body = re.sub(r"^-\s*", "", body)
    items = [clean(x) for x in re.split(r",\s*-\s*", body) if clean(x)]
    return [item for item in items if item]


def main() -> None:
    if not CODE_CSV.exists():
        raise SystemExit(f"Missing primary input: {CODE_CSV}")
    if not CROSSWALK_CSV.exists():
        raise SystemExit(f"Missing input: {CROSSWALK_CSV}")

    # ------------------------------------------------------------------ codes
    rows = read_csv_dicts(CODE_CSV)
    records: list[dict] = []
    seen_codes: set[str] = set()

    for row in rows:
        code = unbounded_formula(row.get("CIPCode"))
        if not CODE_RE.match(code):
            raise SystemExit(f"Unexpected CIP code format: {code!r}")
        if code in seen_codes:
            raise SystemExit(f"Duplicate CIP code in {CODE_CSV.name}: {code}")
        seen_codes.add(code)

        raw_title = clean(row.get("CIPTitle"))
        definition = clean(row.get("CIPDefinition"))
        action = clean(row.get("Action"))
        text_change = clean(row.get("TextChange")).lower() == "yes"

        records.append(
            {
                "code": code,
                "title": strip_trailing_period(raw_title),
                "title_source": raw_title,
                "definition": definition or None,
                "action": action or None,
                "text_change": text_change,
                "cip_family": unbounded_formula(row.get("CIPFamily")),
                "cross_references": parse_cross_references(
                    unbounded_formula(row.get("CrossReferences"))
                ),
                "examples": parse_examples(unbounded_formula(row.get("Examples"))),
            }
        )

    records.sort(key=lambda r: r["code"])

    two = [r for r in records if len(r["code"]) == 2]
    four = [r for r in records if len(r["code"]) == 5]
    six = [r for r in records if len(r["code"]) == 7]

    # Validate hierarchy consistency.
    for r in two:
        if r["cip_family"] != r["code"]:
            raise SystemExit(f"Family mismatch for {r['code']}: {r['cip_family']}")
    for r in records:
        expected_family = r["code"][:2]
        if r["cip_family"] and r["cip_family"] != expected_family:
            raise SystemExit(
                f"Family mismatch for {r['code']}: CIPFamily={r['cip_family']}"
            )

    # Attach children code lists (hierarchy).
    two_out = []
    for r in two:
        two_out.append(
            {
                "code": r["code"],
                "title": r["title"],
                "definition": r["definition"],
                "action": r["action"],
                "text_change": r["text_change"],
                "four_digit_codes": [x["code"] for x in four if x["code"].startswith(r["code"] + ".")],
                "six_digit_count": sum(1 for x in six if x["code"].startswith(r["code"] + ".")),
            }
        )

    four_out = []
    for r in four:
        four_out.append(
            {
                "code": r["code"],
                "title": r["title"],
                "definition": r["definition"],
                "action": r["action"],
                "text_change": r["text_change"],
                "two_digit_code": r["code"][:2],
                "six_digit_codes": [x["code"] for x in six if x["code"].startswith(r["code"])],
            }
        )

    six_out = []
    for r in six:
        six_out.append(
            {
                "code": r["code"],
                "title": r["title"],
                "definition": r["definition"],
                "action": r["action"],
                "text_change": r["text_change"],
                "two_digit_code": r["code"][:2],
                "four_digit_code": r["code"][:5],
                "cross_references": r["cross_references"],
                "examples": r["examples"],
            }
        )

    # --------------------------------------------------------------- crosswalk
    cross_rows = read_csv_dicts(CROSSWALK_CSV)
    crosswalk: list[dict] = []
    for row in cross_rows:
        cip2010 = unbounded_formula(row.get("CIPCode2010"))
        cip2020 = unbounded_formula(row.get("CIPCode2020"))
        if cip2020 and not CODE_RE.match(cip2020):
            raise SystemExit(f"Unexpected 2020 code in crosswalk: {cip2020!r}")
        if cip2010 and not CODE_RE.match(cip2010):
            raise SystemExit(f"Unexpected 2010 code in crosswalk: {cip2010!r}")
        crosswalk.append(
            {
                "cip_2010": cip2010 or None,
                "title_2010": strip_trailing_period(clean(row.get("CIPTitle2010"))) or None,
                "action": clean(row.get("Action")) or None,
                "text_change": clean(row.get("Text change")).lower() == "yes",
                "cip_2020": cip2020 or None,
                "title_2020": strip_trailing_period(clean(row.get("CIPTitle2020"))) or None,
            }
        )

    # ------------------------------------------------------------------ counts
    def action_counts(items: list[dict]) -> dict[str, int]:
        out: dict[str, int] = {}
        for it in items:
            key = it["action"] or "unknown"
            out[key] = out.get(key, 0) + 1
        return dict(sorted(out.items()))

    sources = []
    for fname, url in FILE_URLS.items():
        p = HERE / fname
        if p.exists():
            sources.append(
                {
                    "file": fname,
                    "url": url,
                    "sha256": sha256_of(p),
                    "bytes": p.stat().st_size,
                }
            )

    result = {
        "standard": "NCES CIP 2020",
        "title": (
            "Classification of Instructional Programs: 2020 Edition (CIP-2020)"
        ),
        "authority": (
            "National Center for Education Statistics (NCES), U.S. Department of "
            "Education"
        ),
        "source": {
            "website": "https://nces.ed.gov/ipeds/cipcode/",
            "files": sources,
            "retrieved": RETRIEVED,
        },
        "generated_by": Path(__file__).name,
        "notes": [
            "CIP is the U.S. National Center for Education Statistics classification "
            "of instructional programs (fields of study and program completions).",
            "The taxonomy has three levels: two-digit series (general groupings), "
            "four-digit series (intermediate groupings) and six-digit series "
            "(specific instructional programs).",
            "Codes, titles, definitions, actions (New / Moved from / Moved to / "
            "Deleted / No substantive changes) and text-change flags are taken "
            "verbatim from the official CIPCode2020.csv export; a single trailing "
            "full stop was removed from titles for usability (see title_source).",
            "The CSV stores codes inside Excel formula wrappers (=\"01.0101\"); the "
            "wrapper is stripped here.",
            "Deleted and moved codes are retained as published, identified by the "
            "action field.",
            "The two-digit list includes the two RESERVED series (21 and 55); the "
            "CIP 2020 introduction states 'There are 48 two-digit series'.",
        ],
        "counts": {
            "two_digit_series": len(two),
            "four_digit_series": len(four),
            "six_digit_series": len(six),
            "two_digit_reserved": sum(
                1 for r in two if r["title"].strip().upper() == "RESERVED"
            ),
            "two_digit_by_action": action_counts(two),
            "four_digit_by_action": action_counts(four),
            "six_digit_by_action": action_counts(six),
            "six_digit_with_cross_references": sum(
                1 for r in six if r["cross_references"]
            ),
            "six_digit_with_examples": sum(1 for r in six if r["examples"]),
            "crosswalk_2010_to_2020_entries": len(crosswalk),
            "crosswalk_new_in_2020": sum(
                1 for c in crosswalk if c["action"] == "New"
            ),
        },
        "two_digit_series": two_out,
        "four_digit_series": four_out,
        "six_digit_series": six_out,
        "crosswalk_2010_to_2020": {
            "description": (
                "Official CIP 2010 -> CIP 2020 crosswalk "
                "(Crosswalk2010to2020.csv). Entries with cip_2010 = null are new "
                "in 2020; entries with action = 'Deleted' map to a 'Deleted, report "
                "under ...' title."
            ),
            "count": len(crosswalk),
            "entries": crosswalk,
        },
    }

    OUTPUT.write_text(
        json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"Wrote {OUTPUT}")
    print(json.dumps(result["counts"], indent=2))
    print("sources:", [s["file"] for s in sources])


if __name__ == "__main__":
    main()
