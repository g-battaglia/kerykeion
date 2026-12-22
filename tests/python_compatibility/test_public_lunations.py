"""Public lunation shape, validation and direct-Swiss phase checks.

No reference vectors are stored. The synthetic Source differential supplies
application parity; these checks independently exercise the actual native Swiss
position service and its documented public lifecycle. Existing optional LEB
coverage is retained separately; it is not part of the Swiss-only validation.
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
from kerykeion import LunationFinderFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend
from kerykeion.lunations.factory import (  # noqa: E402
    LunationModel,
    LunationsCollectionModel,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)
ISO_STAMP = re.compile(r"^-?\d{4,}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$")
PHASES = ("new", "first_quarter", "full", "last_quarter")


def leb_available():
    return Path(LEB_FILE).is_file()


def separation(jd):
    sun = backend.ephe.calc_ut(jd, 0)
    moon = backend.ephe.calc_ut(jd, 1)
    return (float(moon[0][0]) - float(sun[0][0])) % 360.0


class PublicLunationFinderTests(unittest.TestCase):
    """Public lunation ingress scans through the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_export_surface_and_signatures(self):
        self.assertIs(kerykeion.LunationFinderFactory, LunationFinderFactory)
        self.assertIn("LunationFinderFactory", kerykeion.__all__)
        for entry in (LunationFinderFactory.from_iso_range, LunationFinderFactory.from_julian_day):
            params = inspect.signature(entry).parameters
            self.assertIsNone(params["phases"].default)
            self.assertEqual(params["zodiac_type"].default, "Tropical")
            self.assertIsNone(params["sidereal_mode"].default)
        # Lazy schema homes resolve to the landed models.
        from kerykeion.schemas import LunationModel as LazySingle
        from kerykeion.schemas import LunationsCollectionModel as LazyCollection

        self.assertIs(LazySingle, LunationModel)
        self.assertIs(LazyCollection, LunationsCollectionModel)

    def test_iso_scan_shape_and_ordering(self):
        result = LunationFinderFactory.from_iso_range("2026-01-01", "2026-03-01")
        self.assertIsInstance(result, LunationsCollectionModel)
        self.assertGreaterEqual(len(result.lunations), 8)
        self.assertEqual(
            sorted(lun.phase for lun in result.lunations),
            sorted(lun.phase for lun in result.lunations),
        )
        self.assertTrue(all(lun.phase in PHASES for lun in result.lunations))
        jds = [lun.julian_day for lun in result.lunations]
        self.assertEqual(jds, sorted(jds))
        self.assertTrue(result.start_jd < result.end_jd)
        self.assertTrue(all(result.start_jd <= jd <= result.end_jd for jd in jds))
        for lun in result.lunations:
            self.assertIsInstance(lun, LunationModel)
            self.assertRegex(lun.iso_utc, ISO_STAMP)
            self.assertEqual(lun.sun.name, "Sun")
            self.assertEqual(lun.moon.name, "Moon")
        # Rough monthly cadence: consecutive hits days apart, never clustered.
        gaps = [b - a for a, b in zip(jds, jds[1:])]
        self.assertTrue(all(gap > 1.0 for gap in gaps))

    def test_hits_are_genuine_phases(self):
        targets = {"new": 0.0, "first_quarter": 90.0, "full": 180.0, "last_quarter": 270.0}
        result = LunationFinderFactory.from_iso_range("2026-01-01", "2026-02-15")
        self.assertGreaterEqual(len(result.lunations), 4)
        for lun in result.lunations:
            diff = (separation(lun.julian_day) - targets[lun.phase]) % 360.0
            self.assertLessEqual(min(diff, 360.0 - diff), 0.01)

    def test_phases_subset_and_empty(self):
        full = LunationFinderFactory.from_iso_range("2026-01-01", "2026-03-01", phases=["full"])
        self.assertTrue(full.lunations)
        self.assertTrue(all(lun.phase == "full" for lun in full.lunations))
        dupes = LunationFinderFactory.from_iso_range(
            "2026-01-01", "2026-03-01", phases=["full", "full"]
        )
        self.assertEqual(
            [lun.julian_day for lun in dupes.lunations],
            [lun.julian_day for lun in full.lunations],
        )
        empty = LunationFinderFactory.from_iso_range("2026-01-01", "2026-03-01", phases=[])
        self.assertEqual(empty.lunations, [])
        inverted = LunationFinderFactory.from_julian_day(2461000.0, 2460000.0)
        self.assertEqual(inverted.lunations, [])

    def test_date_only_end_widening(self):
        # A date-only end bound runs through the end of its UTC day.
        narrowed = LunationFinderFactory.from_iso_range("2026-01-01", "2026-01-03T00:00:00")
        widened = LunationFinderFactory.from_iso_range("2026-01-01", "2026-01-03")
        self.assertGreaterEqual(len(widened.lunations), len(narrowed.lunations))

    def test_iso_and_julian_day_agree(self):
        via_iso = LunationFinderFactory.from_iso_range("2026-02-01T00:00:00", "2026-02-20T00:00:00")
        self.assertTrue(via_iso.lunations)
        via_jd = LunationFinderFactory.from_julian_day(via_iso.start_jd, via_iso.end_jd)
        self.assertEqual(
            [lun.julian_day for lun in via_jd.lunations],
            [lun.julian_day for lun in via_iso.lunations],
        )

    def test_invalid_public_inputs(self):
        with expect_public_failure(self, ValueError):
            LunationFinderFactory.from_iso_range("2026-01-01", "2026-03-01", phases=["bogus"])
        with expect_public_failure(self, ValueError):
            LunationFinderFactory.from_julian_day(float("nan"), 2461000.0)
        with expect_public_failure(self, ValueError):
            LunationFinderFactory.from_julian_day(0.0, 1e12)
        with expect_public_failure(self, KerykeionException):
            LunationFinderFactory.from_iso_range("not-a-date", "2026-03-01")
        with expect_public_failure(self, KerykeionException):
            LunationFinderFactory.from_iso_range(
                "2026-01-01", "2026-03-01", zodiac_type="Weird"
            )
        with expect_public_failure(self, KerykeionException):
            LunationFinderFactory.from_iso_range(
                "2026-01-01", "2026-03-01", zodiac_type="Sidereal"
            )
        with expect_public_failure(self, KerykeionException):
            LunationFinderFactory.from_iso_range(
                "2026-01-01",
                "2026-03-01",
                zodiac_type="Sidereal",
                sidereal_mode="BOGUS",
            )
        with expect_public_failure(self, KerykeionException):
            LunationFinderFactory.from_iso_range(
                "2026-01-01", "2026-03-01", zodiac_type="Sidereal", sidereal_mode="USER"
            )

    def test_sidereal_times_match_tropical(self):
        tropical = LunationFinderFactory.from_iso_range("2026-01-01", "2026-03-01")
        sidereal = LunationFinderFactory.from_iso_range(
            "2026-01-01", "2026-03-01", zodiac_type="Sidereal", sidereal_mode="LAHIRI"
        )
        self.assertEqual(len(sidereal.lunations), len(tropical.lunations))
        for trop, sid in zip(tropical.lunations, sidereal.lunations):
            self.assertEqual(sid.phase, trop.phase)
            self.assertAlmostEqual(sid.julian_day, trop.julian_day, places=5)

    def test_closed_handle_refusal_and_reopen(self):
        backend.ephe.close()
        try:
            with self.assertRaises(Exception) as ctx:
                LunationFinderFactory.from_iso_range("2026-01-01", "2026-03-01")
            self.assertIn("closed", str(ctx.exception).lower())
        finally:
            select_real_backend(backend.ephe)
        result = LunationFinderFactory.from_iso_range("2026-01-01", "2026-01-15")
        self.assertTrue(result.lunations)


    def test_leb_selection_serves(self):
        if not leb_available():
            self.skipTest("no approved LEB data installed")
        backend.ephe.select_leb(LEB_FILE)
        try:
            result = LunationFinderFactory.from_iso_range("2026-01-01", "2026-02-15")
        finally:
            select_real_backend(backend.ephe)
        self.assertGreaterEqual(len(result.lunations), 4)
        targets = {"new": 0.0, "first_quarter": 90.0, "full": 180.0, "last_quarter": 270.0}
        backend.ephe.select_leb(LEB_FILE)
        try:
            for lun in result.lunations:
                diff = (separation(lun.julian_day) - targets[lun.phase]) % 360.0
                self.assertLessEqual(min(diff, 360.0 - diff), 0.05)
        finally:
            select_real_backend(backend.ephe)

    def test_models_are_mutable_canonical(self):
        result = LunationFinderFactory.from_iso_range("2026-01-01", "2026-01-20")
        self.assertTrue(result.lunations)
        lun = result.lunations[0]
        lun.phase = lun.phase
        with self.assertRaises(ValidationError):
            LunationModel(
                phase="new",
                julian_day=lun.julian_day,
                iso_utc=lun.iso_utc,
                sun=lun.sun,
            )
        self.assertTrue(math.isfinite(result.start_jd))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--leb-file", default=LEB_FILE)
    args, remaining = parser.parse_known_args()
    LEB_FILE = args.leb_file
    unittest.main(argv=[sys.argv[0], *remaining], verbosity=2)
