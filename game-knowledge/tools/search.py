"""Local, rebuildable knowledge and source search with current rights filtering."""

import argparse
import hashlib
from html.parser import HTMLParser
import json
import platform
from pathlib import Path
import re
import shutil
import sqlite3
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from library import ROOT, check_content, load_catalog, rights_valid


def documents(root):
    from contracts import load_documents

    return load_documents(root)


class BodyText(HTMLParser):
    def __init__(self, marker):
        super().__init__(convert_charrefs=True)
        self.marker = marker
        self.active = not marker
        self.skip = 0
        self.parts = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if not self.active and (
            attrs.get("itemprop") == "articleBody"
            or self.marker == "main"
            and tag == "main"
        ):
            self.active = True
        if tag in ("script", "style", "nav", "footer", "header"):
            self.skip += 1
        if (
            self.active
            and not self.skip
            and tag in ("p", "div", "li", "pre", "h1", "h2", "h3", "tr", "br")
        ):
            self.parts.append("\n")

    def handle_endtag(self, tag):
        if tag in ("script", "style", "nav", "footer", "header"):
            self.skip = max(0, self.skip - 1)
        if self.active and tag == "footer":
            self.active = False

    def handle_data(self, text):
        if self.active and not self.skip:
            self.parts.append(text)


def html_text(text):
    marker = (
        "articleBody"
        if 'itemprop="articleBody"' in text
        else "main"
        if "<main" in text
        else ""
    )
    p = BodyText(marker)
    p.feed(text)
    return "\n".join(
        " ".join(line.split()) for line in "".join(p.parts).splitlines() if line.strip()
    )


def local_path(root, record):
    originals = (root / "originals").resolve()
    if record.get("offline_path"):
        p = originals / "game-programming-patterns" / record["offline_path"]
    else:
        p = originals / record["id"] / record.get("filename", "")
    if not p.is_relative_to(originals) or p != p.resolve() or "_intake" in p.parts:
        raise ValueError("source outside registered original directory")
    return p


def analysis_allowed(record):
    return (
        rights_valid(record.get("rights"))
        and record["rights"]["permitted_uses"]["analysis"] == "allowed"
    )


def fingerprint(root, catalog, notes):
    h = hashlib.sha256(Path(__file__).read_bytes())
    h.update(str(shutil.which("pdftotext")).encode())
    ocr_source = Path(__file__).with_name("pdf_ocr.swift")
    if ocr_source.exists():
        h.update(ocr_source.read_bytes())
    h.update((platform.system() + str(shutil.which("swiftc"))).encode())
    for module in ("contracts.py", "library.py"):
        h.update(Path(__file__).with_name(module).read_bytes())
    h.update((root / "references/catalog.json").read_bytes())
    terms = root / "references/search-terms.json"
    if terms.exists():
        h.update(terms.read_bytes())
    for item in notes.values():
        h.update(str(item["path"]).encode())
        h.update(Path(item["path"]).read_bytes())
    for d in catalog["documents"]:
        if (
            not analysis_allowed(d)
            or d["rights"]["permitted_uses"].get("local_storage") != "allowed"
        ):
            continue
        p = local_path(root, d)
        if p.is_file():
            s = p.stat()
            h.update(f"{p}:{s.st_size}:{s.st_mtime_ns}".encode())
    return h.hexdigest()


def chunks(text, size=1800):
    # Bounded excerpts avoid full source dumps and retain predictable offsets.
    for start in range(0, len(text), size):
        yield start, text[start : start + size]


def ocr_pdf(path, cache):
    limitation = "PDF font encoding prevents reliable text extraction; local OCR unavailable; open PDF"
    source = Path(__file__).with_name("pdf_ocr.swift")
    compiler = shutil.which("swiftc")
    if (
        cache is None
        or platform.system() != "Darwin"
        or not compiler
        or not source.is_file()
    ):
        return [], limitation
    cache.mkdir(parents=True, exist_ok=True)
    source_hash = hashlib.sha256(
        source.read_bytes() + platform.mac_ver()[0].encode()
    ).hexdigest()
    key = hashlib.sha256(path.read_bytes() + source_hash.encode()).hexdigest()
    cached = cache / (key + ".json")
    try:
        if cached.exists():
            result = json.loads(cached.read_text())
        else:
            binary = cache / ("pdf-ocr-" + source_hash)
            if not binary.exists():
                with tempfile.TemporaryDirectory(dir=cache) as tmp:
                    built = Path(tmp) / "ocr"
                    subprocess.run(
                        [compiler, "-O", str(source), "-o", str(built)],
                        check=True,
                        capture_output=True,
                        timeout=60,
                    )
                    built.replace(binary)
            output = subprocess.run(
                [str(binary), str(path)], check=True, capture_output=True, timeout=120
            )
            result = json.loads(output.stdout)
            if (
                not isinstance(result, list)
                or not result
                or any(
                    not isinstance(p.get("page"), int)
                    or not isinstance(p.get("text"), str)
                    for p in result
                )
            ):
                raise ValueError("invalid OCR pages")
            temporary = cached.with_suffix(".tmp")
            temporary.write_text(json.dumps(result, ensure_ascii=False))
            temporary.replace(cached)
        return [
            (p["page"], p["text"]) for p in result if p["text"].strip()
        ], "local OCR (Vision); verify quotations against PDF"
    except (OSError, ValueError, KeyError, subprocess.SubprocessError):
        return [], limitation


def extract(path, cache=None):
    ext = path.suffix.lower()
    if ext == ".pdf":
        if not shutil.which("pdftotext"):
            return [], "pdftotext unavailable"
        p = subprocess.run(
            ["pdftotext", "-layout", str(path), "-"], capture_output=True, timeout=45
        )
        text = p.stdout.decode("utf8", "replace")
        if p.returncode:
            return [], "PDF extraction failed"
        bad = sum(ord(c) < 32 and c not in "\n\t\r\f" for c in text)
        if bad > max(5, len(text) * 0.005):
            return ocr_pdf(path, cache)
        return [(i + 1, t) for i, t in enumerate(text.split("\f")) if t.strip()], None
    if ext == ".xlsx":
        with zipfile.ZipFile(path) as z:
            strings = []
            if "xl/sharedStrings.xml" in z.namelist():
                ns = {"s": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
                strings = [
                    "".join(n.itertext())
                    for n in ET.fromstring(z.read("xl/sharedStrings.xml")).findall(
                        "s:si", ns
                    )
                ]
            return [(None, "\n".join(strings))], None
    if ext in (".rst", ".xml"):
        content = path.read_bytes()
        document = check_content(content, path.name)
        if ext == ".rst":
            return [(None, content.decode("utf-8-sig"))], None
        text = "\n".join(
            part.strip()
            for node in document.iter()
            for part in (node.get("name"), node.get("type"), node.text)
            if part and part.strip()
        )
        return [(None, text)], None
    if ext not in (
        ".md",
        ".org",
        ".html",
        ".txt",
        ".py",
        ".js",
        ".gd",
        ".cs",
        ".cpp",
        ".rs",
        ".json",
        "",
    ):
        return [], None
    text = path.read_text(errors="replace")
    if ext == ".html":
        text = html_text(text)
    return [(None, text)], None


def ensure_index(root):
    root = Path(root).resolve()
    catalog = load_catalog(root / "references/catalog.json")
    notes = documents(root)
    sig = fingerprint(root, catalog, notes)
    folder = root / ".cache"
    folder.mkdir(exist_ok=True)
    path = folder / "search.sqlite3"
    if path.exists():
        try:
            db = sqlite3.connect(path)
            if db.execute(
                'select value from meta where key="fingerprint"'
            ).fetchone() == (sig,):
                return db, catalog, notes
            db.close()
        except sqlite3.DatabaseError:
            pass
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        new = Path(tmp) / "index.sqlite3"
        db = sqlite3.connect(new)
        db.execute("create table meta(key text primary key,value text)")
        db.execute("create table issues(id text,reason text)")
        db.execute(
            'create virtual table passages using fts5(id UNINDEXED,kind UNINDEXED,title,terms,body,path UNINDEXED,page UNINDEXED,section UNINDEXED, tokenize="unicode61")'
        )

        def add(id, kind, title, terms, body, path, page=None, section=""):
            db.execute(
                "insert into passages values(?,?,?,?,?,?,?,?)",
                (id, kind, title, terms, body, str(path), page, section),
            )

        for id, item in notes.items():
            m = item["metadata"]
            if m.get("rights", {}).get("permitted_uses", {}).get("analysis") in (
                "denied",
                "unknown",
            ):
                continue
            title = m.get("title") or m.get("source", {}).get("title", id)
            aliases = " ".join(m.get("aliases", []))
            for start, chunk in chunks(item["body"]):
                add(
                    id,
                    m["type"],
                    title,
                    aliases,
                    chunk,
                    item["path"],
                    section=f"character {start}",
                )
        for d in catalog["documents"] + catalog.get("assets", []):
            if not analysis_allowed(d):
                continue
            kind = "asset" if d in catalog.get("assets", []) else "original"
            p = local_path(root, d)
            target = p if p.is_file() else d["url"]
            add(d["id"], kind, d["title"], d.get("description", ""), "", target)
            if (
                kind == "asset"
                or not p.is_file()
                or d["rights"]["permitted_uses"].get("local_storage") != "allowed"
            ):
                continue
            try:
                pages, issue = extract(p, folder / "ocr")
            except (
                OSError,
                ValueError,
                subprocess.TimeoutExpired,
                zipfile.BadZipFile,
                ET.ParseError,
            ) as e:
                pages, issue = [], str(e)
            if issue:
                db.execute("insert into issues values(?,?)", (d["id"], issue))
            for page, text in pages:
                for start, chunk in chunks(text):
                    add(
                        d["id"],
                        kind,
                        d["title"],
                        "",
                        chunk,
                        target,
                        page,
                        f"OCR character {start}"
                        if issue and issue.startswith("local OCR")
                        else f"character {start}",
                    )
        db.execute('insert into meta values("fingerprint",?)', (sig,))
        db.commit()
        db.close()
        new.replace(path)
    return sqlite3.connect(path), catalog, notes


ENGLISH_FILLERS = {
    "a",
    "an",
    "the",
    "of",
    "in",
    "on",
    "to",
    "for",
    "and",
    "or",
    "is",
    "with",
    "at",
}


def expanded_terms(root, query):
    query = query[:500]
    terms = [query.casefold().strip()]
    terms += [
        t for t in re.findall(r"[\w]+", query.casefold()) if t not in ENGLISH_FILLERS
    ]
    p = Path(root) / "references/search-terms.json"
    if p.exists():
        for group in json.loads(p.read_text()):
            if any(t.casefold() in query.casefold() for t in group["triggers"]):
                terms += group["terms"]
    return list(dict.fromkeys(t for t in terms if t))


QUERY_FILTER_WORDS = {
    "직접",
    "사용할",
    "분석용",
    "분석만",
    "directly",
    "바로",
    "사용",
    "가능",
    "가능한",
    "가능하게",
    "있는",
    "할",
    "수",
    "상업",
    "상업용",
    "상업적",
    "상업적으로",
    "에셋",
    "자료",
    "찾기",
    "찾아줘",
    "분석",
    "전용",
    "레퍼런스",
    "참고자료",
    "commercial",
    "assets",
    "asset",
    "cc0",
    "analysis",
    "only",
    "reference",
    "references",
    "usable",
    "available",
} | ENGLISH_FILLERS


def filter_topics(query):
    query = re.sub(r"\bcc0(?:[- ]1\.0)?(?: universal)?\b", "", query, flags=re.I)
    return [
        word
        for word in re.findall(r"\w+", query.casefold())
        if word not in QUERY_FILTER_WORDS
    ]


def is_cc0(rights):
    return bool(
        re.fullmatch(
            r"cc0(?:[- ]1\.0)?(?: universal)?",
            rights["license"]["type"].casefold().strip(),
        )
    )


def analysis_references(query, notes, records, limit):
    topics = filter_topics(query)
    results = []
    for ident, item in notes.items():
        metadata = item["metadata"]
        if metadata.get("type") != "Reference":
            continue
        source_id = metadata.get("source_id")
        record = records.get(source_id) if isinstance(source_id, str) else None
        source = metadata.get("source")
        rights = metadata.get("rights")
        if (
            not record
            or not rights_valid(rights)
            or rights != record.get("rights")
            or not isinstance(source, dict)
            or source.get("url") != record.get("url")
        ):
            continue
        uses = rights["permitted_uses"]
        if uses["analysis"] != "allowed" or uses["generation_input"] == "allowed":
            continue
        title = metadata["source"]["title"]
        text = (title + " " + item["body"]).casefold()
        if not all(topic in text for topic in topics):
            continue
        results.append(
            {
                "id": ident,
                "title": title,
                "kind": "Reference",
                "summary": excerpt(item["body"], topics),
                "evidence": [metadata["source_id"]],
                "path": str(item["path"]),
                "page": None,
                "section": "analysis reference",
                "rights": rights,
            }
        )
    return sorted(results, key=lambda result: result["id"])[: max(1, min(limit, 50))]


def search(root, query, limit=5, commercial=False):
    if not query.strip():
        return []
    root = Path(root).resolve()
    db, catalog, notes = ensure_index(root)
    lowered = query.casefold()
    asset_query = bool(re.search(r"에셋|\bassets?\b", lowered))
    cc0 = bool(re.search(r"\bcc0\b", lowered)) and (
        asset_query or lowered.strip() == "cc0"
    )
    usable = asset_query and any(
        term in lowered for term in ("사용 가능", "usable", "available")
    )
    commercial = (
        commercial
        or asset_query
        and any(term in lowered for term in ("상업", "commercial"))
    )
    analysis_only = any(
        term in lowered
        for term in ("분석 전용", "분석용", "분석만", "analysis only", "analysis-only")
    ) and any(term in lowered for term in ("레퍼런스", "참고자료", "reference"))
    current = {x["id"]: x for x in catalog["documents"] + catalog.get("assets", [])}
    if analysis_only:
        db.close()
        return [] if commercial else analysis_references(query, notes, current, limit)
    if commercial or cc0 or usable:
        allowed = [
            d
            for d in catalog.get("assets", [])
            if analysis_allowed(d)
            and d["rights"]["permitted_uses"].get("generation_input") == "allowed"
            and (
                not (commercial or cc0)
                or d["rights"]["permitted_uses"].get("commercial_use") == "allowed"
            )
            and (not cc0 or is_cc0(d["rights"]))
        ]
        db.close()
        topic = filter_topics(query)
        if topic:

            def relevant(d):
                text = (d["title"] + " " + d.get("description", "")).casefold()
                return all(t in text for t in topic)

            allowed = [d for d in allowed if relevant(d)]
        return [
            {
                "id": d["id"],
                "title": d["title"],
                "kind": "asset",
                "summary": d.get("description", ""),
                "evidence": [d["rights"]["evidence_url"]],
                "path": d["url"],
                "page": None,
                "section": "catalog",
                "rights": d["rights"],
            }
            for d in allowed[: max(1, min(limit, 50))]
        ]
    terms = expanded_terms(root, query)
    tokens = list(
        dict.fromkeys(
            t
            for term in terms
            for t in re.findall(r"\w+", term)
            if t not in ENGLISH_FILLERS
        )
    )
    if query.strip().casefold() == "a*":
        tokens = ["astar", "pathfinding"]
        terms = ["A*", "경로 탐색"]
    if not tokens:
        db.close()
        return []
    match = " OR ".join('"' + t + '"*' for t in tokens)
    rows = db.execute(
        "select id,kind,title,terms,body,path,page,section,bm25(passages,0,0,6,8,1) from passages where passages match ? order by bm25(passages,0,0,6,8,1) limit 250",
        (match,),
    ).fetchall()
    db.close()
    ranked = {}
    # Only match inflected Korean words against explicit concept vocabulary.
    stems = set(
        re.findall(
            r"\b([가-힣]{2,}?)(?:을|를|이|가|은|는|와|과|의|으로|로|에서|에|도|만"
            r"|하다|한다|하고|하는|해서|하면|합니다)\b",
            query[:500],
        )
    )
    actions = {
        stem + "기" for stem in re.findall(r"\b([가-힣]{2,})(?:며|는|고)\b", query[:500])
    }
    # Exact title/alias matches remain discoverable even when punctuation tokenizes away.
    for id, item in notes.items():
        m = item["metadata"]
        if m.get("rights", {}).get("permitted_uses", {}).get("analysis") in (
            "denied",
            "unknown",
        ):
            continue
        heading = m.get("title", "")
        aliases = m.get("aliases", [])
        names = [heading, *aliases]
        exact = any(query.casefold().strip() == a.casefold() for a in names)
        matches = set()
        if m["type"] == "Concept" and (stems or actions):
            matches = stems.intersection(re.findall(r"\b[가-힣]+\b", " ".join(names)))
            matches.update(actions.intersection(aliases))
        if exact or matches:
            # A standalone alias is more specific than one word of a longer alias.
            strength = len(matches) + len(matches.intersection(names))
            rows.append(
                (
                    id,
                    m["type"],
                    heading,
                    " ".join(aliases),
                    item["body"],
                    str(item["path"]),
                    None,
                    "document",
                    -100 if exact else -20 * strength,
                )
            )
    for id, record in current.items():
        name = record.get("filename", "").casefold()
        needle = query.strip().casefold()
        if not analysis_allowed(record):
            continue
        if needle == id.casefold() or name.endswith(needle) and len(needle) > 3:
            target = local_path(root, record)
            rows.append(
                (
                    id,
                    "original",
                    record["title"],
                    "",
                    "",
                    str(target) if target.is_file() else record["url"],
                    None,
                    "catalog",
                    -200,
                )
            )
    for id, kind, title, aliases, body, path, page, section, rank in rows:
        heading = (title + " " + aliases).casefold()
        score = -rank
        needle = query.strip().casefold()
        # Preserve exact phrases and code identifiers before broader conceptual matches.
        if len(needle) > 2 and re.search(
            r"(?<!\w)" + re.escape(needle) + r"(?!\w)", body.casefold()
        ):
            score += 160
        if len(needle) > 2 and needle in heading:
            score += 100
        for term in terms:
            if term.casefold() not in ENGLISH_FILLERS and term.casefold() in heading:
                score += 20 + len(term) * 0.4
        if kind == "Concept":
            score += 12
        if id in notes:
            evidence = notes[id]["metadata"].get("evidence", [])
            if not evidence and notes[id]["metadata"].get("source_id"):
                evidence = [notes[id]["metadata"]["source_id"]]
        else:
            evidence = [current[id]["url"]]
        result = {
            "id": id,
            "title": title,
            "kind": kind,
            "summary": excerpt(body, terms),
            "evidence": evidence,
            "path": path,
            "page": page,
            "section": section,
            "extraction": "ocr" if section.startswith("OCR ") else "text",
        }
        if id not in ranked or score > ranked[id][0]:
            ranked[id] = (score, result)
    return [
        r
        for _, r in sorted(ranked.values(), key=lambda v: (-v[0], v[1]["id"]))[
            : max(1, min(limit, 50))
        ]
    ]


def excerpt(body, terms):
    if terms and len(terms[0]) > 2 and terms[0].casefold() in body.casefold():
        start = max(0, body.casefold().find(terms[0].casefold()) - 70)
        return body[start : start + 280]
    positions = [
        body.casefold().find(t.casefold())
        for t in terms
        if len(t) > 1 and t.casefold() in body.casefold()
    ]
    start = max(0, min(positions) - 70) if positions else 0
    return body[start : start + 280]


def get_concept(root, id, full=False):
    item = documents(Path(root).resolve()).get(id)
    if not item:
        raise KeyError(id)
    meta = item["metadata"]
    result = {
        "id": id,
        "title": meta.get("title", meta.get("source", {}).get("title", id)),
        "metadata": meta,
        "summary": item["body"][:280],
        "path": str(item["path"]),
    }
    if full:
        result["body"] = item["body"]
    return result


def get_related(root, id, direction="both"):
    import networkx as nx

    notes = documents(Path(root).resolve())
    graph = nx.MultiDiGraph()
    for source, item in notes.items():
        graph.add_node(source)
        for rel in item["metadata"].get("related", []):
            graph.add_edge(source, rel["target"], type=rel["type"])
    if id not in graph:
        raise KeyError(id)
    out = []
    if direction in ("both", "outgoing"):
        out += [
            {"id": target, "relation": attrs["type"], "direction": "outgoing"}
            for _, target, attrs in graph.out_edges(id, data=True)
        ]
    if direction in ("both", "incoming"):
        out += [
            {"id": source, "relation": attrs["type"], "direction": "incoming"}
            for source, _, attrs in graph.in_edges(id, data=True)
        ]
    return out


def find_references(root, id):
    root = Path(root).resolve()
    notes = documents(root)
    catalog = load_catalog(root / "references/catalog.json")
    records = {d["id"]: d for d in catalog["documents"] + catalog.get("assets", [])}
    out = []
    seen = set()

    def visit(ref):
        if ref in seen:
            return
        seen.add(ref)
        if ref in notes:
            m = notes[ref]["metadata"]
            for target in m.get("evidence", []):
                visit(target)
            if m.get("source_id"):
                visit(m["source_id"])
            elif m.get("source", {}).get("url"):
                for d in records.values():
                    if d["url"] == m["source"]["url"]:
                        visit(d["id"])
            return
        d = records.get(ref)
        if not d:
            return
        p = local_path(root, d)
        reviews = [
            {"id": key, "path": str(v["path"])}
            for key, v in notes.items()
            if v["metadata"].get("source_id") == ref
            or v["metadata"].get("source", {}).get("url") == d["url"]
        ]
        out.append(
            {
                "id": ref,
                "title": d["title"],
                "path": str(p) if p.is_file() else d["url"],
                "rights": d["rights"],
                "reviews": reviews,
            }
        )

    if id not in notes and id not in records:
        raise KeyError(id)
    visit(id)
    return out


search_knowledge = search


def index_status(root):
    db, c, n = ensure_index(root)
    issues = [
        {"id": id, "reason": reason}
        for id, reason in db.execute("select id,reason from issues")
    ]
    count = db.execute("select count(*)from passages").fetchone()[0]
    db.close()
    return {
        "passages": count,
        "extraction_issues": [
            x for x in issues if not x["reason"].startswith("local OCR")
        ],
        "ocr_sources": [x for x in issues if x["reason"].startswith("local OCR")],
    }


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--root", type=Path, default=ROOT)
    s = p.add_subparsers(dest="command", required=True)
    q = s.add_parser("search")
    q.add_argument("query")
    q.add_argument("--limit", type=int, default=5)
    q.add_argument("--commercial", action="store_true")
    for name in ("get_concept", "get_related", "find_references"):
        s.add_parser(name).add_argument("id")
    s.add_parser("status")
    a = p.parse_args()
    value = (
        search(a.root, a.query, a.limit, a.commercial)
        if a.command == "search"
        else index_status(a.root)
        if a.command == "status"
        else globals()[a.command](a.root, a.id)
    )
    print(json.dumps(value, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
