#!/usr/bin/env python3
"""Download and convert ESCO knowledge concepts into JSON.

ESCO (European Skills, Competences, Qualifications and Occupations) is the
European Commission's classification of skills, competences, qualifications and
occupations.  The official ESCO dataset download portal requires an e-mail
registration, so this script uses the official ESCO REST API instead
(https://ec.europa.eu/esco/api) to retrieve all ESCO skills and keeps the ones
whose skill type is ``knowledge`` (ESCO "knowledge concepts").

Note: the ESCO API ``offset`` parameter is a *page index* given ``limit``
(offset=1 returns the second page of ``limit`` skills), not an item offset.

Files:
  * Input (raw, downloaded by this script when missing or with --download):
        ``esco_knowledge_api_raw.json``
  * Output:
        ``esco_knowledge_concepts.json`` next to this script.

Required package: ``requests`` (available in the conda ``pytorch_env`` environment).
Usage:
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe convert_esco.py
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe convert_esco.py --download
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
RAW_FILE = HERE / "esco_knowledge_api_raw.json"
OUTPUT = HERE / "esco_knowledge_concepts.json"

ESCO_API_BASE = "https://ec.europa.eu/esco/api"
KNOWLEDGE_TYPE_URI = "http://data.europa.eu/esco/skill-type/knowledge"
PAGE_LIMIT = 1000
MAX_RETRIES = 3


def _session():
    import requests

    session = requests.Session()
    session.headers.update(
        {
            "User-Agent": (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
                "(KHTML, like Gecko) Chrome/124.0 Safari/537.36"
            ),
            "Accept": "application/json,*/*",
        }
    )
    return session


def download_raw(output_path: Path) -> None:
    """Enumerate ESCO skills through the official API and store knowledge ones."""
    session = _session()
    knowledge_items: list[dict] = []
    seen: set[str] = set()
    page_index = 0  # ESCO API: "offset" is the page index given the "limit"
    scanned = 0
    total = None

    while True:
        params = {
            "type": "skill",
            "language": "en",
            "offset": page_index,
            "limit": PAGE_LIMIT,
        }
        data = None
        last_err = None
        for attempt in range(1, MAX_RETRIES + 1):
            try:
                resp = session.get(
                    ESCO_API_BASE + "/search", params=params, timeout=(15, 300)
                )
                resp.raise_for_status()
                data = resp.json()
                break
            except Exception as exc:  # noqa: BLE001
                last_err = exc
                print(
                    f"  request page={page_index} attempt {attempt} failed: {exc!r}",
                    flush=True,
                )
                time.sleep(3 * attempt)
        if data is None:
            raise SystemExit(
                f"ESCO API request failed at page {page_index}: {last_err!r}"
            )

        total = data.get("total", total)
        page = (data.get("_embedded") or {}).get("results") or []
        if not page:
            break
        for item in page:
            types = item.get("hasSkillType") or []
            if any(t.rstrip("/") == KNOWLEDGE_TYPE_URI for t in types):
                uri = item.get("uri")
                if uri and uri not in seen:
                    seen.add(uri)
                    knowledge_items.append(item)
        scanned += len(page)
        page_index += 1
        print(
            f"  scanned {scanned}/{total} skills -> {len(knowledge_items)} knowledge concepts",
            flush=True,
        )
        if total is not None and page_index * PAGE_LIMIT >= total:
            break

    raw = {
        "api": ESCO_API_BASE,
        "endpoint": "/search",
        "query": {
            "type": "skill",
            "language": "en",
            "page_limit": PAGE_LIMIT,
            "text": None,
        },
        "retrieved_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "total_skills_scanned": total,
        "knowledge_count": len(knowledge_items),
        "results": knowledge_items,
    }
    output_path.write_text(
        json.dumps(raw, ensure_ascii=False, indent=1), encoding="utf-8"
    )
    print(
        f"Saved {len(knowledge_items)} knowledge concepts "
        f"(of {total} skills) to {output_path}",
        flush=True,
    )


def _suffix(uri: str) -> str:
    return uri.rstrip("/").rsplit("/", 1)[-1]


def convert(raw_path: Path) -> dict:
    raw = json.loads(raw_path.read_text(encoding="utf-8"))
    concepts_by_uri: dict[str, dict] = {}

    for item in raw.get("results", []):
        types = [_suffix(t) for t in (item.get("hasSkillType") or [])]
        if "knowledge" not in types:
            continue
        uri = item.get("uri")
        if not uri:
            continue
        preferred_labels = item.get("preferredLabel") or {}
        reuse = item.get("hasReuseLevel") or []
        concepts_by_uri[uri] = {
            "uri": uri,
            "esco_id": _suffix(uri),
            "preferred_label": item.get("title")
            or preferred_labels.get("en")
            or preferred_labels.get("en-us"),
            "preferred_labels": preferred_labels,
            "class": item.get("className"),
            "skill_type": "knowledge",
            "skill_type_uri": KNOWLEDGE_TYPE_URI,
            "reuse_level": _suffix(reuse[0]) if reuse else None,
            "broader_hierarchy_concepts": item.get("broaderHierarchyConcept") or [],
            "top_concept_in_scheme": item.get("isTopConceptInScheme") or [],
            "in_scheme": item.get("isInScheme") or [],
        }

    concepts = sorted(
        concepts_by_uri.values(),
        key=lambda c: (c["preferred_label"] or "").casefold(),
    )

    reuse_counts: dict[str, int] = {}
    for c in concepts:
        key = c["reuse_level"] or "unspecified"
        reuse_counts[key] = reuse_counts.get(key, 0) + 1

    sha256 = hashlib.sha256(raw_path.read_bytes()).hexdigest()

    return {
        "standard": (
            "ESCO - European Skills, Competences, Qualifications and Occupations"
        ),
        "selected_subset": "ESCO knowledge concepts (skill type = knowledge)",
        "authority": (
            "European Commission - Directorate-General for Employment, Social "
            "Affairs and Inclusion (with Cedefop)"
        ),
        "source": {
            "api": ESCO_API_BASE,
            "endpoint": "/search",
            "raw_file": raw_path.name,
            "sha256": sha256,
            "retrieved_utc": raw.get("retrieved_utc"),
            "total_skills_scanned": raw.get("total_skills_scanned"),
        },
        "generated_by": Path(__file__).name,
        "notes": (
            "The ESCO dataset download portal requires e-mail registration, so the "
            "official ESCO REST API was used. All ESCO skills were enumerated and "
            "filtered to skill type 'knowledge' (concept scheme skills)."
        ),
        "count": len(concepts),
        "reuse_level_counts": dict(sorted(reuse_counts.items())),
        "concepts": concepts,
    }


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--download",
        action="store_true",
        help="Re-download the raw ESCO knowledge concepts from the official API.",
    )
    args = parser.parse_args(argv)

    if args.download or not RAW_FILE.exists():
        print("Downloading ESCO knowledge concepts from the official API ...")
        download_raw(RAW_FILE)

    result = convert(RAW_FILE)
    if result["count"] == 0:
        raise SystemExit("No knowledge concepts found in the raw ESCO file")
    OUTPUT.write_text(
        json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"Wrote {OUTPUT}")
    print(f"knowledge concepts: {result['count']}")
    print(f"reuse levels: {result['reuse_level_counts']}")


if __name__ == "__main__":
    main(sys.argv[1:])
