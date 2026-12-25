import copy
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).parents[1]
sys.path[:0] = [str(ROOT / "tools"), str(ROOT / "tests")]
import contracts
from design_fixture import design_library


class CompositionTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = design_library(cls)
        cls.example = contracts.read_mapping(
            (ROOT / "schemas/designs/aerial-cut.yaml").read_text()
        )
        cls.capabilities = [
            {
                "tool": "python",
                "available": True,
                "required": True,
                "evidence": sys.executable,
            }
        ]

    def setUp(self):
        self.data = copy.deepcopy(self.example)
        self.design = self.data["design"]
        self.leap, self.cut = self.design["actions"]

    def build(self):
        return contracts.build_spec_from_design(self.data, self.capabilities, self.root)

    def test_arbitrary_design_survives_projection_and_validation(self):
        self.cut["id"] = "sparrow_turn"
        self.design["intents"][1]["targets"] = ["sparrow_turn"]
        self.design["interactions"][0]["actions"][1] = "sparrow_turn"
        spec = self.build()
        self.assertEqual(self.design, spec["design"])
        self.assertEqual("undecided", spec["visual"]["dimension"])
        self.assertEqual(self.capabilities, spec["capabilities"])
        self.assertEqual([], contracts.validate_spec(spec, self.root))
        self.assertIn("sparrow_turn", " ".join(spec["gameplay"]["rules"]))
        self.assertIn("strike_pressed", " ".join(spec["gameplay"]["inputs"]))
        self.assertIn("player.motion", " ".join(spec["gameplay"]["states"]))
        self.assertIn("cut_contact", " ".join(spec["acceptance"]))
        self.assertIn("airborne-attack", spec["knowledge_refs"])
        self.assertIn("rivals2-howto-attack", spec["knowledge_refs"])
        first = spec["gameplay"]["parameters"][0]
        self.assertEqual((150, "ms"), (first["value"], first["unit"]))
        self.assertIn("L112-L115", first["description"])

    def invalid_fields(self, *cases):
        for item, field, value, error in cases:
            with (
                self.subTest(field=field, value=value),
                patch.dict(item, {field: value}),
                self.assertRaisesRegex(ValueError, error),
            ):
                self.build()

    def test_intent_coverage_unique_ids_and_declared_signals(self):
        intents = self.design["intents"]
        self.invalid_fields(
            (self.design, "request", "   ", "request"),
            (self.design, "intents", intents[:1], "intent.*rising_cut"),
            (intents[0], "targets", ["air_spin"], "target.*air_spin"),
            (intents[1], "id", "leap", "duplicate.*leap"),
            (self.cut, "id", self.leap["id"], "duplicate.*aerial_step"),
            (
                self.design["interactions"][0],
                "id",
                "rising_cut",
                "duplicate.*rising_cut",
            ),
            (self.leap, "events", self.cut["events"], "duplicate.*cut_contact"),
            (self.leap, "actor", "ghost", "actor.*ghost"),
            *[
                (self.cut, key, "no_signal", "signal.*no_signal")
                for key in ("input", "start", "end", "cancel")
            ],
            (self.cut, "cancel", None, "cancel"),
            (self.cut["states"], "cancel", None, "cancel"),
        )

    def test_actor_initial_and_all_transitions_use_declared_axes_and_values(self):
        player = self.design["actors"]["player"]
        self.invalid_fields(
            (player, "initial", {"motion": "grounded"}, "initial"),
            (player, "initial", {"motion": "stunned", "combat": "idle"}, "stunned"),
            (
                player["states"],
                "combat",
                ["idle", "idle", "attacking"],
                "duplicate.*idle",
            ),
            (self.cut["states"], "entry", {"unknown": "grounded"}, "unknown"),
            *[
                (self.leap["states"], phase, {"motion": "missing"}, "missing")
                for phase in ("entry", "running", "finish", "cancel")
            ],
        )

    def test_observations_and_unresolved_must_refer_to_the_design(self):
        measure = self.design["measurements"][0]
        self.design["actors"]["player"]["states"]["unused"] = ["idle"]
        self.design["actors"]["player"]["initial"]["unused"] = "idle"
        warning = {"question": "도구의 로그 형식을 정했는가?", "critical": False}
        self.invalid_fields(
            (measure, "observe", {}, "observ"),
            (measure, "observe", {"events": ["ghost"]}, "ghost"),
            (measure, "observe", {"states": ["player.unused"]}, "player.unused"),
            (measure, "observe", {"parameters": ["ghost"]}, "ghost"),
            (
                self.design,
                "unresolved",
                [dict(warning, critical=True, actions=["rising_cut"])],
                "critical",
            ),
            (self.design, "unresolved", [warning], "unresolved"),
            *[
                (
                    self.design,
                    "unresolved",
                    [{**warning, field: ["missing"]}],
                    "missing",
                )
                for field in ("intents", "actions", "tools")
            ],
        )
        self.design["unresolved"] = [dict(warning, tools=["python"])]
        self.assertEqual(self.design, self.build()["design"])

    def test_strict_numbers_units_ranges_and_parameter_references(self):
        hold, leap, _, startup = self.design["parameters"]
        self.invalid_fields(
            (startup, "id", "leap_ticks", "duplicate.*leap_ticks"),
            (startup, "value", -1, "range"),
            (startup, "min", 3, "range"),
            (startup, "max", 1, "range"),
            (hold, "value", 201, "range"),
            (self.leap, "duration", "hold_ms", "tick"),
            (self.leap, "duration", "missing", "missing"),
            (self.leap, "duration", 0, "duration"),
            (self.cut, "priority", True, "priority"),
            *[
                (self.design, "tick_rate_hz", value, "tick_rate_hz")
                for value in (True, 0, -60, float("nan"), float("inf"))
            ],
            *[
                (leap, key, value, "tick|value|min|max")
                for key in ("value", "min", "max")
                for value in (False, 45.25, float("nan"), float("-inf"))
            ],
        )
        self.assertEqual(1e-7, contracts.read_mapping('{"n":1e-7}')["n"])

    def test_half_open_windows_use_action_relative_ticks(self):
        event = self.cut["events"][0]
        self.invalid_fields(
            *[
                (event, "window", window, "tick|window|missing")
                for window in (
                    [-1, 1],
                    [2, 2],
                    [3, 2],
                    [0, 9],
                    [0.5, 3],
                    [True, 4],
                    ["hold_ms", 4],
                    [0, "missing"],
                )
            ],
        )
        self.design["parameters"][-1]["value"] = 0
        event["window"] = ["startup", "cut_ticks"]
        spec = self.build()
        self.assertIn("[startup, cut_ticks)", " ".join(spec["gameplay"]["rules"]))

    def test_each_pair_needs_one_policy_and_concurrent_states_must_agree(self):
        pair = self.design["interactions"][0]
        self.design["intents"].pop()
        self.invalid_fields(
            (self.design, "interactions", [], "missing.*policy"),
            (
                self.design,
                "interactions",
                [pair, dict(pair, id="other", actions=pair["actions"][::-1])],
                "duplicate.*pair",
            ),
            (pair, "actions", ["aerial_step"] * 2, "duplicate.*action"),
            (pair, "actions", ["aerial_step", "ghost"], "unknown.*action.*ghost"),
            *[
                (
                    self.cut["states"],
                    phase,
                    {"combat": "idle", "motion": "grounded"},
                    "concurrent.*motion",
                )
                for phase in ("running", "finish", "cancel")
            ],
        )

    def test_exclusive_resolves_only_simultaneous_starts_and_after_uses_normal_completion(
        self,
    ):
        pair = self.design["interactions"][0]
        pair["policy"] = "exclusive"
        self.cut["states"]["entry"]["motion"] = "grounded"
        self.invalid_fields((self.cut, "priority", 1, "priority"))
        rules = " ".join(self.build()["gameplay"]["rules"])
        self.assertIn("진행 중이면 새 요청을 거부", rules)
        self.assertIn("우선순위가 큰 행동", rules)
        pair["policy"] = "after"
        rules = " ".join(self.build()["gameplay"]["rules"])
        self.assertIn("정상 종료", rules)
        self.assertIn("한 번만", rules)
        self.assertIn("취소는 인정하지 않", rules)
        self.invalid_fields(
            (self.cut["states"]["entry"], "motion", "airborne", "after.*motion"),
            (self.leap, "cancel", "landed", "cancel.*end"),
        )

    def test_after_cycle_and_unreachable_entry_are_rejected(self):
        self.invalid_fields(
            (
                self.leap["states"]["entry"],
                "motion",
                "airborne",
                "unreachable.*aerial_step",
            ),
        )
        self.cut["states"]["entry"]["motion"] = "grounded"
        self.design["interactions"][0]["policy"] = "after"
        self.design["actions"].append(dict(self.leap, id="follow_up"))
        self.design["intents"][0]["targets"].append("follow_up")
        for before, after in [
            ("rising_cut", "follow_up"),
            ("follow_up", "aerial_step"),
        ]:
            self.design["interactions"].append(
                {
                    "id": f"then_{after}",
                    "policy": "after",
                    "actions": [before, after],
                    "description": "연결",
                }
            )
        with self.assertRaisesRegex(ValueError, "cycle"):
            self.build()

    def test_every_generated_field_is_rechecked_against_design(self):
        spec = self.build()
        for field in (
            "knowledge_refs",
            "acceptance",
            "core_loop",
            "inputs",
            "states",
            "rules",
            "parameters",
        ):
            output = spec if field in spec else spec["gameplay"]
            changed = [] if field == "parameters" else ["dash"]
            with self.subTest(field=field), patch.dict(output, {field: changed}):
                self.assertTrue(contracts.validate_spec(spec, self.root))
        spec["design"]["parameters"][-1]["value"] = 3
        self.assertTrue(contracts.validate_spec(spec, self.root))

    def test_one_concept_can_resolve_whole_evidence_or_select_a_subset(self):
        self.leap.pop("sources")
        spec = self.build()
        evidence = contracts.design_evidence(spec["design"], self.root)
        self.assertEqual(
            {a["id"] for a in self.design["actions"]}, {e["action"] for e in evidence}
        )
        jump = next(e for e in evidence if e["concept"] == "variable-jump")
        self.assertEqual(
            {"ex-walking-04", "ex-walking-06"}, {r["id"] for r in jump["references"]}
        )
        for item in evidence:
            self.assertTrue(Path(item["path"]).is_file())
            self.assertTrue(item["references"])
            for ref in item["references"]:
                self.assertTrue(Path(ref["path"]).is_file())
                self.assertTrue(ref["locator"])
                self.assertTrue(ref["url"].startswith("https://"))

    def test_each_concept_requires_its_own_known_permitted_source(self):
        self.invalid_fields(
            (self.leap, "concepts", ["ex-walking-06"], "Concept"),
            (self.leap, "concepts", ["rivals2-howto-attack-review"], "Concept"),
            (self.cut, "sources", ["saltmire-hitbox"], "source.*melee-attack"),
            (
                self.leap,
                "sources",
                ["ex-walking-06", "knightcharacter"],
                "source.*knightcharacter",
            ),
            (
                self.leap,
                "sources",
                ["ex-walking-06", "rivals2-howto-attack"],
                "source.*rivals2",
            ),
            (
                self.data,
                "generation_inputs",
                ["rivals2-howto-attack"],
                "generation_input not allowed",
            ),
            (
                self.data,
                "generation_inputs",
                ["variable-jump"],
                "generation input must identify",
            ),
        )

    def test_source_values_require_real_locators_units_and_links(self):
        hold = self.design["parameters"][0]
        self.invalid_fields(
            (hold, "unit", "s", "unit"),
            (hold["concept_parameter"], "parameter", "fake", "parameter.*fake"),
            (
                hold["concept_parameter"],
                "concept",
                "melee-attack",
                "concept.*melee-attack",
            ),
            (hold["provenance"], "source_id", "ex-walking-04", "source.*ex-walking-04"),
            (
                hold["provenance"],
                "source_id",
                "saltmire-hitbox",
                "source.*saltmire-hitbox",
            ),
            (hold["provenance"], "locator", "L899-L905", "locator"),
            (hold["provenance"], "locator", "L114-L112", "locator"),
            (hold["provenance"], "locator", "missing.section", "locator"),
            (hold, "provenance", {"kind": "experiment", "rationale": ""}, "rationale"),
        )

    def test_local_paths_and_analysis_rights_are_checked_against_live_catalog(self):
        from library import load_catalog

        catalog = load_catalog(self.root / "references/catalog.json")
        docs = contracts.load_documents(self.root)
        spec = self.build()
        with patch.dict(
            docs["airborne-attack"], path=self.root / "knowledge/core/no-such.md"
        ):
            errors = contracts.validate_spec(spec, self.root, catalog, docs)
            self.assertIn("path", " ".join(errors))
        doc = next(d for d in catalog["documents"] if d["id"] == "ex-walking-06")
        with patch.dict(doc["rights"]["permitted_uses"], analysis="denied"):
            errors = contracts.validate_spec(spec, self.root, catalog, docs)
            self.assertIn("analysis", " ".join(errors))

    def test_pdf_parameter_uses_local_page_bounds_and_requires_pdfinfo(self):
        import os
        import shutil

        self.leap.update(
            concepts=["pursuit"],
            sources=["game-ai-pro-6"],
            parameters=["max_cells"],
        )
        self.design["measurements"][0]["observe"]["parameters"][0] = "max_cells"
        parameter = self.design["parameters"][0] = {
            "id": "max_cells",
            "min": 1,
            "value": 25,
            "max": 100,
            "unit": "cell",
            "provenance": {
                "kind": "source",
                "source_id": "game-ai-pro-6",
                "locator": "p.6",
            },
        }
        with (
            patch.dict(os.environ, PATH=""),
            self.assertRaisesRegex(ValueError, "pdfinfo"),
        ):
            self.build()
        if shutil.which("pdfinfo"):
            self.assertEqual([], contracts.validate_spec(self.build(), self.root))
            self.invalid_fields(
                *[
                    (parameter["provenance"], "locator", position, "locator")
                    for position in ("p.0", "p.9", "L112", "page 6")
                ],
            )

    def test_exported_schemas_match_contracts_and_design_input(self):
        import json

        models = {
            **contracts.MODELS,
            "Skill": contracts.Skill,
            "DesignInput": contracts.DesignInput,
        }
        for name, model in models.items():
            with self.subTest(model=name):
                stem = "design-input" if name == "DesignInput" else name.lower()
                schema = ROOT / "schemas" / f"{stem}.schema.json"
                self.assertEqual(
                    model.model_json_schema(), json.loads(schema.read_text())
                )
