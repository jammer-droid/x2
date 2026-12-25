import pathlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).parents[1] / "tools"))
import contracts


class FrontmatterTest(unittest.TestCase):
    def test_yaml_preserves_url_and_body(self):
        text = "---\nid: sample\nurl: https://example.com/a---b\n---\nBody\n---\nmore"
        metadata, body = contracts.parse_frontmatter(text)
        self.assertEqual(metadata["url"], "https://example.com/a---b")
        self.assertEqual(body, "Body\n---\nmore")

    def test_duplicate_json_and_yaml_fields_rejected(self):
        for value in (
            '{"id":"one","id":"two"}',
            "id: one\nid: two",
            "rights:\n  allowed: true\n  allowed: false",
        ):
            with self.assertRaisesRegex(ValueError, "duplicate"):
                contracts.parse_frontmatter("---\n" + value + "\n---\nBody")


class SpecificationTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from library import load_catalog
        import copy

        cls.root = pathlib.Path(__file__).parents[1]
        cls.catalog = load_catalog(cls.root / "references/catalog.json")
        cls.documents = contracts.load_documents(cls.root)
        cls.example = contracts.read_mapping(
            (cls.root / "schemas/examples/undecided-action.yaml").read_text()
        )

    def check(self, spec, catalog=None, documents=None):
        return contracts.validate_spec(
            spec,
            self.root,
            catalog if catalog is not None else self.catalog,
            documents if documents is not None else self.documents,
        )

    def test_undecided_example_and_variation(self):
        self.assertEqual([], self.check(self.example))
        self.assertEqual(
            [],
            contracts.validate_spec(
                self.root / "schemas/examples/variation.yaml", self.root
            ),
        )
        self.assertEqual([], self.check({"specification": self.example, "brief": {}}))

    def test_variation_changes_only_visual_hold_parameter(self):
        import copy

        baseline = copy.deepcopy(self.example)
        variation = contracts.read_mapping(
            (self.root / "schemas/examples/variation.yaml").read_text()
        )
        self.assertEqual(variation["base_prototype"], baseline["id"])
        for key in ("id", "base_prototype", "hypothesis", "preserve", "change"):
            baseline.pop(key)
            variation.pop(key)
        baseline_hold = next(
            p for p in baseline["gameplay"]["parameters"] if p["id"] == "visual-hold"
        )
        variation_hold = next(
            p for p in variation["gameplay"]["parameters"] if p["id"] == "visual-hold"
        )
        self.assertEqual(0, baseline_hold["value"])
        self.assertEqual(50, variation_hold["value"])
        variation_hold["value"] = baseline_hold["value"]
        self.assertEqual(baseline, variation)

    def test_analysis_is_not_generation_permission(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["knowledge_refs"] = ["swink-game-feel-review"]
        self.assertEqual([], self.check(spec))
        spec["generation_inputs"] = ["swink-game-feel-review"]
        self.assertIn(
            "generation_input not allowed: swink-game-feel-review", self.check(spec)
        )

    def test_forged_reference_rights_do_not_authorize_input(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["generation_inputs"] = ["swink-game-feel-review"]
        documents = copy.deepcopy(self.documents)
        documents["swink-game-feel-review"]["metadata"]["rights"]["permitted_uses"][
            "generation_input"
        ] = "allowed"
        errors = self.check(spec, documents=documents)
        self.assertTrue(any("Reference rights differ" in error for error in errors))
        self.assertIn("generation_input not allowed: swink-game-feel-review", errors)

    def test_commercial_generation_requires_both_permissions(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["generation_inputs"] = ["knightcharacter"]
        spec["commercial_use"] = True
        self.assertEqual([], self.check(spec))
        catalog = copy.deepcopy(self.catalog)
        next(r for r in catalog["assets"] if r["id"] == "knightcharacter")["rights"][
            "permitted_uses"
        ]["commercial_use"] = "unknown"
        self.assertIn(
            "commercial_use not allowed: knightcharacter",
            self.check(spec, catalog=catalog),
        )

    def test_unknown_ids_and_duplicate_catalog_are_rejected(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["knowledge_refs"] = ["missing"]
        spec["generation_inputs"] = ["missing-asset"]
        errors = self.check(spec)
        self.assertIn("unknown knowledge reference: missing", errors)
        self.assertIn("unknown generation input: missing-asset", errors)
        catalog = copy.deepcopy(self.catalog)
        catalog["documents"].append(copy.deepcopy(catalog["documents"][0]))
        self.assertTrue(
            any(
                "duplicate material id" in e
                for e in self.check(self.example, catalog=catalog)
            )
        )

    def test_malformed_catalog_returns_actionable_error(self):
        import copy

        catalog = copy.deepcopy(self.catalog)
        catalog["sources"][0] = None
        self.assertTrue(
            any("sources.0" in e for e in self.check(self.example, catalog=catalog))
        )

    def test_missing_required_tool_and_false_boolean_are_rejected(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["capabilities"][0]["available"] = False
        self.assertTrue(
            any("required capability is unavailable" in e for e in self.check(spec))
        )
        spec = copy.deepcopy(self.example)
        spec["commercial_use"] = "false"
        self.assertTrue(any("commercial_use" in e for e in self.check(spec)))

    def test_yaml_marker_is_not_required_frontmatter(self):
        import yaml

        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "spec.yaml"
            path.write_text("---\n" + yaml.safe_dump(self.example, allow_unicode=True))
            self.assertEqual(
                [],
                contracts.validate_spec(path, self.root, self.catalog, self.documents),
            )

    def test_null_reference_source_is_reported(self):
        import copy

        docs = copy.deepcopy(self.documents)
        docs["swink-game-feel-review"]["metadata"]["source"] = None
        spec = copy.deepcopy(self.example)
        spec["knowledge_refs"] = ["swink-game-feel-review"]
        errors = self.check(spec, documents=docs)
        self.assertTrue(any("source" in e for e in errors))

    def test_parameter_units_and_bilingual_aliases_required(self):
        import copy

        concept = copy.deepcopy(self.documents["dash"]["metadata"])
        concept["aliases"] = ["dash"]
        concept["parameters"][0]["unit"] = ""
        errors = contracts.model_errors(concept)
        self.assertTrue(
            any("Korean and English" in e and "parameters.0.unit" in e for e in errors)
        )

    def test_missing_direct_and_transitive_evidence_rejected(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["knowledge_refs"] = ["dash"]
        documents = copy.deepcopy(self.documents)
        documents["dash"]["metadata"]["evidence"] = ["nonexistent-source"]
        self.assertIn(
            "missing evidence: dash -> nonexistent-source",
            self.check(spec, documents=documents),
        )
        documents = copy.deepcopy(self.documents)
        documents["dash"]["metadata"]["related"] = [
            {"type": "visualized_by", "target": "root-motion"}
        ]
        documents["root-motion"]["metadata"]["evidence"] = ["missing-transitive-source"]
        self.assertIn(
            "missing evidence: root-motion -> missing-transitive-source",
            self.check(spec, documents=documents),
        )

    def test_transitive_reference_rights_and_source_rejected(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["knowledge_refs"] = ["dash"]
        documents = copy.deepcopy(self.documents)
        documents["dash"]["metadata"]["evidence"] = ["swink-game-feel-review"]
        reference = documents["swink-game-feel-review"]["metadata"]
        reference["rights"]["permitted_uses"]["generation_input"] = "allowed"
        self.assertTrue(
            any(
                "Reference rights differ" in e
                for e in self.check(spec, documents=documents)
            )
        )
        reference["source_id"] = "missing-transitive-source"
        self.assertTrue(
            any(
                "unknown Reference source_id" in e
                for e in self.check(spec, documents=documents)
            )
        )

    def test_related_cycles_are_safe_and_missing_targets_rejected(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["knowledge_refs"] = ["dash"]
        documents = copy.deepcopy(self.documents)
        documents["dash"]["metadata"]["related"] = [
            {"type": "visualized_by", "target": "root-motion"}
        ]
        documents["root-motion"]["metadata"]["related"] = [
            {"type": "uses", "target": "dash"}
        ]
        self.assertEqual([], self.check(spec, documents=documents))
        documents["root-motion"]["metadata"]["related"].append(
            {"type": "uses", "target": "missing-related"}
        )
        self.assertIn(
            "missing related target: root-motion", self.check(spec, documents=documents)
        )

    def test_selected_non_mapping_metadata_rejected(self):
        import copy

        spec = copy.deepcopy(self.example)
        spec["knowledge_refs"] = ["dash"]
        documents = copy.deepcopy(self.documents)
        documents["dash"]["metadata"] = None
        self.assertTrue(
            any(
                "metadata must be a mapping" in e
                for e in self.check(spec, documents=documents)
            )
        )


class MalformedMetadataTest(unittest.TestCase):
    def test_unknown_type_and_non_mapping_report_errors(self):
        self.assertEqual(["metadata must be a mapping"], contracts.model_errors(None))
        self.assertEqual(
            ["unknown contract type"], contracts.model_errors({"type": []})
        )

    def test_unhashable_source_and_relation_report_errors(self):
        self.assertEqual(
            ["unknown Reference source_id"],
            contracts.reference_errors({"source_id": []}, {}),
        )
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "knowledge").mkdir()
            (root / "knowledge/bad.md").write_text(
                '---\n{"id":"bad","type":"Concept","related":[{"type":"uses","target":[]}]}\n---\n'
            )
            errors = contracts.validate_knowledge(
                root, {"sources": [], "documents": []}
            )
            self.assertTrue(any("missing related target" in e for e in errors))


class ParameterValueTest(unittest.TestCase):
    def test_enum_values_and_finite_numbers(self):
        from pydantic import ValidationError

        base = {"id": "mode", "unit": "enum", "description": "Meaningful choice"}
        self.assertEqual(
            "choice",
            contracts.ParameterValue.model_validate({**base, "value": "choice"}).value,
        )
        for invalid in ("", float("nan"), True):
            with self.assertRaises(ValidationError):
                contracts.ParameterValue.model_validate({**base, "value": invalid})


if __name__ == "__main__":
    unittest.main()
