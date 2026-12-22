"""Installed public chart-data checks, not full Python 1:1 acceptance.

Exercises the public ``ChartDataFactory`` ingress through the installed
wheel: generic dispatch plus the ordinary-subject conveniences, option
semantics (point/aspect filters, axis limit, orb adjustments, distribution
method), dual-chart house comparison and relationship scoring, and
source-exact validation errors. No Python astronomy engine is imported;
astronomy executes in the explicitly selected native analytical session,
which is not default LibEphemeris parity.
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
from kerykeion import AstrologicalSubjectFactory, ChartDataFactory  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import DualChartDataModel, SingleChartDataModel  # noqa: E402


def first_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 2023, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


def second_subject():
    """Second finite ordinary offline subject for dual charts."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Paris", 1990, 1, 1, 12, 0, lng=2.35, lat=48.85,
        tz_str="Europe/Paris", online=False,
    )


class PublicChartDataTests(unittest.TestCase):
    """Public chart-data ingress preserves the pinned factory contract."""

    def test_generic_signature_defaults_and_keyword_only_options(self):
        parameters = inspect.signature(ChartDataFactory.create_chart_data).parameters
        self.assertIs(parameters["second_subject"].default, None)
        self.assertIs(parameters["active_points"].default, None)
        self.assertIs(parameters["active_aspects"].default, None)
        self.assertIs(parameters["include_house_comparison"].default, True)
        self.assertIs(parameters["include_relationship_score"].default, False)
        self.assertIs(parameters["axis_orb_limit"].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertIsNone(parameters["axis_orb_limit"].default)
        self.assertIsNone(parameters["point_orb_adjustments"].default)
        self.assertEqual(parameters["point_orb_adjustment_strategy"].default, "max_explicit")
        self.assertEqual(parameters["distribution_method"].default, "weighted")
        self.assertIsNone(parameters["custom_distribution_weights"].default)

    def test_natal_convenience_matches_generic_dispatch(self):
        subject = first_subject()
        convenient = ChartDataFactory.create_natal_chart_data(subject)
        generic = ChartDataFactory.create_chart_data("Natal", subject)
        self.assertIsInstance(convenient, SingleChartDataModel)
        self.assertEqual(convenient.chart_type, "Natal")
        self.assertEqual(convenient.subject.name, "Rome")
        self.assertTrue(convenient.aspects)
        self.assertEqual(convenient.model_dump(), generic.model_dump())

    def test_natal_distributions_sum_to_one_hundred(self):
        chart = ChartDataFactory.create_natal_chart_data(first_subject())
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

    def test_active_points_filter_restricts_aspects(self):
        subject = first_subject()
        chart = ChartDataFactory.create_natal_chart_data(subject, active_points=["Sun", "Moon"])
        self.assertEqual(set(chart.active_points), {"Sun", "Moon"})
        for aspect in chart.aspects:
            self.assertIn(aspect.p1_name, ("Sun", "Moon"))
            self.assertIn(aspect.p2_name, ("Sun", "Moon"))

    def test_axis_orb_limit_only_tightens(self):
        subject = first_subject()
        full = ChartDataFactory.create_natal_chart_data(subject)
        limited = ChartDataFactory.create_natal_chart_data(subject, axis_orb_limit=0.5)
        self.assertLessEqual(len(limited.aspects), len(full.aspects))
        self.assertIsInstance(limited, SingleChartDataModel)

    def test_point_orb_adjustment_shapes_and_rejections(self):
        subject = first_subject()
        scalar = ChartDataFactory.create_natal_chart_data(
            subject, point_orb_adjustments={"Sun": 1.5, "Moon": 1.5})
        per_aspect = ChartDataFactory.create_natal_chart_data(
            subject, point_orb_adjustments={"Sun": {"*": 1.5, "conjunction": 3.0}})
        disabled = ChartDataFactory.create_natal_chart_data(subject, point_orb_adjustments={})
        self.assertIsInstance(scalar, SingleChartDataModel)
        self.assertIsInstance(per_aspect, SingleChartDataModel)
        self.assertIsInstance(disabled, SingleChartDataModel)
        # The Source factory exposes the child validator's original ValueError.
        with self.assertRaisesRegex(ValueError, "must be a finite number"):
            ChartDataFactory.create_natal_chart_data(
                subject, point_orb_adjustments={"Sun": "wide"})
        with self.assertRaises(ValueError):
            ChartDataFactory.create_natal_chart_data(
                subject, point_orb_adjustment_strategy="widest")
        # The source's runtime treats every non-'weighted' spelling as
        # pure count, despite the narrower annotated literal vocabulary.
        counted = ChartDataFactory.create_natal_chart_data(subject, distribution_method="counts")
        pure = ChartDataFactory.create_natal_chart_data(subject, distribution_method="pure_count")
        self.assertEqual(counted.element_distribution, pure.element_distribution)
        self.assertEqual(counted.quality_distribution, pure.quality_distribution)

    def test_synastry_houses_and_opt_in_score(self):
        scored = ChartDataFactory.create_synastry_chart_data(first_subject(), second_subject())
        self.assertIsInstance(scored, DualChartDataModel)
        self.assertEqual(scored.chart_type, "Synastry")
        self.assertEqual(scored.first_subject.name, "Rome")
        self.assertEqual(scored.second_subject.name, "Paris")
        self.assertIsNotNone(scored.house_comparison)
        self.assertIsNotNone(scored.relationship_score)
        unscored = ChartDataFactory.create_chart_data(
            "Synastry", first_subject(), second_subject())
        self.assertIsNone(unscored.relationship_score)
        self.assertIsNotNone(unscored.house_comparison)

    def test_transit_and_progression_conveniences(self):
        transit = ChartDataFactory.create_transit_chart_data(first_subject(), second_subject())
        progression = ChartDataFactory.create_progression_chart_data(
            first_subject(), second_subject())
        self.assertIsInstance(transit, DualChartDataModel)
        self.assertEqual(transit.chart_type, "Transit")
        self.assertIsNotNone(transit.house_comparison)
        self.assertIsNone(transit.relationship_score)
        self.assertIsInstance(progression, DualChartDataModel)
        self.assertEqual(progression.chart_type, "Progression")

    def test_original_gallery_nonweighted_distribution_spellings(self):
        """Source classic/traditional requests count each point as one."""
        subject = first_subject()
        pure = ChartDataFactory.create_natal_chart_data(subject, distribution_method="pure_count")
        for spelling in ("classic", "traditional"):
            with self.subTest(spelling=spelling):
                chart = ChartDataFactory.create_natal_chart_data(subject, distribution_method=spelling)
                self.assertEqual(chart.element_distribution, pure.element_distribution)
                self.assertEqual(chart.quality_distribution, pure.quality_distribution)
                custom = ChartDataFactory.create_natal_chart_data(
                    subject, distribution_method=spelling, custom_distribution_weights={"Sun": 5.0})
                expected = ChartDataFactory.create_natal_chart_data(
                    subject, distribution_method="pure_count", custom_distribution_weights={"Sun": 5.0})
                self.assertEqual(custom.element_distribution, expected.element_distribution)
                self.assertEqual(custom.quality_distribution, expected.quality_distribution)

    def test_pure_count_distribution_is_valid(self):
        chart = ChartDataFactory.create_natal_chart_data(
            first_subject(), distribution_method="pure_count")
        elements = chart.element_distribution
        self.assertEqual(
            elements.fire_percentage + elements.earth_percentage
            + elements.air_percentage + elements.water_percentage, 100,
        )

    def test_chart_type_and_subject_shape_errors(self):
        subject = first_subject()
        with self.assertRaises(KerykeionException) as caught:
            ChartDataFactory.create_chart_data("NatalFoo", subject)
        self.assertEqual(
            str(caught.exception),
            "Unknown chart_type 'NatalFoo'. Valid chart types: Natal, Synastry, "
            "Transit, Composite, DualReturnChart, SingleReturnChart, Progression.",
        )
        with self.assertRaises(KerykeionException) as caught:
            ChartDataFactory.create_chart_data("Synastry", subject)
        self.assertEqual(str(caught.exception), "Second subject is required for Synastry charts.")
        with self.assertRaises(KerykeionException) as caught:
            ChartDataFactory.create_chart_data("Composite", subject)
        self.assertEqual(
            str(caught.exception),
            "First subject must be a CompositeSubjectModel for Composite charts.",
        )
        with self.assertRaises(KerykeionException) as caught:
            ChartDataFactory.create_chart_data("DualReturnChart", subject, subject)
        self.assertTrue(str(caught.exception).startswith(
            "Second subject must be a PlanetReturnModel for DualReturnChart charts."))
        with self.assertRaises(KerykeionException) as caught:
            ChartDataFactory.create_chart_data("SingleReturnChart", subject)
        self.assertEqual(
            str(caught.exception),
            "First subject must be a PlanetReturnModel for SingleReturnChart charts.",
        )


if __name__ == "__main__":
    unittest.main()
