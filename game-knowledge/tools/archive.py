#!/usr/bin/env python3
"""Back up a verified local library and restore it into a new directory offline."""

import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import tempfile
import uuid
import zipfile

from library import ROOT, load_catalog, validate
from collect_all import rebuild_index

DEFAULT_DIRECTORY = (
    Path.home() / "Library/Application Support/x2-game-knowledge/backups"
)
EDITORIAL_DIRECTORIES = {
    "knowledge",
    "references",
    "tools",
    "tests",
    "schemas",
    "skills",
    "experiments",
    "fixtures",
    "examples",
}
EDITORIAL_FILES = {"README.md", "AGENTS.md", ".gitignore", "pyproject.toml", "uv.lock"}
EXCLUDED = {
    "_intake",
    "__pycache__",
    ".venv",
    ".cache",
    ".pytest_cache",
    ".ruff_cache",
    ".DS_Store",
}


def verify(root):
    errors = validate(root, load_catalog(root / "references/catalog.json"), True)
    if errors:
        raise ValueError("library validation failed: " + "; ".join(errors))


def selected_files(root):
    catalog = load_catalog(root / "references/catalog.json")
    paths = {
        root / name
        for name in EDITORIAL_FILES
        if (root / name).is_file() and not (root / name).is_symlink()
    }
    for directory in EDITORIAL_DIRECTORIES:
        for path in (root / directory).rglob("*"):
            if (
                not EXCLUDED.intersection(path.relative_to(root).parts)
                and path.suffix != ".pyc"
                and path.is_file()
                and not any(
                    part.is_symlink()
                    for part in [path, *path.parents]
                    if part != root.parent
                )
            ):
                paths.add(path)
    for document in catalog["documents"]:
        if document["rights"]["permitted_uses"]["local_storage"] != "allowed":
            continue
        directory = root / "originals" / document["id"]
        paths.update((directory / document["filename"], directory / "receipt.json"))
        if document.get("offline_path"):
            paths.add(
                root / "originals/game-programming-patterns" / document["offline_path"]
            )
    for path in sorted(paths):
        if path.is_symlink() or not path.resolve().is_relative_to(root.resolve()):
            raise ValueError(f"unsupported linked file: {path}")
        yield path


def backup(root, directory=DEFAULT_DIRECTORY):
    root = root.resolve()
    directory = directory.expanduser().resolve()
    if directory.is_relative_to(root.parent):
        raise ValueError("backup directory must be outside the worktree")
    verify(root)
    directory.mkdir(parents=True, exist_ok=True)
    stamp = datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%SZ")
    destination = directory / f"{stamp}-{uuid.uuid4().hex[:8]}.zip"
    with tempfile.TemporaryDirectory(prefix=".snapshot-", dir=directory) as tmp:
        stage = Path(tmp) / "library"
        stage.mkdir()
        hashes = {}
        for source in selected_files(root):
            relative = source.relative_to(root)
            target = stage / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
            hashes[relative.as_posix()] = hashlib.sha256(
                target.read_bytes()
            ).hexdigest()
        verify(stage)
        manifest = {"version": 1, "created_at": stamp, "files": hashes}
        temporary = Path(tmp) / "archive.zip"
        with zipfile.ZipFile(
            temporary, "w", compression=zipfile.ZIP_DEFLATED
        ) as output:
            output.writestr("manifest.json", json.dumps(manifest, indent=2) + "\n")
            for name in hashes:
                output.write(stage / name, name)
        with temporary.open("rb") as handle:
            os.fsync(handle.fileno())
        os.link(temporary, destination)
        descriptor = os.open(directory, os.O_RDONLY)
        try:
            os.fsync(descriptor)
        finally:
            os.close(descriptor)
    return destination


def restore(archive, destination):
    destination = destination.expanduser().absolute()
    if destination.exists() or destination.is_symlink():
        raise ValueError("restore destination already exists")
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".restore-", dir=destination.parent) as tmp:
        stage = Path(tmp) / "library"
        stage.mkdir()
        with zipfile.ZipFile(archive) as source:
            manifest = json.loads(source.read("manifest.json"))
            if manifest.get("version") != 1 or not isinstance(
                manifest.get("files"), dict
            ):
                raise ValueError("invalid archive manifest")
            names = source.namelist()
            if len(names) != len(set(names)) or set(names) != {
                "manifest.json",
                *manifest["files"],
            }:
                raise ValueError("archive members differ from manifest")
            for name, expected_hash in manifest["files"].items():
                relative = PurePosixPath(name)
                if (
                    relative.is_absolute()
                    or ".." in relative.parts
                    or "\\" in name
                    or not relative.parts
                ):
                    raise ValueError("invalid archive path")
                if (
                    relative.parts[0] not in EDITORIAL_DIRECTORIES | {"originals"}
                    and name not in EDITORIAL_FILES
                ):
                    raise ValueError("unexpected archive file")
                if EXCLUDED.intersection(relative.parts) or relative.suffix == ".pyc":
                    raise ValueError("excluded archive file")
                content = source.read(name)
                if hashlib.sha256(content).hexdigest() != expected_hash:
                    raise ValueError(f"archive integrity failure: {name}")
                target = stage / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(content)
        verify(stage)
        rebuild_index(stage)
        # mkdir is exclusive, so a concurrent creation cannot overwrite existing work.
        destination.mkdir()
        try:
            for path in stage.iterdir():
                shutil.move(str(path), destination / path.name)
        except BaseException:
            shutil.rmtree(destination)
            raise
    return destination


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    create = commands.add_parser("backup")
    create.add_argument("--root", type=Path, default=ROOT)
    create.add_argument("--directory", type=Path, default=DEFAULT_DIRECTORY)
    recover = commands.add_parser("restore")
    recover.add_argument("archive", type=Path)
    recover.add_argument("destination", type=Path)
    args = parser.parse_args()
    if args.command == "backup":
        print(backup(args.root, args.directory))
    else:
        print(restore(args.archive, args.destination))


if __name__ == "__main__":
    main()
