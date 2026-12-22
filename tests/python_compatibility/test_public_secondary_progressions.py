# isort: skip_file
"""Public secondary-progressions and solar-arc checks through native Core.

Exercises the public ``SecondaryProgressionFactory.compute`` /
``compute_full`` and ``SolarArcFactory.compute`` /
``compute_directed_subject`` ingress through the installed wheel: export
surface, day-for-a-year math over the landed public subject ingress,
target-year/ISO entry agreement, refusal contracts and directed-subject
shapes. No Python astronomy engine is imported; progression math is pure
civil/JD arithmetic plus recasts through the existing birth-data path,
with the native Swiss backend.
"""

import hashlib
import importlib.abc
import inspect
import sys
import unittest
from datetime import datetime, timezone
from pathlib import Path
from typing import get_args
from unittest.mock import call, patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402, F401
from kerykeion import (  # noqa: E402
    AstrologicalSubjectFactory,
    SecondaryProgressionFactory,
    SolarArcFactory,
)
from kerykeion.secondary_progressions.factory import (  # noqa: E402
    DAYS_PER_TROPICAL_YEAR,
    ProgressedPointModel,
    ProgressedToNatalAspectModel,
    SecondaryProgressionFactory as DirectFactory,
    SecondaryProgressionsResultModel,
)
from kerykeion.secondary_progressions.solar_arc import (  # noqa: E402
    SolarArcDirectedAspectModel,
    SolarArcDirectedPointModel,
    SolarArcFactory as DirectSolarArc,
    SolarArcSubjectModel,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import AstrologicalSubjectModel  # noqa: E402
from kerykeion.schemas.literals import Houses  # noqa: E402
from kerykeion.ephemeris_backend.backend import ephe  # noqa: E402
from kerykeion.midpoints import MidpointFactory  # noqa: E402
from kerykeion.utilities.core import (  # noqa: E402
    HOUSE_FIELD_NAMES,
    datetime_to_julian,
    get_kerykeion_point_from_degree,
    normalize_degree,
)

TARGET_ISO = "2026-04-25T00:00:00Z"
HOUSE_NAMES = get_args(Houses)


def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


def synthetic_subject(*, sun=10.0, moon=70.0):
    """Validated public model with invented longitudes, not ephemeris evidence.

    Equal 30-degree cusps and four points isolate ordering, mutation and
    aspect rules. Calendar labels describe 2000-01-01 UTC; no astronomy runs.
    """
    points = {
        name.lower(): get_kerykeion_point_from_degree(degree, name, "AstrologicalPoint")
        for name, degree in (
            ("Sun", sun), ("Moon", moon), ("Ascendant", 0.0), ("Medium_Coeli", 270.0)
        )
    }
    houses = {
        field: get_kerykeion_point_from_degree(index * 30.0, name, "House")
        for index, (field, name) in enumerate(zip(HOUSE_FIELD_NAMES, HOUSE_NAMES))
    }
    return AstrologicalSubjectModel(
        name="Synthetic", city="Fixture", nation="ZZ", lng=0.0, lat=0.0,
        tz_str="UTC", iso_formatted_local_datetime="2000-01-01T00:00:00+00:00",
        iso_formatted_utc_datetime="2000-01-01T00:00:00+00:00",
        julian_day=2451544.5, day_of_week="Saturday", year=2000, month=1,
        day=1, hour=0, minute=0, is_diurnal=True, zodiac_type="Tropical",
        houses_system_identifier="A", houses_system_name="Equal",
        perspective_type="Apparent Geocentric", houses_names_list=list(HOUSE_NAMES),
        active_points=["Sun", "Moon", "Ascendant", "Medium_Coeli"],
        **points, **houses,
    )


class PublicSecondaryProgressionTests(unittest.TestCase):
    """Public secondary-progressions/solar-arc ingress preserves the pinned contract."""

    def test_export_surface_and_signatures(self):
        import kerykeion.secondary_progressions
        self.assertIs(kerykeion.SecondaryProgressionFactory, SecondaryProgressionFactory)
        self.assertIs(kerykeion.SecondaryProgressionFactory, DirectFactory)
        self.assertIs(
            kerykeion.SecondaryProgressionFactory,
            kerykeion.secondary_progressions.SecondaryProgressionFactory,
        )
        self.assertIs(kerykeion.SolarArcFactory, SolarArcFactory)
        self.assertIs(kerykeion.SolarArcFactory, DirectSolarArc)
        self.assertEqual(
            list(kerykeion.secondary_progressions.__all__),
            [
                "ProgressedPointModel",
                "ProgressedToNatalAspectModel",
                "SecondaryProgressionFactory",
                "SecondaryProgressionsResultModel",
                "SolarArcDirectedAspectModel",
                "SolarArcDirectedPointModel",
                "SolarArcFactory",
                "SolarArcSubjectModel",
            ],
        )
        self.assertIn("SecondaryProgressionFactory", kerykeion.__all__)
        self.assertIn("SolarArcFactory", kerykeion.__all__)
        self.assertEqual(DAYS_PER_TROPICAL_YEAR, 365.24219)
        params = inspect.signature(SecondaryProgressionFactory.compute).parameters
        self.assertIsNone(params["target_iso_utc_datetime"].default)
        self.assertIsNone(params["target_year"].default)
        self.assertIsNone(params["progressed_subject_name"].default)
        full_params = inspect.signature(SecondaryProgressionFactory.compute_full).parameters
        self.assertEqual(full_params["aspect_orb"].default, 3.0)
        self.assertTrue(full_params["compute_aspects"].default)
        arc_params = inspect.signature(SolarArcFactory.compute).parameters
        self.assertIsNone(arc_params["target_iso_utc_datetime"].default)
        self.assertIsNone(arc_params["target_year"].default)
        # Lazy schema homes resolve to the landed models.
        from kerykeion.schemas import ProgressedPointModel as LazyPoint
        from kerykeion.schemas import ProgressedToNatalAspectModel as LazyAspect
        from kerykeion.schemas import SecondaryProgressionsResultModel as LazyResult
        from kerykeion.schemas import SolarArcDirectedAspectModel as LazyDirectedAspect
        from kerykeion.schemas import SolarArcDirectedPointModel as LazyDirectedPoint
        from kerykeion.schemas import SolarArcSubjectModel as LazyDirected
        self.assertIs(LazyPoint, ProgressedPointModel)
        self.assertIs(LazyAspect, ProgressedToNatalAspectModel)
        self.assertIs(LazyResult, SecondaryProgressionsResultModel)
        self.assertIs(LazyDirectedAspect, SolarArcDirectedAspectModel)
        self.assertIs(LazyDirectedPoint, SolarArcDirectedPointModel)
        self.assertIs(LazyDirected, SolarArcSubjectModel)

    def test_day_for_a_year_math(self):
        natal = rome_subject()
        progressed = SecondaryProgressionFactory.compute(
            natal, target_iso_utc_datetime=TARGET_ISO,
        )
        self.assertIsInstance(progressed, AstrologicalSubjectModel)
        target_jd = datetime_to_julian(datetime(2026, 4, 25, tzinfo=timezone.utc))
        expected = natal.julian_day + (target_jd - natal.julian_day) / DAYS_PER_TROPICAL_YEAR
        self.assertAlmostEqual(progressed.julian_day, expected, places=6)
        # About 36 days after birth: the progressed Sun moved ~36 degrees.
        self.assertAlmostEqual(progressed.julian_day - natal.julian_day, 35.86, delta=0.5)
        self.assertIn("Progressed 2026-04-25", progressed.name)
        self.assertEqual(progressed.city, natal.city)
        self.assertEqual(progressed.zodiac_type, natal.zodiac_type)

    def test_target_year_agrees_with_iso_january(self):
        natal = rome_subject()
        by_year = SecondaryProgressionFactory.compute(natal, target_year=2026)
        by_iso = SecondaryProgressionFactory.compute(
            natal, target_iso_utc_datetime="2026-01-01T00:00:00Z",
        )
        self.assertEqual(by_year.model_dump(), by_iso.model_dump())
        named = SecondaryProgressionFactory.compute(
            natal, target_year=2026, progressed_subject_name="Custom",
        )
        self.assertEqual(named.name, "Custom")

    def test_refusal_contracts(self):
        natal = rome_subject()
        with self.assertRaises(KerykeionException) as caught:
            SecondaryProgressionFactory.compute(natal)
        self.assertIn("Pass one of", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            SecondaryProgressionFactory.compute(
                natal, target_iso_utc_datetime=TARGET_ISO, target_year=2026,
            )
        self.assertIn("Pass exactly one of", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            SecondaryProgressionFactory.compute(natal, target_iso_utc_datetime="not-a-date")
        self.assertIn("Invalid `target_iso_utc_datetime`: 'not-a-date'", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            SecondaryProgressionFactory.compute(
                natal, target_iso_utc_datetime="2026-04-25T00:00:00",
            )
        self.assertIn("must include `Z`", str(caught.exception))
        broken = natal.model_copy(deep=True)
        broken.julian_day = None
        with self.assertRaises(KerykeionException) as caught:
            SecondaryProgressionFactory.compute(broken, target_iso_utc_datetime=TARGET_ISO)
        self.assertIn("missing Julian Day", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            SolarArcFactory.compute(broken, target_iso_utc_datetime=TARGET_ISO)
        self.assertIn("missing Julian Day", str(caught.exception))

    def test_compute_full_shape_and_orbs(self):
        natal = rome_subject()
        result = SecondaryProgressionFactory.compute_full(
            natal, target_iso_utc_datetime=TARGET_ISO,
        )
        self.assertIsInstance(result, SecondaryProgressionsResultModel)
        self.assertEqual(result.natal_name, natal.name)
        self.assertEqual(result.target_iso_utc_datetime, "2026-04-25T00:00:00.000000Z")
        self.assertIsInstance(result.progressed_subject, AstrologicalSubjectModel)
        self.assertGreater(len(result.progressed_points), 0)
        for point in result.progressed_points:
            self.assertIsInstance(point, ProgressedPointModel)
            self.assertEqual(
                point.sign_changed, point.natal_sign != point.progressed_sign,
            )
        for contact in result.progressed_to_natal_aspects:
            self.assertIsInstance(contact, ProgressedToNatalAspectModel)
            self.assertLessEqual(contact.orb, 3.0 + 1e-9)
        silenced = SecondaryProgressionFactory.compute_full(
            natal, target_iso_utc_datetime=TARGET_ISO, compute_aspects=False,
        )
        self.assertEqual(silenced.progressed_to_natal_aspects, [])
        self.assertEqual(
            silenced.progressed_subject.model_dump(),
            result.progressed_subject.model_dump(),
        )

    def test_solar_arc_advances_natal_frame(self):
        natal = rome_subject()
        result = SolarArcFactory.compute(natal, target_iso_utc_datetime=TARGET_ISO)
        self.assertIsInstance(result, SolarArcSubjectModel)
        self.assertEqual(result.natal_name, natal.name)
        expected_arc = normalize_degree(
            result.directed_points[0].directed_abs_pos
            - result.directed_points[0].natal_abs_pos
        )
        self.assertAlmostEqual(result.solar_arc, expected_arc, places=9)
        progressed = SecondaryProgressionFactory.compute(
            natal, target_iso_utc_datetime=TARGET_ISO,
        )
        sun_arc = normalize_degree(progressed.sun.abs_pos - natal.sun.abs_pos)
        self.assertAlmostEqual(result.solar_arc, sun_arc, places=6)
        for directed in result.directed_points:
            self.assertIsInstance(directed, SolarArcDirectedPointModel)
            self.assertAlmostEqual(
                directed.directed_abs_pos,
                normalize_degree(directed.natal_abs_pos + result.solar_arc),
                places=9,
            )
            self.assertEqual(
                directed.sign_changed, directed.natal_sign != directed.directed_sign,
            )

    def test_compute_directed_subject_shape(self):
        natal = rome_subject()
        result = SolarArcFactory.compute(natal, target_iso_utc_datetime=TARGET_ISO)
        directed = SolarArcFactory.compute_directed_subject(
            natal, target_iso_utc_datetime=TARGET_ISO,
        )
        self.assertIsInstance(directed, AstrologicalSubjectModel)
        self.assertEqual(directed.name, "Rome (directed)")
        self.assertAlmostEqual(
            directed.sun.abs_pos,
            normalize_degree(natal.sun.abs_pos + result.solar_arc),
            places=9,
        )
        # House cusps stay on the natal frame; speeds are uniform arc rates.
        self.assertEqual(directed.first_house.abs_pos, natal.first_house.abs_pos)
        self.assertAlmostEqual(directed.sun.speed, directed.moon.speed, places=12)
        self.assertFalse(directed.sun.retrograde)
        self.assertIsNone(directed.sun.motion_state)

    def test_directed_subject_has_independent_nested_public_data(self):
        natal = rome_subject()
        before = natal.model_dump()
        directed = SolarArcFactory.compute_directed_subject(natal, target_year=2026)
        self.assertIs(type(directed), type(natal))
        self.assertIsNot(directed.first_house, natal.first_house)
        self.assertEqual(directed.first_house.model_fields_set,
                         natal.first_house.model_fields_set)
        self.assertIsNot(directed.active_points, natal.active_points)
        self.assertIsNot(directed.fixed_stars, natal.fixed_stars)
        self.assertIsNot(directed.ephemeris_warnings, natal.ephemeris_warnings)
        if natal.lunar_phase is not None:
            self.assertIsNot(directed.lunar_phase, natal.lunar_phase)
            self.assertEqual(directed.lunar_phase.model_fields_set,
                             natal.lunar_phase.model_fields_set)
        directed.first_house.abs_pos += 1.0
        directed.active_points.clear()
        self.assertEqual(natal.model_dump(), before)

    def test_solar_arc_refusals(self):
        natal = rome_subject()
        with self.assertRaises(KerykeionException) as caught:
            SolarArcFactory.compute(natal)
        self.assertIn("Pass exactly one of", str(caught.exception))
        sunless = natal.model_copy(deep=True)
        sunless.sun = None
        with self.assertRaises(KerykeionException) as caught:
            SolarArcFactory.compute(sunless, target_iso_utc_datetime=TARGET_ISO)
        self.assertIn("missing the Sun", str(caught.exception))

    def test_models_are_mutable(self):
        natal = rome_subject()
        result = SolarArcFactory.compute(natal, target_iso_utc_datetime=TARGET_ISO)
        result.solar_arc = 0.0
        self.assertEqual(result.solar_arc, 0.0)
        full = SecondaryProgressionFactory.compute_full(
            natal, target_iso_utc_datetime=TARGET_ISO,
        )
        full.natal_name = "Renamed"
        self.assertEqual(full.natal_name, "Renamed")

    def test_ancient_iso_target(self):
        natal = rome_subject()
        progressed = SecondaryProgressionFactory.compute(
            natal, target_iso_utc_datetime="+010000-01-01T00:00:00Z",
        )
        self.assertIn("Progressed 10000-01-01", progressed.name)
        self.assertGreater(progressed.julian_day, natal.julian_day)




    def test_complete_parameter_order_kinds_and_defaults(self):
        targets = [("target_iso_utc_datetime", None), ("target_year", None)]
        aspect_options = [
            ("active_points", None), ("compute_aspects", True), ("aspect_orb", 3.0),
            ("aspects", None), ("point_orb_adjustments", None),
            ("point_orb_adjustment_strategy", "max_explicit"),
        ]
        cases = (
            (SecondaryProgressionFactory.compute,
             targets + [("progressed_subject_name", None)], "AstrologicalSubjectModel"),
            (SecondaryProgressionFactory.compute_full,
             targets + [("progressed_subject_name", None)] + aspect_options,
             "SecondaryProgressionsResultModel"),
            (SolarArcFactory.compute, targets + aspect_options, "SolarArcSubjectModel"),
            (SolarArcFactory.compute_directed_subject, targets, "AstrologicalSubjectModel"),
        )
        for factory, options, result_type in cases:
            with self.subTest(factory=factory.__qualname__):
                signature = inspect.signature(factory)
                self.assertEqual(
                    [(p.name, p.kind, p.default) for p in signature.parameters.values()],
                    [("natal_subject", inspect.Parameter.POSITIONAL_OR_KEYWORD,
                      inspect.Parameter.empty)] +
                    [(name, inspect.Parameter.KEYWORD_ONLY, default) for name, default in options],
                )
                self.assertEqual(signature.parameters["natal_subject"].annotation,
                                 "AstrologicalSubjectModel")
                self.assertEqual(signature.return_annotation, result_type)
                with self.assertRaises(TypeError):
                    factory(synthetic_subject(), TARGET_ISO)

    def test_source_validation_precedence_and_disabled_aspects(self):
        natal = synthetic_subject()
        natal.julian_day = None
        with self.assertRaises(KerykeionException) as caught:
            SecondaryProgressionFactory.compute(natal, target_year=2000,
                                                target_iso_utc_datetime=TARGET_ISO)
        self.assertEqual(str(caught.exception),
                         "Natal subject is missing Julian Day - cannot progress.")
        natal.sun = None
        with self.assertRaises(KerykeionException) as caught:
            SolarArcFactory.compute(natal)
        self.assertEqual(str(caught.exception),
                         "Natal subject is missing the Sun — cannot compute solar arc.")
        for factory in (SecondaryProgressionFactory.compute_full, SolarArcFactory.compute):
            with self.subTest(factory=factory.__qualname__):
                # The WHOLE adjustment table is checked even with no aspects,
                # before missing natal data or missing target errors.
                with self.assertRaises(ValueError) as caught:
                    factory(natal, compute_aspects=False,
                            point_orb_adjustments={"Unused": {"conjunction": float("nan")}})
                self.assertIn("point_orb_adjustments['Unused']['conjunction']", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
