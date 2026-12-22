"""Typed public aspect routes and canonical result ownership."""
import json
from pathlib import Path
import unittest
from unittest.mock import patch
from kerykeion import _native
from kerykeion.aspects import AspectsFactory, factory, orb_utils, utils
from kerykeion.schemas.models import AstrologicalSubjectModel


class NativeSignal(Exception): pass


class NativeAspectsTests(unittest.TestCase):
    def subject(self):
        data = json.loads((Path(__file__).resolve().parents[2] / "validation/references/reference-chartdata/first_subject.json").read_text())
        return AstrologicalSubjectModel.model_validate(data)

    def test_six_public_factory_routes_use_native(self):
        first, second = self.subject(), self.subject()
        for native, call in (
            ("aspect_factory_longitudinal", lambda: AspectsFactory.single_chart_aspects(first)),
            ("aspect_factory_longitudinal", lambda: AspectsFactory.dual_chart_aspects(first, second)),
            ("aspect_factory_declination", lambda: AspectsFactory.single_chart_declination_aspects(first)),
            ("aspect_factory_declination", lambda: AspectsFactory.dual_chart_declination_aspects(first, second)),
            ("aspect_factory_alias", lambda: AspectsFactory.natal_aspects(first)),
            ("aspect_factory_alias", lambda: AspectsFactory.synastry_aspects(first, second)),
        ):
            with self.subTest(native=native), patch.object(_native, native, side_effect=NativeSignal):
                with self.assertRaises(NativeSignal): call()

    def test_utility_and_orb_native_routes(self):
        subject = self.subject()
        for native, call in (
            ("aspect_from_points", lambda: utils.get_aspect_from_two_points([], 0.0, 1.0)),
            ("aspect_movement", lambda: utils.calculate_aspect_movement(0.0, 60.0, 60.0, 1.0, 0.0)),
            ("aspect_planet_id", lambda: utils.planet_id_decoder([], "Sun")),
            ("aspect_active_points", lambda: utils.get_active_points_list(subject, ["Sun"])),
            ("orb_validate_table", lambda: orb_utils.validate_point_orb_adjustments(None)),
            ("orb_lookup_point", lambda: orb_utils.lookup_point_adjustment(None)),
            ("orb_has_aspect_entries", lambda: orb_utils.has_aspect_keyed_adjustments(None)),
            ("orb_resolve_pair", lambda: orb_utils.resolve_pair_orb_adjustment("Sun", "Moon", None)),
            ("orb_resolve_aspects", lambda: orb_utils.resolve_pair_orb_adjustments_for_aspects("Sun", "Moon", None, "sum", [])),
        ):
            with self.subTest(native=native), patch.object(_native, native, side_effect=NativeSignal):
                with self.assertRaises(NativeSignal): call()

    def test_results_keep_original_subject_and_point_owners(self):
        first, second = self.subject(), self.subject()
        self.assertIs(AspectsFactory.single_chart_aspects(first).subject, first)
        result = AspectsFactory.dual_chart_aspects(first, second)
        self.assertIs(result.first_subject, first)
        self.assertIs(result.second_subject, second)
        selected = utils.get_active_points_list(first, ["Moon", "Sun", "Sun"])
        self.assertIs(selected[0], first.sun)
        self.assertIs(selected[1], first.moon)

    def test_factory_never_calls_python_utility_computation(self):
        subject = self.subject()
        with patch.object(factory, "get_aspect_from_two_points", side_effect=AssertionError("Python calculation")), patch.object(factory, "get_active_points_list", side_effect=AssertionError("Python selection")), patch.object(factory, "calculate_aspect_movement", side_effect=AssertionError("Python movement")):
            result = AspectsFactory.single_chart_aspects(subject)
        self.assertIs(result.subject, subject)

    def test_public_artifact_sets_keep_canonical_types_and_pairs(self):
        for value in (factory.GEOMETRIC_OPPOSITE_PAIRS, factory.MEAN_TRUE_NODE_ARTIFACT_PAIRS, factory.SINGLE_CHART_ARTIFACT_PAIRS):
            self.assertIs(type(value), frozenset)
            self.assertTrue(all(type(pair) is frozenset and len(pair) == 2 for pair in value))
        self.assertIn(frozenset(("Ascendant", "Descendant")), factory.SINGLE_CHART_ARTIFACT_PAIRS)
        self.assertIn(frozenset(("Mean_North_Lunar_Node", "True_North_Lunar_Node")), factory.SINGLE_CHART_ARTIFACT_PAIRS)
        self.assertEqual(factory.SINGLE_CHART_ARTIFACT_PAIRS, factory.GEOMETRIC_OPPOSITE_PAIRS | factory.MEAN_TRUE_NODE_ARTIFACT_PAIRS)


if __name__ == "__main__": unittest.main()
