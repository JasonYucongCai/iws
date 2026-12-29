#!/usr/bin/env python3
"""Convert the ISCED-F 2013 detailed field descriptions PDF into JSON.

Input : the ISCED-F 2013 PDF stored in this folder (the only *.pdf file).
Output: ``isced_f_2013.json`` next to this script.

The parser reads the classification hierarchy (broad / narrow / detailed fields)
from Appendix II ("Numerical code list") and the detailed-field descriptions
(definition, programmes classified here, inclusions, exclusions) from the body of
the document.

Required package: ``pypdf`` (available in the conda ``pytorch_env`` environment).
Usage:
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe convert_isced_f_2013.py
"""

from __future__ import annotations

import hashlib
import json
import re
from pathlib import Path

from pypdf import PdfReader

HERE = Path(__file__).resolve().parent
OUTPUT = HERE / "isced_f_2013.json"
SOURCE_URL = (
    "https://www.uis.unesco.org/sites/default/files/medias/fichiers/2025/04/"
    "international-standard-classification-of-education-fields-of-education-and-"
    "training-2013-detailed-field-descriptions-2015-en.pdf"
)


# --------------------------------------------------------------------------- #
# Low-level PDF line extraction (text + x position + bold ratio)
# --------------------------------------------------------------------------- #
def extract_lines(page) -> list[dict]:
    """Return the page lines as dicts with ``text``, ``x`` and ``bold`` ratio.

    ``bold`` is the fraction of non-space characters drawn with a bold font.
    Headings in the ISCED-F PDF are typeset in Arial Bold; body text is Arial.
    ``x`` is the horizontal start position of the line, used to tell indented
    list items (x > 85) from paragraph text (x ≈ 72).
    """
    events: list[tuple[str, bool, float]] = []

    def visitor(text, cm, tm, font_dict, font_size):
        if not text:
            return
        font = ""
        if isinstance(font_dict, dict):
            font = str(font_dict.get("/BaseFont", ""))
        bold = "Bold" in font
        x = float(tm[4]) if tm else 0.0
        events.append((text, bold, x))

    page.extract_text(visitor_text=visitor)

    raw_lines: list[tuple[float, list[tuple[str, bool]]]] = []
    cur: list[tuple[str, bool]] = []
    cx = None
    for text, bold, x in events:
        for ch in text:
            if ch == "\n":
                if cur:
                    raw_lines.append((cx if cx is not None else 0.0, cur))
                cur = []
                cx = None
            elif ch != "\r":
                if cx is None and not ch.isspace():
                    cx = x
                cur.append((ch, bold))
    if cur:
        raw_lines.append((cx if cx is not None else 0.0, cur))

    lines: list[dict] = []
    for x, chars in raw_lines:
        txt = "".join(c for c, _ in chars).strip()
        if not txt:
            continue
        nonspace = [b for c, b in chars if not c.isspace()]
        ratio = sum(nonspace) / len(nonspace) if nonspace else 0.0
        lines.append({"x": round(x, 1), "bold": round(ratio, 2), "text": txt})
    return lines


def clean_text(text: str) -> str:
    """Collapse PDF whitespace and normalise spaces around dashes."""
    text = text.replace("\u00ad", "")
    text = re.sub(r"\s+", " ", text).strip()
    return text


# --------------------------------------------------------------------------- #
# Appendix II - Numerical code list (complete code hierarchy)
# --------------------------------------------------------------------------- #
CODE_RE = re.compile(r"^(\d{2,4})\s+(.+)$")


def parse_appendix_two(pages_lines: list[list[dict]]) -> tuple[list, list, list]:
    """Parse Appendix II headings into broad, narrow and detailed field lists.

    Appendix II uses bold lines for headings (2/3/4 digit codes and their wrapped
    title continuations). Non-bold lines are example/synonym lists and are
    ignored here.
    """
    headings: list[dict] = []
    current: dict | None = None

    for lines in pages_lines:
        for line in lines:
            if line["bold"] < 0.8:
                continue
            text = line["text"]
            if re.match(r"^\s*-?\s*\d+\s*-?\s*$", text):  # page number
                continue
            m = CODE_RE.match(text)
            if m:
                current = {"code": m.group(1), "title": m.group(2).strip()}
                headings.append(current)
            elif current is not None:
                # Wrapped continuation of the previous heading title.
                if not re.match(r"^(Appendix|Numerical\b)", text):
                    current["title"] = (current["title"] + " " + text).strip()

    broad: list[dict] = []
    narrow: list[dict] = []
    detailed: list[dict] = []

    cur_broad: dict | None = None
    cur_narrow: dict | None = None
    for h in headings:
        code = h["code"]
        label = clean_text(h["title"])
        if len(code) == 2:
            cur_broad = {"code": code, "label": label}
            broad.append(cur_broad)
            cur_narrow = None
        elif len(code) == 3:
            cur_narrow = {
                "code": code,
                "label": label,
                "broad_field_code": cur_broad["code"] if cur_broad else None,
            }
            narrow.append(cur_narrow)
        elif len(code) == 4:
            detailed.append(
                {
                    "code": code,
                    "label": label,
                    "narrow_field_code": cur_narrow["code"] if cur_narrow else None,
                    "broad_field_code": cur_broad["code"] if cur_broad else None,
                }
            )
    return broad, narrow, detailed


# --------------------------------------------------------------------------- #
# Main body - detailed field descriptions
# --------------------------------------------------------------------------- #
LIST_HEADER_RE = re.compile(
    r"^Programmes and qualifications with the following main(?:\s+subject)? content "
    r"are classified here\s*:?\s*$",
    re.IGNORECASE,
)
INCLUSIONS_RE = re.compile(r"^Inclusions?\s*:?\s*$", re.IGNORECASE)
EXCLUSIONS_RE = re.compile(r"^Exclusions?\s*:?\s*$", re.IGNORECASE)
ALSO_CLASSIFIED_RE = re.compile(r"^Also classified here\s*:?\s*$", re.IGNORECASE)
REMARKS_RE = re.compile(r"^Remarks?\s*:?\s*$", re.IGNORECASE)


def section_label(text: str) -> str | None:
    if LIST_HEADER_RE.match(text):
        return "classified_here"
    if INCLUSIONS_RE.match(text):
        return "inclusions"
    if EXCLUSIONS_RE.match(text):
        return "exclusions"
    if ALSO_CLASSIFIED_RE.match(text):
        return "also_classified_here"
    if REMARKS_RE.match(text):
        return "remarks"
    return None


def parse_descriptions(pages_lines: list[list[dict]]) -> list[dict]:
    """Parse the detailed-field description pages (body of the document).

    Headings are detected by bold font plus a leading 2/3/4 digit code. Content
    is assigned to the current detailed field and current section (description,
    classified_here, inclusions, exclusions, ...).

    Returns raw entries where paragraph sections are lists of physical lines.
    """
    entries: list[dict] = []
    entry_by_code: dict[str, dict] = {}

    cur_broad: dict | None = None
    cur_narrow: dict | None = None
    cur_entry: dict | None = None
    section: str | None = None
    pending_heading: dict | None = None

    def flush_into_entry() -> None:
        """Join accumulated physical lines into paragraph strings."""
        if cur_entry is None:
            return
        for key in ("description", "inclusions", "exclusions", "also_classified_here", "remarks"):
            lines = cur_entry.setdefault("_raw", {}).get(key)
            if lines is not None:
                cur_entry.setdefault(key, None)
                cur_entry[key] = clean_text(" ".join(lines)) or None
        cur_entry.pop("_raw", None)

    for page_no, lines in enumerate(pages_lines, start=1):
        for line in lines:
            text = line["text"]

            # Skip the running page-number footer (e.g. "- 7 -").
            if re.fullmatch(r"-\s*\d+\s*-", text):
                continue

            # --- headings -------------------------------------------------
            if line["bold"] >= 0.85:
                m = CODE_RE.match(text)
                if m and len(m.group(1)) in (2, 3, 4):
                    flush_into_entry()
                    code = m.group(1)
                    label = clean_text(m.group(2))
                    if len(code) == 2:
                        cur_broad = {"code": code, "label": label}
                        cur_narrow = None
                        cur_entry = None
                        pending_heading = {"level": 2, "obj": cur_broad}
                    elif len(code) == 3:
                        cur_narrow = {"code": code, "label": label}
                        cur_entry = None
                        pending_heading = {"level": 3, "obj": cur_narrow}
                    else:
                        cur_entry = {
                            "code": code,
                            "label": label,
                            "broad": dict(cur_broad) if cur_broad else None,
                            "narrow": dict(cur_narrow) if cur_narrow else None,
                            "description": None,
                            "classified_here": [],
                            "inclusions": None,
                            "exclusions": None,
                            "also_classified_here": None,
                            "remarks": None,
                            "source_pages": [page_no],
                            "_raw": {},
                        }
                        entries.append(cur_entry)
                        if code not in entry_by_code:
                            entry_by_code[code] = cur_entry
                        section = "description"
                        pending_heading = {"level": 4, "obj": cur_entry}
                    continue

                if pending_heading is not None:
                    # Bold continuation of a wrapped heading title.
                    pending_heading["obj"]["label"] = clean_text(
                        pending_heading["obj"]["label"] + " " + text
                    )
                    continue
            else:
                pending_heading = None

            if cur_entry is None:
                continue

            # --- section labels ------------------------------------------
            lab = section_label(text)
            if lab:
                section = lab
                continue

            # --- content -------------------------------------------------
            if section == "classified_here":
                if line["x"] > 85:
                    cur_entry["classified_here"].append(clean_text(text))
                else:
                    # continuation of the previous item (not observed in this PDF,
                    # kept for robustness)
                    if cur_entry["classified_here"]:
                        cur_entry["classified_here"][-1] = clean_text(
                            cur_entry["classified_here"][-1] + " " + text
                        )
                    else:
                        cur_entry["classified_here"].append(clean_text(text))
            elif section in (
                "description",
                "inclusions",
                "exclusions",
                "also_classified_here",
                "remarks",
            ):
                cur_entry["_raw"].setdefault(section, []).append(text)

            if page_no not in cur_entry["source_pages"]:
                cur_entry["source_pages"].append(page_no)

    flush_into_entry()
    return entries


# --------------------------------------------------------------------------- #
# Driver
# --------------------------------------------------------------------------- #
def main() -> None:
    pdfs = sorted(HERE.glob("*.pdf"))
    if not pdfs:
        raise SystemExit(f"No PDF found in {HERE}")
    pdf_path = pdfs[0]
    data = pdf_path.read_bytes()
    sha256 = hashlib.sha256(data).hexdigest()

    reader = PdfReader(str(pdf_path))
    all_lines = [extract_lines(page) for page in reader.pages]
    all_text = [page.extract_text() or "" for page in reader.pages]
    total_pages = len(reader.pages)

    def find_page(predicate) -> int:
        for i, t in enumerate(all_text):
            if predicate(t):
                return i
        return -1

    def has_header_line(t: str, header: str) -> bool:
        return any(line.strip() == header for line in t.splitlines())

    intro_page = find_page(lambda t: has_header_line(t, "Introduction"))
    appendix_i = find_page(lambda t: has_header_line(t, "Appendix I"))
    appendix_ii = find_page(lambda t: has_header_line(t, "Appendix II"))
    appendix_iii = find_page(lambda t: has_header_line(t, "Appendix III"))

    if min(intro_page, appendix_i, appendix_ii, appendix_iii) < 0:
        raise SystemExit(
            f"Could not locate document sections: intro={intro_page}, "
            f"appI={appendix_i}, appII={appendix_ii}, appIII={appendix_iii}"
        )

    # Body of detailed-field descriptions: after the Introduction page up to
    # (but excluding) Appendix I.
    body_lines = all_lines[intro_page + 1 : appendix_i]
    appendix_two_lines = all_lines[appendix_ii:appendix_iii]

    # Rebase description line pages to absolute page numbers (1-based).
    body_lines_abs = body_lines
    body_start_page = intro_page + 2  # 1-based page number of first body page
    descriptions = parse_descriptions(body_lines_abs)
    # Fix per-entry source page numbers (they were relative to body start).
    for d in descriptions:
        d["source_pages"] = [p + body_start_page - 1 for p in d["source_pages"]]

    broad_fields, narrow_fields, detailed_codes = parse_appendix_two(
        appendix_two_lines
    )
    desc_by_code = {d["code"]: d for d in descriptions}

    broad_by_code = {b["code"]: b for b in broad_fields}
    narrow_by_code = {n["code"]: n for n in narrow_fields}

    detailed_fields: list[dict] = []
    for dc in detailed_codes:
        code = dc["code"]
        desc = desc_by_code.get(code)
        broad = broad_by_code.get(dc.get("broad_field_code"))
        narrow = narrow_by_code.get(dc.get("narrow_field_code"))
        detailed_fields.append(
            {
                "code": code,
                "label": desc["label"] if desc else dc["label"],
                "label_appendix": dc["label"],
                "broad_field": {"code": broad["code"], "label": broad["label"]}
                if broad
                else None,
                "narrow_field": {"code": narrow["code"], "label": narrow["label"]}
                if narrow
                else None,
                "description": desc["description"] if desc else None,
                "classified_here": desc["classified_here"] if desc else [],
                "inclusions": desc["inclusions"] if desc else None,
                "exclusions": desc["exclusions"] if desc else None,
                "also_classified_here": desc["also_classified_here"]
                if desc
                else None,
                "remarks": desc["remarks"] if desc else None,
                "source_pages": desc["source_pages"] if desc else [],
            }
        )

    # Any described code missing from Appendix II (should not happen).
    appendix_codes = {d["code"] for d in detailed_codes}
    orphan_codes = sorted(set(desc_by_code) - appendix_codes)

    result = {
        "standard": "ISCED-F 2013",
        "title": (
            "International Standard Classification of Education: Fields of "
            "education and training 2013 (ISCED-F 2013) - Detailed field descriptions"
        ),
        "authority": "UNESCO Institute for Statistics (UIS)",
        "source": {
            "file": pdf_path.name,
            "url": SOURCE_URL,
            "sha256": sha256,
            "pages": total_pages,
        },
        "generated_by": Path(__file__).name,
        "notes": (
            "Classification hierarchy (broad/narrow/detailed codes) is parsed from "
            "Appendix II (Numerical code list); definitions, lists of programmes "
            "classified here, inclusions and exclusions are parsed from the main "
            "detailed-field description pages."
        ),
        "counts": {
            "broad_fields": len(broad_fields),
            "narrow_fields": len(narrow_fields),
            "detailed_fields": len(detailed_fields),
            "detailed_fields_with_description": sum(
                1 for f in detailed_fields if f["description"]
            ),
            "classified_here_items": sum(
                len(f["classified_here"]) for f in detailed_fields
            ),
            "described_codes_not_in_appendix_ii": orphan_codes,
        },
        "broad_fields": [
            {
                "code": b["code"],
                "label": b["label"],
                "narrow_field_codes": [
                    n["code"] for n in narrow_fields if n["broad_field_code"] == b["code"]
                ],
            }
            for b in broad_fields
        ],
        "narrow_fields": [
            {
                "code": n["code"],
                "label": n["label"],
                "broad_field_code": n["broad_field_code"],
                "detailed_field_codes": [
                    d["code"]
                    for d in detailed_fields
                    if d["narrow_field"] and d["narrow_field"]["code"] == n["code"]
                ],
            }
            for n in narrow_fields
        ],
        "detailed_fields": detailed_fields,
    }

    OUTPUT.write_text(
        json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"Wrote {OUTPUT}")
    print(json.dumps(result["counts"], indent=2))


if __name__ == "__main__":
    main()
