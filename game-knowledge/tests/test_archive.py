import importlib.util
import json
import pathlib
import sys
import tempfile
import unittest

TOOLS = pathlib.Path(__file__).parents[1] / "tools"
sys.path.insert(0, str(TOOLS))
spec = importlib.util.spec_from_file_location("knowledge_archive", TOOLS / "archive.py")
archive = importlib.util.module_from_spec(spec)
spec.loader.exec_module(archive)


class ArchiveTest(unittest.TestCase):
    def fixture(self, root):
        (root / "references").mkdir(parents=True)
        (root / "references/catalog.json").write_text(
            json.dumps({"sources": [], "documents": []})
        )
        import hashlib

        rights = {
            "license": {"type": "MIT"},
            "evidence_url": "https://example.com/license",
            "checked_at": "2026-12-24",
            "attribution": "Author",
            "permitted_uses": {
                u: "allowed"
                for u in (
                    "analysis",
                    "local_storage",
                    "generation_input",
                    "commercial_use",
                    "modification",
                    "redistribution",
                )
            },
        }
        doc = {
            "id": "sample",
            "source_id": "source",
            "title": "Sample",
            "url": "https://example.com/a.pdf",
            "filename": "a.pdf",
            "rights": rights,
        }
        catalog = {
            "sources": [
                {
                    "id": "source",
                    "title": "Source",
                    "urls": ["https://example.com"],
                    "rights": rights,
                }
            ],
            "documents": [doc],
        }
        (root / "references/catalog.json").write_text(json.dumps(catalog))
        original = root / "originals/sample"
        original.mkdir(parents=True)
        content = b"%PDF-1.4 fixture"
        (original / "a.pdf").write_bytes(content)
        (original / "receipt.json").write_text(
            json.dumps(
                {
                    "filename": "a.pdf",
                    "sha256": hashlib.sha256(content).hexdigest(),
                    "source_url": doc["url"],
                    "rights": rights,
                }
            )
        )
        (root / "README.md").write_text("Uncommitted learning notes")
        (root / "originals/_intake").mkdir(parents=True)
        (root / "originals/_intake/private.txt").write_text("exclude")
        (root / "LOCAL-INDEX.md").write_text("generated")
        (root / "skills/demo").mkdir(parents=True)
        (root / "skills/demo/SKILL.md").write_text(
            "---\nname: demo\ndescription: Test editorial skill\n---\n\n## 입력\nValid fixture content.\n\n## 절차\nValid fixture content.\n\n## 도구\nValid fixture content.\n\n## 출력\nValid fixture content.\n\n## 검증\nValid fixture content.\n\n## 종료 조건\nValid fixture content.\n"
        )
        (root / "skills/.DS_Store").write_bytes(b"cache")
        (root / "skills/.venv").mkdir()
        (root / "skills/.venv/cache").write_text("exclude")
        (root / "skills/link").symlink_to(root / "README.md")
        (root / "pyproject.toml").write_text("[project]\nname='sample'")

    def test_round_trip_without_network_and_excludes_intake(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            source = base / "worktree/game-knowledge"
            self.fixture(source)
            from unittest.mock import patch

            with patch(
                "urllib.request.urlopen",
                side_effect=AssertionError("network forbidden"),
            ):
                backup = archive.backup(source, base / "backups")
            destination = base / "restored"
            archive.restore(backup, destination)
            self.assertEqual(
                (source / "README.md").read_bytes(),
                (destination / "README.md").read_bytes(),
            )
            self.assertEqual(
                (source / "originals/sample/a.pdf").read_bytes(),
                (destination / "originals/sample/a.pdf").read_bytes(),
            )
            self.assertFalse((destination / "originals/_intake").exists())
            self.assertEqual(
                (destination / "skills/demo/SKILL.md").read_text(),
                "---\nname: demo\ndescription: Test editorial skill\n---\n\n## 입력\nValid fixture content.\n\n## 절차\nValid fixture content.\n\n## 도구\nValid fixture content.\n\n## 출력\nValid fixture content.\n\n## 검증\nValid fixture content.\n\n## 종료 조건\nValid fixture content.\n",
            )
            self.assertTrue((destination / "pyproject.toml").is_file())
            self.assertFalse((destination / "skills/.DS_Store").exists())
            self.assertFalse((destination / "skills/.venv").exists())
            self.assertFalse((destination / "skills/link").exists())
            self.assertIn(
                "originals/sample/a.pdf", (destination / "LOCAL-INDEX.md").read_text()
            )
            with self.assertRaisesRegex(ValueError, "exists"):
                archive.restore(backup, destination)
            self.assertEqual(
                (destination / "README.md").read_text(), "Uncommitted learning notes"
            )

    def test_corruption_leaves_no_restore_destination(self):
        import zipfile

        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            source = base / "worktree/game-knowledge"
            self.fixture(source)
            backup = archive.backup(source, base / "backups")
            altered = base / "altered.zip"
            with (
                zipfile.ZipFile(backup) as original,
                zipfile.ZipFile(altered, "w") as output,
            ):
                for name in original.namelist():
                    output.writestr(
                        name, b"changed" if name == "README.md" else original.read(name)
                    )
            destination = base / "restored"
            with self.assertRaisesRegex(
                ValueError, "archive integrity failure: README.md"
            ):
                archive.restore(altered, destination)
            self.assertFalse(destination.exists())

    def test_unverified_original_rejects_backup(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            source = base / "worktree/game-knowledge"
            self.fixture(source)
            (source / "originals/sample/a.pdf").write_bytes(b"changed")
            with self.assertRaisesRegex(
                ValueError, "original integrity failure: sample"
            ):
                archive.backup(source, base / "backups")
            self.assertFalse((base / "backups").exists())


if __name__ == "__main__":
    unittest.main()
