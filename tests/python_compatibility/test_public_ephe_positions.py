"""Installed per-call single-body position checks, not full Python 1:1 acceptance.

Exercises ``ephe.calc_ut`` through the installed wheel: real analytical
positions agreeing with the factory subject cast at the same instant, open-
session inheritance, validation/lifecycle errors and explicit LEB serving.
No Python astronomy engine is imported; the analytical selection is
explicitly labeled, not default LibEphemeris parity. Remaining per-call
families (stars, events, tracing, data discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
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
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from position_sdk_support import LEB_FILE as DEFAULT_LEB_FILE, SWISS_PATH, assert_sdk_position, sdk_positions  # noqa: E402

LEB_FILE = DEFAULT_LEB_FILE


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEphePositionsTests(unittest.TestCase):
    """Shared native boundary serves one real per-call body position."""

    def setUp(self):
        backend.ephe.select_analytical()

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_sun_matches_subject_point(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        pos = backend.ephe.calc_ut(subject.julian_day, 0)
        self.assertAlmostEqual(pos[0][0], subject.sun.abs_pos, places=9)
        self.assertAlmostEqual(pos[0][3], subject.sun.speed, places=9)
        self.assertTrue(math.isfinite(pos[0][1]))
        self.assertTrue(math.isfinite(pos[0][2]))
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_moon_position_finite(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        pos = backend.ephe.calc_ut(subject.julian_day, 1)
        self.assertAlmostEqual(pos[0][0], subject.moon.abs_pos, places=9)
        self.assertAlmostEqual(pos[0][3], subject.moon.speed, places=9)
        self.assertIs(type(pos), tuple)
        self.assertIs(type(pos[0]), tuple)
        self.assertEqual(len(pos[0]), 6)
        self.assertTrue(all(math.isfinite(word) for word in pos[0]))

    def test_open_session_inheritance(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        tropical = backend.ephe.calc_ut(subject.julian_day, 0)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            inherited = backend.ephe.calc_ut(subject.julian_day, 0)
            explicit = backend.ephe.calc_ut(
                subject.julian_day, 0,
                zodiac_type="Tropical", perspective_type="Apparent Geocentric",
            )
        # The sidereal longitude rides the ayanamsa (~24 deg off tropical here).
        self.assertNotAlmostEqual(inherited[0][0], tropical[0][0], places=0)
        self.assertAlmostEqual(explicit[0][0], tropical[0][0], places=9)

    def test_invalid_configuration(self):
        backend.ephe.set_ephe_path(SWISS_PATH)
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with self.assertRaises(ValueError) as caught:
            backend.ephe.calc_ut(subject.julian_day, 0, zodiac_type="invalid")
        self.assertIn("Unknown zodiac_type", str(caught.exception))
        day = subject.julian_day
        requests = [(0, 258 | backend.ephe.FLG_TOPOCTR, None), (9999, 258, None)]
        # This fixture explicitly selects the optional Swiss analytical owner, even
        # when the package's import-time facade is LibEphemeris.
        expected = sdk_positions(day, requests, analytical=True, engine="swisseph")
        assert_sdk_position(self, expected[requests[0]],
                            lambda: backend.ephe.calc_ut(day, 0, perspective_type="Topocentric"))
        assert_sdk_position(self, expected[requests[1]],
                            lambda: backend.ephe.calc_ut(day, 9999))

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.calc_ut(subject.julian_day, 0)
        backend.ephe.reopen()
        pos = backend.ephe.calc_ut(subject.julian_day, 0)
        self.assertTrue(math.isfinite(pos[0][0]))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_positions(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        pos = backend.ephe.calc_ut(subject.julian_day, 0)
        self.assertTrue(math.isfinite(pos[0][0]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
