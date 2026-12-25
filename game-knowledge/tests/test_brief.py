import copy
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parents[1] / "tools"))
import brief
from contracts import validate_spec

ROOT = Path(__file__).parents[1]


class BriefTest(unittest.TestCase):
    def test_action_brief_has_grounded_spec_and_five_sections(self):
        result = brief.build_generation_brief(
            "빠르게 접근해서 적을 강하게 공격하는 액션 게임을 만들고 싶다. 아직 2D와 3D는 결정하지 않았다.",
            root=ROOT,
        )
        spec = result["specification"]
        self.assertEqual(validate_spec(spec, ROOT), [])
        self.assertEqual(spec["visual"]["dimension"], "undecided")
        self.assertIn("dash", spec["knowledge_refs"])
        self.assertIn("melee-attack", spec["knowledge_refs"])
        self.assertEqual(
            set(result["brief"]), {"what", "how", "bake", "observe", "judge"}
        )
        self.assertTrue(result["evidence"])
        self.assertTrue(
            all(c["available"] for c in spec["capabilities"] if c["required"])
        )

    def test_jump_and_commercial_no_unlicensed_material(self):
        result = brief.build_generation_brief(
            "점프가 답답하다. 착지 직전 입력을 기억해줘", root=ROOT, commercial=True
        )
        spec = result["specification"]
        self.assertIn("input-buffer", spec["knowledge_refs"])
        self.assertNotIn("melee-attack", spec["knowledge_refs"])
        self.assertEqual(validate_spec(spec, ROOT), [])

    def test_variant_preserves_base_and_changes_explicit_parameter(self):
        base = brief.build_generation_brief("점프 조작감", root=ROOT)["specification"]
        before = copy.deepcopy(base)
        result = brief.build_generation_brief(
            "점프 입력 버퍼 조절",
            root=ROOT,
            base=base,
            preserve=["이동 속도와 점프 궤적"],
            change=["입력 유효 시간"],
            parameters={"input_buffer": 0.12},
        )
        self.assertEqual(base, before)
        spec = result["specification"]
        self.assertEqual(spec["base_prototype"], base["id"])
        self.assertEqual(spec["gameplay"]["states"], base["gameplay"]["states"])
        self.assertEqual(
            next(
                p["value"]
                for p in spec["gameplay"]["parameters"]
                if p["id"] == "input_buffer"
            ),
            0.12,
        )
        self.assertEqual(validate_spec(spec, ROOT), [])

    def test_explicit_dimension_and_invalid_timings(self):
        result = brief.build_generation_brief("2D 대시 공격", root=ROOT)
        self.assertEqual(result["specification"]["visual"]["dimension"], "2d")
        self.assertTrue(
            all(a["dimension"] == "2d" for a in result["brief"]["bake"]["assets"])
        )
        for parameters in (
            {"active": 0},
            {"active": 1.5},
            {"sim_step": 0},
            {"dash_speed": -1},
            {"pose_hold": float("nan")},
        ):
            with self.assertRaises(ValueError):
                brief.build_generation_brief(
                    "대시 공격", root=ROOT, parameters=parameters
                )

    def test_identity_tracks_final_semantics_not_host_paths(self):
        from unittest.mock import patch

        query = "근접 공격"
        a = brief.build_generation_brief(
            query, root=ROOT, parameters={"pose_hold": 0.04}
        )
        b = brief.build_generation_brief(
            query, root=ROOT, parameters={"pose_hold": 0.08}
        )
        commercial = brief.build_generation_brief(
            query, root=ROOT, parameters={"pose_hold": 0.04}, commercial=True
        )
        self.assertNotEqual(a["specification"]["id"], b["specification"]["id"])
        self.assertNotEqual(a["specification"]["id"], commercial["specification"]["id"])
        tools = copy.deepcopy(a["specification"]["capabilities"])
        for tool in tools:
            tool["evidence"] = "/different/host/path"
        with patch.object(brief, "capabilities", return_value=tools):
            same = brief.build_generation_brief(
                query, root=ROOT, parameters={"pose_hold": 0.04}
            )
        self.assertEqual(a["specification"]["id"], same["specification"]["id"])

    def test_brief_instructions_match_experiment_family(self):
        import json

        jump = brief.build_generation_brief("점프", root=ROOT)["brief"]
        combat = brief.build_generation_brief("대시 공격", root=ROOT)["brief"]
        for section in ("bake", "observe", "judge"):
            jump_text = json.dumps(jump[section], ensure_ascii=False)
            combat_text = json.dumps(combat[section], ensure_ascii=False)
            self.assertNotIn("attack_id", jump_text)
            self.assertNotIn("hit 사건", jump_text)
            self.assertNotIn("jump_id", combat_text)
            self.assertNotIn("착지", combat_text)

    def test_unsupported_or_ambiguous_variant_is_rejected(self):
        with self.assertRaises(ValueError):
            brief.build_generation_brief("우주 무역 경제 시뮬레이션", root=ROOT)
        base = brief.build_generation_brief("점프", root=ROOT)["specification"]
        with self.assertRaises(ValueError):
            brief.build_generation_brief("점프 개선", root=ROOT, base=base)


if __name__ == "__main__":
    unittest.main()
