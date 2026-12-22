"""Installed per-call return-crossing checks, not full Python 1:1 acceptance.

Exercises ``ephe.solar_crossing`` and ``ephe.lunar_crossing`` through the
installed wheel: the ``solcross_ut``/``mooncross_ut``-equivalent forward
searches for the next solar/lunar return, open-session inheritance,
validation/lifecycle errors and explicit LEB serving. No Python astronomy
engine is imported; the analytical selection is explicitly labeled, not
default LibEphemeris parity. Remaining per-call families (node/heliocentric
crossings, rise/eclipse/occultation/heliacal, tracing, data discovery,
non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import math
from pathlib import Path
import sys
import unittest

from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, real_backend, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheReturnsTests(unittest.TestCase):
    """Shared native boundary serves two real per-call return searches."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_solar_return_bounded_ahead(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        target = subject.sun.abs_pos
        # An on-target seed answers itself (native solcross_ut semantics).
        on_target = backend.ephe.solar_crossing(subject.julian_day, target)
        self.assertTrue(math.isfinite(on_target))
        self.assertGreaterEqual(on_target, subject.julian_day)
        self.assertLessEqual(on_target - subject.julian_day, 370.0)
        # Seeded five days early, the forward search lands near the natal day.
        crossing = backend.ephe.solar_crossing(subject.julian_day - 5.0, target)
        self.assertTrue(math.isfinite(crossing))
        self.assertGreater(crossing, subject.julian_day - 5.0)
        self.assertLess(abs(crossing - subject.julian_day), 2.0)
        # The Sun is back at the natal longitude on the crossing day.
        pos = backend.ephe.calc_ut(crossing, 0)
        delta = abs((pos[0][0] - target + 180.0) % 360.0 - 180.0)
        self.assertLess(delta, 0.05)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_analytical_lunar_return_bounded_ahead(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        target = subject.moon.abs_pos
        # An on-target seed answers itself (native mooncross_ut semantics).
        on_target = backend.ephe.lunar_crossing(subject.julian_day, target)
        self.assertTrue(math.isfinite(on_target))
        self.assertGreaterEqual(on_target, subject.julian_day)
        self.assertLessEqual(on_target - subject.julian_day, 30.0)
        # Seeded five days early, the forward search lands near the natal day.
        crossing = backend.ephe.lunar_crossing(subject.julian_day - 5.0, target)
        self.assertTrue(math.isfinite(crossing))
        self.assertGreater(crossing, subject.julian_day - 5.0)
        self.assertLess(abs(crossing - subject.julian_day), 2.0)
        pos = backend.ephe.calc_ut(crossing, 1)
        delta = abs((pos[0][0] - target + 180.0) % 360.0 - 180.0)
        self.assertLess(delta, 0.05)

    def test_open_session_inheritance(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        target = subject.sun.abs_pos
        tropical = backend.ephe.solar_crossing(subject.julian_day, target)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            if real_backend() == "libephemeris":
                with self.assertRaises(_native.NativeCalculationError) as caught:
                    backend.ephe.solar_crossing(subject.julian_day, target)
                self.assertEqual(caught.exception.args[0], "unsupported_capability")
            else:
                inherited = backend.ephe.solar_crossing(subject.julian_day, target)
            explicit = backend.ephe.solar_crossing(
                subject.julian_day, target,
                zodiac_type="Tropical", perspective_type="Apparent Geocentric",
            )
        # The sidereal search runs in a different frame, so it lands elsewhere.
        if real_backend() == "swisseph":
            self.assertGreater(abs(inherited - tropical), 1.0)
        self.assertAlmostEqual(explicit, tropical, places=9)

    def test_invalid_configuration(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        target = subject.sun.abs_pos
        with self.assertRaises(ValueError) as caught:
            backend.ephe.solar_crossing(subject.julian_day, target, zodiac_type="invalid")
        self.assertIn("Unknown zodiac_type", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            backend.ephe.lunar_crossing(subject.julian_day, target, perspective_type="Topocentric")
        self.assertIn("topo=(lng, lat, alt)", str(caught.exception))
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.solar_crossing(float("nan"), target)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.lunar_crossing(subject.julian_day, float("inf"))
        self.assertEqual(caught.exception.args[0], "invalid_configuration")

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        target = subject.sun.abs_pos
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.solar_crossing(subject.julian_day, target)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.lunar_crossing(subject.julian_day, target)
        backend.ephe.reopen()
        self.assertTrue(math.isfinite(backend.ephe.solar_crossing(subject.julian_day, target)))
        self.assertTrue(math.isfinite(backend.ephe.lunar_crossing(subject.julian_day, target)))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_both(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        seed = subject.julian_day - 1.0
        solar = backend.ephe.solar_crossing(seed, subject.sun.abs_pos)
        lunar = backend.ephe.lunar_crossing(seed, subject.moon.abs_pos)
        self.assertTrue(math.isfinite(solar))
        self.assertGreater(solar, seed)
        self.assertLessEqual(solar - seed, 370.0)
        self.assertTrue(math.isfinite(lunar))
        self.assertGreater(lunar, seed)
        self.assertLessEqual(lunar - seed, 30.0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
