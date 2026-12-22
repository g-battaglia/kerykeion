"""Installed public astro-cartography checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.astro_cartography`` ingress through the
installed wheel: export surface (factory plus models plus top-level
re-export), live offline line geometry over the shared native per-call
``equatorial``/``sidereal_time`` boundary, MC/IC meridian consistency,
ASC/DSC horizon-geometry bounds, zodiac independence, deterministic
grids, planet selection/dedup and the documented validation failures.
No Python astronomy engine is imported; the analytical selection is not
default LibEphemeris parity. Remaining families (primary directions and
the other mapped families) stay open.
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
import kerykeion.astro_cartography  # noqa: E402
from kerykeion.astro_cartography import (  # noqa: E402
    ACGLineModel,
    ACGLinePointModel,
    AstroCartographyFactory,
)
from kerykeion.astro_cartography.factory import (  # noqa: E402
    AstroCartographyFactory as DirectFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402


def make_subject(name="Rome"):
    from kerykeion import AstrologicalSubjectFactory

    return AstrologicalSubjectFactory.from_birth_data(
        name, 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicAstroCartographyTests(unittest.TestCase):
    """Public astro-cartography ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion.astro_cartography

        self.assertIs(AstroCartographyFactory, DirectFactory)
        self.assertIs(kerykeion.AstroCartographyFactory, AstroCartographyFactory)
        self.assertIn("AstroCartographyFactory", kerykeion.__all__)
        self.assertEqual(
            list(kerykeion.astro_cartography.__all__),
            ["AstroCartographyFactory", "ACGLineModel", "ACGLinePointModel"],
        )
        self.assertTrue(inspect.isfunction(AstroCartographyFactory.compute))
        params = inspect.signature(AstroCartographyFactory.compute).parameters
        self.assertEqual(list(params), ["subject", "step", "tolerance", "lat_range", "planets"])
        for name in ("step", "tolerance", "lat_range", "planets"):
            self.assertEqual(params[name].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertEqual(params["step"].default, 1.0)
        self.assertIsNone(params["tolerance"].default)
        self.assertEqual(params["tolerance"].default, None)
        self.assertEqual(params["lat_range"].default, (-66, 66))
        self.assertIsNone(params["planets"].default)
        self.assertEqual(
            AstroCartographyFactory.PLANETS,
            ["Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter",
             "Saturn", "Uranus", "Neptune", "Pluto"],
        )
        self.assertEqual(AstroCartographyFactory.MAX_PROJECTED_POINTS, 1_000_000)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_live_default_shape(self):
        lines = AstroCartographyFactory.compute(make_subject(), step=2.0)
        by_key = {(line.planet, line.line_type): line for line in lines}
        for planet in AstroCartographyFactory.PLANETS:
            self.assertIn((planet, "MC"), by_key)
            self.assertIn((planet, "IC"), by_key)
        # Default grid -66..66 step 2 -> 67 shared latitudes on MC/IC lines.
        for planet in AstroCartographyFactory.PLANETS:
            mc = by_key[(planet, "MC")]
            ic = by_key[(planet, "IC")]
            self.assertIsInstance(mc, ACGLineModel)
            self.assertEqual(len(mc.points), 67)
            self.assertEqual(len(ic.points), 67)
            self.assertEqual([p.latitude for p in mc.points][0], -66)
            self.assertEqual([p.latitude for p in mc.points][-1], 66)
        self.assertGreaterEqual(len(lines), 20)

    def test_mc_ic_antimeridian(self):
        lines = AstroCartographyFactory.compute(make_subject(), step=6.0, planets=["Sun", "Mars"])
        by_key = {(line.planet, line.line_type): line for line in lines}
        for planet in ("Sun", "Mars"):
            mc_lng = by_key[(planet, "MC")].points[0].longitude
            ic_lng = by_key[(planet, "IC")].points[0].longitude
            wrapped = ((ic_lng - mc_lng + 540.0) % 360.0) - 180.0
            self.assertAlmostEqual(abs(wrapped), 180.0, places=3)

    def test_asc_dsc_geometry_bounds(self):
        lines = AstroCartographyFactory.compute(make_subject(), step=2.0, planets=["Sun"])
        by_key = {(line.planet, line.line_type): line for line in lines}
        grid = [p.latitude for p in by_key[("Sun", "MC")].points]
        for key in (("Sun", "ASC"), ("Sun", "DSC")):
            self.assertIn(key, by_key)
            for point in by_key[key].points:
                self.assertIsInstance(point, ACGLinePointModel)
                self.assertIn(point.latitude, grid)
                self.assertGreaterEqual(point.longitude, -180.0)
                self.assertLessEqual(point.longitude, 180.0)

    def test_deterministic_and_tolerance_ignored(self):
        first = AstroCartographyFactory.compute(make_subject(), step=4.0, planets=["Venus"])
        second = AstroCartographyFactory.compute(make_subject(), step=4.0, planets=["Venus"], tolerance=0.5)
        self.assertEqual(
            [(l.planet, l.line_type, [(p.longitude, p.latitude) for p in l.points]) for l in first],
            [(l.planet, l.line_type, [(p.longitude, p.latitude) for p in l.points]) for l in second],
        )

    def test_zodiac_independent_lines(self):
        from kerykeion import AstrologicalSubjectFactory

        tropical = make_subject("Rome T")
        sidereal = AstrologicalSubjectFactory.from_birth_data(
            "Rome S", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False,
            zodiac_type="Sidereal", sidereal_mode="LAHIRI",
        )
        self.assertEqual(tropical.julian_day, sidereal.julian_day)
        tropical_lines = AstroCartographyFactory.compute(tropical, step=4.0, planets=["Sun", "Moon"])
        sidereal_lines = AstroCartographyFactory.compute(sidereal, step=4.0, planets=["Sun", "Moon"])
        self.assertEqual(
            [[(p.longitude, p.latitude) for p in line.points] for line in tropical_lines],
            [[(p.longitude, p.latitude) for p in line.points] for line in sidereal_lines],
        )

    def test_planet_selection_and_dedup(self):
        lines = AstroCartographyFactory.compute(
            make_subject(), step=6.0, planets=["Sun", "Sun", "Moon"]
        )
        self.assertEqual(
            sorted((line.planet, line.line_type) for line in lines),
            sorted(
                (planet, kind)
                for planet in ("Sun", "Moon")
                for kind in ("MC", "IC", "ASC", "DSC")
            ),
        )
        self.assertEqual(len([l for l in lines if (l.planet, l.line_type) == ("Sun", "MC")]), 1)

    def test_empty_selection_returns_empty(self):
        self.assertEqual(AstroCartographyFactory.compute(make_subject(), planets=[]), [])

    def test_invalid_planets_refused(self):
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), planets=["Sun", "Krypton"])
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), planets="Sun")
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), planets=b"Sun")

    def test_bad_step_refused(self):
        for bad in (0, -1.0, float("nan"), float("inf"), True, "2"):
            with self.subTest(step=bad), expect_public_failure(self, KerykeionException):
                AstroCartographyFactory.compute(make_subject(), step=bad)

    def test_bad_lat_range_refused(self):
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), lat_range=(-66,))
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), lat_range=(True, 66))
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), lat_range=(-66, float("nan")))
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), lat_range=(-91, 66))
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), lat_range=(10, -10))

    def test_grid_safety_limit(self):
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(make_subject(), step=1e-9)

    def test_missing_julian_day_refused(self):
        subject = make_subject().model_copy(update={"julian_day": None})
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(subject)
        bad = make_subject().model_copy(update={"julian_day": float("nan")})
        with expect_public_failure(self, KerykeionException):
            AstroCartographyFactory.compute(bad)


if __name__ == "__main__":
    unittest.main()
