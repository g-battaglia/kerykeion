"""Installed native equatorial/twilight/sect boundary regressions.

No Python astronomy is imported. The analytical backend is explicitly selected;
optional --leb-file repeats acquisition checks with real supplied LEB data, not
cross-engine agreement or scientific acceptance. No reference vectors persist.
"""

import argparse
import importlib.abc
import math
import os
import sys
import unittest

from failures import expect_public_failure
from pathlib import Path


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """Reject a hidden alternate astronomy executor at import time."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.moon_phase_details.utils import equatorial_to_horizontal  # noqa: E402

JD = 2461188.5
LEB_FILE = os.environ.get("KERYKEION_LEB_FILE")
if LEB_FILE:
    LEB_FILE = str(Path(LEB_FILE).resolve(strict=True))


class PublicHorizonTests(unittest.TestCase):
    """Acquisition, configuration, lifecycle and geometric boundary contracts."""

    def setUp(self):
        if not hasattr(_native, "native_swiss_version"):
            self.skipTest("requires installed native Swiss support")
        backend.ephe.select_analytical()

    def test_equatorial_actual_acquisition(self):
        result = backend.ephe.equatorial(JD, 0)
        self.assertEqual(set(result), {"right_ascension", "declination"})
        self.assertTrue(all(math.isfinite(value) for value in result.values()))
        self.assertTrue(0.0 <= result["right_ascension"] < 360.0)
        self.assertTrue(-90.0 <= result["declination"] <= 90.0)
        position, _ = backend.ephe.calc_ut(JD, 0, 258 | backend.ephe.FLG_EQUATORIAL)
        self.assertEqual((result["right_ascension"], result["declination"]), position[:2])

    def test_equatorial_config_inheritance_and_explicit_override(self):
        tropical = backend.ephe.equatorial(JD, 1)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            self.assertEqual(backend.ephe.equatorial(JD, 1), tropical)
        observer = (12.5, 41.9, 100.0)
        direct = backend.ephe.equatorial(JD, 1, perspective_type="Topocentric", topo=observer)
        with backend.ephemeris_session(perspective_type="Topocentric", topo=observer):
            self.assertEqual(backend.ephe.equatorial(JD, 1), direct)
            self.assertEqual(backend.ephe.equatorial(JD, 1, perspective_type="Apparent Geocentric"), tropical)
        self.assertNotEqual(direct, tropical)

    def test_equatorial_invalid_configuration(self):
        for jd, body in ((float("nan"), 0), (JD, 99999)):
            with self.subTest(jd=jd, body=body), expect_public_failure(self, _native.NativeCalculationError):
                backend.ephe.equatorial(jd, body)
        with expect_public_failure(self, _native.NativeCalculationError):
            backend.ephe.equatorial(JD, 0, perspective_type="Topocentric")
        with expect_public_failure(self, ValueError):
            backend.ephe.equatorial(JD, 0, perspective_type="bogus")

    def test_twilight_order_and_raw_event_values(self):
        answers = {}
        flags = 4 if backend.ephe.selected_backend == "analytical" else 2
        for kind, depression in (("civil", 1024), ("nautical", 2048), ("astronomical", 4096)):
            for rising in (True, False):
                value = backend.ephe.twilight_crossing(JD, kind, rising, 41.9, 12.5)
                self.assertIsNotNone(value)
                self.assertGreater(value, JD)
                self.assertLess(value, JD + 1.0)
                event = (1 if rising else 2) | depression
                status, times = backend.ephe.rise_trans(JD, 0, event, (12.5, 41.9, 0.0), 0.0, 0.0, flags)
                self.assertEqual(status, 0)
                self.assertEqual(value, times[0])
                answers[kind, rising] = value
        self.assertLess(answers["astronomical", True], answers["nautical", True])
        self.assertLess(answers["nautical", True], answers["civil", True])
        self.assertLess(answers["civil", False], answers["nautical", False])
        self.assertLess(answers["nautical", False], answers["astronomical", False])
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            self.assertEqual(backend.ephe.twilight_crossing(JD, "civil", True, 41.9, 12.5), answers["civil", True])

    def test_twilight_polar_absence_and_invalid_inputs(self):
        for rising in (True, False):
            self.assertIsNone(backend.ephe.twilight_crossing(2461212.5, "civil", rising, 89.0, 0.0))
        for args in (
            (float("inf"), "civil", True, 0.0, 0.0),
            (JD, "bogus", True, 0.0, 0.0),
            (JD, "civil", True, 91.0, 0.0),
            (JD, "civil", True, 0.0, float("nan")),
        ):
            with self.subTest(args=args), expect_public_failure(self, _native.NativeCalculationError):
                backend.ephe.twilight_crossing(*args)

    def test_public_horizontal_cardinals_and_zenith(self):
        jd = 2451545.0
        meridian_ra = 280.46061837
        altitude, azimuth = equatorial_to_horizontal(meridian_ra, 20.0, jd, 45.0, 0.0)
        self.assertAlmostEqual(altitude, 65.0, places=10)
        self.assertAlmostEqual(azimuth, 180.0, places=10)
        zenith = equatorial_to_horizontal(meridian_ra, 0.0, jd, 0.0, 0.0)
        self.assertEqual(zenith, (90.0, 0.0))

    def test_exact_orb_preserves_tiny_signed_differences(self):
        if LEB_FILE is None:
            self.skipTest("explicit --leb-file required")
        from kerykeion.aspects.utils import get_aspect_from_two_points
        settings = [{"name": "conjunction", "degree": 0, "orb": 0}]
        backend.ephe.select_leb(LEB_FILE)
        self.assertEqual(backend.ephe.difdeg2n(1e-15, 0.0), 1e-15)
        self.assertEqual(backend.ephe.difdeg2n(0.0, 1e-15), 0.0)
        self.assertFalse(get_aspect_from_two_points(settings, 1e-15, 0.0)["verdict"])
        self.assertTrue(get_aspect_from_two_points(settings, 0.0, 1e-15)["verdict"])
        self.assertEqual(backend.ephe.difdeg2n(180.0, 0.0), -180.0)
        # Lib retains the sign of exact negative zero, not just its magnitude.
        self.assertEqual(backend.ephe.difdeg2n(-0.0, 0.0).hex(), '-0x0.0p+0')
        self.assertTrue(math.isnan(backend.ephe.difdeg2n(float("inf"), 0.0)))
        if hasattr(_native, "native_swiss_version"):
            backend.ephe.select_analytical()
            self.assertEqual(backend.ephe.difdeg2n(1e-15, 0.0), 0.0)
            self.assertTrue(get_aspect_from_two_points(settings, 1e-15, 0.0)["verdict"])

    def test_sect_sun_altitude_and_invalid_height(self):
        value = backend.ephe.sun_altitude(JD, 41.9, 12.5)
        self.assertTrue(math.isfinite(value))
        position, _ = backend.ephe.calc_ut(JD, 0, 258)
        _, altitude, _ = backend.ephe.azalt(JD, 0, (12.5, 41.9, 0.0), 0.0, 0.0, (position[0], 0.0, 1.0))
        self.assertEqual(value, altitude)
        self.assertTrue(-90.0 <= value <= 90.0)
        with expect_public_failure(self, _native.NativeCalculationError):
            backend.ephe.sun_altitude(JD, 41.9, 12.5, float("nan"))

    def test_closed_refusal_and_reopen(self):
        before = backend.ephe.equatorial(JD, 0)
        backend.ephe.close()
        for operation in (
            lambda: backend.ephe.equatorial(JD, 0),
            lambda: backend.ephe.twilight_crossing(JD, "civil", True, 41.9, 12.5),
            lambda: backend.ephe.sun_altitude(JD, 41.9, 12.5),
        ):
            with expect_public_failure(self, backend.EpheSessionClosedError):
                operation()
        # Pure geometry has no session lifecycle.
        self.assertEqual(equatorial_to_horizontal(280.46061837, 0.0, 2451545.0, 0.0, 0.0), (90.0, 0.0))
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.equatorial(JD, 0), before)


class LebHorizonTests(PublicHorizonTests):
    """Repeat ready native operation contracts with an explicitly supplied image."""

    def setUp(self):
        if LEB_FILE is None:
            self.skipTest("explicit --leb-file required")
        backend.ephe.select_leb(LEB_FILE)



if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--leb-file")
    args, remainder = parser.parse_known_args()
    if args.leb_file:
        LEB_FILE = str(Path(args.leb_file).resolve(strict=True))
    unittest.main(argv=[sys.argv[0], *remainder])
