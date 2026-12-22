"""Canonical model declarations and public Pydantic refusal shape."""

import ast
import copy
import hashlib
import subprocess
import sys
import unittest
from datetime import UTC, datetime
from pathlib import Path

from kerykeion.schemas import models
from pydantic import ValidationError


class NativeModelRuleTests(unittest.TestCase):
    def test_immutable_source_rules_and_declarations_match(self):
        # This historical declaration hash belongs to 6.0.3. Never redirect the
        # runtime differential tests below away from their verified 6.1.1 export.
        from compatibility_paths import SOURCE_REPOSITORY
        text = subprocess.check_output([
            "git", "-C", str(SOURCE_REPOSITORY), "show",
            "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/schemas/models.py",
        ])
        self.assertEqual(hashlib.sha256(text).hexdigest(),
                         "01bc6e00857f2a170fb7c6b6dd77c267ec912cbd8dace98281cf2312a0fba330")
        source, current = ast.parse(text), ast.parse(Path(models.__file__).read_text())

        v2_models = {"ScoreContactV2Model", "ScoreMetadataV2Model", "RelationshipScoreV2Model"}
        from kerykeion.relationship_score.v2 import models as v2
        feature = ast.parse(Path(v2.__file__).read_text())
        self.assertEqual({node.name for node in feature.body if isinstance(node, ast.ClassDef)}, v2_models)
        for name in v2_models:
            self.assertIs(getattr(models, name), getattr(v2, name))

        def declarations(tree, *, candidate=False):
            fields = []
            for node in ast.walk(tree):
                if not isinstance(node, (ast.Module, ast.ClassDef)):
                    continue
                owner = node.name if isinstance(node, ast.ClassDef) else None
                for field in node.body:
                    if not isinstance(field, ast.AnnAssign):
                        continue
                    name = field.target.id if isinstance(field.target, ast.Name) else None
                    if name == "_VOC_ASPECT_DEGREES":
                        continue
                    if candidate and (owner, name) == ("DualChartDataModel", "relationship_score"):
                        self.assertEqual(ast.unparse(field),
                                         "relationship_score: Optional[Union['RelationshipScoreV2Model', 'RelationshipScoreModel']] = None")
                        field = ast.parse("relationship_score: Optional['RelationshipScoreModel'] = None").body[0]
                    fields.append((owner, ast.dump(field, include_attributes=False)))
            return fields

        self.assertEqual(declarations(source), declarations(current, candidate=True))
        names = {"_validate_user_ayanamsa", "_davison_charts_carry_no_house_frame",
                 "_thresholds_must_widen_outwards", "_validate_voc_aspect_degrees",
                 "_require_aware", "_derive_major_phase_and_stage",
                 "_each_group_is_a_real_crowd", "_read_coincident_cusps_off_a_pre_a88_payload"}

        added_docs = {
            "_validate_user_ayanamsa": (
                "Require the complete custom epoch/degree pair when USER mode needs it.\n\n"
                "Return this model on success; an incomplete consulted pair fails model\n"
                "validation rather than selecting another ayanamsa or calculating a chart."
            ),
            "_validate_voc_aspect_degrees": (
                "Require aspect_degrees to match the named exact Ptolemaic angle.\n\n"
                "Return this model unchanged on success. A mismatch is a validation\n"
                "failure; no angle, event time or planetary position is recalculated."
            ),
        }

        def validators(tree, *, candidate=False):
            found = {}
            for node in ast.walk(tree):
                if isinstance(node, ast.FunctionDef) and node.name in names:
                    node = copy.deepcopy(node)
                    doc = ast.get_docstring(node)
                    if node.name in added_docs:
                        self.assertEqual(doc, added_docs[node.name] if candidate else None)
                        doc = None
                    node.body = ([node.body[0]] if doc is not None else []) + [ast.Pass()]
                    found[node.name] = ast.dump(node, include_attributes=False)
            return found

        actual_validators = validators(current, candidate=True)
        self.assertEqual(validators(source), actual_validators)
        self.assertEqual(set(actual_validators), names)

    def test_pydantic_error_locations_and_message(self):
        with self.assertRaises(ValidationError) as raised:
            models.SolarPhaseThresholdsModel(
                cazimi_deg=10, combust_deg=8, under_beams_deg=17
            )
        error = raised.exception.errors(include_url=False)[0]
        self.assertEqual(error["loc"], ())
        self.assertEqual(error["type"], "value_error")
        self.assertEqual(
            str(error["ctx"]["error"]),
            "Solar-phase thresholds must widen outwards: cazimi_deg (10.0) < combust_deg (8.0) < under_beams_deg (17.0).",
        )

    def test_sun_time_awareness_optional_and_errors(self):
        aware = datetime(2026, 1, 1, tzinfo=UTC)
        self.assertIs(models.MoonPhaseSunInfoModel(sunrise=aware).sunrise, aware)
        self.assertIsNone(models.MoonPhaseSunInfoModel(sunrise=None).sunrise)
        with self.assertRaisesRegex(ValidationError, "sun times must be timezone-aware"):
            models.MoonPhaseSunInfoModel(sunrise=datetime(2026, 1, 1))

    def test_public_event_model_declarations_match(self):
        from compatibility_paths import SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT
        from tools.run_python_tests import installed_native
        from tools.rust_core.declarative_parity import contains_unknown, run_pair
        from tools.rust_core.differential import verify_source

        modules = (
            "kerykeion.astro_cartography.factory",
            "kerykeion.eclipses.factory",
            "kerykeion.fixed_stars.catalog",
            "kerykeion.heliacal.factory",
            "kerykeion.lunations.factory",
            "kerykeion.midpoints.factory",
            "kerykeion.mundane_aspects.factory",
            "kerykeion.occultations.factory",
            "kerykeion.planetary_nodes.factory",
            "kerykeion.primary_directions.factory",
            "kerykeion.retrograde_stations.factory",
            "kerykeion.secondary_progressions.factory",
            "kerykeion.secondary_progressions.solar_arc",
            "kerykeion.sign_ingresses.factory",
        )
        admitted = installed_native()
        candidate_root = None if admitted else Path(models.__file__).resolve().parents[2]
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        source, candidate = run_pair(
            SOURCE_PYTHON, sys.executable, modules, SOURCE_ROOT, candidate_root, s1=True
        )
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        if admitted is not None:
            self.assertEqual(candidate["runtime"]["extension_sha256"], admitted[1]["sha256"])
        self.assertEqual(source["runtime"]["dependencies"], candidate["runtime"]["dependencies"])

        def fields(snapshot, module):
            return {
                name: row["value"]
                for name, row in snapshot["modules"][module]["symbols"].items()
                if row["kind"] == "class_declaration" and row["value"]["kind"] == "pydantic_model"
            }

        for module in modules:
            with self.subTest(module=module):
                expected, actual = fields(source, module), fields(candidate, module)
                self.assertTrue(expected, "empty Source model selection")
                self.assertFalse(contains_unknown(expected))
                self.assertFalse(contains_unknown(actual))
                self.assertEqual(actual, expected)


if __name__ == "__main__":
    unittest.main()
