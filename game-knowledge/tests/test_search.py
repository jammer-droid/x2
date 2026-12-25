import json
from pathlib import Path
import sys
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parents[1] / "tools"
sys.path.insert(0, str(TOOLS))
import search as kbsearch


class Fixture:
    def fixture(self, root):
        (root / "references").mkdir()
        (root / "knowledge").mkdir()
        (root / "references/search-terms.json").write_bytes(
            (TOOLS.parent / "references/search-terms.json").read_bytes()
        )
        rights = {
            "license": {"type": "CC0"},
            "evidence_url": "https://example.org/license",
            "checked_at": "2026-12-24",
            "attribution": "Example",
            "permitted_uses": {
                k: "allowed"
                for k in [
                    "analysis",
                    "local_storage",
                    "generation_input",
                    "commercial_use",
                    "modification",
                    "redistribution",
                ]
            },
        }
        catalog = {
            "sources": [{"id": "source"}],
            "documents": [],
            "assets": [
                {
                    "id": "asset",
                    "source_id": "source",
                    "title": "Character",
                    "url": "https://example.org/asset",
                    "rights": rights,
                }
            ],
        }
        (root / "references/catalog.json").write_text(json.dumps(catalog))
        self.note(root, "hitstop", "히트스톱", ["hitstop"], "접촉의 변화를 읽게 한다.")
        return catalog

    def note(self, root, id, title, aliases, body, evidence=None):
        m = {
            "id": id,
            "type": "Concept",
            "title": title,
            "aliases": aliases,
            "related": [],
            "evidence": evidence or [],
        }
        (root / "knowledge" / f"{id}.md").write_text(
            "---\n" + json.dumps(m, ensure_ascii=False) + "\n---\n" + body
        )


class SearchTest(Fixture, unittest.TestCase):
    def test_korean_action_endings_require_an_explicit_nominal_alias(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t)
            self.fixture(root)
            self.note(root, "roll", "회피", ["구르기", "뛰기"], "move")
            self.note(root, "chase", "추적", ["따라가기"], "follow")
            for query in ("구르며 적의 공격을 피한다", "구르는", "구르고"):
                with self.subTest(query=query):
                    self.assertEqual(
                        ["roll"], [r["id"] for r in kbsearch.search(root, query)]
                    )
            self.assertEqual("chase", kbsearch.search(root, "따라가며")[0]["id"])
            self.assertEqual([], kbsearch.search(root, "뛰고"))

    def test_korean_inflections_match_concept_title_or_alias_words(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t)
            self.fixture(root)
            self.note(root, "shot", "투사체", ["화살 발사", "연사", "총"], "remote")
            self.note(root, "dash", "대시", ["회피 이동"], "move")
            self.note(root, "roll", "회피 구르기", ["회피"], "roll")
            self.note(root, "chase", "추적", ["장애물 우회"], "follow")
            for query, ident in (
                ("화살을 쏜다", "shot"),
                ("총을 연사한다", "shot"),
                ("회피하다", "roll"),
                ("대시로 회피하고 싶다", "dash"),
                ("적이 장애물을 우회해서 플레이어를 추적한다", "chase"),
            ):
                with self.subTest(query=query):
                    self.assertEqual(ident, kbsearch.search(root, query)[0]["id"])
            for query in ("총을", "화살표를", "연사력", "추적자", "대시보드"):
                with self.subTest(query=query):
                    self.assertEqual([], kbsearch.search(root, query))

    def test_symptom_query_and_fresh_edit(self):
        with tempfile.TemporaryDirectory() as t:
            r = Path(t)
            self.fixture(r)
            self.assertEqual(kbsearch.search(r, "공격이 가볍다")[0]["id"], "hitstop")
            self.note(r, "pivot", "스프라이트 피벗", ["sprite pivot"], "발 위치 정렬")
            self.assertEqual(kbsearch.search(r, "피벗")[0]["id"], "pivot")

    def test_current_rights_and_empty_query(self):
        with tempfile.TemporaryDirectory() as t:
            r = Path(t)
            c = self.fixture(r)
            self.assertEqual(
                [x["id"] for x in kbsearch.search(r, "상업 사용 가능 에셋")], ["asset"]
            )
            c["assets"][0]["rights"]["permitted_uses"]["commercial_use"] = "unknown"
            (r / "references/catalog.json").write_text(json.dumps(c))
            self.assertEqual(kbsearch.search(r, "상업 사용 가능 에셋"), [])
            self.assertEqual(kbsearch.search(r, "   "), [])
            self.assertEqual(kbsearch.search(r, "O'Reilly"), [])

    def test_body_only_html_and_source_resolution(self):
        with tempfile.TemporaryDirectory() as t:
            r = Path(t)
            c = self.fixture(r)
            c["documents"] = [
                {
                    "id": "doc",
                    "source_id": "source",
                    "title": "Guide",
                    "filename": "g.html",
                    "url": "https://example.org/g",
                    "rights": c["assets"][0]["rights"],
                }
            ]
            (r / "references/catalog.json").write_text(json.dumps(c))
            p = r / "originals/doc"
            p.mkdir(parents=True)
            (p / "g.html").write_text(
                '<html><nav>navigationonly</nav><div itemprop="articleBody"><h1>Motion</h1><p>needleinside</p></div><footer>footeronly</footer></html>'
            )
            self.note(r, "concept", "Motion", ["motion"], "Movement", ["doc"])
            self.assertEqual(kbsearch.search(r, "navigationonly"), [])
            result = kbsearch.search(r, "needleinside")[0]
            self.assertEqual(result["id"], "doc")
            self.assertIn("g.html", result["path"])
            self.assertEqual(kbsearch.find_references(r, "concept")[0]["id"], "doc")
            self.assertEqual(kbsearch.get_concept(r, "concept")["id"], "concept")


class SourceTextTest(Fixture, unittest.TestCase):
    def original(self, root, filename, body):
        catalog = self.fixture(root)
        doc = dict(catalog["assets"][0], id="doc", title="Guide", filename=filename)
        catalog["documents"].append(doc)
        (root / "references/catalog.json").write_text(json.dumps(catalog))
        path = root / "originals/doc" / filename
        path.parent.mkdir(parents=True)
        path.write_text(body)
        return path

    def test_xml_class_text_includes_names_and_descriptions(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t)
            path = self.original(
                root,
                "api.xml",
                '<class name="SampleProbe" api_type="schemaonly">'
                "<brief_description>Tests visibility.</brief_description>"
                '<methods><method name="read_sample">'
                "<description>Returns the elevation.</description></method></methods>"
                '<members><member name="sample_radius">Range.</member></members></class>',
            )
            for word in ("SampleProbe", "read_sample", "sample_radius", "elevation"):
                with self.subTest(word=word):
                    result = kbsearch.search(root, word)[0]
                    self.assertEqual(Path(result["path"]), path.resolve())
                    self.assertEqual(result["section"], "character 0")
                    self.assertIn(word, result["summary"])
                    self.assertNotIn("<method", result["summary"])
            self.assertEqual(kbsearch.search(root, "schemaonly"), [])

    def test_rst_body_and_location(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t)
            path = self.original(root, "guide.rst", "Timing\n======\n\nSample interval.")
            result = kbsearch.search(root, "interval")[0]
            self.assertEqual(Path(result["path"]), path.resolve())
            self.assertEqual(result["section"], "character 0")
            self.assertIn("Sample interval", result["summary"])

    def test_only_registered_and_permitted_bodies_are_indexed(self):
        with tempfile.TemporaryDirectory() as t:
            root = Path(t)
            path = self.original(root, "guide.rst", "Sample interval.")
            for directory in ("_intake", "unregistered"):
                other = root / "originals" / directory / "guide.rst"
                other.parent.mkdir()
                other.write_text("Hiddenmaterial")
            self.assertEqual(kbsearch.search(root, "Hiddenmaterial"), [])
            catalog = root / "references/catalog.json"
            original = catalog.read_text()
            for use in ("local_storage", "analysis", "evidence_url"):
                with self.subTest(use=use):
                    data = json.loads(original)
                    rights = data["documents"][0]["rights"]
                    if use == "evidence_url":
                        del rights[use]
                    else:
                        rights["permitted_uses"][use] = "unknown"
                    catalog.write_text(json.dumps(data))
                    self.assertEqual(kbsearch.search(root, "interval"), [])
            catalog.write_text(original)
            path.unlink()
            path.symlink_to(root / "originals/_intake/guide.rst")
            with self.assertRaisesRegex(ValueError, "outside registered"):
                kbsearch.search(root, "Hiddenmaterial")


class RetrievalTest(Fixture, unittest.TestCase):
    def test_commercial_topic_and_excerpt(self):
        with tempfile.TemporaryDirectory() as t:
            r = Path(t)
            c = self.fixture(r)
            c["assets"][0]["title"] = "3D Knight"
            particle = json.loads(json.dumps(c["assets"][0]))
            particle.update(
                id="particle", title="Particle pack", description="2D 파티클 스프라이트"
            )
            c["assets"].append(particle)
            (r / "references/catalog.json").write_text(json.dumps(c))
            self.assertEqual(
                [x["id"] for x in kbsearch.search(r, "상업용 2D 파티클 에셋")],
                ["particle"],
            )
            self.note(r, "astar", "A* 경로 탐색", ["A*"], "알고리즘")
            self.assertEqual(kbsearch.search(r, "A*")[0]["id"], "astar")
            self.note(r, "long", "Long", [], "prefix " * 80 + "needleword end")
            self.assertIn("needleword", kbsearch.search(r, "needleword")[0]["summary"])
            self.assertNotIn("body", kbsearch.get_concept(r, "long"))
            self.assertIn("body", kbsearch.get_concept(r, "long", full=True))


class BoundaryTest(Fixture, unittest.TestCase):
    def test_references_follow_review_and_relations_both_directions(self):
        with tempfile.TemporaryDirectory() as t:
            r = Path(t)
            self.fixture(r)
            self.note(r, "child", "Child", [], "Child", ["asset"])
            p = r / "knowledge/hitstop.md"
            text = p.read_text()
            m = json.loads(text.split("---")[1])
            m["related"] = [{"type": "uses", "target": "child"}]
            m["evidence"] = ["child"]
            p.write_text("---\n" + json.dumps(m) + "\n---\nbody")
            self.assertEqual(kbsearch.find_references(r, "hitstop")[0]["id"], "asset")
            self.assertEqual(
                kbsearch.get_related(r, "child")[0]["direction"], "incoming"
            )
            self.assertEqual(kbsearch.search(r, '" OR * : ( --'), [])

    def test_denied_analysis_is_not_indexed(self):
        with tempfile.TemporaryDirectory() as t:
            r = Path(t)
            c = self.fixture(r)
            c["assets"][0]["rights"]["permitted_uses"]["analysis"] = "denied"
            c["assets"][0]["title"] = "Forbiddenword"
            (r / "references/catalog.json").write_text(json.dumps(c))
            self.assertEqual(kbsearch.search(r, "Forbiddenword"), [])


class RightsAndCorpusTest(Fixture, unittest.TestCase):
    def test_commercial_requires_evidence_and_analysis_permission(self):
        with tempfile.TemporaryDirectory() as t:
            r = Path(t)
            c = self.fixture(r)
            self.assertEqual(len(kbsearch.search(r, "상업 에셋")), 1)
            del c["assets"][0]["rights"]["evidence_url"]
            (r / "references/catalog.json").write_text(json.dumps(c))
            self.assertEqual(kbsearch.search(r, "상업 에셋"), [])
            c["assets"][0]["rights"]["evidence_url"] = "https://example.org/license"
            c["assets"][0]["rights"]["permitted_uses"]["analysis"] = "denied"
            (r / "references/catalog.json").write_text(json.dumps(c))
            self.assertEqual(kbsearch.search(r, "상업 에셋"), [])

    @unittest.skipUnless(
        (TOOLS.parent / "originals/game-ai-pro-114/receipt.json").exists(),
        "local corpus not restored",
    )
    def test_real_corpus_queries_and_pdf(self):
        r = TOOLS.parent
        cases = {
            "공격이 가볍다": {"hitstop", "knockback", "camera-shake"},
            "점프가 답답하다": {"input-buffer", "coyote-time"},
            "도트 캐릭터 흔들림": {"sprite-pivot"},
            "3D 발 미끄러짐": {"root-motion"},
            "적 공격 가독성": {"silhouette", "anticipation"},
            "행동 트리": {"behavior-tree"},
            "공격에 무게감을 부여하는 방법": {"hitstop", "knockback", "camera-shake"},
            "이동·점프 조작감 개선 방법": {
                "acceleration",
                "variable-jump",
                "input-buffer",
                "coyote-time",
            },
            "동일 메커닉의 2D/3D 표현 방식": {"representation"},
        }
        for query, expected in cases.items():
            with self.subTest(query=query):
                self.assertTrue(
                    expected <= {x["id"] for x in kbsearch.search(r, query)}
                )
        assets = kbsearch.search(r, "직접 사용 가능한 CC0 에셋")
        self.assertTrue(assets)
        for item in assets:
            self.assertEqual("asset", item["kind"])
            self.assertTrue(kbsearch.is_cc0(item["rights"]))
            self.assertEqual(
                "allowed", item["rights"]["permitted_uses"]["generation_input"]
            )
        references = kbsearch.search(r, "분석 전용 레퍼런스")
        self.assertTrue(references)
        for item in references:
            self.assertEqual("Reference", item["kind"])
            self.assertEqual("allowed", item["rights"]["permitted_uses"]["analysis"])
            self.assertNotEqual(
                "allowed", item["rights"]["permitted_uses"]["generation_input"]
            )
        self.assertEqual("acceleration", kbsearch.search(r, "deceleration")[0]["id"])
        self.assertEqual("impact-layers", kbsearch.search(r, "impact-burst")[0]["id"])
        self.assertTrue(kbsearch.search(r, "상업 사용 가능 에셋"))
        self.assertEqual(
            [x["id"] for x in kbsearch.search(r, "상업용 2D 파티클 에셋")],
            ["particle-pack"],
        )
        self.assertEqual(kbsearch.search(r, "A*")[0]["id"], "pathfinding")
        self.assertEqual(
            kbsearch.search(r, "reset_hits")[0]["id"], "kelvarion-hitbox-2d"
        )
        self.assertEqual(kbsearch.search(r, "player.cs")[0]["id"], "celeste-player")
        self.assertTrue(kbsearch.search(r, "상업적으로 사용 가능한 에셋"))
        if any(
            "local OCR" in x["reason"]
            for x in kbsearch.index_status(r)["extraction_issues"]
        ):
            self.assertEqual(
                kbsearch.search(r, "Invasion of Privacy")[0]["id"], "game-ai-pro-8"
            )
        import shutil

        if shutil.which("pdftotext"):
            result = kbsearch.search(r, "BH_RUNNING")[0]
            self.assertEqual(result["id"], "game-ai-pro-114")
            self.assertEqual(result["page"], 4)
            self.assertIn("BH_RUNNING", result["summary"])


class OCRTest(unittest.TestCase):
    def test_invalid_font_uses_local_fallback(self):
        from unittest.mock import patch
        import subprocess

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "file.pdf"
            path.write_bytes(b"%PDF")
            response = subprocess.CompletedProcess(
                [], 0, stdout=b"\x01" * 100, stderr=b""
            )
            with (
                patch.object(kbsearch.shutil, "which", return_value="/pdftotext"),
                patch.object(kbsearch.subprocess, "run", return_value=response),
                patch.object(
                    kbsearch,
                    "ocr_pdf",
                    return_value=(
                        [(1, "Verified title")],
                        "local OCR (Vision); verify quotations against PDF",
                    ),
                ) as fallback,
            ):
                pages, issue = kbsearch.extract(path, Path(tmp) / "cache")
            self.assertEqual(pages, [(1, "Verified title")])
            self.assertIn("OCR", issue)
            fallback.assert_called_once()


class OCRAvailabilityTest(unittest.TestCase):
    def test_other_platform_retains_limitation_without_network(self):
        from unittest.mock import patch

        with patch.object(kbsearch.platform, "system", return_value="Linux"):
            pages, issue = kbsearch.ocr_pdf(Path("/unused.pdf"), Path("/unused-cache"))
        self.assertEqual(pages, [])
        self.assertIn("unavailable", issue)


class PrecisionTest(Fixture, unittest.TestCase):
    def test_phrase_identifier_filename_and_commercial_particles(self):
        with tempfile.TemporaryDirectory() as t:
            r = Path(t)
            c = self.fixture(r)
            self.note(r, "pivot", "Sprite pivot", ["offset"], "unrelated")
            self.note(
                r, "phrase", "Guide", [], "Invasion of Privacy describes a mission"
            )
            self.assertEqual(
                kbsearch.search(r, "Invasion of Privacy")[0]["id"], "phrase"
            )
            self.note(r, "partial", "Reset", ["reset"], "ordinary reset")
            self.note(r, "exact", "Example", [], "func reset_hits(): pass")
            self.assertEqual(kbsearch.search(r, "reset_hits")[0]["id"], "exact")
            c["documents"] = [
                {
                    "id": "celeste",
                    "source_id": "source",
                    "title": "Celeste",
                    "filename": "celeste-player.cs",
                    "url": "https://example.org/player",
                    "rights": c["assets"][0]["rights"],
                }
            ]
            (r / "references/catalog.json").write_text(json.dumps(c))
            self.assertEqual(kbsearch.search(r, "player.cs")[0]["id"], "celeste")
            self.assertEqual(
                kbsearch.search(r, "상업적으로 사용 가능한 에셋")[0]["id"], "asset"
            )


class CatalogIntentTest(Fixture, unittest.TestCase):
    def test_cc0_is_license_and_permission_filtered_with_topic(self):
        import copy

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            catalog = self.fixture(root)
            catalog["assets"][0]["description"] = "2D 캐릭터"
            other = copy.deepcopy(catalog["assets"][0])
            other.update(id="mit-asset", title="MIT Character")
            other["rights"]["license"]["type"] = "MIT"
            catalog["assets"].append(other)
            blocked = copy.deepcopy(catalog["assets"][0])
            blocked["id"] = "unknown-asset"
            blocked["rights"]["permitted_uses"]["generation_input"] = "unknown"
            catalog["assets"].append(blocked)
            (root / "references/catalog.json").write_text(json.dumps(catalog))
            self.assertEqual(
                ["asset"],
                [r["id"] for r in kbsearch.search(root, "직접 사용 가능한 CC0 에셋")],
            )
            self.assertEqual(
                ["asset"],
                [r["id"] for r in kbsearch.search(root, "CC0 2D 캐릭터 에셋")],
            )
            self.assertEqual(
                {"asset", "mit-asset"},
                {r["id"] for r in kbsearch.search(root, "상업 사용 가능 에셋")},
            )
            self.assertEqual([], kbsearch.search(root, "CC0 3D 에셋"))

    def test_analysis_only_returns_current_authorized_references(self):
        import copy

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            catalog = self.fixture(root)
            rights = copy.deepcopy(catalog["assets"][0]["rights"])
            rights["permitted_uses"]["generation_input"] = "unknown"
            source = {
                "id": "camera-source",
                "source_id": "source",
                "title": "Camera reference",
                "url": "https://example.org/camera",
                "filename": "original.html",
                "rights": rights,
            }
            catalog["documents"] = [source]
            (root / "references/catalog.json").write_text(json.dumps(catalog))
            meta = {
                "id": "camera-review",
                "type": "Reference",
                "source_id": source["id"],
                "source": {"title": source["title"], "url": source["url"]},
                "rights": copy.deepcopy(rights),
            }
            path = root / "knowledge/camera.md"
            path.write_text("---\n" + json.dumps(meta) + "\n---\n카메라 흔들림 분석")
            self.assertEqual(
                ["camera-review"],
                [r["id"] for r in kbsearch.search(root, "분석 전용 레퍼런스")],
            )
            self.assertEqual(
                ["camera-review"],
                [r["id"] for r in kbsearch.search(root, "카메라 분석 전용 레퍼런스")],
            )
            self.assertEqual([], kbsearch.search(root, "점프 분석 전용 레퍼런스"))
            meta["rights"]["permitted_uses"]["analysis"] = "denied"
            path.write_text("---\n" + json.dumps(meta) + "\n---\n카메라")
            self.assertEqual([], kbsearch.search(root, "분석 전용 레퍼런스"))
