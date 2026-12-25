#!/usr/bin/env python3
"""Resume permitted document collection, preserving existing verified originals."""

import argparse
import hashlib
import json
import pathlib
import time
from library import ROOT, collect, load_catalog, refresh_offline_copy


def rebuild_index(root):
    catalog = load_catalog(root / "references/catalog.json")
    lines = [
        "# 로컬 원본 목차",
        "",
        "검증된 로컬 원본을 읽는 목차다.",
        "",
    ]
    for source in catalog["sources"]:
        available = [
            d
            for d in catalog["documents"]
            if d["source_id"] == source["id"]
            and (root / "originals" / d["id"] / "receipt.json").exists()
        ]
        if not available:
            continue
        lines.extend(["## " + source["title"], ""])
        support = []
        for doc in catalog["documents"]:
            if doc["source_id"] != source["id"]:
                continue
            path = (
                (
                    pathlib.Path("originals/game-programming-patterns")
                    / doc["offline_path"]
                )
                if "offline_path" in doc
                else pathlib.Path("originals") / doc["id"] / doc["filename"]
            )
            if (root / path).is_file():
                line = f"- [{doc['title']}]({path.as_posix().replace(' ', '%20')}) · `{doc['id']}`"
                if doc.get("offline_path") and pathlib.Path(
                    doc["filename"]
                ).suffix not in (".html",):
                    support.append(line)
                else:
                    lines.append(line)
        if support:
            lines.extend(
                ["", "<details><summary>그림·스타일·라이선스 원본</summary>", ""]
                + support
                + ["", "</details>"]
            )
        lines.append("")
    (root / "LOCAL-INDEX.md").write_text("\n".join(lines) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source")
    args = parser.parse_args()
    catalog = load_catalog(ROOT / "references/catalog.json")
    failures = []
    for document in catalog["documents"]:
        if args.source and document["source_id"] != args.source:
            continue
        if document["rights"]["permitted_uses"]["local_storage"] != "allowed":
            continue
        directory = ROOT / "originals" / document["id"]
        receipt = directory / "receipt.json"
        valid = False
        if receipt.exists():
            try:
                data = json.loads(receipt.read_text())
                original = directory / data["filename"]
                valid = (
                    original.is_file()
                    and hashlib.sha256(original.read_bytes()).hexdigest()
                    == data["sha256"]
                    and data["source_url"] == document["url"]
                    and data["filename"] == document["filename"]
                    and data.get("rights") == document["rights"]
                )
            except (ValueError, KeyError, OSError):
                valid = False
        if not valid:
            try:
                collect(ROOT, document)
                print(document["id"], flush=True)
            except Exception as error:
                failures.append(f"{document['id']}: {error}")
                print(failures[-1], flush=True)
                continue
            time.sleep(0.15)
        refresh_offline_copy(ROOT, document)
    rebuild_index(ROOT)
    print("\n".join(failures) if failures else "OK")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
