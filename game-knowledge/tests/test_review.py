import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parents[1] / "tools"))
import review


class ReviewTest(unittest.TestCase):
    def fixture(self, root):
        (root / "references").mkdir()
        (root / "knowledge").mkdir()
        (root / "originals/sample").mkdir(parents=True)
        data = b"original text"
        (root / "originals/sample/sample.txt").write_bytes(data)
        (root / "originals/sample/receipt.json").write_text(
            json.dumps(
                {
                    "sha256": review.digest(data),
                    "source_url": "https://example.com/text",
                    "rights": {"permitted_uses": {"local_storage": "allowed"}},
                }
            )
        )
        (root / "references/catalog.json").write_text(
            json.dumps(
                {
                    "sources": [],
                    "documents": [
                        {
                            "id": "sample",
                            "filename": "sample.txt",
                            "url": "https://example.com/text",
                            "rights": {"permitted_uses": {"local_storage": "allowed"}},
                        }
                    ],
                    "assets": [],
                }
            )
        )
        for ident, evidence in [("ref", ["sample"]), ("concept", ["ref"])]:
            (root / "knowledge" / f"{ident}.md").write_text(
                "---\n"
                + json.dumps({"id": ident, "evidence": evidence})
                + "\n---\nBody"
            )

    def test_source_change_marks_transitive_dependents(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.fixture(root)
            review.record(
                root, ["sample", "ref", "concept"], "tester", "Compared fixture"
            )
            self.assertEqual(review.check(root), [])
            (root / "originals/sample/sample.txt").write_text("changed")
            rows = review.check(root)
            self.assertEqual({r["id"] for r in rows}, {"sample", "ref", "concept"})
            with self.assertRaises(ValueError):
                review.record(root, ["sample"], "tester", "Compared changed")
            receipt = root / "originals/sample/receipt.json"
            data = json.loads(receipt.read_text())
            data["sha256"] = review.digest(b"changed")
            receipt.write_text(json.dumps(data))
            self.assertEqual(
                {row["id"] for row in review.check(root)}, {"sample", "ref", "concept"}
            )

    def test_selective_record_does_not_clear_other_reviews(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.fixture(root)
            review.record(
                root, ["sample", "ref", "concept"], "tester", "Compared fixture"
            )
            p = root / "knowledge/ref.md"
            p.write_text(p.read_text() + " changed")
            review.record(root, ["ref"], "tester", "Compared revised note")
            self.assertEqual({r["id"] for r in review.check(root)}, {"concept"})

    def test_retired_item_stays_resolved_until_reintroduced(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.fixture(root)
            review.record(root, ["sample", "ref", "concept"], "tester", "Compared")
            p = root / "knowledge/concept.md"
            body = p.read_text()
            p.unlink()
            self.assertEqual({r["id"] for r in review.check(root)}, {"concept"})
            review.retire(root, ["concept"], "tester", "Removed obsolete concept")
            self.assertEqual(review.check(root), [])
            p.write_text(body)
            self.assertEqual({r["id"] for r in review.check(root)}, {"concept"})

    def test_remote_metadata_and_rights_changes_require_review(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.fixture(root)
            p = root / "references/catalog.json"
            c = json.loads(p.read_text())
            c["documents"][0]["rights"]["permitted_uses"]["local_storage"] = "unknown"
            p.write_text(json.dumps(c))
            review.record(
                root, ["sample", "ref", "concept"], "tester", "Compared remote article"
            )
            c["documents"][0]["locator"] = "Changed section"
            p.write_text(json.dumps(c))
            self.assertEqual(
                {r["id"] for r in review.check(root)}, {"sample", "ref", "concept"}
            )

    def test_catalog_provenance_changes_mark_transitive_dependents(self):
        changes = {
            "upstream_commit": "new-revision",
            "title": "Corrected title",
            "author": "Corrected author",
            "publication_dates": {"datePublished": "2026-01-01"},
            "description": "Corrected asset description",
            "license_scope": "Code only, assets excluded",
            "verified_headings": ["Corrected section"],
        }
        for key, value in changes.items():
            with self.subTest(field=key), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                self.fixture(root)
                review.record(
                    root, ["sample", "ref", "concept"], "tester", "Compared fixture"
                )
                path = root / "references/catalog.json"
                catalog = json.loads(path.read_text())
                catalog["documents"][0][key] = value
                path.write_text(json.dumps(catalog))
                self.assertEqual(
                    {"sample", "ref", "concept"}, {r["id"] for r in review.check(root)}
                )

    def test_godot_chrome_change_keeps_review_but_body_change_invalidates(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.fixture(root)
            path = root / "references/catalog.json"
            catalog = json.loads(path.read_text())
            url = "https://docs.godotengine.org/en/stable/a.html"
            catalog["documents"][0]["url"] = url
            path.write_text(json.dumps(catalog))
            original = root / "originals/sample/sample.txt"
            receipt_path = original.with_name("receipt.json")
            receipt = json.loads(receipt_path.read_text())
            receipt["source_url"] = url

            def update(body):
                original.write_bytes(body)
                receipt["sha256"] = review.digest(body)
                receipt_path.write_text(json.dumps(receipt))

            initial = b'<nav>one</nav><div itemprop="articleBody"><p>Meaning</p></div><footer>one</footer>'
            update(initial)
            review.record(
                root, ["sample", "ref", "concept"], "tester", "Compared fixture"
            )
            update(initial.replace(b"one", b"two"))
            self.assertEqual([], review.check(root))
            update(initial.replace(b"Meaning", b"Changed"))
            self.assertEqual(
                {"sample", "ref", "concept"}, {r["id"] for r in review.check(root)}
            )

    def test_volatile_godot_footer_ignored_but_body_not(self):
        one = b'<div itemprop="articleBody"><p>Meaning</p></div><footer>x</footer>'
        two = one.replace(b">x<", b">y<")
        self.assertEqual(
            review.content_digest(one, "https://docs.godotengine.org/en/stable/a.html"),
            review.content_digest(two, "https://docs.godotengine.org/en/stable/a.html"),
        )
        self.assertNotEqual(
            review.content_digest(one, "https://docs.godotengine.org/en/stable/a.html"),
            review.content_digest(
                one.replace(b"Meaning", b"Changed"),
                "https://docs.godotengine.org/en/stable/a.html",
            ),
        )


if __name__ == "__main__":
    unittest.main()
