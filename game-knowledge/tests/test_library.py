import importlib.util
import pathlib
import tempfile
import unittest
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parents[1] / "tools"))

spec = importlib.util.spec_from_file_location(
    "library", pathlib.Path(__file__).parents[1] / "tools/library.py"
)
lib = importlib.util.module_from_spec(spec)
spec.loader.exec_module(lib)


class LibraryTest(unittest.TestCase):
    def test_unknown_rights_block_collection_before_network(self):
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaisesRegex(ValueError, "local_storage"):
                lib.collect(
                    pathlib.Path(root),
                    {"id": "sample", "url": "https://example.com", "rights": {}},
                )

    def test_path_escape_rejected(self):
        with self.assertRaises(ValueError):
            lib.safe_id("../outside")

    def test_broken_evidence_and_missing_concept_fields(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "knowledge").mkdir()
            (root / "knowledge/bad.md").write_text(
                '---\n{"id":"bad","type":"Concept","evidence":["missing"]}\n---\nText'
            )
            errors = lib.validate(root, {"sources": [], "documents": []})
            self.assertTrue(any("missing evidence" in e for e in errors))
            self.assertTrue(any("Field required" in e and "title" in e for e in errors))


class ResponseTest(unittest.TestCase):
    def test_class_xml_rejects_dtd_and_entities(self):
        for dtd in (
            '<!DOCTYPE class SYSTEM "https://example.invalid/class.dtd">',
            '<!DOCTYPE class [<!ENTITY label "Not documentation">]>',
        ):
            xml = dtd + '<class name="Probe"><description>Sample</description></class>'
            for encoding in ("utf-8", "utf-16"):
                with (
                    self.subTest(dtd=dtd, encoding=encoding),
                    self.assertRaises(ValueError),
                ):
                    lib.check_content(xml.encode(encoding), "Probe.xml")

    def test_xml_requires_a_named_godot_class_with_documentation(self):
        lib.check_content(
            b'<class name="Probe"><description>Checks a point.</description></class>',
            "Probe.xml",
        )
        for content in (
            b"<html>Login</html>",
            b"<error>Not found</error>",
            b"<class><description>Missing name</description></class>",
            b'<class name="Probe"><description>  </description></class>',
            b'<class name="Probe"><description>Truncated',
        ):
            with self.subTest(content=content), self.assertRaises(ValueError):
                lib.check_content(content, "Probe.xml")

    def test_rst_rejects_web_and_error_responses(self):
        lib.check_content(b"Timing\n======\n\nCheck the sample interval.", "guide.rst")
        for content in (b"<html>Login</html>", b"404: Not Found", b"Bad Gateway"):
            with self.subTest(content=content), self.assertRaises(ValueError):
                lib.check_content(content, "guide.rst")

    def test_error_payloads_are_rejected(self):
        for data in (b"", b"<html>Access Denied</html>"):
            with self.assertRaises(ValueError):
                lib.check_content(data, "sample.pdf")

    def test_reference_null_fields_are_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "knowledge").mkdir()
            (root / "knowledge/test.md").write_text(
                '---\n{"id":"test","type":"Reference","source":null,"rights":null,"observations":null,"hypotheses":null,"transferable_principles":null}\n---\n'
            )
            self.assertTrue(lib.validate(root, {"sources": [], "documents": []}))


class CollectionTest(unittest.TestCase):
    def test_failed_refresh_preserves_original_and_receipt(self):
        from unittest.mock import patch
        from io import BytesIO

        class Response(BytesIO):
            url = "https://example.com/doc.pdf"
            headers = {"Content-Type": "application/pdf"}

        document = {
            "id": "sample",
            "url": "https://example.com/doc.pdf",
            "filename": "doc.pdf",
            "rights": {
                "license": {"type": "MIT"},
                "evidence_url": "https://example.com/license",
                "checked_at": "2026-12-24",
                "attribution": "Author",
                "permitted_uses": {u: "allowed" for u in lib.USES},
            },
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            with patch.object(
                lib.urllib.request,
                "urlopen",
                return_value=Response(b"%PDF-1.4 valid sample"),
            ):
                lib.collect(root, document)
            before = {
                p.name: p.read_bytes() for p in (root / "originals/sample").iterdir()
            }
            with patch.object(
                lib.urllib.request,
                "urlopen",
                return_value=Response(b"<html>Access Denied</html>"),
            ):
                with self.assertRaises(ValueError):
                    lib.collect(root, document)
            after = {
                p.name: p.read_bytes() for p in (root / "originals/sample").iterdir()
            }
            self.assertEqual(before, after)


class RightsTest(unittest.TestCase):
    def test_invalid_asset_rights_are_reported(self):
        with tempfile.TemporaryDirectory() as tmp:
            errors = lib.validate(
                pathlib.Path(tmp),
                {
                    "sources": [],
                    "documents": [],
                    "assets": [{"id": "bad", "source_id": "missing", "rights": None}],
                },
            )
            self.assertTrue(errors)


class ContractRegressionTest(unittest.TestCase):
    def catalog(self):
        rights = {
            "license": {"type": "MIT"},
            "evidence_url": "https://example.com/license",
            "checked_at": "2026-12-24",
            "attribution": "Author",
            "permitted_uses": {u: "allowed" for u in lib.USES},
        }
        return {
            "sources": [
                {
                    "id": "source",
                    "title": "Source",
                    "urls": ["https://example.com"],
                    "rights": rights,
                }
            ],
            "documents": [],
            "assets": [
                {
                    "id": "asset",
                    "title": "Asset",
                    "source_id": "source",
                    "url": "https://example.com/asset",
                    "rights": rights,
                }
            ],
        }

    def test_missing_source_urls(self):
        c = self.catalog()
        del c["sources"][0]["urls"]
        self.assertIn(
            "sources.0.urls", "\n".join(lib.validate(pathlib.Path("/nonexistent"), c))
        )

    def test_missing_asset_url(self):
        c = self.catalog()
        del c["assets"][0]["url"]
        self.assertIn(
            "assets.0.url", "\n".join(lib.validate(pathlib.Path("/nonexistent"), c))
        )

    def test_offline_path_escape(self):
        c = self.catalog()
        c["assets"][0]["offline_path"] = "../README.md"
        self.assertIn(
            "invalid offline_path",
            "\n".join(lib.validate(pathlib.Path("/nonexistent"), c)),
        )


class FinalRegressionTest(unittest.TestCase):
    def test_incomplete_rights_never_fetch(self):
        from unittest.mock import patch

        doc = {
            "id": "test",
            "url": "https://example.com",
            "rights": {"permitted_uses": {"local_storage": "allowed"}},
        }
        with patch.object(lib.urllib.request, "urlopen") as fetch:
            with self.assertRaisesRegex(ValueError, "invalid rights evidence"):
                lib.collect(pathlib.Path("/nonexistent"), doc)
            fetch.assert_not_called()

    def test_selective_refresh_updates_offline_copy(self):
        from unittest.mock import patch
        from io import BytesIO

        class Response(BytesIO):
            url = "https://example.com/chapter.html"
            headers = {"Content-Type": "text/html"}

        rights = ContractRegressionTest().catalog()["assets"][0]["rights"]
        doc = {
            "id": "chapter",
            "url": Response.url,
            "filename": "chapter.html",
            "rights": rights,
            "offline_path": "html/chapter.html",
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            for body in (
                b"<html>first version</html>",
                b"<html>updated version</html>",
            ):
                with patch.object(
                    lib.urllib.request, "urlopen", return_value=Response(body)
                ):
                    lib.collect(root, doc)
                self.assertEqual(
                    body,
                    (
                        root / "originals/game-programming-patterns/html/chapter.html"
                    ).read_bytes(),
                )


if __name__ == "__main__":
    unittest.main()
