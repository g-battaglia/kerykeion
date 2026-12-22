"""Installed public Davison-composite recast checks.

Exercises ``CompositeSubjectFactory.get_davison_composite_subject_model``
through the installed wheel: the Davison chart is a real natal chart cast
at the parents' midpoint in time (Julian Day) and space, with source-exact
signature, USER-mode refusal, enrichment inheritance and calendar
decomposition over the native ``revjul`` inverse. No Python astronomy
engine is imported; astronomy executes in the explicitly selected native
analytical session, which is not default LibEphemeris parity.
"""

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
    CompositeSubjectFactory,
)
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import CompositeSubjectModel  # noqa: E402
from kerykeion.utilities.core import circular_mean  # noqa: E402


def first_subject(**overrides):
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    options = dict(
        name="Rome", year=2023, month=6, day=15, hour=14, minute=30,
        lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
    )
    options.update(overrides)
    return AstrologicalSubjectFactory.from_birth_data(**options)


def second_subject(**overrides):
    """Second finite ordinary offline subject for the pair."""
    options = dict(
        name="Paris", year=1990, month=1, day=1, hour=12, minute=0,
        lng=2.35, lat=48.85, tz_str="Europe/Paris", online=False,
    )
    options.update(overrides)
    return AstrologicalSubjectFactory.from_birth_data(**options)


def davison_model(**overrides):
    """Davison recast of the two finite subjects."""
    return CompositeSubjectFactory(first_subject(), second_subject()).get_davison_composite_subject_model(
        **overrides
    )


class PublicDavisonTests(unittest.TestCase):
    """Public Davison ingress preserves the pinned factory contract."""

    def test_davison_signature_keyword_only_defaults(self):
        parameters = inspect.signature(
            CompositeSubjectFactory.get_davison_composite_subject_model
        ).parameters
        self.assertEqual(parameters["custom_ayanamsa_t0"].default, None)
        self.assertEqual(parameters["custom_ayanamsa_ayan_t0"].default, None)
        self.assertEqual(parameters["custom_ayanamsa_t0"].kind, inspect.Parameter.KEYWORD_ONLY)

    def test_davison_model_shape_and_recast_identity(self):
        first, second = first_subject(), second_subject()
        model = CompositeSubjectFactory(first, second).get_davison_composite_subject_model()
        self.assertIsInstance(model, CompositeSubjectModel)
        self.assertEqual(model.composite_chart_type, "Davison")
        self.assertEqual(model.name, "Rome and Paris Composite Chart")
        self.assertEqual(model.first_subject.name, "Rome")
        self.assertEqual(model.second_subject.name, "Paris")
        self.assertEqual(model.city, f"Davison({first.city}-{second.city})")
        self.assertEqual(model.nation, first.nation)
        self.assertEqual(model.tz_str, "Etc/GMT")
        self.assertIsNone(model.house_anchor)
        self.assertIsNone(model.house_frame)
        named = CompositeSubjectFactory(first, second, "Ours").get_davison_composite_subject_model()
        self.assertEqual(named.name, "Ours")

    def test_davison_midpoint_in_time(self):
        first, second = first_subject(), second_subject()
        model = CompositeSubjectFactory(first, second).get_davison_composite_subject_model()
        expected_jd = (first.julian_day + second.julian_day) / 2.0
        self.assertAlmostEqual(model.julian_day, expected_jd, places=4)

    def test_davison_midpoint_in_space(self):
        first, second = first_subject(), second_subject()
        model = CompositeSubjectFactory(first, second).get_davison_composite_subject_model()
        self.assertAlmostEqual(model.lat, (first.lat + second.lat) / 2.0, places=9)
        self.assertAlmostEqual(
            model.lng, circular_mean(first.lng + 180.0, second.lng + 180.0) - 180.0, places=9)

    def test_davison_is_a_real_cast_chart(self):
        model = davison_model()
        self.assertGreaterEqual(model.sun.abs_pos, 0.0)
        self.assertLess(model.sun.abs_pos, 360.0)
        self.assertTrue(model.first_house.abs_pos is not None)
        recast = AstrologicalSubjectFactory.from_iso_utc_time(
            model.name, model.iso_formatted_utc_datetime,
            lng=model.lng, lat=model.lat, tz_str="Etc/GMT", online=False,
        )
        self.assertAlmostEqual(recast.sun.abs_pos, model.sun.abs_pos, places=4)

    def test_user_sidereal_mode_requires_custom_ayanamsa(self):
        first = first_subject(
            zodiac_type="Sidereal", sidereal_mode="USER",
            custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0)
        second = second_subject(
            zodiac_type="Sidereal", sidereal_mode="USER",
            custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0)
        factory = CompositeSubjectFactory(first, second)
        with expect_public_failure(self, KerykeionException):
            factory.get_davison_composite_subject_model()
        model = factory.get_davison_composite_subject_model(
            custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0)
        self.assertEqual(model.composite_chart_type, "Davison")

    def test_dignities_inherited_only_when_both_parents(self):
        both = CompositeSubjectFactory(
            first_subject(calculate_dignities=True),
            second_subject(calculate_dignities=True),
        ).get_davison_composite_subject_model()
        self.assertIsNotNone(both.sun.essential_dignity)
        single = CompositeSubjectFactory(
            first_subject(calculate_dignities=True), second_subject()
        ).get_davison_composite_subject_model()
        self.assertIsNone(single.sun.essential_dignity)

    def test_nakshatra_disagreement_warns_and_falls_back(self):
        factory = CompositeSubjectFactory(
            first_subject(calculate_nakshatra=True, nakshatra_ayanamsa="LAHIRI"),
            second_subject(calculate_nakshatra=True, nakshatra_ayanamsa="RAMAN"),
        )
        with self.assertLogs("kerykeion.composite_subject.factory", level="WARNING") as logs:
            model = factory.get_davison_composite_subject_model()
        self.assertEqual(model.composite_chart_type, "Davison")
        self.assertTrue(any("different ayanamsas" in message for message in logs.output))

    def test_revjul_calendar_inverses(self):
        year, month, day, hour_frac = backend.ephe.revjul(2451545.0, 1)
        self.assertEqual((year, month, day), (2000, 1, 1))
        self.assertAlmostEqual(hour_frac, 12.0, places=9)
        year, month, day, _ = backend.ephe.revjul(2451545.0, 0)
        self.assertEqual((year, month, day), (1999, 12, 19))
        with expect_public_failure(self, ValueError):
            backend.ephe.revjul(2451545.0, 7)

    def test_davison_bce_midpoint_stays_on_julian_branch(self):
        from compatibility_paths import real_backend
        from contextlib import nullcontext
        from test_differential_subjects import SubjectEphe, subject_provider

        forward, reverse = backend.ephe.julday, backend.ephe.revjul

        class CivilDavisonEphe(SubjectEphe):
            # Keep the real Julian/Gregorian conversions while supplying
            # positions outside the installed Base image's coverage.
            @staticmethod
            def julday(year, month, day, hour=0.0, calendar=1):
                return forward(year, month, day, hour, calendar)

            @staticmethod
            def revjul(jd, calendar=1):
                return reverse(jd, calendar)

        scope = subject_provider(CivilDavisonEphe()) if real_backend() == "libephemeris" else nullcontext()
        with scope:
            first = first_subject(year=0, month=6, day=15, hour=12, minute=0)
            second = second_subject(year=0, month=6, day=17, hour=12, minute=0)
            model = CompositeSubjectFactory(first, second).get_davison_composite_subject_model()
        self.assertEqual(model.composite_chart_type, "Davison")
        self.assertAlmostEqual(
            model.julian_day, (first.julian_day + second.julian_day) / 2.0, places=4)


if __name__ == "__main__":
    unittest.main()
