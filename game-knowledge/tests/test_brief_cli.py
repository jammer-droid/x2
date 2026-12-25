import copy
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / "tools"), str(ROOT / "tests")]
from contracts import read_mapping, validate_spec
from design_fixture import design_library

EXAMPLE = ROOT / "schemas/designs/aerial-cut.yaml"


class BriefCliTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = design_library(cls)

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.output = self.folder / "spec.json"

    def run_cli(self, *args, output=None):
        return subprocess.run(
            [
                sys.executable,
                "-B",
                ROOT / "tools/brief.py",
                "--root",
                self.root,
                *args,
                "--spec-out",
                output or self.output,
            ],
            check=False,
            capture_output=True,
            text=True,
            cwd=self.folder,
        )

    def assert_rejected(self, *args):
        process = self.run_cli(*args)
        self.assertEqual(process.returncode, 2, process.stderr)
        self.assertEqual(process.stdout, "")
        self.assertNotIn("Traceback", process.stderr)
        self.assertFalse(self.output.exists())
        return process.stderr

    def generate(self, *args, output=None):
        process = self.run_cli(*args, output=output)
        self.assertEqual(process.returncode, 0, process.stderr)
        result = json.loads(process.stdout)
        path = output or self.output
        self.assertEqual(json.loads(path.read_text()), result["specification"])
        self.assertEqual(validate_spec(path, self.root), [])
        return result

    def test_composed_brief_uses_the_same_actions_and_measurements_as_the_file(self):
        data = read_mapping(EXAMPLE.read_text())
        design = data["design"]
        result = self.generate("--design", EXAMPLE)
        spec, brief = result["specification"], result["brief"]
        self.assertEqual(spec["design"], design)
        reordered = self.folder / "design.json"
        reordered.write_text(json.dumps(data, sort_keys=True))
        same = self.generate("--design", reordered, output=self.folder / "same.json")
        self.assertEqual(spec["id"], same["specification"]["id"])
        self.assertEqual(set(brief), {"what", "how", "bake", "observe", "judge"})
        self.assertEqual(brief["what"]["request"], design["request"])
        self.assertEqual(brief["what"]["hypothesis"], data["hypothesis"])
        self.assertEqual(brief["how"]["specification_id"], spec["id"])
        self.assertEqual(brief["how"]["inputs"], spec["gameplay"]["inputs"])
        self.assertEqual(brief["how"]["rules"], spec["gameplay"]["rules"])
        self.assertEqual(brief["how"]["parameters"], spec["gameplay"]["parameters"])
        self.assertEqual(brief["how"]["interactions"], design["interactions"])
        self.assertEqual(brief["bake"]["visual"], data["visual"])
        self.assertEqual(brief["bake"]["capabilities"], spec["capabilities"])
        self.assertEqual(brief["bake"]["assets"], [])
        self.assertEqual(brief["bake"]["constraints"], data["constraints"])
        self.assertIn("도형", brief["bake"]["method"])
        self.assertIn("실행 증거 없음", brief["observe"]["status"])
        self.assertEqual(brief["judge"]["automatic"], spec["acceptance"])
        self.assertIn("보류", brief["judge"]["decision"])
        for measurement in design["measurements"]:
            self.assertIn(measurement["scenario"], brief["observe"]["replay"])
            self.assertIn(measurement["observe"], brief["observe"]["targets"])
            self.assertIn(measurement["question"], brief["judge"]["human"])
        self.assertTrue(result["search_matches"])
        self.assertEqual(
            {(e["action"], e["concept"]) for e in result["evidence"]},
            {(a["id"], c) for a in design["actions"] for c in a["concepts"]},
        )
        for evidence in result["evidence"]:
            self.assertTrue(Path(evidence["path"]).is_file())
            self.assertTrue(evidence["references"])
            for ref in evidence["references"]:
                self.assertTrue(Path(ref["path"]).is_file())
                self.assertTrue(ref["locator"])
                self.assertTrue(ref["url"].startswith("https://"))

    def test_variation_recomputes_only_requested_values_and_keeps_the_base(self):
        base_path = self.folder / "base.json"
        base = self.generate("--design", EXAMPLE, output=base_path)["specification"]
        original = base_path.read_bytes()
        preserve = "입력 신호와 상태 전이"
        change = "도약을 유지할 수 있는 시간을 줄여 이동 궤적을 비교한다."
        args = ["--base", base_path, "--preserve", preserve, "--change", change]
        result = self.generate(*args, "--parameters", '{"hold_ms":120}')
        spec = result["specification"]
        self.assertNotEqual(base["id"], spec["id"])
        self.assertEqual(base["id"], spec["base_prototype"])
        self.assertEqual([preserve], spec["preserve"])
        self.assertEqual([change], spec["change"])
        expected = copy.deepcopy(base)
        expected.update(
            id=spec["id"],
            base_prototype=base["id"],
            preserve=[preserve],
            change=[change],
        )
        changed = next(
            p for p in expected["design"]["parameters"] if p["id"] == "hold_ms"
        )
        changed["value"] = 120
        changed["provenance"] = {"kind": "experiment", "rationale": change}
        parameter = next(
            p for p in spec["gameplay"]["parameters"] if p["id"] == "hold_ms"
        )
        self.assertEqual(parameter["value"], 120)
        self.assertIn(change, parameter["description"])
        next(
            p for p in expected["gameplay"]["parameters"] if p["id"] == "hold_ms"
        ).update(parameter)
        self.assertEqual(spec, expected)
        self.assertEqual(
            result["brief"]["how"]["parameters"], spec["gameplay"]["parameters"]
        )
        self.assertEqual(base_path.read_bytes(), original)

    def test_legacy_variation_without_query_inherits_only_a_known_experiment(self):
        baseline = self.folder / "base.json"
        request = "빠르게 접근해서 적을 강하게 공격하는 액션 게임을 만들고 싶다. 아직 2D와 3D는 결정하지 않았다."
        base = self.generate(request, output=baseline)["specification"]
        args = [
            "--base",
            baseline,
            "--preserve",
            "이동과 공격 판정",
            "--change",
            "회복 길이",
            "--parameters",
            '{"recovery":9}',
        ]
        self.assert_rejected("점프", *args)
        self.assert_rejected("회피하면서 원거리 공격", *args)
        self.assertIn(
            "--change", self.assert_rejected("근접 공격의 회복만 조절", *args)
        )
        unknown = self.folder / "ambiguous.json"
        unknown.write_text(json.dumps(dict(base, id="jump-unknown")))
        self.assertIn("--base", self.assert_rejected("--base", unknown, *args[2:]))
        variant = self.generate(*args)
        spec = variant["specification"]
        self.assertEqual(spec["base_prototype"], base["id"])
        self.assertEqual(spec["knowledge_refs"], base["knowledge_refs"])
        self.assertEqual(spec["change"], ["회복 길이"])
        self.assertEqual(variant["brief"]["what"]["request"], "회복 길이")
        gameplay = copy.deepcopy(base["gameplay"])
        next(p for p in gameplay["parameters"] if p["id"] == "recovery")["value"] = 9
        self.assertEqual(spec["gameplay"], gameplay)
        self.assertEqual(variant["brief"]["how"]["parameters"], gameplay["parameters"])
        self.assertIn("attack_id", variant["brief"]["observe"]["events"])

    def test_variation_requires_a_real_change_and_keeps_unmodified_sources(self):
        baseline = self.folder / "base.json"
        base = self.generate("--design", EXAMPLE, output=baseline)["specification"]
        legacy = self.folder / "legacy.json"
        self.generate("점프", output=legacy)
        options = ["--preserve", "입력", "--change", "시간 비교", "--parameters"]
        for value in ("2", "2.0"):
            self.assertIn(
                "--parameters",
                self.assert_rejected(
                    "--base", baseline, *options, '{"startup":' + value + "}"
                ),
            )
        self.assertIn(
            "--parameters",
            self.assert_rejected(
                "점프", "--base", legacy, *options, '{"input_buffer":0.1}'
            ),
        )
        variant = self.generate(
            "--base", baseline, *options, '{"startup":3,"hold_ms":150.0}'
        )["specification"]
        for item in base["design"]["parameters"]:
            if item["id"] != "startup":
                self.assertIn(item, variant["design"]["parameters"])

    def test_invalid_cli_inputs_never_create_or_replace_a_spec(self):
        duplicate = self.folder / "duplicate.yaml"
        duplicate.write_text(EXAMPLE.read_text() + "\ncommercial_use: true\n")
        invalid = self.folder / "invalid.json"
        invalid.write_text('{"specification":null}')
        for args, field in (
            (
                ["점프", "--parameters", '{"input_buffer":0.2,"input_buffer":0.1}'],
                "input_buffer",
            ),
            (["점프", "--parameters", "[]"], "--parameters"),
            (["점프", "--parameters", "null"], "--parameters"),
            (["점프", "--parameters", '{"sim_step":true}'], "sim_step"),
            (["점프", "--parameters", '{"sim_step":1e999}'], "sim_step"),
            (["점프", "--base", invalid], "--base"),
            (["--design", duplicate], "commercial_use"),
            (["--base", duplicate], "commercial_use"),
            (["--design", EXAMPLE, "--base", EXAMPLE], "--base"),
            (["--design", EXAMPLE, "--design", EXAMPLE], "--design"),
            (["--design", EXAMPLE, "--parameters", "{}"], "--parameters"),
            (["--design", EXAMPLE, "--change", "추가"], "--change"),
            (["--design", EXAMPLE, "--commercial"], "commercial_use"),
            (["점프", "--design", EXAMPLE], "design.request"),
        ):
            with self.subTest(args=args):
                self.assertIn(field, self.assert_rejected(*args))
        self.output.write_text("기존 파일")
        result = self.run_cli("--design", EXAMPLE)
        self.assertEqual(result.returncode, 2)
        self.assertEqual(self.output.read_text(), "기존 파일")

    def test_new_action_json_keeps_request_and_only_selected_assets(self):
        data = read_mapping("""
hypothesis: 조명이 잠시 밝아지면 플레이어가 스위치 반응을 확인하기 쉽다.
preserve: [카메라 위치]
change: [조명 유지 시간]
visual: {dimension: 3d, art_style: 던전, camera: 고정, motion: 점멸}
constraints: [기본 도형으로 검증한다.]
generation_inputs: [modulardungeon]
commercial_use: true
design:
  request: "  스위치로 던전 조명을 켠다.  "
  intents: [{id: brighten, text: 조명을 켠다., targets: [illuminate]}]
  actors:
    lamp: {states: {power: [dim, lit]}, initial: {power: dim}}
  signals: {pressed: 스위치를 누른다.}
  tick_rate_hz: 30
  parameters:
    - {id: shine, unit: tick, min: 1, max: 1500, value: 1100,
       provenance: {kind: experiment, rationale: 긴 점등 반응을 비교한다.}}
  actions:
    - id: illuminate
      actor: lamp
      input: pressed
      states: {entry: {power: dim}, running: {power: lit}, finish: {power: dim}}
      duration: shine
      priority: 1
      events: [{id: glow, window: [10, 20], description: 밝기 기록}]
      concepts: [state-machine]
  interactions: []
  measurements:
    - {scenario: 한 번 누른다., observe: {states: [lamp.power], events: [glow]},
       expected: 처음 10 tick 뒤 밝기를 기록한다., question: "반응을 확인할 수 있는가?"}
  unresolved:
    - {question: "빛의 색을 정할 것인가?", critical: false, actions: [illuminate]}
""")
        source = self.folder / "light.json"
        source.write_text(json.dumps(data))
        request = data["design"]["request"]
        self.assertIn(
            "design.request", self.assert_rejected(request.strip(), "--design", source)
        )
        result = self.generate(request, "--design", source, "--commercial")
        brief = result["brief"]
        self.assertEqual(result["specification"]["design"], data["design"])
        self.assertEqual(brief["what"]["request"], request)
        self.assertEqual(brief["observe"]["events"], ["glow"])
        self.assertEqual(brief["bake"]["unresolved"], data["design"]["unresolved"])
        self.assertEqual([a["id"] for a in brief["bake"]["assets"]], ["modulardungeon"])
        self.assertFalse(brief["bake"]["assets"][0]["downloaded"])
        for word in ("attack_id", "jump_id", "근접", "착지", "대시"):
            self.assertNotIn(word, json.dumps(brief, ensure_ascii=False))

    def test_simple_legacy_requests_allow_intent_preserving_variations(self):
        for query, dimension, concept in (
            ("빠르게 접근해 근접 공격을 하는 2D 액션 게임", "2d", "melee-attack"),
            ("점프 입력 버퍼를 조절한다", "undecided", "input-buffer"),
            ("2D 근접 공격의 타격감을 비교한다", "2d", "melee-attack"),
        ):
            with self.subTest(query=query):
                result = self.generate(query, output=self.folder / f"{query}.json")
                spec = result["specification"]
                self.assertEqual(spec["visual"]["dimension"], dimension)
                self.assertIn(concept, spec["knowledge_refs"])

    def test_requests_beyond_legacy_examples_get_search_and_design_guidance(self):
        for query, concept in (
            ("활로 원거리 공격", "projectile"),
            ("대시로 회피", "dash"),
            ("점프 중 공격", "airborne-attack"),
            ("패링", "parry"),
            ("적 추적", "pursuit"),
            ("원거리와 근접 혼합", "projectile"),
            ("공격하지 않는다", ""),
            ("근접 공격 없이 회피", ""),
            ("점프하지 않고 걷는 게임", ""),
        ):
            with self.subTest(query=query):
                message = self.assert_rejected(query)
                self.assertIn("--design", message)
                self.assertIn("design-mechanic", message)
                if concept:
                    self.assertIn(concept, message)


if __name__ == "__main__":
    unittest.main()
