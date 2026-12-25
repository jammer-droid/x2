#!/usr/bin/env python3
"""Record explicit source comparisons and report affected documents. No remote checks."""

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
from urllib.parse import urlparse

from library import ROOT, load_catalog, safe_id


def digest(data):
    return hashlib.sha256(data).hexdigest()


def fingerprint(value):
    return digest(json.dumps(value, ensure_ascii=False, sort_keys=True).encode())


def content_digest(data, url):
    if urlparse(url).hostname == "docs.godotengine.org":
        marker = b'itemprop="articleBody">'
        if marker not in data or b"<footer>" not in data.split(marker, 1)[1]:
            raise ValueError("Godot article body boundaries missing")
        data = data.split(marker, 1)[1].split(b"<footer>", 1)[0]
    return digest(data)


def inventory(root):
    from contracts import parse_frontmatter

    catalog = load_catalog(root / "references/catalog.json")
    nodes = {}
    for item in catalog["documents"] + catalog.get("assets", []):
        ident = safe_id(item["id"])
        value = {"catalog": item}
        error = None
        if item.get("rights", {}).get("permitted_uses", {}).get(
            "local_storage"
        ) == "allowed" and item.get("filename"):
            if Path(item["filename"]).name != item["filename"]:
                raise ValueError(f"unsafe filename: {ident}")
            directory = root / "originals" / ident
            try:
                data = (directory / item["filename"]).read_bytes()
                receipt = json.loads((directory / "receipt.json").read_text())
                if (
                    receipt.get("source_url") != item["url"]
                    or receipt.get("rights") != item["rights"]
                ):
                    raise ValueError("receipt URL or rights differ from catalog")
                if digest(data) != receipt.get("sha256"):
                    raise ValueError("original differs from receipt")
                value["content_sha256"] = content_digest(data, item["url"])
            except (OSError, ValueError, KeyError) as exc:
                error = str(exc)
        else:
            value["remote_check"] = "not performed; records last supplied metadata only"
        nodes[ident] = {
            "fingerprint": fingerprint(value),
            "dependencies": [],
            "error": error,
            "content_sha256": value.get("content_sha256"),
            "source": {
                "url": item.get("url"),
                "locator": item.get("locator"),
                "checked_at": item.get("rights", {}).get("checked_at"),
                "remote_changes_checked": False,
            },
        }
    for path in sorted((root / "knowledge").rglob("*.md")):
        if path.name == "README.md":
            continue
        metadata, body = parse_frontmatter(path.read_text())
        ident = metadata["id"]
        if ident in nodes:
            raise ValueError(f"duplicate ID: {ident}")
        dependencies = list(metadata.get("evidence", []))
        if metadata.get("source_id"):
            dependencies.append(metadata["source_id"])
        nodes[ident] = {
            "fingerprint": fingerprint({"metadata": metadata, "body": body}),
            "dependencies": dependencies,
            "error": None,
        }
    return nodes


def state(nodes, ident):
    visited = {}
    errors = []

    def walk(key):
        if key in visited:
            return
        node = nodes.get(key)
        if node is None:
            visited[key] = "missing"
            errors.append(f"missing dependency {key}")
            return
        visited[key] = node["fingerprint"]
        if node["error"]:
            errors.append(f"{key}: {node['error']}")
        for dependency in node["dependencies"]:
            walk(dependency)

    walk(ident)
    return fingerprint(visited), errors


def read_reviews(root):
    path = root / "references/reviewed.json"
    if not path.exists():
        return {"version": 1, "entries": {}}
    data = json.loads(path.read_text())
    if data.get("version") != 1 or not isinstance(data.get("entries"), dict):
        raise ValueError("invalid review snapshot")
    return data


def check(root):
    nodes = inventory(root)
    prior = read_reviews(root)["entries"]
    rows = []
    for ident in sorted(nodes):
        current, errors = state(nodes, ident)
        old = prior.get(ident)
        reason = (
            "; ".join(errors)
            if errors
            else (
                "unreviewed"
                if old is None
                else "content, rights or evidence changed"
                if old.get("retired") or old["fingerprint"] != current
                else None
            )
        )
        if reason:
            rows.append({"id": ident, "status": "needs-review", "reason": reason})
    for ident in sorted(set(prior) - set(nodes)):
        if prior[ident].get("retired"):
            continue
        rows.append(
            {"id": ident, "status": "needs-review", "reason": "reviewed item removed"}
        )
    return rows


def record(root, ids, reviewer, note):
    if not ids or not reviewer.strip() or not note.strip():
        raise ValueError("explicit IDs, reviewer and comparison note required")
    nodes = inventory(root)
    data = read_reviews(root)
    additions = {}
    for ident in ids:
        if ident not in nodes:
            raise ValueError(f"unknown ID: {ident}")
        current, errors = state(nodes, ident)
        if errors:
            raise ValueError("; ".join(errors))
        additions[ident] = {
            "fingerprint": current,
            "content_sha256": nodes[ident].get("content_sha256"),
            "source": nodes[ident].get("source"),
            "reviewer": reviewer,
            "note": note,
            "reviewed_at": datetime.now(timezone.utc).isoformat(),
        }
    data["entries"].update(additions)
    target = root / "references/reviewed.json"
    temporary = target.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
    temporary.replace(target)


def retire(root, ids, reviewer, note):
    if not ids or not reviewer.strip() or not note.strip():
        raise ValueError("explicit IDs, reviewer and retirement note required")
    nodes = inventory(root)
    data = read_reviews(root)
    for ident in ids:
        if ident in nodes or ident not in data["entries"]:
            raise ValueError(
                f"retirement requires previously reviewed removed ID: {ident}"
            )
    for ident in ids:
        data["entries"][ident].update(
            retired=True,
            retirement_note=note,
            retired_by=reviewer,
            retired_at=datetime.now(timezone.utc).isoformat(),
        )
    target = root / "references/reviewed.json"
    temporary = target.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
    temporary.replace(target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("check")
    rec = sub.add_parser(
        "record", help="Use only after comparing these selected IDs and their evidence"
    )
    ret = sub.add_parser("retire", help="Acknowledge deliberately removed reviewed IDs")
    ret.add_argument("ids", nargs="+")
    ret.add_argument("--reviewer", required=True)
    ret.add_argument("--note", required=True)
    rec.add_argument("ids", nargs="+")
    rec.add_argument("--reviewer", required=True)
    rec.add_argument("--note", required=True)
    args = parser.parse_args()
    if args.command == "retire":
        retire(args.root, args.ids, args.reviewer, args.note)
        print(json.dumps({"retired": args.ids}))
        return 0
    if args.command == "record":
        record(args.root, args.ids, args.reviewer, args.note)
        print(json.dumps({"recorded": args.ids}, ensure_ascii=False))
        return 0
    rows = check(args.root)
    print(
        json.dumps(
            {"needs_review": rows, "remote_changes_checked": False},
            ensure_ascii=False,
            indent=2,
        )
    )
    return bool(rows)


if __name__ == "__main__":
    raise SystemExit(main())
