"""Installed per-call node/heliocentric-crossing checks, not full Python 1:1 acceptance.

Exercises ``ephe.lunar_node_crossing`` and ``ephe.heliocentric_crossing``
through the installed wheel: the ``mooncross_node_ut``/``helio_cross_ut``
-equivalent forward searches, open-session inheritance (node ignores the
block like the pinned empty-session read, heliocentric inherits it like
the source ``helio_iflag``), validation/lifecycle errors and explicit LEB
serving. No Python astronomy engine is imported; the analytical selection
is explicitly labeled, not default LibEphemeris parity. Remaining
per-call families (rise/eclipse/occultation/heliacal, tracing, data
discovery, non-LEB modes) stay open.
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
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, real_backend, select_real_backend  # noqa: E402
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheNodeHelioTests(unittest.TestCase):
    """Shared native boundary serves node and heliocentric crossing searches."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_node_crossing_bounded_ahead(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        hit = backend.ephe.lunar_node_crossing(subject.julian_day)
        self.assertTrue(math.isfinite(hit["julian_day"]))
        self.assertGreater(hit["julian_day"], subject.julian_day)
        self.assertLessEqual(hit["julian_day"] - subject.julian_day, 28.0)
        self.assertTrue(0.0 <= hit["longitude"] < 360.0)
        # The Moon is back on the ecliptic at the crossing instant.
        pos = backend.ephe.calc_ut(hit["julian_day"], 1)
        self.assertLess(abs(pos[0][1]), 0.5)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_analytical_heliocentric_bounded_ahead(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        # Mars target: the forward search must land within one orbit (~687d).
        crossing = backend.ephe.heliocentric_crossing(subject.julian_day, 4, 0.0)
        self.assertTrue(math.isfinite(crossing))
        self.assertGreater(crossing, subject.julian_day)
        self.assertLessEqual(crossing - subject.julian_day, 720.0)
        # A later seed lands on a later crossing (forward solver monotonicity).
        later = backend.ephe.heliocentric_crossing(crossing + 1.0, 4, 0.0)
        self.assertGreater(later, crossing)

    def test_open_session_inheritance(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        tropical = backend.ephe.heliocentric_crossing(subject.julian_day, 4, 0.0)
        node_plain = backend.ephe.lunar_node_crossing(subject.julian_day)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            if real_backend() == "swisseph":
                helio_inherited = backend.ephe.heliocentric_crossing(subject.julian_day, 4, 0.0)
            else:
                with self.assertRaises(_native.NativeCalculationError) as caught:
                    backend.ephe.heliocentric_crossing(subject.julian_day, 4, 0.0)
                self.assertEqual(caught.exception.args[0], "unsupported_capability")
            helio_explicit = backend.ephe.heliocentric_crossing(
                subject.julian_day, 4, 0.0,
                zodiac_type="Tropical", perspective_type="Apparent Geocentric",
            )
            node_blocked = backend.ephe.lunar_node_crossing(subject.julian_day)
        # The sidereal heliocentric search runs in a different frame, so it lands elsewhere.
        if real_backend() == "swisseph":
            self.assertGreater(abs(helio_inherited - tropical), 1.0)
        self.assertAlmostEqual(helio_explicit, tropical, places=9)
        # Node crossings are zodiac-independent: the block steers nothing.
        self.assertAlmostEqual(node_blocked["julian_day"], node_plain["julian_day"], places=9)

    def test_invalid_configuration(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.lunar_node_crossing(float("nan"))
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(ValueError) as caught:
            backend.ephe.heliocentric_crossing(
                subject.julian_day, 4, 0.0, zodiac_type="invalid")
        self.assertIn("Unknown zodiac_type", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            backend.ephe.heliocentric_crossing(
                subject.julian_day, 4, 0.0, perspective_type="Topocentric")
        self.assertIn("topo=(lng, lat, alt)", str(caught.exception))
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliocentric_crossing(subject.julian_day, 999, 0.0)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.heliocentric_crossing(subject.julian_day, 4, float("inf"))
        self.assertEqual(caught.exception.args[0], "invalid_configuration")

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.lunar_node_crossing(subject.julian_day)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.heliocentric_crossing(subject.julian_day, 4, 0.0)
        backend.ephe.reopen()
        hit = backend.ephe.lunar_node_crossing(subject.julian_day)
        self.assertTrue(math.isfinite(hit["julian_day"]))
        self.assertTrue(math.isfinite(
            backend.ephe.heliocentric_crossing(subject.julian_day, 4, 0.0)))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_both(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        hit = backend.ephe.lunar_node_crossing(subject.julian_day)
        self.assertTrue(math.isfinite(hit["julian_day"]))
        self.assertGreater(hit["julian_day"], subject.julian_day)
        self.assertLessEqual(hit["julian_day"] - subject.julian_day, 28.0)
        helio = backend.ephe.heliocentric_crossing(subject.julian_day, 4, 0.0)
        self.assertTrue(math.isfinite(helio))
        self.assertGreater(helio, subject.julian_day)
        self.assertLessEqual(helio - subject.julian_day, 720.0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
