"""Public house-overlay entrypoints use typed native kernels."""
import json
from pathlib import Path
import unittest
from unittest.mock import patch
from kerykeion import _native
from kerykeion.house_comparison import HouseComparisonFactory
from kerykeion.house_comparison.utils import calculate_points_in_reciprocal_houses, calculate_cusps_in_reciprocal_houses
from kerykeion.schemas.models import AstrologicalSubjectModel

class NativeSignal(Exception): pass

class NativeHouseComparisonTests(unittest.TestCase):
    def subjects(self):
        data = json.loads((Path(__file__).resolve().parents[2] / "validation/references/reference-chartdata/first_subject.json").read_text())
        return AstrologicalSubjectModel.model_validate(data), AstrologicalSubjectModel.model_validate(data)
    def test_four_explicit_native_routes(self):
        first, second = self.subjects()
        with patch.object(_native, "house_comparison_initialize", side_effect=NativeSignal):
            with self.assertRaises(NativeSignal): HouseComparisonFactory(first, second, ["Sun"])
        factory = HouseComparisonFactory(first, second, ["Sun"])
        with patch.object(_native, "house_comparison_compute", side_effect=NativeSignal):
            with self.assertRaises(NativeSignal): factory.get_house_comparison()
        for name, call in (
            ("house_comparison_points", lambda: calculate_points_in_reciprocal_houses(first, second, ["Sun"])),
            ("house_comparison_cusps", lambda: calculate_cusps_in_reciprocal_houses(first, second)),
        ):
            with patch.object(_native, name, side_effect=NativeSignal):
                with self.assertRaises(NativeSignal): call()
    def test_factory_does_not_reenter_python_utility_computation(self):
        first, second = self.subjects()
        with patch("kerykeion.house_comparison.factory.calculate_points_in_reciprocal_houses", side_effect=AssertionError("Python computation")), patch("kerykeion.house_comparison.factory.calculate_cusps_in_reciprocal_houses", side_effect=AssertionError("Python computation")):
            result = HouseComparisonFactory(first, second, ["Sun"]).get_house_comparison()
        self.assertEqual([row.point_name for row in result.first_points_in_second_houses], ["Sun"])
        self.assertEqual(len(result.first_cusps_in_second_houses), 12)
    def test_constructor_copies_selection_and_retains_subject_models(self):
        first, second = self.subjects()
        active = ["Sun"]
        factory = HouseComparisonFactory(first, second, active)
        active.append("Moon")
        self.assertEqual(factory.active_points, ["Sun"])
        self.assertIs(factory.first_subject, first)
        self.assertIs(factory.second_subject, second)

if __name__ == "__main__": unittest.main()
