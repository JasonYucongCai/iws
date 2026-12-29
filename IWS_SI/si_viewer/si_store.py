"""IWS_SI/si_viewer/si_store.py

Read-only data access for the SI viewer (no Qt). Opens SI v4.0.0 corpus databases
(`IWS_SI/SI_construct/**/corpus.sqlite`) and the SI file map (`IWS_SI/runtime/si_file_map.sqlite`)
with SQLite `mode=ro`, so inspecting a corpus can never modify it. The column layout mirrors
`section_specs()` in IWS_Kernel/SI_protocol/si_core/src/protocol.cpp; writes stay with the C++
kernel (`iws_si.exe`).
"""

from __future__ import annotations

import io
import re
import sqlite3
import zipfile
from dataclasses import dataclass, field
from pathlib import Path

SI_ROOT = Path(__file__).resolve().parent.parent
CONSTRUCT_DIR = SI_ROOT / "SI_construct"
FILE_MAP = SI_ROOT / "runtime" / "si_file_map.sqlite"

# (column, number, heading, Markdown depth, is BLOB) - same order as si_core protocol.cpp.
SECTIONS = [
    ("SI_Section_1_1", "1.1", "Title", 2, False),
    ("SI_Section_1_2", "1.2", "Keywords", 2, False),
    ("SI_Section_1_3", "1.3", "Scientific Classification", 2, False),
    ("SI_Section_1_4", "1.4", "Abstract", 2, False),
    ("SI_Section_1_5", "1.5", "Outgoing Local Map", 2, False),
    ("SI_Section_1_6", "1.6", "Incoming Local Map", 2, False),
    ("SI_Section_1_7", "1.7", "References", 2, False),
    ("SI_Section_1_8", "1.8", "Key Data and Mathematical Equations", 2, False),
    ("SI_Section_1_9", "1.9", "Table of Contents", 2, False),
    ("SI_Section_1_10_1", "1.10.1", "Scientific Infrastructure Version", 3, False),
    ("SI_Section_1_10_2", "1.10.2", "Document Versions and Changes", 3, False),
    ("SI_Section_2", "2", "Source Extraction", 1, False),
    ("SI_Section_3", "3", "Extraction and Verification", 1, False),
    ("SI_Section_4", "4", "Post Processing", 1, False),
    ("SI_Section_5_1", "5.1", "Source References", 2, False),
    ("SI_Section_5_2", "5.2", "Source Pages", 2, True),
]
# Parent headings that have no column of their own.
GROUP_HEADINGS = {"1": "Abstract", "1.10": "Version Log", "5": "Source Facsimiles"}

_LINK = re.compile(r"\[([^\]]*)\]\(([^)\s]+)\)")


def _ro_connect(path: Path) -> sqlite3.Connection:
    """Open a SQLite file read-only (URI `mode=ro`)."""
    con = sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)
    con.row_factory = sqlite3.Row
    return con


def first_line(text: str) -> str:
    """First nonblank line without the Markdown hard-break spaces (Subsection 1.1 display title)."""
    for line in (text or "").splitlines():
        if line.strip():
            return line.strip()
    return ""


def markdown_links(text: str) -> list[tuple[str, str]]:
    """All `[label](href)` links in a Markdown value, in order."""
    return _LINK.findall(text or "")


def si_id_from_href(href: str) -> str:
    """SI_ID named by a local `.md` link (`../x/<SI_ID>.md#frag` -> `<SI_ID>`), else ''."""
    path = href.split("#", 1)[0].split("?", 1)[0]
    name = path.replace("\\", "/").rsplit("/", 1)[-1]
    return name[:-3] if name.lower().endswith(".md") else ""


@dataclass
class CorpusInfo:
    """One corpus database: file-map key (or derived key), path, title, registered flag."""

    key: str
    path: Path
    title: str
    registered: bool
    document_count: int | None = None


@dataclass
class DocumentRow:
    """Document list entry: SI_ID, display title, title path (line 2 of 1.1), book-index flag."""

    si_id: str
    title: str
    title_path: str
    is_book_index: bool
    depth: int = 0


@dataclass
class Facsimiles:
    """Decoded Subsection 5.2 archive: `source_facsimiles.md` text plus all entries by name."""

    markdown: str
    entries: dict[str, bytes] = field(default_factory=dict)


def list_corpora() -> list[CorpusInfo]:
    """Registered corpora from the file map plus any unregistered corpus.sqlite under SI_construct."""
    found: dict[Path, CorpusInfo] = {}
    if FILE_MAP.exists():
        con = _ro_connect(FILE_MAP)
        try:
            for row in con.execute("SELECT corpus_key, path, title, document_count FROM corpora"):
                path = Path(row["path"])
                if not path.is_absolute():
                    path = (FILE_MAP.parent / path).resolve()
                found[path] = CorpusInfo(row["corpus_key"], path, row["title"], True, row["document_count"])
        finally:
            con.close()
    if CONSTRUCT_DIR.exists():
        for path in CONSTRUCT_DIR.rglob("corpus.sqlite"):
            path = path.resolve()
            if path not in found:
                rel = path.parent.relative_to(CONSTRUCT_DIR).as_posix()
                found[path] = CorpusInfo(f"SI_construct/{rel}", path, rel, False)
    return sorted(found.values(), key=lambda c: c.key.lower())


class Corpus:
    """A read-only open corpus. Every query here is SELECT-only."""

    def __init__(self, info: CorpusInfo):
        self.info = info
        self.con = _ro_connect(info.path)
        self.metadata = {r["key"]: r["value"] for r in self.con.execute("SELECT key, value FROM metadata")}

    def close(self) -> None:
        self.con.close()

    @property
    def directory(self) -> Path:
        return self.info.path.parent

    def assets_directory(self) -> Path | None:
        """Metadata `assets_directory` resolved against the corpus folder (Subsection 5.1 base)."""
        rel = self.metadata.get("assets_directory")
        return (self.directory / rel).resolve() if rel else None

    def documents(self) -> list[DocumentRow]:
        """All documents: book index first, then its Source Map order, then the rest by title."""
        rows = {}
        for r in self.con.execute("SELECT SI_ID, SI_Section_1_1, is_book_index FROM documents"):
            lines = [l.strip() for l in (r["SI_Section_1_1"] or "").splitlines() if l.strip()]
            title = lines[0] if lines else r["SI_ID"]
            title_path = lines[1] if len(lines) > 1 else ""
            rows[r["SI_ID"]] = DocumentRow(r["SI_ID"], title, title_path, bool(r["is_book_index"]))
        ordered: list[DocumentRow] = []
        for index in sorted((d for d in rows.values() if d.is_book_index), key=lambda d: d.title.lower()):
            ordered.append(index)
            outgoing = self.con.execute(
                "SELECT SI_Section_1_5 FROM documents WHERE SI_ID = ?", (index.si_id,)).fetchone()[0]
            for _, href in markdown_links(outgoing):
                doc = rows.get(si_id_from_href(href))
                if doc is not None and doc not in ordered:
                    doc.depth = max(0, doc.title_path.count(" - ") - 1) if doc.title_path else 1
                    ordered.append(doc)
        rest = sorted((d for d in rows.values() if d not in ordered), key=lambda d: d.title.lower())
        return ordered + rest

    def document(self, si_id: str) -> sqlite3.Row | None:
        """Full documents row (all section columns, including the 5.2 BLOB)."""
        return self.con.execute("SELECT * FROM documents WHERE SI_ID = ?", (si_id,)).fetchone()

    def has_document(self, si_id: str) -> bool:
        return self.con.execute("SELECT 1 FROM documents WHERE SI_ID = ?", (si_id,)).fetchone() is not None

    def search(self, query: str, limit: int = 200) -> list[tuple[str, str, str]]:
        """FTS5 search over title and content -> (SI_ID, title, snippet); falls back to LIKE on bad syntax."""
        try:
            return [(r[0], first_line(r[1]), r[2]) for r in self.con.execute(
                "SELECT SI_ID, title, snippet(documents_fts, 2, '[', ']', ' ... ', 14) "
                "FROM documents_fts WHERE documents_fts MATCH ? ORDER BY rank LIMIT ?", (query, limit))]
        except sqlite3.Error:
            like = f"%{query}%"
            return [(r[0], first_line(r[1]), "") for r in self.con.execute(
                "SELECT SI_ID, SI_Section_1_1 FROM documents WHERE SI_Section_1_1 LIKE ? "
                "OR SI_Section_2 LIKE ? LIMIT ?", (like, like, limit))]

    def section_history(self, si_id: str) -> list[sqlite3.Row]:
        return self.con.execute(
            "SELECT section, created_at, previous_value FROM section_history WHERE SI_ID = ? ORDER BY id",
            (si_id,)).fetchall()

    def processing_runs(self, si_id: str) -> list[sqlite3.Row]:
        return self.con.execute(
            "SELECT run_id, created_at, summary FROM processing_runs WHERE SI_ID = ? ORDER BY id",
            (si_id,)).fetchall()

    def statistics(self) -> list[tuple[str, object]]:
        """Corpus-level counts shown on the Corpus tab."""
        q = lambda sql: self.con.execute(sql).fetchone()[0]
        return [
            ("documents", q("SELECT COUNT(*) FROM documents")),
            ("book indexes", q("SELECT COUNT(*) FROM documents WHERE is_book_index <> 0")),
            ("documents with 5.2 facsimiles", q("SELECT COUNT(*) FROM documents WHERE length(SI_Section_5_2) > 0")),
            ("pending 1.3 classification", q("SELECT COUNT(*) FROM documents WHERE SI_Section_1_3 LIKE '%`9999`%'")),
            ("assets", q("SELECT COUNT(*) FROM assets")),
            ("preserved files", q("SELECT COUNT(*) FROM preserved_files")),
            ("source inventory", q("SELECT COUNT(*) FROM source_inventory")),
            ("section history rows", q("SELECT COUNT(*) FROM section_history")),
            ("processing runs", q("SELECT COUNT(*) FROM processing_runs")),
        ]


def document_markdown(row: sqlite3.Row, columns: list[str] | None = None) -> str:
    """Markdown for the given section columns (default: all text sections), with v4 headings."""
    wanted = set(columns) if columns else None
    parts: list[str] = []
    emitted_groups: set[str] = set()
    for column, number, heading, depth, is_blob in SECTIONS:
        if is_blob or (wanted is not None and column not in wanted):
            continue
        parents = [p for p in ("1", "1.10", "5") if number.startswith(p + ".")]
        for parent in parents:
            if parent not in emitted_groups and wanted is None:
                emitted_groups.add(parent)
                parts.append(f"{'#' * (parent.count('.') + 1)} {parent}. {GROUP_HEADINGS[parent]}")
        parts.append(f"{'#' * depth} {number}. {heading}")
        value = row[column] or ""
        parts.append(value.strip() if value.strip() else "*(empty)*")
    return "\n\n".join(parts) + "\n"


def facsimiles(blob: bytes | None) -> Facsimiles | None:
    """Decode a Subsection 5.2 BLOB (ZIP with `source_facsimiles.md` and page PNGs)."""
    if not blob:
        return None
    with zipfile.ZipFile(io.BytesIO(blob)) as archive:
        entries = {name: archive.read(name) for name in archive.namelist() if not name.endswith("/")}
    text = entries.get("source_facsimiles.md", b"").decode("utf-8", "replace")
    return Facsimiles(text, entries)


def find_corpus_for(si_id: str, corpora: list[CorpusInfo]) -> CorpusInfo | None:
    """Corpus that holds `si_id` (used when a link leaves the current corpus)."""
    for info in corpora:
        try:
            con = _ro_connect(info.path)
            try:
                if con.execute("SELECT 1 FROM documents WHERE SI_ID = ?", (si_id,)).fetchone():
                    return info
            finally:
                con.close()
        except sqlite3.Error:
            continue
    return None
