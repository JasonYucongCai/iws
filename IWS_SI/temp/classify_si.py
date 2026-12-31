"""IWS_SI/temp/classify_si.py

Assigns Subsection 1.3 "Scientific Classification" (SI v4.0.0 protocol, Section 2.2.3) to every SI document
in IWS_SI/SI_construct/corpus.sqlite.

This is a temporary migration tool, not part of the kernel. It uses the DeepSeek API through the openai SDK
(installed in the pytorch_env conda environment) to run small tool-using agent loops: each loop classifies
a batch of documents, may look up codes in IWS_Kernel/SI_protocol/Standards through tools, and submits the
six fields. Batches run in parallel. Results are saved to si_classification/results.jsonl (resumable) and
written into the corpora only by the `apply` subcommand, which mirrors the kernel's write_section rules
(Subsection 1.3 text format, section_history row, updated_at) and validates every value against the Standards.

Subcommands:
    run    classify pending documents (deduplicated by content) through the LLM agent loops
    apply  validate the saved results and write them into IWS_SI/SI_construct DBs
    status show pending/classified counts per corpus and saved result counts
    verify run the kernel `classification` summary and `verify` operation on each corpus (read-only)

Usage:
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe -B IWS_SI\\temp\\classify_si.py run
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe -B IWS_SI\\temp\\classify_si.py apply
    C:\\Users\\xuanh\\anaconda3\\envs\\pytorch_env\\python.exe -B IWS_SI\\temp\\classify_si.py verify
"""

from __future__ import annotations

import argparse
import asyncio
import collections
import datetime as dt
import hashlib
import json
import math
import os
import random
import re
import sqlite3
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable, Iterable

ROOT = Path(__file__).resolve().parents[2]
STANDARDS_DIR = ROOT / "IWS_Kernel" / "SI_protocol" / "Standards"
CONSTRUCT_DIR = ROOT / "IWS_SI" / "SI_construct"
TEMP_DIR = Path(__file__).resolve().parent
STATE_DIR = TEMP_DIR / "si_classification"
ENV_JSON = ROOT / "IWS_IPP" / "IWS_IPP_LLM_backend" / ".env.json"
KERNEL_EXE = ROOT / "IWS_Kernel" / "SI_protocol" / "si_core" / "build" / "iws_si.exe"

PLACEHOLDER_NA = "Not applicable"
PLACEHOLDER_NR = "Not assessed"
PLACEHOLDERS = (PLACEHOLDER_NA, PLACEHOLDER_NR)
ISCED_UNKNOWN = "9999"

FIELD_NAMES = ["ISCED-F 2013", "NCES CIP 2020", "Knowledge level", "Cognitive difficulty", "Competency",
               "Job responsibility"]
FIELD_KEYS = ["isced_f_2013", "nces_cip_2020", "knowledge_level", "cognitive_difficulty", "competency",
              "job_responsibility"]

PENDING_CLASSIFICATION = (
    "- ISCED-F 2013: `9999`\n"
    "- NCES CIP 2020: Not assessed\n"
    "- Knowledge level: Not assessed\n"
    "- Cognitive difficulty: Not assessed\n"
    "- Competency: Not assessed\n"
    "- Job responsibility: Not assessed"
)

ESCO_URI_RE = re.compile(r"https?://data\.europa\.eu/esco/[^\s)>\]`'\",;]+")


# ----------------------------------------------------------------------------------------------------------------
# Text helpers
# ----------------------------------------------------------------------------------------------------------------

def log(message: str) -> None:
    print(message, flush=True)


def utc_iso_timestamp() -> str:
    """UTC timestamp in the kernel's format (YYYY-MM-DDTHH:MM:SS.mmmZ)."""
    now = dt.datetime.now(dt.timezone.utc)
    return now.strftime("%Y-%m-%dT%H:%M:%S.") + f"{now.microsecond // 1000:03d}Z"


def unquote(value: Any) -> str:
    """Strip whitespace and one surrounding pair of backticks, like si::core::unquote."""
    text = str(value if value is not None else "").strip()
    if len(text) >= 2 and text[0] == "`" and text[-1] == "`":
        text = text[1:-1].strip()
    return text


def one_line(value: Any) -> str:
    """Collapse all whitespace runs into single spaces and strip."""
    return re.sub(r"\s+", " ", unquote(value)).strip()


def format_classification(fields: dict[str, str]) -> str:
    """Format the six fields exactly like si::core::format_classification (first four backtick-quoted)."""
    lines: list[str] = []
    for index, key in enumerate(FIELD_KEYS):
        value = fields[key]
        if index <= 3 and value not in PLACEHOLDERS:
            value = f"`{value}`"
        lines.append(f"- {FIELD_NAMES[index]}: {value}")
    return "\n".join(lines)


def placeholder(value: str) -> str | None:
    lowered = value.strip().lower()
    if lowered == "not applicable":
        return PLACEHOLDER_NA
    if lowered == "not assessed":
        return PLACEHOLDER_NR
    return None


def norm_token(token: str) -> str:
    """Conservative plural/verb suffix stripping used for Standards search only."""
    if len(token) > 5 and token.endswith("ies"):
        token = token[:-3] + "y"
    elif len(token) > 5 and token.endswith("ing"):
        token = token[:-3]
    elif len(token) > 4 and token.endswith("ed"):
        token = token[:-2]
    elif len(token) > 4 and token.endswith("es"):
        token = token[:-2]
    elif len(token) > 3 and token.endswith("s") and not token.endswith("ss"):
        token = token[:-1]
    return token


STOP_WORDS = set(
    "a an the of and or to in for on with by from as is are be this that these those its it their such other "
    "into within over under about than then any all each which who whom whose what when where how not no "
    "can could may might will would shall should do does did done has have had having".split()
)


def tokenize(text: str) -> list[str]:
    tokens = []
    for raw in re.findall(r"[A-Za-z0-9]+", (text or "").lower()):
        if len(raw) <= 1 or raw in STOP_WORDS:
            continue
        tokens.append(norm_token(raw))
    return tokens


class TextIndex:
    """Tiny BM25-style index for Standards code search (titles weighted above body text)."""

    def __init__(self, payloads: list[Any], text_fn: Callable[[Any], tuple[str, str]]):
        self.payloads = payloads
        self.titles: list[str] = []
        self.postings: dict[str, list[tuple[int, float]]] = collections.defaultdict(list)
        df: collections.Counter[str] = collections.Counter()
        for idx, payload in enumerate(payloads):
            title, body = text_fn(payload)
            self.titles.append(title.lower())
            weights: collections.Counter[str] = collections.Counter()
            for token in tokenize(title):
                weights[token] += 3.0
            for token in tokenize(body):
                weights[token] += 1.0
            for token, weight in weights.items():
                self.postings[token].append((idx, weight))
                df[token] += 1
        total = max(1, len(payloads))
        self.idf = {token: math.log(1.0 + (total - count + 0.5) / (count + 0.5)) for token, count in df.items()}

    def search(self, query: str, limit: int = 8) -> list[Any]:
        query = (query or "").strip()
        if not query:
            return []
        scores: dict[int, float] = collections.defaultdict(float)
        for token in tokenize(query):
            idf = self.idf.get(token)
            if idf is None:
                continue
            for idx, weight in self.postings[token]:
                scores[idx] += idf * (1.0 + math.log(weight))
        phrase = query.lower()
        if len(phrase) >= 3:
            for idx, title in enumerate(self.titles):
                if phrase in title:
                    scores[idx] += 6.0
                elif len(phrase) >= 5 and phrase[:5] in title:
                    scores[idx] += 1.0
        if not scores:
            for idx, title in enumerate(self.titles):
                if phrase and phrase in title:
                    scores[idx] = 1.0
        ranked = sorted(scores.items(), key=lambda item: (-item[1], item[0]))
        return [self.payloads[idx] for idx, _ in ranked[:limit]]


# ----------------------------------------------------------------------------------------------------------------
# Standards
# ----------------------------------------------------------------------------------------------------------------

class Standards:
    """Loaded Standards JSON tables plus the Subsection 1.3 validation rules of si_core/classification.cpp."""

    def __init__(self, root: Path = STANDARDS_DIR):
        self.root = root
        isced = json.loads((root / "ISCED-F 2013" / "isced_f_2013.json").read_text(encoding="utf-8"))
        self.isced: dict[str, str] = {}
        self.isced_rows: list[dict[str, Any]] = []
        for row in isced["detailed_fields"]:
            code = str(row["code"]).strip()
            label = str(row.get("label", "")).strip()
            broad = (row.get("broad_field") or {}).get("label", "")
            self.isced[code] = label
            self.isced_rows.append({"code": code, "label": label, "description": row.get("description", ""),
                                    "broad": broad})
        self.isced_search = TextIndex(self.isced_rows, lambda r: (r["label"], r.get("description", "")))

        cip = json.loads((root / "NCES CIP 2020" / "nces_cip_2020.json").read_text(encoding="utf-8"))
        self.cip: dict[str, dict[str, Any]] = {}
        for row in cip["six_digit_series"]:
            code = str(row["code"]).strip()
            action = str(row.get("action", ""))
            current = action not in ("Deleted", "Moved from")
            entry = {"code": code, "title": row.get("title", ""), "definition": row.get("definition", ""),
                     "action": action, "current": current}
            existing = self.cip.get(code)
            if existing is None or (not existing["current"] and current):
                self.cip[code] = entry
        self.cip_current = sorted((e for e in self.cip.values() if e["current"]), key=lambda e: e["code"])
        self.cip_search = TextIndex(self.cip_current, lambda e: (e["title"], e.get("definition", "")))

        eqf = json.loads((root / "EQF" / "eqf_levels.json").read_text(encoding="utf-8"))
        self.eqf = {int(level["level"]): level for level in eqf["levels"]}

        bloom = json.loads((root / "BloomsTaxonomy" / "blooms_taxonomy.json").read_text(encoding="utf-8"))
        self.bloom_rows = bloom["revised_2001"]["levels"]
        self.bloom = [str(level["level"]) for level in self.bloom_rows]
        self.bloom_canonical = {name.lower(): name for name in self.bloom}

        icsc = json.loads((root / "ICSC" / "icsc_master_standard.json").read_text(encoding="utf-8"))
        self.icsc_factors = icsc["master_standard"]["factors"]

        esco = json.loads((root / "ESCO" / "esco_knowledge_concepts.json").read_text(encoding="utf-8"))
        self.esco = [{"uri": c["uri"], "label": c.get("preferred_label", ""),
                      "reuse_level": c.get("reuse_level", "")} for c in esco["concepts"]]
        self.esco_uris = {c["uri"] for c in self.esco}
        self.esco_search = TextIndex(self.esco, lambda c: (c["label"], ""))

    # ---- prompt reference text ---------------------------------------------------------------------------

    def isced_prompt_list(self) -> str:
        groups: collections.OrderedDict[str, list[tuple[str, str]]] = collections.OrderedDict()
        for row in self.isced_rows:
            groups.setdefault(row["broad"] or "Other", []).append((row["code"], row["label"]))
        lines: list[str] = []
        for broad, items in groups.items():
            lines.append(f"{broad}:")
            lines.extend(f"  {code} {label}" for code, label in items)
        return "\n".join(lines)

    def eqf_knowledge_lines(self) -> str:
        return "\n".join(f"   {level} {self.eqf[level].get('knowledge', '')}" for level in sorted(self.eqf))

    # ---- validation ----------------------------------------------------------------------------------------

    def normalize_and_validate(self, raw: dict[str, Any]) -> tuple[dict[str, str], list[str]]:
        errors: list[str] = []
        fields: dict[str, str] = {}

        missing = [key for key in FIELD_KEYS if key not in raw or raw[key] is None]
        for key in missing:
            errors.append(f"missing field {key}")
        if missing:
            return {key: "" for key in FIELD_KEYS}, errors

        isced = one_line(raw["isced_f_2013"])
        fields["isced_f_2013"] = isced

        cip = one_line(raw["nces_cip_2020"])
        cip_ph = placeholder(cip)
        if cip_ph:
            cip = cip_ph
        fields["nces_cip_2020"] = cip

        knowledge = one_line(raw["knowledge_level"])
        kp = placeholder(knowledge)
        if kp:
            knowledge = kp
        fields["knowledge_level"] = knowledge

        cognitive = one_line(raw["cognitive_difficulty"])
        cp = placeholder(cognitive)
        if cp:
            cognitive = cp
        elif cognitive.lower() in self.bloom_canonical:
            cognitive = self.bloom_canonical[cognitive.lower()]
        fields["cognitive_difficulty"] = cognitive

        competency = one_line(raw["competency"])
        c_ph = placeholder(competency)
        fields["competency"] = c_ph or competency

        job = one_line(raw["job_responsibility"])
        j_ph = placeholder(job)
        fields["job_responsibility"] = j_ph or job

        if not re.fullmatch(r"\d{4}", isced) or isced not in self.isced:
            errors.append(f"isced_f_2013 must be a four-digit detailed field code from isced_f_2013.json: {isced!r}")

        if cip not in PLACEHOLDERS:
            if not re.fullmatch(r"\d{2}\.\d{4}", cip):
                errors.append(f"nces_cip_2020 must be NN.NNNN, 'Not applicable' or 'Not assessed': {cip!r}")
            else:
                entry = self.cip.get(cip)
                if entry is None:
                    errors.append(f"nces_cip_2020 code is not in nces_cip_2020.json: {cip}")
                elif not entry["current"]:
                    errors.append(f"nces_cip_2020 code is not current ({entry['action']}): {cip}")

        if knowledge not in PLACEHOLDERS:
            if knowledge not in {str(level) for level in self.eqf}:
                errors.append(f"knowledge_level must be an EQF level 1-8: {knowledge!r}")

        if cognitive not in PLACEHOLDERS and cognitive not in self.bloom:
            errors.append(f"cognitive_difficulty must be one of {', '.join(self.bloom)}: {cognitive!r}")

        if not fields["competency"]:
            errors.append("competency must not be empty")
        elif len(fields["competency"]) > 600:
            errors.append("competency must be at most 600 characters")
        if not fields["job_responsibility"]:
            errors.append("job_responsibility must not be empty")
        elif len(fields["job_responsibility"]) > 600:
            errors.append("job_responsibility must be at most 600 characters")

        for uri in ESCO_URI_RE.findall(fields["competency"]):
            if uri not in self.esco_uris:
                errors.append(f"ESCO URI is not in the local knowledge-concept subset: {uri}")

        return fields, errors

    # ---- tool implementations ------------------------------------------------------------------------------

    def tool_search_isced(self, query: str, limit: int = 8) -> list[dict[str, str]]:
        limit = max(1, min(int(limit or 8), 20))
        results: list[dict[str, str]] = []
        code = query.strip()
        if code in self.isced:
            results.append({"code": code, "label": self.isced[code]})
        for row in self.isced_search.search(query, limit):
            results.append({"code": row["code"], "label": row["label"]})
        unique: list[dict[str, str]] = []
        seen: set[str] = set()
        for item in results:
            if item["code"] not in seen:
                seen.add(item["code"])
                unique.append(item)
        return unique[:limit]

    def tool_search_cip(self, query: str, limit: int = 8) -> list[dict[str, str]]:
        limit = max(1, min(int(limit or 8), 20))
        results: list[dict[str, str]] = []
        code = query.strip()
        if code in self.cip and self.cip[code]["current"]:
            entry = self.cip[code]
            results.append({"code": entry["code"], "title": entry["title"],
                            "definition": one_line(entry["definition"])[:170]})
        for entry in self.cip_search.search(query, limit):
            definition = one_line(entry.get("definition", ""))
            results.append({"code": entry["code"], "title": entry["title"], "definition": definition[:170]})
        unique: list[dict[str, str]] = []
        seen: set[str] = set()
        for item in results:
            if item["code"] not in seen:
                seen.add(item["code"])
                unique.append(item)
        return unique[:limit]

    def tool_get_cip(self, code: str) -> dict[str, Any]:
        code = code.strip()
        entry = self.cip.get(code)
        if entry is None:
            return {"error": f"code {code} is not in nces_cip_2020.json; use search_cip to find current codes"}
        return {"code": entry["code"], "title": entry["title"], "action": entry["action"],
                "current": entry["current"], "definition": one_line(entry.get("definition", ""))[:1000]}

    def tool_search_esco(self, query: str, limit: int = 5) -> list[dict[str, str]]:
        limit = max(1, min(int(limit or 5), 10))
        return [{"uri": c["uri"], "label": c["label"], "reuse_level": c["reuse_level"]}
                for c in self.esco_search.search(query, limit)]


# ----------------------------------------------------------------------------------------------------------------
# Prompts and tools
# ----------------------------------------------------------------------------------------------------------------

SYSTEM_PROMPT_TEMPLATE = """You are the classifier for Subsection 1.3 "Scientific Classification" of IWS Scientific Infrastructure (SI) v4.0.0 documents (protocol Section 2.2.3). You receive a batch of SI documents from one corpus. Classify every document independently from its own content, then call submit_classifications once with one item per document (the same index numbers as in the batch).

The six dimensions are independent. Judge the knowledge the document itself presents, not the degree, job, or seniority of its author or reader. Write Competency and Job responsibility in English even when the document is in another language.

Classify every document independently from its own title, keywords, abstract and excerpt. Documents in one batch often come from different industries or subjects: never copy one document's classification to its neighbours, and never give the whole batch a single uniform code unless every document individually warrants it.

FIELD RULES

- isced_f_2013 (required): four-digit UNESCO ISCED-F 2013 detailed field code for the primary knowledge domain (subject matter) of the document. Pick the most specific accurate code from the ISCED-F list below. Use "9999" only when the domain is genuinely unknown or the document has no substantive subject of its own (for example a root index that only lists other documents). Never use "Not applicable" or "Not assessed" here.
   Domain guidance for industry-classification entries and company or institution records:
   - For an entry of an industry or activity classification (a category name plus an industry code, e.g. "Crop and animal production", "Wood processing, wood/bamboo products", "Securities brokerage", "Internet data services"), the knowledge domain is the field that studies or teaches that activity itself, NOT Economics. Map the named activity to its field, for example: crop and livestock farming -> 0811; forestry -> 0821; fishing -> 0831; mining -> 0724; food processing -> 0721; textiles, clothing and leather -> 0723; wood, paper, plastic and glass products -> 0722; chemical industry -> 0711; metal trades and machinery -> 0715; motor vehicles, ships and aircraft -> 0716; electrical equipment, electronics and instruments -> 0713 or 0714; construction -> 0732; wholesale and retail -> 0416; transport, logistics, warehousing and postal -> 1041; hotels and restaurants -> 1013; banking, securities, insurance and other finance -> 0412; accounting and tax -> 0411; software, internet and IT services -> 0613 (or 0612 for network/database services); education -> 0110-0114; health -> 091x; arts, sports and recreation -> 0211, 0215 or 1014; scientific research -> the science field concerned.
   - Use 0311 Economics ONLY when the document itself is about economics as a discipline (economic theory, policy, markets, macroeconomics or microeconomics). Never use 0311 as a default for an industry-classification entry or a business record.
   - For a profile of a named company, institution or other organization (not an activity category), use the domain of the industry or activity it operates in, following the same guidance.

- nces_cip_2020: U.S. NCES CIP 2020 six-digit program code "NN.NNNN" whose program definition best matches the subject of the document. Compare CIP program definitions with search_cip / get_cip; never derive the CIP code mechanically from the ISCED-F code. Only current codes are allowed (not "Deleted" or "Moved from"). Prefer a specific program code when its definition fits; use a general NN.XX01 code when no specific one matches. Do not answer "Not applicable" merely because the document is a textbook excerpt, glossary entry, or activity-classification entry rather than a college syllabus: if an instructional program definition covers the document's subject, give its code (for an activity-classification entry, choose the program that teaches that activity's subject, e.g. crop production -> a Crop Production program, banking -> a Banking and Financial Support Services program). Use "Not applicable" when no U.S. instructional program corresponds to the content at all, for example the profile of a specific named company or institution, a root or hub index that only lists other documents, or a directory listing. Use "Not assessed" only when the excerpt is too thin to identify the subject.

- knowledge_level: one EQF knowledge descriptor level "1"-"8" for the depth and complexity of the knowledge the document itself presents (not the reader's qualification). Descriptors:
{eqf_lines}
   Typical anchors: a single glossary definition or simple classification entry -> 2; an introductory textbook section -> 3-4; an exam-level professional curriculum chapter -> 4-5; a specialised upper-level or graduate textbook treatment -> 6-7; a research-frontier result -> 7-8.

- cognitive_difficulty: exactly one of Remember, Understand, Apply, Analyze, Evaluate, Create: the dominant cognitive operation a reader must perform to understand or use this document's content.
   Remember: recall facts, definitions, names, formulas, classification entries.
   Understand: explain, interpret, paraphrase, classify, summarize, give examples.
   Apply: use knowledge in concrete or new situations; execute procedures, calculate, solve routine problems.
   Analyze: break material into parts; compare, differentiate, explain relationships, determine causes.
   Evaluate: judge, critique, assess methods or materials against criteria.
   Create: synthesize a new whole; design, plan, produce original work.
   Choose the highest operation the document substantially demands; do not pick Apply for a text that only explains a procedure, or Remember for a text that argues or compares.

- competency: what the user must be able to do after studying this document: ONE natural English sentence, at most 35 words, beginning with an action verb, appropriate to the chosen knowledge_level and guided by the EQF skills descriptors (level 1: carry out simple tasks under direct supervision; 2: use relevant information and simple rules/tools to solve routine problems; 3: select and apply basic methods, tools, materials and information to accomplish tasks; 4: generate solutions to specific problems in a field; 5: develop creative solutions to abstract problems; 6: solve complex and unpredictable problems with mastery and innovation; 7: solve specialised research/innovation problems and integrate knowledge from different fields; 8: solve critical problems and extend or redefine existing knowledge or practice). Do not copy source phrases verbatim. Where a clearly relevant ESCO knowledge concept exists, cite its URI exactly as returned by search_esco, in parentheses at the end (at most two URIs). Never state a proficiency score. Use "Not applicable" only if the document demands no ability at all.

- job_responsibility: if the document defines or describes the responsibilities of a specific job role (a job posting, job description, or professional duties standard), describe that role's scope, judgment, and accountability in ONE English sentence using the UN ICSC Master Standard factors (I Professional knowledge; II Difficulty of work; III Independence of work; IV Work relationships; V Supervisory responsibility; VI Impact of work). For study material, textbook sections, practice problems, glossary entries, company or institution profiles, classification entries, indexes, and other content that does not define a job role, use "Not applicable". Use "Not assessed" only when a role is clearly implied but the excerpt gives insufficient evidence.

ISCED-F 2013 detailed fields (code label):
{isced_list}

OUTPUT RULES
- Every value is one line of plain text: no line breaks, no markdown, no backticks.
- knowledge_level is "1".."8"; cognitive_difficulty is exactly Remember, Understand, Apply, Analyze, Evaluate or Create; nces_cip_2020 is "NN.NNNN", "Not applicable" or "Not assessed".
- Confirm codes with the lookup tools whenever you are not certain. submit_classifications validates every item against the Standards and returns errors if anything is invalid; fix the errors and resubmit.
"""

ISP_TEMPLATE = """Corpus: {corpus_key} ({corpus_label})
This batch contains {count} SI document(s) from this corpus. Each document is an SI v4.0.0 record; the excerpt is the beginning of Section 2 Source Extraction.

{blocks}

Classify all {count} document(s). Look up codes with the tools when needed, then call submit_classifications with items for indices 0..{last_index}."""


def build_system_prompt(std: Standards) -> str:
    return SYSTEM_PROMPT_TEMPLATE.format(eqf_lines=std.eqf_knowledge_lines(), isced_list=std.isced_prompt_list())


TOOLS = [
    {
        "type": "function",
        "function": {
            "name": "search_isced",
            "description": "Search the ISCED-F 2013 detailed fields by English keywords; returns code and label.",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "English keywords describing the subject field"},
                    "limit": {"type": "integer", "description": "Maximum results (default 8)"},
                },
                "required": ["query"],
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "search_cip",
            "description": "Search current NCES CIP 2020 six-digit program codes by English keywords and compare titles/definitions.",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "English keywords describing the instructional program subject"},
                    "limit": {"type": "integer", "description": "Maximum results (default 8)"},
                },
                "required": ["query"],
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "get_cip",
            "description": "Get the full definition and current status of one NCES CIP 2020 six-digit code.",
            "parameters": {
                "type": "object",
                "properties": {"code": {"type": "string", "description": "CIP code like 52.0801"}},
                "required": ["code"],
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "search_esco",
            "description": "Search the local ESCO knowledge concepts subset; returns exact URIs and labels for citations in competency.",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "English keywords describing a skill or knowledge concept"},
                    "limit": {"type": "integer", "description": "Maximum results (default 5)"},
                },
                "required": ["query"],
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "submit_classifications",
            "description": "Submit the final Subsection 1.3 classification for every document in the batch.",
            "parameters": {
                "type": "object",
                "properties": {
                    "items": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "index": {"type": "integer"},
                                "isced_f_2013": {"type": "string"},
                                "nces_cip_2020": {"type": "string"},
                                "knowledge_level": {"type": "string"},
                                "cognitive_difficulty": {"type": "string"},
                                "competency": {"type": "string"},
                                "job_responsibility": {"type": "string"},
                            },
                            "required": ["index", "isced_f_2013", "nces_cip_2020", "knowledge_level",
                                         "cognitive_difficulty", "competency", "job_responsibility"],
                        },
                    },
                },
                "required": ["items"],
            },
        },
    },
]


def flatten(text: str | None, limit: int) -> str:
    return re.sub(r"\s+", " ", text or "").strip()[:limit]


@dataclass
class Doc:
    corpus: str
    corpus_key: str
    si_id: str
    title: str
    keywords: str
    abstract: str
    section2: str
    sig: str

    def prompt_block(self, index: int) -> str:
        return (
            f"### Document {index}\n"
            f"SI_ID: {self.si_id}\n"
            f"Title: {flatten(self.title, 320)}\n"
            f"Keywords: {flatten(self.keywords, 260)}\n"
            f"Abstract: {flatten(self.abstract, 520)}\n"
            f"Excerpt: {flatten(self.section2, 950)}"
        )


def build_user_prompt(std: Standards, docs: list[Doc], corpus_label: str) -> str:
    blocks = "\n\n".join(doc.prompt_block(index) for index, doc in enumerate(docs))
    corpus_key = docs[0].corpus_key if docs else ""
    return ISP_TEMPLATE.format(corpus_key=corpus_key, corpus_label=corpus_label, count=len(docs), blocks=blocks,
                               last_index=len(docs) - 1)


def tool_result_error(message: str) -> dict[str, Any]:
    return {"error": message}


def run_tool(name: str, args: dict[str, Any], std: Standards) -> dict[str, Any] | list[Any]:
    try:
        if name == "search_isced":
            return std.tool_search_isced(str(args.get("query", "")), int(args.get("limit", 8)))
        if name == "search_cip":
            return std.tool_search_cip(str(args.get("query", "")), int(args.get("limit", 8)))
        if name == "get_cip":
            return std.tool_get_cip(str(args.get("code", "")))
        if name == "search_esco":
            return std.tool_search_esco(str(args.get("query", "")), int(args.get("limit", 5)))
        return tool_result_error(f"unknown tool {name}")
    except Exception as error:  # noqa: BLE001 - tool errors go back to the model
        return tool_result_error(f"{type(error).__name__}: {error}")


def validate_submission(raw_items: Any, docs: list[Doc], std: Standards) -> tuple[list[dict[str, str]] | None, list[str], list[str]]:
    """Validate a submit_classifications payload. Returns (fields_by_index or None, errors, warnings)."""
    errors: list[str] = []
    warnings: list[str] = []
    if not isinstance(raw_items, list):
        return None, ["items must be an array of classification objects"], warnings
    by_index: dict[int, dict[str, str]] = {}
    for position, item in enumerate(raw_items):
        if not isinstance(item, dict):
            errors.append(f"item {position}: must be an object")
            continue
        index = item.get("index")
        if not isinstance(index, int) or isinstance(index, bool):
            errors.append(f"item {position}: index must be an integer")
            continue
        if index < 0 or index >= len(docs):
            errors.append(f"item {position}: index {index} is out of range 0..{len(docs) - 1}")
            continue
        if index in by_index:
            errors.append(f"index {index}: appears more than once")
            continue
        fields, field_errors = std.normalize_and_validate(item)
        for field_error in field_errors:
            errors.append(f"index {index}: {field_error}")
        if fields["competency"] == PLACEHOLDER_NA:
            warnings.append(f"index {index}: competency is Not applicable")
        if fields["job_responsibility"] == PLACEHOLDER_NR:
            warnings.append(f"index {index}: job_responsibility is Not assessed")
        by_index[index] = fields
    for index in range(len(docs)):
        if index not in by_index:
            errors.append(f"index {index}: missing")
    if errors:
        return None, errors, warnings
    return [by_index[index] for index in range(len(docs))], [], warnings


# ----------------------------------------------------------------------------------------------------------------
# Corpus access
# ----------------------------------------------------------------------------------------------------------------

def corpus_databases(construct_dir: Path) -> list[Path]:
    return sorted(construct_dir.rglob("corpus.sqlite"))


def corpus_rel(path: Path, construct_dir: Path) -> str:
    return path.parent.relative_to(construct_dir).as_posix()


def content_signature(title: str, keywords: str, abstract: str, section2: str) -> str:
    digest = hashlib.sha256()
    for part in (title, keywords, abstract, section2):
        digest.update((part or "").encode("utf-8"))
        digest.update(b"\x1f")
    return digest.hexdigest()[:40]


def connect_readonly(path: Path) -> sqlite3.Connection:
    return sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)


def load_corpus_docs(path: Path, rel: str, construct_dir: Path) -> tuple[list[Doc], str]:
    conn = connect_readonly(path)
    try:
        meta = dict(conn.execute("SELECT key, value FROM metadata").fetchall())
        corpus_key = meta.get("corpus_key") or ("SI_construct/" + rel)
        rows = conn.execute(
            "SELECT SI_ID, SI_Section_1_1, SI_Section_1_2, SI_Section_1_3, SI_Section_1_4, SI_Section_2 "
            "FROM documents ORDER BY id_i"
        ).fetchall()
    finally:
        conn.close()
    docs: list[Doc] = []
    for si_id, title, keywords, _class, abstract, section2 in rows:
        title = title or ""
        keywords = keywords or ""
        abstract = abstract or ""
        section2 = section2 or ""
        docs.append(Doc(corpus=rel, corpus_key=corpus_key, si_id=si_id, title=title, keywords=keywords,
                        abstract=abstract, section2=section2,
                        sig=content_signature(title, keywords, abstract, section2)))
    return docs, corpus_key


def corpus_label(path: Path, construct_dir: Path) -> str:
    meta_title = ""
    try:
        conn = connect_readonly(path)
        meta = dict(conn.execute("SELECT key, value FROM metadata").fetchall())
        meta_title = meta.get("corpus_title") or ""
        conn.close()
    except Exception:  # noqa: BLE001
        pass
    rel = corpus_rel(path, construct_dir)
    return f"{meta_title}; {rel}" if meta_title else rel


# ----------------------------------------------------------------------------------------------------------------
# LLM configuration
# ----------------------------------------------------------------------------------------------------------------

@dataclass
class LlmConfig:
    api_key: str
    base_url: str
    model: str


def load_llm_config(env_path: Path, model_override: str | None) -> LlmConfig:
    if not env_path.exists():
        raise SystemExit(f"LLM config not found: {env_path}")
    data = json.loads(env_path.read_text(encoding="utf-8"))
    for provider in data.get("providers", []):
        if provider.get("vendor") != "deepseek" and provider.get("name") != "deepseek":
            continue
        models = provider.get("models") or []
        if not models:
            continue
        chosen = None
        if model_override:
            for model in models:
                if model.get("id") == model_override:
                    chosen = model
                    break
            if chosen is None:
                continue
        else:
            chosen = models[0]
        api_key = provider.get("apiKey")
        if not api_key:
            raise SystemExit("DeepSeek provider has no apiKey in .env.json")
        return LlmConfig(api_key=api_key, base_url=str(chosen.get("url") or "https://api.deepseek.com"),
                         model=str(chosen.get("id") or "deepseek-flash"))
    raise SystemExit("No DeepSeek provider/model found in .env.json")


# ----------------------------------------------------------------------------------------------------------------
# Agent loop
# ----------------------------------------------------------------------------------------------------------------

class BatchFailure(Exception):
    pass


MAX_ROUNDS = 10


async def create_chat(client: Any, model: str, effort: str | None, messages: list[dict[str, Any]],
                      sem: asyncio.Semaphore, stats: dict[str, int]) -> Any:
    import openai

    last_error: Exception | None = None
    for attempt in range(8):
        try:
            async with sem:
                kwargs: dict[str, Any] = {
                    "model": model,
                    "messages": messages,
                    "tools": TOOLS,
                    "tool_choice": "auto",
                    "max_tokens": 16000,
                }
                if effort:
                    kwargs["reasoning_effort"] = effort
                response = await client.chat.completions.create(**kwargs)
            usage = getattr(response, "usage", None)
            if usage is not None:
                stats["prompt_tokens"] += int(getattr(usage, "prompt_tokens", 0) or 0)
                stats["completion_tokens"] += int(getattr(usage, "completion_tokens", 0) or 0)
                stats["requests"] += 1
                details = getattr(usage, "completion_tokens_details", None)
                if details is not None:
                    stats["reasoning_tokens"] += int(getattr(details, "reasoning_tokens", 0) or 0)
                stats["cached_tokens"] += int(getattr(usage, "prompt_cache_hit_tokens", 0) or 0)
            return response
        except openai.BadRequestError as error:
            last_error = error
            if effort and "reasoning" in str(error).lower():
                effort = None
                continue
            raise BatchFailure(f"bad request: {error}") from error
        except (openai.RateLimitError, openai.APIConnectionError, openai.APITimeoutError,
                openai.InternalServerError) as error:
            last_error = error
            delay = min(60.0, 2.0 ** attempt + random.random())
            await asyncio.sleep(delay)
        except Exception as error:  # noqa: BLE001 - retry unexpected transport errors a few times
            last_error = error
            delay = min(30.0, 1.5 ** attempt + random.random())
            await asyncio.sleep(delay)
    raise BatchFailure(f"API request failed after retries: {type(last_error).__name__}: {last_error}")


async def classify_batch(client: Any, model: str, effort: str | None, std: Standards, docs: list[Doc],
                         corpus_desc: str, sem: asyncio.Semaphore, stats: dict[str, int],
                         system_prompt: str) -> list[dict[str, str]]:
    messages: list[dict[str, Any]] = [
        {"role": "system", "content": system_prompt},
        {"role": "user", "content": build_user_prompt(std, docs, corpus_desc)},
    ]
    for _round in range(MAX_ROUNDS):
        response = await create_chat(client, model, effort, messages, sem, stats)
        choice = response.choices[0]
        if getattr(choice, "finish_reason", None) == "length":
            raise BatchFailure("model stopped because of the output token limit")
        message = choice.message
        tool_calls = list(getattr(message, "tool_calls", None) or [])
        if not tool_calls:
            messages.append({"role": "assistant", "content": message.content or ""})
            messages.append({"role": "user",
                             "content": "Call submit_classifications now with one item for every document index."})
            continue
        messages.append({
            "role": "assistant",
            "content": message.content or "",
            "tool_calls": [
                {"id": call.id, "type": "function",
                 "function": {"name": call.function.name, "arguments": call.function.arguments}}
                for call in tool_calls
            ],
        })
        for call in tool_calls:
            name = call.function.name
            raw_arguments = call.function.arguments or "{}"
            try:
                arguments = json.loads(raw_arguments)
            except json.JSONDecodeError:
                arguments = None
            if name == "submit_classifications" and isinstance(arguments, dict):
                fields_by_index, errors, _warnings = validate_submission(arguments.get("items"), docs, std)
                if fields_by_index is not None:
                    return fields_by_index
                result: Any = {"accepted": False, "errors": errors[:30]}
            elif arguments is None:
                result = tool_result_error("arguments were not valid JSON")
            elif isinstance(arguments, dict):
                result = run_tool(name, arguments, std)
            else:
                result = tool_result_error("arguments must be a JSON object")
            messages.append({"role": "tool", "tool_call_id": call.id,
                             "content": json.dumps(result, ensure_ascii=False)})
    raise BatchFailure(f"no accepted submission after {MAX_ROUNDS} rounds")


# ----------------------------------------------------------------------------------------------------------------
# Batch planning
# ----------------------------------------------------------------------------------------------------------------

def chunk_docs(docs: list[Doc], max_docs: int, max_chars: int) -> list[list[Doc]]:
    batches: list[list[Doc]] = []
    current: list[Doc] = []
    current_chars = 0
    for doc in docs:
        size = len(doc.prompt_block(0)) + 10
        if current and (len(current) >= max_docs or current_chars + size > max_chars):
            batches.append(current)
            current = []
            current_chars = 0
        current.append(doc)
        current_chars += size
    if current:
        batches.append(current)
    return batches


def sample_evenly(items: list[Any], limit: int) -> list[Any]:
    if limit <= 0 or len(items) <= limit:
        return items
    step = len(items) / limit
    selected = []
    seen: set[int] = set()
    for index in range(limit):
        position = min(len(items) - 1, int(index * step))
        while position in seen and position + 1 < len(items):
            position += 1
        if position not in seen:
            seen.add(position)
            selected.append(items[position])
    return selected


def load_saved_results(results_path: Path) -> dict[str, dict[str, Any]]:
    saved: dict[str, dict[str, Any]] = {}
    if not results_path.exists():
        return saved
    with results_path.open("r", encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if not line:
                continue
            try:
                record = json.loads(line)
            except json.JSONDecodeError:
                continue
            sig = record.get("sig")
            if sig and all(k in record for k in FIELD_KEYS):
                saved[sig] = record
    return saved


# ----------------------------------------------------------------------------------------------------------------
# `run` command
# ----------------------------------------------------------------------------------------------------------------

def collect_plan(args: argparse.Namespace, std: Standards) -> tuple[list[list[Doc]], dict[str, int]]:
    construct_dir = Path(args.construct_dir).resolve()
    state_dir = Path(args.state).resolve()
    results_path = state_dir / "results.jsonl"
    saved = load_saved_results(results_path)
    seen: set[str] = set(saved.keys())

    filters = list(args.corpus or [])
    by_corpus: collections.OrderedDict[str, list[Doc]] = collections.OrderedDict()
    labels: dict[str, str] = {}
    for db in corpus_databases(construct_dir):
        rel = corpus_rel(db, construct_dir)
        if filters and not any(f in rel for f in filters):
            continue
        docs, _corpus_key = load_corpus_docs(db, rel, construct_dir)
        labels[rel] = corpus_label(db, construct_dir)
        by_corpus[rel] = docs

    batches: list[list[Doc]] = []
    totals = {"docs_in_corpora": 0, "new_docs": 0, "already_saved": 0, "batches": 0}
    for rel, docs in by_corpus.items():
        totals["docs_in_corpora"] += len(docs)
        unique: list[Doc] = []
        local_seen: set[str] = set()
        for doc in docs:
            if doc.sig in seen or doc.sig in local_seen:
                continue
            local_seen.add(doc.sig)
            unique.append(doc)
        totals["already_saved"] += len(docs) - len(unique)
        if args.limit:
            unique = sample_evenly(unique, args.limit)
        for doc in unique:
            seen.add(doc.sig)
        totals["new_docs"] += len(unique)
        for chunk in chunk_docs(unique, args.batch_size, args.max_chars):
            batches.append(chunk)
    totals["batches"] = len(batches)
    # Corpus label is stored on Doc.corpus; resolve later through args mapping.
    args._corpus_labels = labels  # type: ignore[attr-defined]
    return batches, totals


async def run_batches(batches: list[list[Doc]], args: argparse.Namespace, std: Standards,
                      results_path: Path, errors_path: Path) -> None:
    import openai

    llm = load_llm_config(Path(args.env_json), args.model)
    log(f"model={llm.model} base_url={llm.base_url} batches={len(batches)} concurrency={args.concurrency} "
        f"effort={args.effort}")
    client = openai.AsyncOpenAI(api_key=llm.api_key, base_url=llm.base_url, timeout=300.0, max_retries=4)
    sem = asyncio.Semaphore(args.concurrency)
    stats = {"prompt_tokens": 0, "completion_tokens": 0, "reasoning_tokens": 0, "cached_tokens": 0, "requests": 0}
    progress = {"batches_done": 0, "docs_done": 0, "errors": 0, "failed_docs": 0, "warnings": 0}
    started = time.monotonic()
    labels: dict[str, str] = getattr(args, "_corpus_labels", {})
    system_prompt = build_system_prompt(std)
    results_handle = results_path.open("a", encoding="utf-8")
    errors_handle = errors_path.open("a", encoding="utf-8")

    def emit_results(docs: list[Doc], fields_list: list[dict[str, str]]) -> None:
        for doc, fields in zip(docs, fields_list):
            record = {"corpus": doc.corpus, "SI_ID": doc.si_id, "sig": doc.sig, **fields,
                      "model": llm.model, "classified_at": utc_iso_timestamp()}
            results_handle.write(json.dumps(record, ensure_ascii=False) + "\n")
        results_handle.flush()

    def emit_error(docs: list[Doc], message: str) -> None:
        record = {"corpus": docs[0].corpus if docs else "", "SI_IDs": [d.si_id for d in docs],
                  "sigs": [d.sig for d in docs], "error": message, "at": utc_iso_timestamp()}
        errors_handle.write(json.dumps(record, ensure_ascii=False) + "\n")
        errors_handle.flush()

    async def handle(batch: list[Doc]) -> None:
        if not batch:
            return
        try:
            fields_list = await classify_batch(client, llm.model, args.effort, std, batch,
                                               labels.get(batch[0].corpus, batch[0].corpus), sem, stats,
                                               system_prompt)
        except asyncio.CancelledError:
            raise
        except Exception as error:  # noqa: BLE001 - split the batch, then record failures
            if len(batch) > 1:
                midpoint = len(batch) // 2
                await handle(batch[:midpoint])
                await handle(batch[midpoint:])
                return
            progress["failed_docs"] += len(batch)
            emit_error(batch, f"{type(error).__name__}: {error}")
            log(f"FAILED doc {batch[0].si_id} ({batch[0].corpus}): {type(error).__name__}: {str(error)[:200]}")
            return
        emit_results(batch, fields_list)
        progress["batches_done"] += 1
        progress["docs_done"] += len(batch)
        if progress["batches_done"] % max(1, len(batches) // 40) == 0 or progress["batches_done"] == len(batches):
            elapsed = time.monotonic() - started
            log(f"[{progress['batches_done']}/{len(batches)} batches] docs={progress['docs_done']} "
                f"failed_docs={progress['failed_docs']} elapsed={elapsed:.0f}s "
                f"requests={stats['requests']} tokens_in={stats['prompt_tokens']} "
                f"tokens_out={stats['completion_tokens']} (reasoning={stats['reasoning_tokens']})")

    try:
        await asyncio.gather(*(handle(batch) for batch in batches))
    finally:
        results_handle.close()
        errors_handle.close()
        elapsed = time.monotonic() - started
        log(f"done: docs={progress['docs_done']} failed_docs={progress['failed_docs']} batches={len(batches)} "
            f"elapsed={elapsed:.0f}s requests={stats['requests']} tokens_in={stats['prompt_tokens']} "
            f"tokens_out={stats['completion_tokens']} reasoning={stats['reasoning_tokens']} "
            f"cached={stats['cached_tokens']}")


def cmd_run(args: argparse.Namespace) -> int:
    std = Standards()
    state_dir = Path(args.state).resolve()
    state_dir.mkdir(parents=True, exist_ok=True)
    batches, totals = collect_plan(args, std)
    log(f"plan: corpora_docs={totals['docs_in_corpora']} already_saved_or_duplicate={totals['already_saved']} "
        f"new_docs={totals['new_docs']} batches={totals['batches']}")
    if not batches:
        log("nothing to do")
        return 0
    asyncio.run(run_batches(batches, args, std, state_dir / "results.jsonl", state_dir / "errors.jsonl"))
    return 0


# ----------------------------------------------------------------------------------------------------------------
# `apply` command
# ----------------------------------------------------------------------------------------------------------------

def cmd_apply(args: argparse.Namespace) -> int:
    std = Standards()
    construct_dir = Path(args.construct_dir).resolve()
    state_dir = Path(args.state).resolve()
    results_path = state_dir / "results.jsonl"
    saved = load_saved_results(results_path)
    log(f"loaded {len(saved)} unique saved results from {results_path}")
    filters = list(args.corpus or [])

    plans: list[dict[str, Any]] = []
    total_missing = 0
    total_invalid = 0
    for db in corpus_databases(construct_dir):
        rel = corpus_rel(db, construct_dir)
        if filters and not any(f in rel for f in filters):
            continue
        docs, _corpus_key = load_corpus_docs(db, rel, construct_dir)
        conn = connect_readonly(db)
        current = dict(conn.execute("SELECT SI_ID, SI_Section_1_3 FROM documents").fetchall())
        conn.close()
        plan = {"rel": rel, "path": db, "docs": len(docs), "missing": [], "invalid": [], "changes": [],
                "already": 0}
        for doc in docs:
            old_value = (current.get(doc.si_id) or "").strip()
            record = saved.get(doc.sig)
            if record is None:
                plan["missing"].append(doc.si_id)
                continue
            raw_fields = {key: record.get(key, "") for key in FIELD_KEYS}
            fields, errors = std.normalize_and_validate(raw_fields)
            if errors:
                plan["invalid"].append((doc.si_id, errors))
                continue
            new_value = format_classification(fields)
            if old_value == new_value:
                plan["already"] += 1
            else:
                plan["changes"].append((doc.si_id, old_value, new_value))
        total_missing += len(plan["missing"])
        total_invalid += len(plan["invalid"])
        plans.append(plan)
        log(f"{rel}: docs={plan['docs']} ready_unchanged={plan['already']} to_update={len(plan['changes'])} "
            f"missing={len(plan['missing'])} invalid={len(plan['invalid'])}")

    if total_invalid:
        for plan in plans:
            for si_id, errors in plan["invalid"]:
                log(f"INVALID {plan['rel']} {si_id}: {'; '.join(errors)}")
        log(f"aborting: {total_invalid} saved results fail Standards validation")
        return 1
    if total_missing and not args.allow_missing:
        for plan in plans:
            if plan["missing"]:
                log(f"MISSING {plan['rel']}: {len(plan['missing'])} documents without saved results, "
                    f"e.g. {plan['missing'][0]}")
        log(f"aborting: {total_missing} documents have no saved result (use --allow-missing for a partial apply)")
        return 1
    if args.dry_run:
        log("dry run: no files written")
        return 0

    backup_path = state_dir / "before_1_3.jsonl"
    backup_handle = backup_path.open("a", encoding="utf-8")
    updated_total = 0
    try:
        for plan in plans:
            changes: list[tuple[str, str, str]] = plan["changes"]
            if not changes and not args.touch_metadata:
                continue
            conn = sqlite3.connect(str(plan["path"]), timeout=120.0, isolation_level=None)
            try:
                conn.execute("BEGIN IMMEDIATE")
                now = utc_iso_timestamp()
                for si_id, old_value, new_value in changes:
                    backup_handle.write(json.dumps(
                        {"corpus": plan["rel"], "SI_ID": si_id, "previous": old_value}, ensure_ascii=False) + "\n")
                    conn.execute(
                        "INSERT INTO section_history(SI_ID, section, previous_value) VALUES (?, ?, ?)",
                        (si_id, "SI_Section_1_3", old_value),
                    )
                    conn.execute(
                        "UPDATE documents SET SI_Section_1_3 = ?, updated_at = ? WHERE SI_ID = ?",
                        (new_value, now, si_id),
                    )
                pending_after = conn.execute(
                    "SELECT count(*) FROM documents WHERE trim(SI_Section_1_3) = ?", (PENDING_CLASSIFICATION,)
                ).fetchone()[0]
                remaining_missing = len(plan["missing"])
                status = "classified" if pending_after == 0 and remaining_missing == 0 else "pending"
                conn.execute(
                    "INSERT INTO metadata(key, value) VALUES('scientific_classification_status', ?) "
                    "ON CONFLICT(key) DO UPDATE SET value = excluded.value", (status,)
                )
                conn.execute("COMMIT")
                updated_total += len(changes)
                log(f"{plan['rel']}: updated={len(changes)} pending_after={pending_after} status={status}")
            except Exception:
                conn.execute("ROLLBACK")
                raise
            finally:
                conn.close()
    finally:
        backup_handle.close()
    log(f"apply complete: updated={updated_total} backup={backup_path}")
    return 0


# ----------------------------------------------------------------------------------------------------------------
# `status` and `verify` commands
# ----------------------------------------------------------------------------------------------------------------

def cmd_status(args: argparse.Namespace) -> int:
    construct_dir = Path(args.construct_dir).resolve()
    state_dir = Path(args.state).resolve()
    saved = load_saved_results(state_dir / "results.jsonl")
    filters = list(args.corpus or [])
    log(f"saved results: {len(saved)}")
    grand = collections.Counter()
    for db in corpus_databases(construct_dir):
        rel = corpus_rel(db, construct_dir)
        if filters and not any(f in rel for f in filters):
            continue
        conn = connect_readonly(db)
        total = conn.execute("SELECT count(*) FROM documents").fetchone()[0]
        pending = conn.execute("SELECT count(*) FROM documents WHERE trim(SI_Section_1_3) = ?",
                               (PENDING_CLASSIFICATION,)).fetchone()[0]
        meta = dict(conn.execute("SELECT key, value FROM metadata").fetchall())
        conn.close()
        docs, _ = load_corpus_docs(db, rel, construct_dir)
        covered = len({d.sig for d in docs if d.sig in saved})
        grand.update({"total": total, "pending": pending, "covered": covered})
        log(f"{rel}: documents={total} pending={pending} classified={total - pending} "
            f"saved_covering={covered} status={meta.get('scientific_classification_status')}")
    log(f"TOTAL documents={grand['total']} pending={grand['pending']} classified={grand['total'] - grand['pending']} "
        f"saved_covering={grand['covered']}")
    return 0


def cmd_verify(args: argparse.Namespace) -> int:
    construct_dir = Path(args.construct_dir).resolve()
    kernel = Path(args.kernel).resolve()
    if not kernel.exists():
        raise SystemExit(f"kernel executable not found: {kernel}")
    filters = list(args.corpus or [])
    env = dict(os.environ, IWS_SI_STANDARDS=str(STANDARDS_DIR))
    failures = 0
    grand = collections.Counter()
    for db in corpus_databases(construct_dir):
        rel = corpus_rel(db, construct_dir)
        if filters and not any(f in rel for f in filters):
            continue
        summary_proc = subprocess.run(
            [str(kernel), "classification", "--database", str(db), "--standards", str(STANDARDS_DIR)],
            capture_output=True, env=env, timeout=900,
        )
        try:
            summary_env = json.loads(summary_proc.stdout.decode("utf-8"))
        except json.JSONDecodeError:
            log(f"{rel}: classification produced non-JSON output: {summary_proc.stdout[:200]!r}")
            failures += 1
            continue
        if not summary_env.get("ok"):
            log(f"{rel}: classification failed: {summary_env.get('error')}")
            failures += 1
            continue
        result = summary_env["result"]
        verify_proc = subprocess.run(
            [str(kernel), "verify", "--database", str(db), "--standards", str(STANDARDS_DIR),
             "--blobs", "false", "--full-integrity", "false"],
            capture_output=True, env=env, timeout=1800,
        )
        try:
            verify_env = json.loads(verify_proc.stdout.decode("utf-8"))
        except json.JSONDecodeError:
            log(f"{rel}: verify produced non-JSON output: {verify_proc.stdout[:200]!r}")
            failures += 1
            continue
        if verify_env.get("ok"):
            v = verify_env.get("result", {})
        else:
            v = {"ok": False, "errors": 1, "warnings": 0, "issues": [
                {"severity": "error", "message": str(verify_env.get("error"))}]}

        def count_of(value: Any) -> int:
            return value if isinstance(value, int) else len(value) if isinstance(value, list) else 0

        error_count = count_of(v.get("errors", 0))
        warning_count = count_of(v.get("warnings", 0))
        ok = bool(verify_env.get("ok")) and bool(v.get("ok", True)) and error_count == 0 and \
            result.get("invalid", 0) == 0 and result.get("pending", 0) == 0
        if not ok:
            failures += 1
        grand.update({"documents": result.get("documents", 0), "pending": result.get("pending", 0),
                      "classified": result.get("classified", 0), "invalid": result.get("invalid", 0),
                      "errors": error_count})
        log(f"{rel}: documents={result.get('documents')} classified={result.get('classified')} "
            f"pending={result.get('pending')} invalid={result.get('invalid')} "
            f"verify_ok={verify_env.get('ok')} errors={error_count} warnings={warning_count} "
            f"fts_mismatch/other={'none' if ok else 'CHECK'}")
        if error_count:
            for item in v.get("issues", [])[:5]:
                log(f"    issue: {item}")
    log(f"VERIFY TOTAL documents={grand['documents']} classified={grand['classified']} "
        f"pending={grand['pending']} invalid={grand['invalid']} errors={grand['errors']} failing_corpora={failures}")
    return 1 if failures else 0


# ----------------------------------------------------------------------------------------------------------------
# CLI
# ----------------------------------------------------------------------------------------------------------------

def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--construct-dir", default=str(CONSTRUCT_DIR), help="SI_construct directory")
    parser.add_argument("--state", default=str(STATE_DIR), help="state directory for results/backups")
    parser.add_argument("--corpus", action="append", default=[], help="only corpora whose relative path contains this text")
    sub = parser.add_subparsers(dest="command", required=True)

    run = sub.add_parser("run", help="classify documents with the LLM agent loops")
    run.add_argument("--env-json", default=str(ENV_JSON), help="LLM backend .env.json path")
    run.add_argument("--model", default=None, help="model id from .env.json (default: first DeepSeek model)")
    run.add_argument("--effort", default="high", choices=["low", "high", "max", "none"],
                     help="reasoning effort passed to the model (none omits it)")
    run.add_argument("--concurrency", type=int, default=24, help="parallel API requests")
    run.add_argument("--batch-size", type=int, default=12, help="maximum documents per agent loop")
    run.add_argument("--max-chars", type=int, default=24000, help="maximum document text characters per batch")
    run.add_argument("--limit", type=int, default=0, help="classify at most N new documents per corpus (pilot)")
    run.set_defaults(func=cmd_run)

    apply = sub.add_parser("apply", help="write saved classifications into the corpora")
    apply.add_argument("--dry-run", action="store_true")
    apply.add_argument("--allow-missing", action="store_true", help="allow partially classified corpora")
    apply.add_argument("--touch-metadata", action="store_true", help="also refresh status when nothing changed")
    apply.set_defaults(func=cmd_apply)

    status = sub.add_parser("status", help="show classification coverage per corpus")
    status.set_defaults(func=cmd_status)

    verify = sub.add_parser("verify", help="run the kernel classification summary and verify on each corpus")
    verify.add_argument("--kernel", default=str(KERNEL_EXE), help="iws_si.exe path")
    verify.set_defaults(func=cmd_verify)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if getattr(args, "effort", None) == "none":
        args.effort = None
    return int(args.func(args))


if __name__ == "__main__":
    sys.exit(main())
