"""Installed public sign-ingress checks, not full Python 1:1 acceptance.

Exercises ``SignIngressFactory.from_iso_range`` / ``from_julian_day`` plus
``sign_periods_from_iso_range`` / ``sign_periods_from_julian_day`` through the
installed wheel: source-exact signatures/defaults, validation order and error
texts, planet subset/empty/inverted contracts, forward scans over the shared
per-call ``calc_ut`` longitudes with the per-planet-step plus bisection
solver, genuine boundary-crossing filtering, chronological ordering, ISO
datestamps, season markers, sidereal time-shift with tropical-only markers,
clipped sign periods, closed-handle lifecycle and explicit LEB serving. No
Python astronomy engine is imported; the analytical selection is explicitly
labeled, not default LibEphemeris parity. Remaining families (nodes, mundane
aspects, transits) stay open.
"""

import argparse
import importlib.abc
import inspect
import math
import re
from pathlib import Path
import sys
import unittest

from failures import expect_public_failure

from pydantic import ValidationError


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
from kerykeion import SignIngressFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend
from kerykeion.sign_ingresses.factory import (  # noqa: E402
    IngressModel,
    SignIngressesCollectionModel,
    SignPeriodModel,
    SignPeriodsCollectionModel,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)
ISO_STAMP = re.compile(r"^-?\d{4,}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$")

PLANET_IDS = {
    "Sun": 0,
    "Moon": 1,
    "Mercury": 2,
    "Venus": 3,
    "Mars": 4,
    "Jupiter": 5,
    "Saturn": 6,
    "Uranus": 7,
    "Neptune": 8,
    "Pluto": 9,
}


def leb_available():
    return Path(LEB_FILE).is_file()


def lon(jd, body):
    return float(backend.ephe.calc_ut(jd, body, 260)[0][0]) % 360.0


def ang_diff(a, b):
    return (a - b + 180.0) % 360.0 - 180.0


class PublicIngressTests(unittest.TestCase):
    """Public sign-ingress scans through the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_export_surface_and_signatures(self):
        self.assertIs(kerykeion.SignIngressFactory, SignIngressFactory)
        self.assertIn("SignIngressFactory", kerykeion.__all__)
        for entry in (
            SignIngressFactory.from_iso_range,
            SignIngressFactory.from_julian_day,
            SignIngressFactory.sign_periods_from_iso_range,
            SignIngressFactory.sign_periods_from_julian_day,
        ):
            params = inspect.signature(entry).parameters
            self.assertIsNone(params["planets"].default)
            self.assertEqual(params["zodiac_type"].default, "Tropical")
            self.assertIsNone(params["sidereal_mode"].default)
        # Lazy schema homes resolve to the landed models.
        from kerykeion.schemas import IngressModel as LazySingle
        from kerykeion.schemas import SignIngressesCollectionModel as LazyCollection
        from kerykeion.schemas import SignPeriodModel as LazyPeriod
        from kerykeion.schemas import SignPeriodsCollectionModel as LazyPeriods

        self.assertIs(LazySingle, IngressModel)
        self.assertIs(LazyCollection, SignIngressesCollectionModel)
        self.assertIs(LazyPeriod, SignPeriodModel)
        self.assertIs(LazyPeriods, SignPeriodsCollectionModel)

    def test_iso_scan_shape_and_ordering(self):
        result = SignIngressFactory.from_iso_range("2026-01-01", "2026-04-01", planets=["Sun"])
        self.assertIsInstance(result, SignIngressesCollectionModel)
        self.assertTrue(result.ingresses)
        self.assertTrue(all(ing.planet == "Sun" for ing in result.ingresses))
        jds = [ing.julian_day for ing in result.ingresses]
        self.assertEqual(jds, sorted(jds))
        self.assertTrue(result.start_jd < result.end_jd)
        self.assertTrue(all(result.start_jd <= jd <= result.end_jd for jd in jds))
        for ing in result.ingresses:
            self.assertIsInstance(ing, IngressModel)
            self.assertRegex(ing.iso_utc, ISO_STAMP)
            self.assertIn(ing.sign_num, range(12))
            self.assertIn(ing.from_sign_num, range(12))
            self.assertTrue(0.0 <= ing.ecliptic_longitude < 360.0)
            self.assertEqual(ing.ecliptic_longitude % 30.0, 0.0)

    def test_sun_march_equinox_marker(self):
        result = SignIngressFactory.from_iso_range("2026-01-01", "2026-12-31", planets=["Sun"])
        aries = [ing for ing in result.ingresses if ing.sign == "Ari"]
        self.assertEqual(len(aries), 1)
        equinox = aries[0]
        self.assertEqual(equinox.from_sign, "Pis")
        self.assertEqual(equinox.ecliptic_longitude, 0.0)
        self.assertFalse(equinox.retrograde)
        self.assertEqual(equinox.season_marker, "march_equinox")
        # The other three cardinal ingresses mark their season too.
        markers = {ing.sign: ing.season_marker for ing in result.ingresses}
        self.assertEqual(markers["Can"], "june_solstice")
        self.assertEqual(markers["Lib"], "september_equinox")
        self.assertEqual(markers["Cap"], "december_solstice")
        self.assertTrue(all(
            ing.season_marker is None for ing in result.ingresses
            if ing.ecliptic_longitude not in (0.0, 90.0, 180.0, 270.0)
        ))

    def test_hits_are_genuine_boundary_crossings(self):
        result = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury"]
        )
        self.assertGreaterEqual(len(result.ingresses), 4)
        for ing in result.ingresses:
            body = PLANET_IDS[ing.planet]
            # The reported boundary is the true longitude at the hit instant.
            self.assertLessEqual(abs(ang_diff(lon(ing.julian_day, body), ing.ecliptic_longitude)), 0.01)
            # Motion carries across the boundary: before is in from_sign, after in to_sign.
            before = int(lon(ing.julian_day - 0.6, body) // 30) % 12
            after = int(lon(ing.julian_day + 0.6, body) // 30) % 12
            self.assertEqual(before, ing.from_sign_num)
            self.assertEqual(after, ing.sign_num)
            # Adjacency matches the retrograde flag direction.
            if ing.retrograde:
                self.assertEqual(ing.sign_num, (ing.from_sign_num - 1) % 12)
            else:
                self.assertEqual(ing.sign_num, (ing.from_sign_num + 1) % 12)

    def test_mercury_retrograde_ingress_exists(self):
        result = SignIngressFactory.from_iso_range(
            "2024-01-01", "2027-01-01", planets=["Mercury"]
        )
        retros = [ing for ing in result.ingresses if ing.retrograde]
        self.assertTrue(retros)
        for ing in retros:
            body = PLANET_IDS[ing.planet]
            self.assertLessEqual(abs(ang_diff(lon(ing.julian_day, body), ing.ecliptic_longitude)), 0.01)

    def test_planets_subset_and_empty(self):
        mercury = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury"]
        )
        self.assertTrue(mercury.ingresses)
        self.assertTrue(all(ing.planet == "Mercury" for ing in mercury.ingresses))
        dupes = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury", "Mercury"]
        )
        self.assertEqual(
            [ing.julian_day for ing in dupes.ingresses],
            [ing.julian_day for ing in mercury.ingresses],
        )
        # The Moon is opt-in: excluded by default, served on request.
        default = SignIngressFactory.from_iso_range("2026-01-01", "2026-02-01")
        self.assertTrue(all(ing.planet != "Moon" for ing in default.ingresses))
        moon = SignIngressFactory.from_iso_range("2026-01-01", "2026-02-01", planets=["Moon"])
        self.assertTrue(moon.ingresses)
        self.assertTrue(all(ing.planet == "Moon" for ing in moon.ingresses))
        empty = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=[]
        )
        self.assertEqual(empty.ingresses, [])
        inverted = SignIngressFactory.from_julian_day(2461000.0, 2460000.0)
        self.assertEqual(inverted.ingresses, [])

    def test_date_only_end_widening(self):
        narrowed = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-06-01T00:00:00", planets=["Mercury"]
        )
        widened = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-06-01", planets=["Mercury"]
        )
        self.assertGreaterEqual(len(widened.ingresses), len(narrowed.ingresses))

    def test_iso_and_julian_day_agree(self):
        via_iso = SignIngressFactory.from_iso_range(
            "2026-02-01T00:00:00", "2026-08-01T00:00:00", planets=["Mars"]
        )
        via_jd = SignIngressFactory.from_julian_day(
            via_iso.start_jd, via_iso.end_jd, planets=["Mars"]
        )
        self.assertEqual(
            [ing.julian_day for ing in via_jd.ingresses],
            [ing.julian_day for ing in via_iso.ingresses],
        )

    def test_invalid_public_inputs(self):
        with expect_public_failure(self, ValueError):
            SignIngressFactory.from_iso_range(
                "2026-01-01", "2026-12-31", planets=["bogus"]
            )
        with expect_public_failure(self, ValueError):
            SignIngressFactory.from_julian_day(float("nan"), 2461000.0)
        with expect_public_failure(self, ValueError):
            SignIngressFactory.from_julian_day(0.0, 1e12)
        with expect_public_failure(self, KerykeionException):
            SignIngressFactory.from_iso_range("not-a-date", "2026-12-31")
        with expect_public_failure(self, KerykeionException):
            SignIngressFactory.from_iso_range(
                "2026-01-01", "2026-12-31", zodiac_type="Weird"
            )
        with expect_public_failure(self, KerykeionException):
            SignIngressFactory.from_iso_range(
                "2026-01-01", "2026-12-31", zodiac_type="Sidereal"
            )
        with expect_public_failure(self, KerykeionException):
            SignIngressFactory.from_iso_range(
                "2026-01-01",
                "2026-12-31",
                zodiac_type="Sidereal",
                sidereal_mode="BOGUS",
            )
        with expect_public_failure(self, KerykeionException):
            SignIngressFactory.from_iso_range(
                "2026-01-01", "2026-12-31", zodiac_type="Sidereal", sidereal_mode="USER"
            )

    def test_sidereal_times_shift_and_markers_drop(self):
        tropical = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Sun"]
        )
        sidereal = SignIngressFactory.from_iso_range(
            "2026-01-01",
            "2026-12-31",
            planets=["Sun"],
            zodiac_type="Sidereal",
            sidereal_mode="LAHIRI",
        )
        trop_aries = next(ing for ing in tropical.ingresses if ing.sign == "Ari")
        sid_aries = next(ing for ing in sidereal.ingresses if ing.sign == "Ari")
        # The sidereal 0° Aries boundary sits ~24° past the tropical one, so
        # the Sun arrives weeks later; cardinal crossings mark no season.
        self.assertGreater(sid_aries.julian_day - trop_aries.julian_day, 10.0)
        self.assertTrue(all(ing.season_marker is None for ing in sidereal.ingresses))

    def test_periods_shape_and_clipping(self):
        full = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Sun"]
        )
        self.assertTrue(full.ingresses)
        first = full.ingresses[0]
        # Exact ingress-to-ingress span opens and closes unclipped.
        exact = SignIngressFactory.sign_periods_from_julian_day(
            first.julian_day, full.ingresses[-1].julian_day, planets=["Sun"]
        )
        sun_periods = [per for per in exact.periods if per.planet == "Sun"]
        self.assertTrue(sun_periods)
        self.assertFalse(sun_periods[0].start_clipped)
        self.assertFalse(sun_periods[-1].end_clipped)
        # Starting inside a stay clips the start; periods are contiguous.
        mid = (first.julian_day + full.ingresses[-1].julian_day) / 2.0
        clipped = SignIngressFactory.sign_periods_from_julian_day(
            mid, full.ingresses[-1].julian_day + 100.0, planets=["Sun"]
        )
        sun_clipped = [per for per in clipped.periods if per.planet == "Sun"]
        self.assertTrue(sun_clipped)
        self.assertTrue(sun_clipped[0].start_clipped)
        self.assertAlmostEqual(sun_clipped[0].start_jd, mid, places=9)
        for prev, cur in zip(sun_clipped, sun_clipped[1:]):
            self.assertAlmostEqual(prev.end_jd, cur.start_jd, places=5)
        # In-range period boundaries are exactly the scanned ingress instants.
        ingresses = SignIngressFactory.from_julian_day(
            full.start_jd, full.end_jd, planets=["Sun"]
        ).ingresses
        periods = SignIngressFactory.sign_periods_from_julian_day(
            full.start_jd, full.end_jd, planets=["Sun"]
        ).periods
        ingress_jds = sorted(ing.julian_day for ing in ingresses)
        for per in periods:
            if not per.start_clipped:
                self.assertIn(per.start_jd, ingress_jds)
            if not per.end_clipped:
                self.assertIn(per.end_jd, ingress_jds)
            self.assertLess(per.start_jd, per.end_jd)
            self.assertRegex(per.start, ISO_STAMP)
            self.assertRegex(per.end, ISO_STAMP)

    def test_closed_handle_refusal_and_reopen(self):
        backend.ephe.close()
        try:
            with self.assertRaises(Exception) as ctx:
                SignIngressFactory.from_iso_range("2026-01-01", "2026-03-01")
            self.assertIn("closed", str(ctx.exception).lower())
        finally:
            select_real_backend(backend.ephe)
        result = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-03-01", planets=["Mercury"]
        )
        self.assertIsInstance(result.ingresses, list)

    def test_leb_selection_serves(self):
        if not leb_available():
            self.skipTest("no approved LEB data installed")
        backend.ephe.select_leb(LEB_FILE)
        try:
            result = SignIngressFactory.from_iso_range(
                "2026-01-01", "2026-12-31", planets=["Mercury"]
            )
        finally:
            select_real_backend(backend.ephe)
        self.assertGreaterEqual(len(result.ingresses), 4)
        backend.ephe.select_leb(LEB_FILE)
        try:
            for ing in result.ingresses:
                self.assertLessEqual(
                    abs(ang_diff(lon(ing.julian_day, PLANET_IDS[ing.planet]), ing.ecliptic_longitude)), 0.05
                )
        finally:
            select_real_backend(backend.ephe)

    def test_models_are_mutable_canonical(self):
        result = SignIngressFactory.from_iso_range(
            "2026-01-01", "2026-04-01", planets=["Sun"]
        )
        self.assertTrue(result.ingresses)
        ing = result.ingresses[0]
        ing.planet = ing.planet
        with self.assertRaises(ValidationError):
            IngressModel(
                planet=ing.planet,
                julian_day=ing.julian_day,
                iso_utc=ing.iso_utc,
            )
        self.assertTrue(math.isfinite(result.start_jd))


if __name__ == '__main__':
    unittest.main()
