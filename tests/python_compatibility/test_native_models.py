"""Installed public Pydantic models, chart data, and SVG rendering."""

from copy import deepcopy
import importlib.abc
import math
import sys
import unittest
from xml.etree import ElementTree
from compatibility_paths import select_real_backend
from native_cases import birth_input


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, ChartDataFactory, ChartDrawer  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas.models import (  # noqa: E402
    AstrologicalSubjectModel, KerykeionPointModel, LunarPhaseModel, SingleChartDataModel,
)
from kerykeion.utilities.core import coincident_cusp_groups  # noqa: E402
from pydantic import ValidationError  # noqa: E402


class NativeModelTests(unittest.TestCase):
    """Pydantic behavior stays Python; calculations and drawing stay native."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)
        self.addCleanup(backend.ephe.reopen)

    def subject(self):
        return AstrologicalSubjectFactory.from_birth_data(**birth_input())

    def test_public_subject_pydantic_chart_and_svg(self):
        subject = self.subject()
        self.assertIsInstance(subject.sun, KerykeionPointModel)
        self.assertEqual(subject.__class__.__module__, "kerykeion.schemas.models")
        self.assertIs(subject["sun"], subject.sun)
        chart = ChartDataFactory.create_natal_chart_data(subject)
        self.assertIs(type(chart), SingleChartDataModel)
        self.assertIsInstance(chart.subject, AstrologicalSubjectModel)
        self.assertEqual(chart.chart_type, "Natal")
        svg = ChartDrawer(chart).generate_svg_string()
        document = ElementTree.fromstring(svg)
        self.assertEqual(document.tag, "{http://www.w3.org/2000/svg}svg")
        self.assertTrue(any(node.tag.endswith("path") for node in document.iter()))
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_public_results_keep_independent_mutable_projections(self):
        subject = self.subject()
        original = subject.model_dump()
        subject["name"] = "Changed by caller"
        self.assertEqual(subject.name, "Changed by caller")
        subject.sun["speed"] = "assignment stays unvalidated"
        self.assertEqual(subject.sun.speed, "assignment stays unvalidated")
        self.assertEqual(self.subject().model_dump(), original)
        self.assertIn("name", subject.model_fields_set)
        self.assertIn("sun", subject.model_fields_set)

    def test_old_lunar_payload_derivation_uses_native_pure_helpers(self):
        payload = dict(degrees_between_s_m=45, moon_phase=4,
                       moon_emoji="🌒", moon_phase_name="Waxing Crescent")
        phase = LunarPhaseModel(**payload)
        self.assertEqual(phase.major_phase, "New Moon")
        self.assertEqual(phase.stage, "waxing")
        self.assertIn("major_phase", phase.model_fields_set)
        self.assertNotIn("major_phase", payload)
        payload.update(major_phase="Full Moon", stage="waning")
        explicit = LunarPhaseModel(**payload)
        self.assertEqual(explicit.major_phase, "Full Moon")
        self.assertEqual(explicit.stage, "waning")

    def test_subject_pre_field_derivation_preserves_original_pydantic_rules(self):
        source = self.subject().model_dump(exclude_none=True)
        source.pop("coincident_house_cusps")
        source["second_house"]["abs_pos"] = " 264.04 "
        source["third_house"]["abs_pos"] = "264.04"
        derived = AstrologicalSubjectModel(**source)
        self.assertIn([2, 3], derived.coincident_house_cusps)
        self.assertIn("coincident_house_cusps", derived.model_fields_set)
        explicit = deepcopy(source)
        explicit["coincident_house_cusps"] = []
        self.assertEqual(AstrologicalSubjectModel(**explicit).coincident_house_cusps, [])

    def test_pydantic_validation_error_not_a_replacement_native_exception(self):
        source = self.subject().model_dump(exclude_none=True)
        source["coincident_house_cusps"] = [[2, 2]]
        with self.assertRaises(ValidationError) as caught:
            AstrologicalSubjectModel(**source)
        self.assertEqual(caught.exception.errors()[0]["loc"], ("coincident_house_cusps",))
        self.assertIs(type(caught.exception), ValidationError)

    def test_coincident_groups_allow_empty_and_large_sequences(self):
        self.assertEqual(coincident_cusp_groups([]), [])
        self.assertEqual(coincident_cusp_groups([0.0, 360.0, 90.0]), [[1, 2]])
        longitudes = list(range(259)) + [258.0]
        self.assertEqual(coincident_cusp_groups(longitudes), [[259, 260]])
        self.assertEqual(coincident_cusp_groups([math.nan, 0.0]), [])


if __name__ == "__main__":
    unittest.main()
