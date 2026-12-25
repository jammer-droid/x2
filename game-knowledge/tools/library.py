#!/usr/bin/env python3
"""Collect explicitly permitted documents and verify local provenance."""

import argparse
import datetime
import hashlib
import json
import pathlib
import re
import urllib.request
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parents[1]
USES = (
    "analysis",
    "local_storage",
    "generation_input",
    "commercial_use",
    "modification",
    "redistribution",
)


def unique_json_pairs(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate field: {key}")
        result[key] = value
    return result


def load_catalog(path):
    catalog = json.loads(path.read_text(), object_pairs_hook=unique_json_pairs)
    if not isinstance(catalog, dict):
        raise ValueError("catalog must be an object")
    for section in ("sources", "documents", "assets"):
        records = catalog.get(section, [])
        if not isinstance(records, list):
            raise ValueError(f"catalog {section} must be a list")
        for record in records:
            if not isinstance(record, dict):
                raise ValueError(f"catalog {section} item must be an object")
            if "rights_profile" in record:
                profile = catalog.get("rights_profiles", {}).get(
                    record["rights_profile"]
                )
                if profile is None:
                    raise ValueError(
                        f"unknown rights_profile: {record['rights_profile']}"
                    )
                if "rights" in record and record["rights"] != profile:
                    raise ValueError(f"conflicting rights fields: {record.get('id')}")
                record["rights"] = profile
    return catalog


def rights_valid(rights):
    from contracts import Rights
    from pydantic import ValidationError

    try:
        Rights.model_validate(rights)
    except ValidationError:
        return False
    return True


def safe_id(value):
    if not isinstance(value, str) or not re.fullmatch(
        r"[a-z0-9]+(?:-[a-z0-9]+)*", value
    ):
        raise ValueError(f"invalid id: {value}")
    return value


def check_content(content, filename):
    if not content.strip():
        raise ValueError("empty response")
    prefix = content[:2048].lower()
    if any(
        marker in prefix
        for marker in (
            b"access denied",
            b"just a moment",
            b"captcha",
            b"<title>404",
            b"<title>403",
        )
    ):
        raise ValueError("error or challenge response")
    suffix = pathlib.Path(filename).suffix.lower()
    signatures = {
        ".png": b"\x89PNG\r\n\x1a\n",
        ".jpg": b"\xff\xd8",
        ".jpeg": b"\xff\xd8",
        ".gif": b"GIF8",
    }
    if suffix in signatures and not content.startswith(signatures[suffix]):
        raise ValueError("expected image signature")
    if suffix == ".org" and b"#+title:" not in prefix:
        raise ValueError("expected Org source")
    if suffix == ".xml":
        import xml.etree.ElementTree as ET

        class ClassTree(ET.TreeBuilder):
            def doctype(self, name, pubid, system):
                raise ValueError("DTD not allowed in Godot class XML")

        try:
            root = ET.fromstring(content, parser=ET.XMLParser(target=ClassTree()))
        except (ET.ParseError, LookupError) as error:
            raise ValueError("invalid Godot class XML") from error
        if (
            root.tag != "class"
            or not root.get("name", "").strip()
            or not any(
                root.findtext(tag, "").strip()
                for tag in ("brief_description", "description")
            )
        ):
            raise ValueError("expected Godot class documentation")
        return root
    if suffix == ".rst":
        text = content.decode("utf-8-sig").lstrip()
        if re.match(
            r"<|\{|[45]\d\d\b|not found|bad gateway|service unavailable|internal server error",
            text,
            re.I,
        ):
            raise ValueError("expected reStructuredText source")
    if suffix == ".svg" and b"<svg" not in prefix:
        raise ValueError("expected SVG")
    if suffix == ".xlsx" and not content.startswith(b"PK"):
        raise ValueError("expected XLSX archive")
    if suffix == ".pdf" and not content.startswith(b"%PDF-"):
        raise ValueError("expected PDF")
    if suffix in (".js", ".py", ".cpp", ".rs", ".cs") and (
        b"<html" in prefix or b"<!doctype html" in prefix
    ):
        raise ValueError("expected source code")
    if suffix == ".html" and b"<html" not in prefix and b"<!doctype html" not in prefix:
        raise ValueError("expected HTML")


def collect(root, document):
    if (
        document.get("rights", {}).get("permitted_uses", {}).get("local_storage")
        != "allowed"
    ):
        raise ValueError(f"local_storage not allowed: {document['id']}")
    if not rights_valid(document.get("rights")):
        raise ValueError("invalid rights evidence")
    offline = document.get("offline_path")
    if offline and (
        pathlib.PurePosixPath(offline).is_absolute()
        or ".." in pathlib.PurePosixPath(offline).parts
    ):
        raise ValueError("invalid offline_path")
    directory = root / "originals" / safe_id(document["id"])
    if not document["url"].startswith("https://"):
        raise ValueError("only HTTPS sources are supported")
    request = urllib.request.Request(
        urllib.parse.quote(document["url"], safe=":/%?=&"),
        headers={"User-Agent": "X2KnowledgeLibrary/1.0"},
    )
    with urllib.request.urlopen(request, timeout=45) as response:
        content = response.read(20 * 1024 * 1024 + 1)
        if len(content) > 20 * 1024 * 1024:
            raise ValueError("document exceeds 20 MiB; catalogue large assets instead")
        receipt = {
            "id": document["id"],
            "source_url": document["url"],
            "resolved_url": response.url,
            "fetched_at": datetime.datetime.now(datetime.UTC).isoformat(),
            "sha256": hashlib.sha256(content).hexdigest(),
            "bytes": len(content),
            "content_type": response.headers.get("Content-Type"),
            "rights": document["rights"],
        }
    filename = document.get("filename", "original.html")
    if pathlib.Path(filename).name != filename or filename in (
        ".",
        "..",
        "receipt.json",
    ):
        raise ValueError("invalid filename")
    check_content(content, filename)
    directory.mkdir(parents=True, exist_ok=True)
    receipt["filename"] = filename
    temporary = directory / ".download"
    temporary.write_bytes(content)
    temporary.replace(directory / filename)
    receipt_temp = directory / ".receipt.json"
    receipt_temp.write_text(json.dumps(receipt, ensure_ascii=False, indent=2) + "\n")
    receipt_temp.replace(directory / "receipt.json")
    refresh_offline_copy(root, document)
    return receipt


def refresh_offline_copy(root, document):
    if "offline_path" not in document:
        return
    relative = pathlib.PurePosixPath(document["offline_path"])
    if relative.is_absolute() or ".." in relative.parts:
        raise ValueError("invalid offline_path")
    source = root / "originals" / safe_id(document["id"]) / document["filename"]
    target = root / "originals/game-programming-patterns" / relative
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(source.read_bytes())


def validate(root, catalog, require_originals=False):
    from contracts import validate_catalog, validate_knowledge

    errors = validate_catalog(catalog)
    if errors:
        return errors
    for document in catalog["documents"]:
        ident = document["id"]
        directory = root / "originals" / ident
        receipt_path = directory / "receipt.json"
        if not receipt_path.exists():
            if (
                require_originals
                and document["rights"]["permitted_uses"]["local_storage"] == "allowed"
            ):
                errors.append(f"missing original: {ident}")
            continue
        try:
            receipt = json.loads(
                receipt_path.read_text(), object_pairs_hook=unique_json_pairs
            )
            if not isinstance(receipt, dict) or any(
                key not in receipt
                for key in ("filename", "sha256", "source_url", "rights")
            ):
                raise ValueError("required receipt fields missing")
            if not isinstance(receipt["sha256"], str) or not re.fullmatch(
                "[0-9a-f]{64}", receipt["sha256"]
            ):
                raise ValueError("invalid SHA256")
        except (ValueError, OSError) as error:
            errors.append(f"invalid receipt: {ident}: {error}")
            continue
        if (
            receipt["filename"] != document["filename"]
            or document["rights"]["permitted_uses"]["local_storage"] != "allowed"
        ):
            errors.append(f"receipt contract mismatch: {ident}")
        if receipt["rights"] != document["rights"]:
            errors.append(f"receipt rights mismatch: {ident}")
        if receipt["source_url"] != document["url"]:
            errors.append(f"source changed: {ident}")
        original = directory / document["filename"]
        try:
            content = original.read_bytes()
            if hashlib.sha256(content).hexdigest() != receipt["sha256"]:
                errors.append(f"original integrity failure: {ident}")
            if require_originals and document.get("offline_path"):
                mirrored = (
                    root
                    / "originals/game-programming-patterns"
                    / document["offline_path"]
                )
                if not mirrored.is_file() or mirrored.read_bytes() != content:
                    errors.append(f"offline copy mismatch: {ident}")
        except OSError:
            errors.append(f"original integrity failure: {ident}")
    errors.extend(validate_knowledge(root, catalog))
    return errors


def main():
    try:
        import contracts
    except ModuleNotFoundError as error:
        import os
        import sys

        interpreter = ROOT / ".venv/bin/python"
        if (
            not interpreter.is_file()
            or pathlib.Path(sys.prefix).resolve() == (ROOT / ".venv").resolve()
            or error.name == "contracts"
        ):
            raise SystemExit(
                "Install project dependencies with uv sync --project game-knowledge --python 3.13"
            ) from error
        os.execv(
            str(interpreter),
            [str(interpreter), str(pathlib.Path(__file__).resolve()), *sys.argv[1:]],
        )
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=pathlib.Path, default=ROOT)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("validate").add_argument("--originals", action="store_true")
    sub.add_parser("validate-spec").add_argument("path", type=pathlib.Path)
    sub.add_parser("collect").add_argument("ids", nargs="+")
    sub.add_parser("search").add_argument("query")
    sub.add_parser("list").add_argument("--use", choices=USES, required=True)
    args = parser.parse_args()
    catalog = load_catalog(args.root / "references/catalog.json")
    if args.command == "validate-spec":
        errors = contracts.validate_spec(args.path, args.root, catalog)
        print("\n".join(errors) if errors else "OK")
        return bool(errors)
    if args.command == "validate":
        errors = validate(args.root, catalog, args.originals)
        print("\n".join(errors) if errors else "OK")
        return bool(errors)
    if args.command == "list" and validate(args.root, catalog):
        raise ValueError("catalog validation failed")
    if args.command == "list":
        for document in catalog["documents"] + catalog.get("assets", []):
            if (
                document.get("rights", {}).get("permitted_uses", {}).get(args.use)
                == "allowed"
            ):
                print(document["id"], document["title"])
    elif args.command == "collect":
        documents = {d["id"]: d for d in catalog["documents"]}
        for ident in args.ids:
            if ident not in documents:
                raise ValueError(f"unknown document: {ident}")
            print(json.dumps(collect(args.root, documents[ident]), ensure_ascii=False))
    else:
        from search import search

        print(json.dumps(search(args.root, args.query), ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    import sys

    try:
        raise SystemExit(main())
    except (ValueError, OSError) as error:
        print(str(error), file=sys.stderr)
        raise SystemExit(1)
