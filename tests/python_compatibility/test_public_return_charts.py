"""Installed public return chart-data checks, not full Python 1:1 acceptance.

Exercises the public ``ChartDataFactory`` return conveniences through the
installed wheel: ``create_return_chart_data`` (DualReturnChart) and
``create_single_wheel_return_chart_data`` (SingleReturnChart) over a real
offline solar return, executed by the native return-chart arms with no
Python astronomy engine. The analytical selection never reads data files,
so this is not default LibEphemeris parity.
"""

import importlib.abc
import inspect
import sys
import unittest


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
    PlanetaryReturnFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import (  # noqa: E402
    DualChartDataModel,
    SingleChartDataModel,
)


def natal_subject():
    """Finite ordinary offline natal subject."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


def solar_return():
    """Finite offline solar return for the natal subject."""
    natal = natal_subject()
    factory = PlanetaryReturnFactory(
        natal, lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
    )
    return natal, factory.next_return_from_date(2024, 1, 1, return_type="Solar")


def lon_delta(a, b):
    """Smallest absolute arc between two longitudes, in degrees."""
    return abs(((a - b + 180.0) % 360.0) - 180.0)


class PublicReturnChartTests(unittest.TestCase):
    """Public return chart conveniences preserve the pinned factory contract."""

    def test_convenience_signatures_defaults_and_keyword_only_options(self):
        dual = inspect.signature(ChartDataFactory.create_return_chart_data).parameters
        self.assertEqual(list(dual)[:2], ["natal_subject", "return_subject"])
        self.assertIsNone(dual["active_points"].default)
        self.assertIsNone(dual["active_aspects"].default)
        self.assertIs(dual["include_house_comparison"].default, True)
        self.assertIs(dual["axis_orb_limit"].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertIsNone(dual["axis_orb_limit"].default)
        self.assertIsNone(dual["point_orb_adjustments"].default)
        self.assertEqual(dual["point_orb_adjustment_strategy"].default, "max_explicit")
        self.assertEqual(dual["distribution_method"].default, "weighted")
        self.assertIsNone(dual["custom_distribution_weights"].default)
        single = inspect.signature(
            ChartDataFactory.create_single_wheel_return_chart_data).parameters
        self.assertEqual(list(single)[:1], ["return_subject"])
        self.assertIsNone(single["active_points"].default)
        self.assertIsNone(single["active_aspects"].default)
        self.assertIs(single["axis_orb_limit"].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertIsNone(single["axis_orb_limit"].default)
        self.assertEqual(single["point_orb_adjustment_strategy"].default, "max_explicit")
        self.assertEqual(single["distribution_method"].default, "weighted")

    def test_dual_convenience_matches_generic_dispatch(self):
        natal, returned = solar_return()
        convenient = ChartDataFactory.create_return_chart_data(natal, returned)
        generic = ChartDataFactory.create_chart_data("DualReturnChart", natal, returned)
        self.assertIsInstance(convenient, DualChartDataModel)
        self.assertEqual(convenient.chart_type, "DualReturnChart")
        self.assertEqual(convenient.model_dump(), generic.model_dump())

    def test_single_convenience_matches_generic_dispatch(self):
        _, returned = solar_return()
        convenient = ChartDataFactory.create_single_wheel_return_chart_data(returned)
        generic = ChartDataFactory.create_chart_data("SingleReturnChart", returned)
        self.assertIsInstance(convenient, SingleChartDataModel)
        self.assertEqual(convenient.chart_type, "SingleReturnChart")
        self.assertEqual(convenient.model_dump(), generic.model_dump())

    def test_dual_chart_shape_and_houses(self):
        natal, returned = solar_return()
        chart = ChartDataFactory.create_return_chart_data(natal, returned)
        self.assertEqual(chart.first_subject.name, "Rome")
        self.assertEqual(chart.second_subject.name, "Rome Solar Return")
        self.assertTrue(chart.aspects)
        self.assertIsNotNone(chart.house_comparison)

    def test_single_chart_shape(self):
        _, returned = solar_return()
        chart = ChartDataFactory.create_single_wheel_return_chart_data(returned)
        self.assertEqual(chart.subject.name, "Rome Solar Return")
        self.assertTrue(chart.aspects)

    def test_distributions_sum_to_one_hundred(self):
        natal, returned = solar_return()
        for chart in (
            ChartDataFactory.create_return_chart_data(natal, returned),
            ChartDataFactory.create_single_wheel_return_chart_data(returned),
        ):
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

    def test_return_target_preserved_in_charts(self):
        natal, returned = solar_return()
        dual = ChartDataFactory.create_return_chart_data(natal, returned)
        single = ChartDataFactory.create_single_wheel_return_chart_data(returned)
        self.assertLess(
            lon_delta(dual.second_subject.sun.abs_pos, natal.sun.abs_pos), 0.05)
        self.assertLess(
            lon_delta(single.subject.sun.abs_pos, natal.sun.abs_pos), 0.05)

    def test_subject_shape_refusals(self):
        natal, returned = solar_return()
        with self.assertRaises(KerykeionException) as caught:
            ChartDataFactory.create_return_chart_data(natal, natal)
        self.assertIn("PlanetReturnModel", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            ChartDataFactory.create_single_wheel_return_chart_data(natal)
        self.assertIn("PlanetReturnModel", str(caught.exception))

    def test_single_return_renders_to_svg(self):
        from kerykeion.charts.drawer import ChartDrawer
        _, returned = solar_return()
        chart = ChartDataFactory.create_single_wheel_return_chart_data(returned)
        svg = ChartDrawer(chart).generate_svg_string()
        self.assertIn("<svg", svg)

    def test_dual_return_renders_to_svg(self):
        from kerykeion.charts.drawer import ChartDrawer
        natal, returned = solar_return()
        chart = ChartDataFactory.create_return_chart_data(natal, returned)
        svg = ChartDrawer(chart).generate_svg_string()
        self.assertIn("<svg", svg)


if __name__ == "__main__":
    unittest.main()
