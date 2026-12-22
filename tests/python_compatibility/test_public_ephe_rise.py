"""Installed per-call rise/set/transit checks, not full Python 1:1 acceptance.

Exercises ``ephe.rise_set`` through the installed wheel: the
``rise_trans``-equivalent horizon search (apparent upper limb under the
source standard atmosphere) plus the pure hour-angle meridian transit,
with no session inheritance (the observer travels in the explicit
arguments), validation/lifecycle errors and explicit LEB serving. No
Python astronomy engine is imported; the analytical selection is
explicitly labeled, not default LibEphemeris parity. Remaining per-call
families (eclipse/occultation/heliacal, tracing, data discovery,
non-LEB modes) stay open.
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


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=ROME_LNG, lat=ROME_LAT, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheRiseTests(unittest.TestCase):
    """Shared native boundary serves horizon rise/set/transit searches."""

    def setUp(self):
        backend.ephe.select_analytical()

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_analytical_sun_rise_set_bounded_ahead(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        hit = backend.ephe.rise_set(subject.julian_day, 0, ROME_LAT, ROME_LNG)
        self.assertEqual(hit["body"], 0)
        self.assertEqual(hit["point"], "Sun")
        for key in ("rise_jd", "set_jd"):
            self.assertTrue(math.isfinite(hit[key]), key)
            self.assertGreater(hit[key], subject.julian_day)
            self.assertLessEqual(hit[key] - subject.julian_day, 2.0)
        # Culmination is a pure hour-angle search: present daily at mid latitudes.
        if hit["transit_jd"] is not None:
            self.assertTrue(math.isfinite(hit["transit_jd"]))
            self.assertGreater(hit["transit_jd"], subject.julian_day)
            self.assertLessEqual(hit["transit_jd"] - subject.julian_day, 2.0)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_analytical_moon_rise_set_bounded_ahead(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        hit = backend.ephe.rise_set(subject.julian_day, 1, ROME_LAT, ROME_LNG)
        self.assertEqual(hit["body"], 1)
        self.assertEqual(hit["point"], "Moon")
        for key in ("rise_jd", "set_jd"):
            self.assertTrue(math.isfinite(hit[key]), key)
            self.assertGreater(hit[key], subject.julian_day)
            self.assertLessEqual(hit[key] - subject.julian_day, 2.0)

    def test_open_session_steers_nothing(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        plain = backend.ephe.rise_set(subject.julian_day, 0, ROME_LAT, ROME_LNG)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            blocked = backend.ephe.rise_set(subject.julian_day, 0, ROME_LAT, ROME_LNG)
        # Horizon geometry reads take no session flags: the block steers nothing.
        for key in ("rise_jd", "set_jd", "transit_jd"):
            if plain[key] is None or blocked[key] is None:
                self.assertIsNone(plain[key])
                self.assertIsNone(blocked[key])
            else:
                self.assertAlmostEqual(blocked[key], plain[key], places=9)

    def test_invalid_configuration(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.rise_set(float("nan"), 0, ROME_LAT, ROME_LNG)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.rise_set(subject.julian_day, 999, ROME_LAT, ROME_LNG)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.rise_set(subject.julian_day, 0, 100.0, ROME_LNG)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.rise_set(subject.julian_day, 0, ROME_LAT, float("inf"))
        self.assertEqual(caught.exception.args[0], "invalid_configuration")

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.rise_set(subject.julian_day, 0, ROME_LAT, ROME_LNG)
        backend.ephe.reopen()
        hit = backend.ephe.rise_set(subject.julian_day, 0, ROME_LAT, ROME_LNG)
        self.assertTrue(math.isfinite(hit["rise_jd"]))
        self.assertTrue(math.isfinite(hit["set_jd"]))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        hit = backend.ephe.rise_set(subject.julian_day, 0, ROME_LAT, ROME_LNG)
        self.assertTrue(math.isfinite(hit["rise_jd"]))
        self.assertGreater(hit["rise_jd"], subject.julian_day)
        self.assertLessEqual(hit["rise_jd"] - subject.julian_day, 2.0)
        self.assertTrue(math.isfinite(hit["set_jd"]))
        self.assertGreater(hit["set_jd"], subject.julian_day)
        self.assertLessEqual(hit["set_jd"] - subject.julian_day, 2.0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
