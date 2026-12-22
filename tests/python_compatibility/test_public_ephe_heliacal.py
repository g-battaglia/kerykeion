"""Installed per-call heliacal checks, not full Python 1:1 acceptance.

Exercises ``ephe.heliacal`` through the installed wheel: the forward
default-flag visibility search (``heliacal_ut``-equivalent) with no
session inheritance (the pinned factory searches inside a path-only
session), validation/lifecycle errors and explicit LEB serving. No Python
astronomy engine is imported; the analytical selection is explicitly
labeled, not default LibEphemeris parity. Remaining per-call families
(tracing, data discovery, non-LEB modes) stay open.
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
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)

# 2024-01-01 00:00 UT: a Venus heliacal rising stands ahead over Rome;
# the same anchor proves Some on the sealed LEB side.
JD_2024 = 2460310.5
VENUS = "Venus"
RISING = 1
ROME_LAT = 41.9
ROME_LON = 12.5

# Source EVENT_TYPE_LABELS values, lowercase unlike the occultation set.
HELIACAL_EVENTS = {"heliacal_rising", "heliacal_setting", "evening_first", "morning_last"}


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheHeliacalTests(unittest.TestCase):
    """Shared native boundary serves heliacal visibility searches."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_rising_bounded_ahead(self):
        hit = backend.ephe.heliacal(JD_2024, VENUS, RISING, ROME_LAT, ROME_LON)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["julian_day"]))
        self.assertGreater(hit["julian_day"], JD_2024)
        self.assertLessEqual(hit["julian_day"] - JD_2024, 800.0)
        self.assertEqual(hit["event"], "heliacal_rising")
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_open_session_steers_nothing(self):
        plain = backend.ephe.heliacal(JD_2024, VENUS, RISING, ROME_LAT, ROME_LON)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            blocked = backend.ephe.heliacal(JD_2024, VENUS, RISING, ROME_LAT, ROME_LON)
        # Heliacal searches take no session flags: the block steers nothing.
        self.assertEqual(blocked, plain)

    def test_invalid_configuration(self):
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliacal(float("nan"), VENUS, RISING, ROME_LAT, ROME_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliacal(JD_2024, "   ", RISING, ROME_LAT, ROME_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliacal(JD_2024, VENUS, 9, ROME_LAT, ROME_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliacal(JD_2024, VENUS, RISING, 91.0, ROME_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliacal(JD_2024, VENUS, RISING, ROME_LAT, 181.0)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliacal(
                JD_2024, VENUS, RISING, ROME_LAT, ROME_LON, atmo=(1.0, 2.0, 3.0)
            )
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliacal(
                JD_2024, VENUS, RISING, ROME_LAT, ROME_LON, observer=(1.0,) * 5
            )
        self.assertEqual(caught.exception.args[0], "invalid_configuration")

    def test_closed_handle_refuses(self):
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.heliacal(JD_2024, VENUS, RISING, ROME_LAT, ROME_LON)
        backend.ephe.reopen()
        hit = backend.ephe.heliacal(JD_2024, VENUS, RISING, ROME_LAT, ROME_LON)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["julian_day"]))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        backend.ephe.select_leb(LEB_FILE)
        hit = backend.ephe.heliacal(JD_2024, VENUS, RISING, ROME_LAT, ROME_LON)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["julian_day"]))
        self.assertGreater(hit["julian_day"], JD_2024)
        self.assertLessEqual(hit["julian_day"] - JD_2024, 800.0)
        self.assertEqual(hit["event"], "heliacal_rising")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
