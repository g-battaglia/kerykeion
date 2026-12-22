"""Installed per-call nodes checks, not full Python 1:1 acceptance.

Exercises ``ephe.nodes`` through the installed wheel: the
``nod_aps_ut``-equivalent single-instant read of ascending/descending node
plus perihelion/aphelion longitudes, always served tropically like the
pinned ``PlanetaryNodesFactory._calculate`` (sidereal flag masked out, no
zodiac/perspective arguments). No Python astronomy engine is imported; the
analytical selection is explicitly labeled, not default LibEphemeris
parity. Remaining per-call families (other event searches, tracing, data
discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import math
from pathlib import Path
import sys
import unittest

from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend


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


class PublicEpheNodesTests(unittest.TestCase):
    """Shared native boundary serves one real per-call nodes read."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_serves_mars_mean_with_bounded_fields(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        nodes = backend.ephe.nodes(subject.julian_day, 4)
        self.assertEqual(nodes["body"], 4)
        self.assertEqual(nodes["point"], "Mars")
        self.assertEqual(nodes["method"], "mean")
        for key in ("ascending_longitude", "descending_longitude",
                    "perihelion_longitude", "aphelion_longitude"):
            self.assertTrue(math.isfinite(nodes[key]), key)
            self.assertGreaterEqual(nodes[key], 0.0)
            self.assertLess(nodes[key], 360.0)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_osculating_method_serves(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        nodes = backend.ephe.nodes(subject.julian_day, 4, "osculating")
        self.assertEqual(nodes["method"], "osculating")
        self.assertTrue(math.isfinite(nodes["ascending_longitude"]))

    def test_invalid_configuration(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.nodes(float("nan"), 4)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.nodes(subject.julian_day, 9999)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        self.assertIn("unknown body id", str(caught.exception))
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.nodes(subject.julian_day, 0)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        self.assertIn("Sun has no geocentric", str(caught.exception))
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.nodes(subject.julian_day, 4, "sidereal")
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        self.assertIn("Invalid nodes method", str(caught.exception))

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.nodes(subject.julian_day, 4)
        backend.ephe.reopen()
        nodes = backend.ephe.nodes(subject.julian_day, 4)
        self.assertTrue(math.isfinite(nodes["ascending_longitude"]))

    def test_session_block_does_not_steer_frame(self):
        # Nodes are always served tropically (source masks FLG_SIDEREAL out);
        # an open sidereal session contributes nothing to this operation.
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        plain = backend.ephe.nodes(subject.julian_day, 4)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            inherited = backend.ephe.nodes(subject.julian_day, 4)
        self.assertAlmostEqual(inherited["ascending_longitude"], plain["ascending_longitude"], places=9)
        self.assertAlmostEqual(inherited["perihelion_longitude"], plain["perihelion_longitude"], places=9)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_mars(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        nodes = backend.ephe.nodes(subject.julian_day, 4)
        self.assertEqual(nodes["body"], 4)
        self.assertEqual(nodes["point"], "Mars")
        for key in ("ascending_longitude", "descending_longitude",
                    "perihelion_longitude", "aphelion_longitude"):
            self.assertTrue(math.isfinite(nodes[key]), key)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_leb_unknown_body_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.nodes(subject.julian_day, 9999)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
