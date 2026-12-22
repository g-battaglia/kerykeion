"""Installed public primary-directions checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.primary_directions`` ingress through the
installed wheel: export surface (factory plus models plus top-level
re-exports), live offline speculum geometry over the shared native
per-call ``equatorial``/``true_obliquity``/``sidereal_time`` boundary,
direction arcs/year conversion/sorting, converse complements, aspect and
year filtering, planetocentric center-body skipping, heliocentric and
topocentric frames and the documented validation failures. No Python
astronomy engine is imported; the explicit backend is native Swiss. Converse entries are the documented arithmetic
complement approximation. Remaining families stay open.
"""

import importlib.abc
import inspect
import sys
import unittest

from failures import expect_public_failure


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
import kerykeion.primary_directions  # noqa: E402
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session  # noqa: E402
from kerykeion.primary_directions import (  # noqa: E402
    PrimaryDirectionModel,
    PrimaryDirectionsFactory,
    SpeculumEntryModel,
)
from kerykeion.primary_directions.factory import (  # noqa: E402
    PrimaryDirectionsFactory as DirectFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402


def make_subject(name="Rome", **kwargs):
    from kerykeion import AstrologicalSubjectFactory

    options = dict(lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    options.update(kwargs)
    return AstrologicalSubjectFactory.from_birth_data(
        name, 1990, 6, 15, 14, 30, **options
    )


class PublicPrimaryDirectionsTests(unittest.TestCase):
    """Public primary-directions ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion.primary_directions

        self.assertIs(PrimaryDirectionsFactory, DirectFactory)
        self.assertIs(kerykeion.PrimaryDirectionsFactory, PrimaryDirectionsFactory)
        self.assertIs(kerykeion.PrimaryDirectionModel, PrimaryDirectionModel)
        self.assertIs(kerykeion.SpeculumEntryModel, SpeculumEntryModel)
        for name in (
            "PrimaryDirectionsFactory",
            "PrimaryDirectionModel",
            "SpeculumEntryModel",
        ):
            self.assertIn(name, kerykeion.__all__)
        self.assertEqual(
            list(kerykeion.primary_directions.__all__),
            ["PrimaryDirectionsFactory", "PrimaryDirectionModel", "SpeculumEntryModel"],
        )
        params = inspect.signature(PrimaryDirectionsFactory.compute).parameters
        self.assertEqual(list(params), ["subject", "max_years", "rate_key", "aspects"])
        for name in ("max_years", "rate_key", "aspects"):
            self.assertEqual(params[name].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertEqual(params["max_years"].default, 100)
        self.assertEqual(params["rate_key"].default, "ptolemy")
        self.assertIsNone(params["aspects"].default)
        self.assertEqual(
            PrimaryDirectionsFactory.DIRECTION_POINTS,
            ["Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
             "Ascendant", "Medium_Coeli"],
        )
        self.assertEqual(
            PrimaryDirectionsFactory.ASPECT_ANGLES,
            {"conjunction": 0, "sextile": 60, "square": 90,
             "trine": 120, "opposition": 180},
        )

    def test_speculum_shape_and_ranges(self):
        subject = make_subject()
        speculum = PrimaryDirectionsFactory.compute_speculum(subject)
        self.assertEqual(
            [entry.name for entry in speculum],
            PrimaryDirectionsFactory.DIRECTION_POINTS,
        )
        for entry in speculum:
            self.assertIsInstance(entry, SpeculumEntryModel)
            point = getattr(subject, entry.name.lower())
            self.assertAlmostEqual(entry.ecliptic_longitude, round(point.abs_pos, 4))
            self.assertGreaterEqual(entry.right_ascension, 0.0)
            self.assertLess(entry.right_ascension, 360.0)
            self.assertGreaterEqual(entry.declination, -90.0)
            self.assertLessEqual(entry.declination, 90.0)
            self.assertGreaterEqual(entry.meridian_distance, -180.0)
            self.assertLessEqual(entry.meridian_distance, 180.0)
            self.assertGreater(entry.semi_arc, 0.0)
            self.assertLessEqual(entry.semi_arc, 180.0)
            self.assertIsInstance(entry.is_above_horizon, bool)
            self.assertTrue(abs(entry.pole) <= 90.0)
            self.assertGreaterEqual(entry.oblique_ascension, 0.0)
            self.assertLess(entry.oblique_ascension, 360.0)

    def test_speculum_is_backend_driven(self):
        subject = make_subject()
        speculum = PrimaryDirectionsFactory.compute_speculum(subject)
        sun = next(entry for entry in speculum if entry.name == "Sun")
        with ephemeris_session():
            eq_pos = ephe.equatorial(subject.julian_day, 0)
        self.assertAlmostEqual(
            sun.right_ascension, round(float(eq_pos["right_ascension"]), 4)
        )
        self.assertAlmostEqual(
            sun.declination, round(float(eq_pos["declination"]), 4)
        )

    def test_directions_shape_sorting_and_year_math(self):
        subject = make_subject()
        directions = PrimaryDirectionsFactory.compute(subject, max_years=20)
        self.assertTrue(directions)
        years = [d.direction_years for d in directions]
        self.assertEqual(years, sorted(years))
        for direction in directions:
            self.assertIsInstance(direction, PrimaryDirectionModel)
            self.assertNotEqual(direction.promissor, direction.significator)
            self.assertIn(direction.aspect, PrimaryDirectionsFactory.ASPECT_ANGLES)
            self.assertGreater(direction.direction_years, 0.1)
            self.assertLessEqual(direction.direction_years, 20)
            self.assertEqual(direction.rate_key, "ptolemy")
            # Years derive from the unrounded arc while arc is stored
            # rounded to 4 decimals, so allow one rounding step of slack.
            self.assertLessEqual(
                abs(direction.direction_years - round(direction.arc / 1.0, 2)),
                0.011,
            )

    def test_converse_entries_complement_direct_arcs(self):
        subject = make_subject()
        max_years = 30
        directions = PrimaryDirectionsFactory.compute(subject, max_years=max_years)
        by_triple = {}
        for direction in directions:
            key = (direction.promissor, direction.significator, direction.aspect)
            by_triple.setdefault(key, {}).setdefault(
                direction.is_converse, []
            ).append(direction.arc)
        self.assertTrue(any(entry for entry in directions if entry.is_converse))
        # Both sides are filtered by the (0.1, max_years] year window
        # independently, so a complement is required only when it would
        # itself land inside the window.
        for key, sides in by_triple.items():
            for is_converse, arcs in sides.items():
                others = sides.get(not is_converse, [])
                for arc in arcs:
                    complement = (360.0 - arc) % 360.0
                    if 0.1 < complement / 1.0 <= max_years:
                        matches = [
                            other for other in others
                            if abs((arc + other) - 360.0) < 0.011
                        ]
                        self.assertTrue(matches, f"no complement for {key}")

    def test_naibod_rate_rescales_years(self):
        subject = make_subject()
        ptolemy = PrimaryDirectionsFactory.compute(
            subject, max_years=5, aspects=["conjunction"]
        )
        naibod = PrimaryDirectionsFactory.compute(
            subject, max_years=6, rate_key="naibod", aspects=["conjunction"]
        )
        self.assertTrue(ptolemy)
        for direction in naibod:
            self.assertEqual(direction.rate_key, "naibod")
            self.assertLessEqual(
                abs(direction.direction_years - round(direction.arc / 0.98564, 2)),
                0.011,
            )
        direct_ptolemy = next(d for d in ptolemy if not d.is_converse)
        twin = next(
            d
            for d in naibod
            if (d.promissor, d.significator, d.aspect, d.is_converse)
            == (direct_ptolemy.promissor, direct_ptolemy.significator,
                direct_ptolemy.aspect, direct_ptolemy.is_converse)
        )
        self.assertAlmostEqual(direct_ptolemy.arc, twin.arc)
        self.assertGreater(twin.direction_years, direct_ptolemy.direction_years)

    def test_aspect_filter_dedup_and_empty(self):
        subject = make_subject()
        only_squares = PrimaryDirectionsFactory.compute(
            subject, max_years=10, aspects=["square"]
        )
        self.assertTrue(only_squares)
        self.assertTrue(all(d.aspect == "square" for d in only_squares))
        deduped = PrimaryDirectionsFactory.compute(
            subject, max_years=10, aspects=["square", "square"]
        )
        self.assertEqual(
            [(d.promissor, d.significator, d.aspect, d.arc, d.is_converse)
             for d in deduped],
            [(d.promissor, d.significator, d.aspect, d.arc, d.is_converse)
             for d in only_squares],
        )
        self.assertEqual(
            PrimaryDirectionsFactory.compute(subject, aspects=[]), []
        )


    def test_determinism(self):
        subject = make_subject()
        first = PrimaryDirectionsFactory.compute(subject, max_years=10)
        second = PrimaryDirectionsFactory.compute(subject, max_years=10)
        self.assertEqual(
            [d.model_dump() for d in first], [d.model_dump() for d in second]
        )

    def test_heliocentric_and_topocentric_frames(self):
        helio = make_subject(perspective_type="Heliocentric")
        helio_speculum = PrimaryDirectionsFactory.compute_speculum(helio)
        # The factory already drops the helio center body from the subject.
        self.assertNotIn("Sun", [entry.name for entry in helio_speculum])
        self.assertTrue(PrimaryDirectionsFactory.compute(helio, max_years=5))
        topo = make_subject(perspective_type="Topocentric")
        self.assertEqual(
            len(PrimaryDirectionsFactory.compute_speculum(topo)), 9
        )

    def test_planetocentric_center_body_skipped(self):
        subject = make_subject()
        selenocentric = subject.model_copy(
            update={"perspective_type": "Selenocentric"}
        )
        names = [
            entry.name
            for entry in PrimaryDirectionsFactory.compute_speculum(selenocentric)
        ]
        self.assertNotIn("Moon", names)
        self.assertEqual(len(names), 8)

    def test_validation_failures(self):
        subject = make_subject()
        with expect_public_failure(self, KerykeionException):
            PrimaryDirectionsFactory.compute(subject, rate_key="sidereal")
        for bad_years in (-1, float("nan"), float("inf")):
            with expect_public_failure(self, KerykeionException):
                PrimaryDirectionsFactory.compute(subject, max_years=bad_years)
        with expect_public_failure(self, KerykeionException):
            PrimaryDirectionsFactory.compute(subject, aspects="conjunction")
        with expect_public_failure(self, KerykeionException):
            PrimaryDirectionsFactory.compute(subject, aspects=["quincunx"])
        with expect_public_failure(self, KerykeionException):
            missing_jd = subject.model_copy(update={"julian_day": None})
            PrimaryDirectionsFactory.compute(missing_jd)
        # Nonfinite declared fields need a clear admission error, not runtime
        # emulation of a malformed model_copy payload.
        with self.assertRaises((TypeError, KerykeionException)):
            bad_jd = subject.model_copy(update={"julian_day": float("nan")})
            PrimaryDirectionsFactory.compute_speculum(bad_jd)
        with expect_public_failure(self, KerykeionException):
            missing_geo = subject.model_copy(update={"lat": None})
            PrimaryDirectionsFactory.compute(missing_geo)


if __name__ == "__main__":
    unittest.main()
