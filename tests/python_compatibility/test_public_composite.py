"""Installed public composite-subject and composite chart-data checks.

Exercises the public ``CompositeSubjectFactory`` ingress (constructor
validation and the midpoint model) and the
``ChartDataFactory.create_composite_chart_data`` convenience through the
installed wheel: the midpoint model is a canonical mutable
``CompositeSubjectModel`` whose Sun is the circular mean of its parents,
and the composite chart is a single-wheel document with aspects and
distributions that renders to SVG. No Python astronomy engine is
imported; astronomy executes in the explicitly selected native
analytical session, which is not default LibEphemeris parity.
"""

import copy
import importlib.abc
import inspect
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import expect_public_failure


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import (  # noqa: E402
    AstrologicalSubjectFactory,
    ChartDataFactory,
    CompositeSubjectFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import (  # noqa: E402
    CompositeSubjectModel,
    SingleChartDataModel,
)
from kerykeion.utilities.core import circular_mean  # noqa: E402


def first_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 2023, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


def second_subject():
    """Second finite ordinary offline subject for the pair."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Paris", 1990, 1, 1, 12, 0, lng=2.35, lat=48.85,
        tz_str="Europe/Paris", online=False,
    )


def composite_model():
    """Midpoint composite of the two finite subjects."""
    return CompositeSubjectFactory(first_subject(), second_subject()).get_midpoint_composite_subject_model()


class PublicCompositeTests(unittest.TestCase):
    """Public composite ingress preserves the pinned factory contract."""

    def test_constructor_signature_defaults(self):
        parameters = inspect.signature(CompositeSubjectFactory.__init__).parameters
        self.assertIsNone(parameters["chart_name"].default)
        self.assertEqual(parameters["house_anchor"].default, "auto")

    def test_midpoint_model_shape_and_name(self):
        model = composite_model()
        self.assertIsInstance(model, CompositeSubjectModel)
        self.assertEqual(model.composite_chart_type, "Midpoint")
        self.assertEqual(model.name, "Rome and Paris Composite Chart")
        self.assertEqual(model.first_subject.name, "Rome")
        self.assertEqual(model.second_subject.name, "Paris")
        named = CompositeSubjectFactory(
            first_subject(), second_subject(), "Ours").get_midpoint_composite_subject_model()
        self.assertEqual(named.name, "Ours")

    def test_midpoint_sun_is_circular_mean(self):
        first, second = first_subject(), second_subject()
        model = CompositeSubjectFactory(first, second).get_midpoint_composite_subject_model()
        self.assertAlmostEqual(
            model.sun.abs_pos, circular_mean(first.sun.abs_pos, second.sun.abs_pos), places=9)

    def test_dunders_str_repr_eq_copy_item(self):
        factory = CompositeSubjectFactory(first_subject(), second_subject())
        self.assertEqual(str(factory), "Composite Chart Data for Rome and Paris Composite Chart")
        self.assertEqual(repr(factory), str(factory))
        twin = CompositeSubjectFactory(first_subject(), second_subject())
        self.assertEqual(factory, twin)
        self.assertEqual(hash(factory), hash(twin))
        clone = copy.copy(factory)
        self.assertEqual(clone, factory)
        self.assertEqual(clone.house_anchor, "auto")
        self.assertIs(factory["name"], factory.name)
        factory["name"] = "Renamed"
        self.assertEqual(factory.name, "Renamed")
        self.assertNotEqual(factory, twin)

    def test_anchor_and_shape_refusals(self):
        with expect_public_failure(self, KerykeionException):
            CompositeSubjectFactory(first_subject(), second_subject(), house_anchor="Ascendant")
        with expect_public_failure(self, KerykeionException):
            CompositeSubjectFactory(None, second_subject())
        lonely = first_subject()
        lonely.active_points = ["Sun"]
        other = second_subject()
        other.active_points = ["Moon"]
        with expect_public_failure(self, KerykeionException):
            CompositeSubjectFactory(lonely, other)

    def test_incompatible_settings_refusals(self):
        first, second = first_subject(), second_subject()
        second.zodiac_type = "Sidereal"
        with expect_public_failure(self, KerykeionException):
            CompositeSubjectFactory(first, second)
        first, second = first_subject(), second_subject()
        second.perspective_type = "Heliocentric"
        with expect_public_failure(self, KerykeionException):
            CompositeSubjectFactory(first, second)

    def test_composite_convenience_matches_generic_dispatch(self):
        model = composite_model()
        convenient = ChartDataFactory.create_composite_chart_data(model)
        generic = ChartDataFactory.create_chart_data("Composite", model)
        self.assertIsInstance(convenient, SingleChartDataModel)
        self.assertEqual(convenient.chart_type, "Composite")
        self.assertTrue(convenient.aspects)
        self.assertEqual(convenient.model_dump(), generic.model_dump())

    def test_composite_distributions_sum_to_one_hundred(self):
        chart = ChartDataFactory.create_composite_chart_data(composite_model())
        elements = chart.element_distribution
        qualities = chart.quality_distribution
        self.assertEqual(
            elements.fire_percentage + elements.earth_percentage
            + elements.air_percentage + elements.water_percentage, 100,
        )
        self.assertEqual(
            qualities.cardinal_percentage + qualities.fixed_percentage
            + qualities.mutable_percentage, 100,
        )

    def test_composite_convenience_signature(self):
        parameters = inspect.signature(ChartDataFactory.create_composite_chart_data).parameters
        self.assertIsNone(parameters["active_points"].default)
        self.assertIsNone(parameters["active_aspects"].default)
        self.assertIsNone(parameters["axis_orb_limit"].default)
        self.assertEqual(parameters["point_orb_adjustment_strategy"].default, "max_explicit")
        self.assertEqual(parameters["distribution_method"].default, "weighted")

    def test_composite_renders_to_svg_with_both_parents(self):
        import xml.etree.ElementTree as ET
        from kerykeion.charts.drawer import ChartDrawer
        chart = ChartDataFactory.create_composite_chart_data(composite_model())
        svg = ChartDrawer(chart).generate_svg_string()
        self.assertIn("<svg", svg)
        ET.fromstring(svg)
        self.assertIn("Rome", svg)
        self.assertIn("Paris", svg)
        self.assertIn("Composite", svg)

    def test_composite_wheel_only_renders_with_both_parents(self):
        from kerykeion.charts.drawer import ChartDrawer
        chart = ChartDataFactory.create_composite_chart_data(composite_model())
        wheel = ChartDrawer(chart).generate_wheel_only_svg_string()
        self.assertIn("<svg", wheel)
        self.assertIn("Rome", wheel)

    def test_davison_flat_model_renders_without_recasting(self):
        """Stored Davison points/time/sect feed all Rust outputs unchanged."""
        import xml.etree.ElementTree as ET
        from unittest.mock import patch
        from kerykeion import ChartDrawer
        model = CompositeSubjectFactory(first_subject(), second_subject()).get_davison_composite_subject_model()
        before = model.model_dump(mode="python")
        self.assertNotIn("year", before)
        with patch.object(AstrologicalSubjectFactory, "from_birth_data", side_effect=AssertionError("unexpected recast")):
            chart = ChartDataFactory.create_composite_chart_data(model)
            natal = ChartDataFactory.create_natal_chart_data(model)
            self.assertIs(chart.subject, model)
            self.assertIs(natal.subject, model)
            for result in (chart, natal):
                self.assertEqual(result.subject.model_dump(mode="python"), before)
            for drawer in (ChartDrawer(chart), ChartDrawer(natal)):
                for method in ("generate_svg_string", "generate_wheel_only_svg_string", "generate_aspect_grid_only_svg_string"):
                    ET.fromstring(getattr(drawer, method)())
        self.assertEqual(model.model_dump(mode="python"), before)

    def test_davison_projection_preserves_optional_base_metadata_and_ignores_civil_extras(self):
        """Canonical Composite inherits optional base metadata, without civil fields."""
        model = CompositeSubjectFactory(first_subject(), second_subject()).get_davison_composite_subject_model()
        fields = model.model_dump(mode="python")
        civil = ("year", "month", "day", "hour", "minute")

        def project():
            supplied = copy.deepcopy(fields)
            stored = CompositeSubjectModel.model_validate(fields)
            result = ChartDataFactory.create_composite_chart_data(stored)
            self.assertEqual(fields, supplied)
            actual = result.subject.model_dump(mode="python")
            for name in civil:
                self.assertNotIn(name, actual)
            expected = {key: value for key, value in supplied.items() if key not in civil}
            self.assertEqual(actual, expected)
            return actual

        # Keep the original three raw input variants. Civil extras are ignored,
        # while a null optional ISO instant remains null without date derivation.
        fields["year"] = None
        project()
        fields["year"] = 1777
        project()
        fields.pop("year")
        fields["iso_formatted_local_datetime"] = None
        self.assertIsNone(project()["iso_formatted_local_datetime"])

    def test_davison_projection_preserves_live_point_edits(self):
        """Chart analysis reads the canonical stored body, not parent averages."""
        model = CompositeSubjectFactory(first_subject(), second_subject()).get_davison_composite_subject_model()
        model.sun.speed = 0.125
        chart = ChartDataFactory.create_composite_chart_data(model)
        self.assertIs(chart.subject, model)
        fields = chart.subject.model_dump(mode="python")
        self.assertEqual(fields["sun"]["speed"], 0.125)
        self.assertEqual(fields["julian_day"], model.julian_day)

    def test_composite_without_parents_is_refused(self):
        """An inconsistent chart role bypassing validation still fails clearly."""
        from kerykeion import _native
        from kerykeion.charts.drawer import ChartDrawer
        natal = ChartDataFactory.create_natal_chart_data(first_subject())
        parentless = natal.model_copy(update={"chart_type": "Composite"})
        with expect_public_failure(self, _native.NativeCalculationError):
            ChartDrawer(parentless).generate_svg_string()


if __name__ == "__main__":
    unittest.main()
