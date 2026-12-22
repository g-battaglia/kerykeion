"""Installed per-call local-eclipse checks, not full Python 1:1 acceptance.

Exercises ``ephe.solar_eclipse_local`` / ``ephe.lunar_eclipse_local``
through the installed wheel: the observer-based forward any-type searches
(``sol_eclipse_when_loc`` / ``lun_eclipse_when_loc``-equivalent) with the
observer in explicit arguments and no session inheritance (local shadow
geometry takes no flags), validation/lifecycle errors and explicit LEB
serving. No Python astronomy engine is imported; the analytical selection
is explicitly labeled, not default LibEphemeris parity. Remaining
per-call families (occultation/heliacal, tracing, data discovery,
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
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE", str(Path.home() / ".libephemeris/leb/base_core.leb2"))

# 2024-01-01 00:00 UT: a 2024 solar and a 2024 lunar eclipse stand ahead
# for the Greenwich observer (same anchor as the native local-eclipse
# conformance arm, which proves Some on both Swiss engines).
JD_2024 = 2460310.5
GREENWICH_LAT = 51.5
GREENWICH_LON = 0.0

SOLAR_KINDS = {"total", "hybrid", "annular", "partial", "other"}
LUNAR_KINDS = {"total", "partial", "penumbral", "other"}


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheLocalEclipseTests(unittest.TestCase):
    """Shared native boundary serves local solar/lunar eclipse searches."""

    def setUp(self):
        backend.ephe.select_analytical()

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_analytical_solar_local_bounded_ahead(self):
        hit = backend.ephe.solar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))
        self.assertGreater(hit["time_maximum_jd"], JD_2024)
        self.assertLessEqual(hit["time_maximum_jd"] - JD_2024, 500.0)
        self.assertIn(hit["kind"], SOLAR_KINDS)
        self.assertTrue(math.isfinite(hit["magnitude"]))
        self.assertGreaterEqual(hit["magnitude"], 0.0)
        self.assertTrue(math.isfinite(hit["obscuration"]))
        self.assertGreaterEqual(hit["obscuration"], 0.0)
        self.assertTrue(math.isfinite(hit["sun_altitude"]))
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_analytical_lunar_local_bounded_ahead(self):
        hit = backend.ephe.lunar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))
        self.assertGreater(hit["time_maximum_jd"], JD_2024)
        self.assertLessEqual(hit["time_maximum_jd"] - JD_2024, 400.0)
        self.assertIn(hit["kind"], LUNAR_KINDS)
        self.assertTrue(math.isfinite(hit["magnitude_umbral"]))
        self.assertTrue(math.isfinite(hit["magnitude_penumbral"]))

    def test_open_session_steers_nothing(self):
        plain_solar = backend.ephe.solar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        plain_lunar = backend.ephe.lunar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            blocked_solar = backend.ephe.solar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
            blocked_lunar = backend.ephe.lunar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        # Local shadow geometry takes no session flags: the block steers nothing.
        for plain, blocked in ((plain_solar, blocked_solar), (plain_lunar, blocked_lunar)):
            if plain is None or blocked is None:
                self.assertIsNone(plain)
                self.assertIsNone(blocked)
            else:
                keys = [key for key in plain.keys() if key != "kind"]
                for key in keys:
                    self.assertAlmostEqual(blocked[key], plain[key], places=9)
                self.assertEqual(blocked["kind"], plain["kind"])

    def test_invalid_configuration(self):
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.solar_eclipse_local(float("nan"), GREENWICH_LAT, GREENWICH_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.lunar_eclipse_local(JD_2024, float("nan"), GREENWICH_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.solar_eclipse_local(JD_2024, 91.0, GREENWICH_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.lunar_eclipse_local(JD_2024, GREENWICH_LAT, 181.0)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")

    def test_closed_handle_refuses(self):
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.solar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.lunar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        backend.ephe.reopen()
        hit = backend.ephe.solar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        backend.ephe.select_leb(LEB_FILE)
        solar = backend.ephe.solar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        self.assertIsNotNone(solar)
        assert solar is not None
        self.assertTrue(math.isfinite(solar["time_maximum_jd"]))
        self.assertGreater(solar["time_maximum_jd"], JD_2024)
        self.assertLessEqual(solar["time_maximum_jd"] - JD_2024, 500.0)
        self.assertIn(solar["kind"], SOLAR_KINDS)
        lunar = backend.ephe.lunar_eclipse_local(JD_2024, GREENWICH_LAT, GREENWICH_LON)
        self.assertIsNotNone(lunar)
        assert lunar is not None
        self.assertTrue(math.isfinite(lunar["time_maximum_jd"]))
        self.assertGreater(lunar["time_maximum_jd"], JD_2024)
        self.assertLessEqual(lunar["time_maximum_jd"] - JD_2024, 400.0)
        self.assertIn(lunar["kind"], LUNAR_KINDS)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
