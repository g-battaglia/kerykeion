"""Installed per-call global-eclipse checks, not full Python 1:1 acceptance.

Exercises ``ephe.solar_eclipse`` / ``ephe.lunar_eclipse`` through the
installed wheel: the geocentric forward any-type global searches
(``sol_eclipse_when_glob`` / ``lun_eclipse_when``-equivalent) with no
session inheritance (global geometry takes no flags), validation/lifecycle
errors and explicit LEB serving. No Python astronomy engine is imported;
the analytical selection is explicitly labeled, not default LibEphemeris
parity. Remaining per-call families (local eclipses, occultation/heliacal,
tracing, data discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import os
import math
from pathlib import Path
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE", str(Path.home() / ".libephemeris/leb/base_core.leb2"))

ROME_LAT = 41.9
ROME_LNG = 12.5

SOLAR_KINDS = {"total", "hybrid", "annular", "partial", "other"}
LUNAR_KINDS = {"total", "partial", "penumbral", "other"}


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=ROME_LNG, lat=ROME_LAT, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheEclipseTests(unittest.TestCase):
    """Shared native boundary serves global solar/lunar eclipse searches."""

    def setUp(self):
        backend.ephe.select_analytical()

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_analytical_solar_bounded_ahead(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        hit = backend.ephe.solar_eclipse(subject.julian_day)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))
        self.assertGreater(hit["time_maximum_jd"], subject.julian_day)
        self.assertLessEqual(hit["time_maximum_jd"] - subject.julian_day, 500.0)
        self.assertIn(hit["kind"], SOLAR_KINDS)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_analytical_lunar_bounded_ahead(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        hit = backend.ephe.lunar_eclipse(subject.julian_day)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))
        self.assertGreater(hit["time_maximum_jd"], subject.julian_day)
        self.assertLessEqual(hit["time_maximum_jd"] - subject.julian_day, 400.0)
        self.assertIn(hit["kind"], LUNAR_KINDS)

    def test_open_session_steers_nothing(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        plain_solar = backend.ephe.solar_eclipse(subject.julian_day)
        plain_lunar = backend.ephe.lunar_eclipse(subject.julian_day)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            blocked_solar = backend.ephe.solar_eclipse(subject.julian_day)
            blocked_lunar = backend.ephe.lunar_eclipse(subject.julian_day)
        # Global shadow geometry takes no session flags: the block steers nothing.
        for plain, blocked in ((plain_solar, blocked_solar), (plain_lunar, blocked_lunar)):
            if plain is None or blocked is None:
                self.assertIsNone(plain)
                self.assertIsNone(blocked)
            else:
                self.assertAlmostEqual(blocked["time_maximum_jd"], plain["time_maximum_jd"], places=9)
                self.assertEqual(blocked["kind"], plain["kind"])

    def test_invalid_configuration(self):
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.solar_eclipse(float("nan"))
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.lunar_eclipse(float("inf"))
        self.assertEqual(caught.exception.args[0], "invalid_configuration")

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.solar_eclipse(subject.julian_day)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.lunar_eclipse(subject.julian_day)
        backend.ephe.reopen()
        hit = backend.ephe.solar_eclipse(subject.julian_day)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        solar = backend.ephe.solar_eclipse(subject.julian_day)
        self.assertIsNotNone(solar)
        assert solar is not None
        self.assertTrue(math.isfinite(solar["time_maximum_jd"]))
        self.assertGreater(solar["time_maximum_jd"], subject.julian_day)
        self.assertLessEqual(solar["time_maximum_jd"] - subject.julian_day, 500.0)
        self.assertIn(solar["kind"], SOLAR_KINDS)
        lunar = backend.ephe.lunar_eclipse(subject.julian_day)
        self.assertIsNotNone(lunar)
        assert lunar is not None
        self.assertTrue(math.isfinite(lunar["time_maximum_jd"]))
        self.assertGreater(lunar["time_maximum_jd"], subject.julian_day)
        self.assertLessEqual(lunar["time_maximum_jd"] - subject.julian_day, 400.0)
        self.assertIn(lunar["kind"], LUNAR_KINDS)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
