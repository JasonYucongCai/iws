#!/usr/bin/env python3
"""Convert the official Europass "Description of the eight EQF levels" page to JSON.

Input : ``eqf_description_eight_levels.html`` stored in this folder.
Output: ``eqf_levels.json`` next to this script.

The official European Union page (europass.europa.eu) contains the eight EQF
level descriptors as HTML accordion tables (Knowledge / Skills / Responsibility
and autonomy) plus the definitions of the three descriptor dimensions.

Standard library only (no third-party packages required).
Usage:
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe convert_eqf.py
"""

from __future__ import annotations

import hashlib
import html as html_lib
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
INPUT = HERE / "eqf_description_eight_levels.html"
OUTPUT = HERE / "eqf_levels.json"
SOURCE_URL = "https://europass.europa.eu/en/description-eight-eqf-levels"


def strip_tags(fragment: str) -> str:
    """Remove HTML tags and normalise whitespace/entities."""
    text = re.sub(r"<[^>]+>", " ", fragment)
    text = html_lib.unescape(text)
    text = text.replace("\xa0", " ")
    return re.sub(r"\s+", " ", text).strip()


def extract_dimensions(html: str) -> list[dict]:
    """Extract the three descriptor dimension definitions."""
    # The phrase also appears in <meta> description tags, so scan every
    # occurrence and use the one whose following paragraphs carry the definitions.
    for m in re.finditer(
        r"The learning outcomes are defined in terms of",
        html,
        flags=re.IGNORECASE,
    ):
        section = html[m.start() : m.start() + 8000]
        paragraphs = re.findall(
            r"<p[^>]*>(.*?)</p>", section, flags=re.DOTALL | re.IGNORECASE
        )
        dims: list[dict] = []
        for p in paragraphs:
            text = strip_tags(p)
            dm = re.match(
                r"^(Knowledge|Skills|Responsibility and autonomy)\s*:\s*(.+)$", text
            )
            if dm:
                dims.append(
                    {
                        "dimension": dm.group(1).strip(),
                        "definition": dm.group(2).strip(),
                    }
                )
            if len(dims) == 3:
                return dims
    return []


def extract_levels(html: str) -> list[dict]:
    """Parse the eight accordion <details> blocks into level descriptors."""
    levels: list[dict] = []
    for details in re.findall(r"<details\b.*?</details>", html, flags=re.DOTALL | re.IGNORECASE):
        summary_match = re.search(
            r"<summary[^>]*>(.*?)</summary>", details, flags=re.DOTALL | re.IGNORECASE
        )
        if not summary_match:
            continue
        summary = strip_tags(summary_match.group(1))
        level_match = re.search(r"Level\s+(\d+)", summary, flags=re.IGNORECASE)
        if not level_match:
            continue
        level_no = int(level_match.group(1))

        table_match = re.search(
            r"<table\b.*?</table>", details, flags=re.DOTALL | re.IGNORECASE
        )
        if not table_match:
            continue
        rows = re.findall(
            r"<tr\b[^>]*>(.*?)</tr>", table_match.group(0), flags=re.DOTALL | re.IGNORECASE
        )
        if len(rows) < 2:
            continue

        # The first row contains the three column headers (Knowledge / Skills /
        # Responsibility and autonomy); the second row holds the descriptor text.
        cells = [
            strip_tags(cell)
            for cell in re.findall(
                r"<t[dh]\b[^>]*>(.*?)</t[dh]>", rows[1], flags=re.DOTALL | re.IGNORECASE
            )
        ]
        if len(cells) != 3:
            raise ValueError(
                f"Unexpected number of descriptor cells for level {level_no}: {cells!r}"
            )
        levels.append(
            {
                "level": level_no,
                "title": f"Level {level_no}",
                "knowledge": cells[0],
                "skills": cells[1],
                "responsibility_and_autonomy": cells[2],
                "source_summary": summary,
            }
        )

    levels.sort(key=lambda item: item["level"])
    return levels


def main() -> None:
    if not INPUT.exists():
        raise SystemExit(f"Input file not found: {INPUT}")
    raw = INPUT.read_bytes()
    html = raw.decode("utf-8", errors="replace")
    sha256 = hashlib.sha256(raw).hexdigest()

    dimensions = extract_dimensions(html)
    if len(dimensions) != 3:
        raise SystemExit(
            f"Expected 3 descriptor dimensions, extracted {len(dimensions)}: {dimensions}"
        )
    levels = extract_levels(html)
    if len(levels) != 8 or [lv["level"] for lv in levels] != list(range(1, 9)):
        raise SystemExit(
            f"Expected levels 1..8, got {[lv['level'] for lv in levels]}"
        )

    result = {
        "standard": "European Qualifications Framework (EQF)",
        "title": "Description of the eight EQF levels",
        "authority": "European Union - Europass / European Commission",
        "source": {
            "file": INPUT.name,
            "url": SOURCE_URL,
            "sha256": sha256,
        },
        "generated_by": Path(__file__).name,
        "description": (
            "Each of the 8 EQF levels is defined by a set of descriptors indicating "
            "the learning outcomes relevant to qualifications at that level in any "
            "qualifications system."
        ),
        "descriptor_dimensions": dimensions,
        "level_count": len(levels),
        "levels": levels,
    }

    OUTPUT.write_text(
        json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"Wrote {OUTPUT}")
    print(f"dimensions: {[d['dimension'] for d in dimensions]}")
    print(f"levels: {[lv['level'] for lv in levels]}")
    for lv in levels[:2] + levels[-1:]:
        print(
            f"  L{lv['level']}: knowledge={lv['knowledge'][:60]!r}; "
            f"skills={lv['skills'][:60]!r}; "
            f"resp={lv['responsibility_and_autonomy'][:60]!r}"
        )


if __name__ == "__main__":
    main()
