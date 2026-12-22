"""Installed public eclipse-factory checks, not full Python 1:1 acceptance.

Exercises ``EclipseFactory.search_global`` / ``search_from_location``
through the installed wheel: source-exact signatures/defaults,
validation order and error texts, count guards, forward scans over the
shared per-call eclipse operations, kind-label mapping, global lunar
magnitudes, guarded Saros/gamma/duration enrichment, zodiac
sign/degree enrichment with sidereal shift, closed-handle lifecycle
and explicit LEB serving. No Python astronomy engine is imported;
the analytical selection is explicitly labeled, not default
LibEphemeris parity. Remaining families (occultation/heliacal
factories, tracing, data discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import inspect
import math
import re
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
import kerykeion  # noqa: E402
from kerykeion import EclipseFactory, _native  # noqa: E402
from kerykeion.eclipses import (  # noqa: E402
    EclipseSearchResultModel,
    LunarEclipseModel,
    SolarEclipseModel,
)
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)

ROME_LAT = 41.9
ROME_LNG = 12.5

SOLAR_KINDS = {"total", "annular-total", "annular", "partial", "unknown"}
LUNAR_KINDS = {"total", "partial", "penumbral", "unknown"}
ISO_STAMP = re.compile(r"^-?\d{4,}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$")


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEclipseFactoryTests(unittest.TestCase):
    """Public eclipse ingress scans through the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_export_surface_and_signatures(self):
        self.assertIs(kerykeion.EclipseFactory, EclipseFactory)
        self.assertIn("EclipseFactory", kerykeion.__all__)
        self.assertEqual(
            inspect.signature(EclipseFactory.search_from_location).parameters["count"].default, 5
        )
        self.assertEqual(
            inspect.signature(EclipseFactory.search_global).parameters["count"].default, 10
        )
        for entry in (EclipseFactory.search_from_location, EclipseFactory.search_global):
            params = inspect.signature(entry).parameters
            self.assertEqual(params["zodiac_type"].default, "Tropical")
            self.assertIsNone(params["sidereal_mode"].default)
            self.assertIsNone(params["start_year"].default)

    def test_global_search_shape(self):
        result = EclipseFactory.search_global(start_year=2026, count=2)
        self.assertIsInstance(result, EclipseSearchResultModel)
        self.assertIsNone(result.latitude)
        self.assertIsNone(result.longitude)
        self.assertEqual(len(result.solar_eclipses), 2)
        self.assertEqual(len(result.lunar_eclipses), 2)
        for event in (*result.solar_eclipses, *result.lunar_eclipses):
            self.assertTrue(math.isfinite(event.maximum_jd))
            self.assertRegex(event.datestamp, ISO_STAMP)
            self.assertTrue(0.0 <= event.ecliptic_longitude < 360.0)
            self.assertIn(event.sign_num, range(12))
            self.assertTrue(0.0 <= event.degree < 30.0)
            self.assertIsNone(event.inex)
        for event in result.solar_eclipses:
            self.assertIsInstance(event, SolarEclipseModel)
            self.assertIn(event.type, SOLAR_KINDS)
            self.assertIsNone(event.magnitude)
            self.assertIsNone(event.obscuration)
        for event in result.lunar_eclipses:
            self.assertIsInstance(event, LunarEclipseModel)
            self.assertIn(event.type, LUNAR_KINDS)
        solar_jds = [event.maximum_jd for event in result.solar_eclipses]
        lunar_jds = [event.maximum_jd for event in result.lunar_eclipses]
        self.assertEqual(solar_jds, sorted(solar_jds))
        self.assertEqual(lunar_jds, sorted(lunar_jds))

    def test_global_agrees_with_per_call_searches(self):
        seed_jd = backend.ephe.julday(2026, 1, 1, 0.0, backend.ephe.GREG_CAL)
        result = EclipseFactory.search_global(start_year=2026, count=1)
        # Compare the same raw requested-source operation used by the factory;
        # the neutral convenience method retains its owner's Moshier selection.
        with backend.ephemeris_session():
            solar_flag, solar_times = backend.ephe.sol_eclipse_when_glob(seed_jd)
            lunar_flag, lunar_times = backend.ephe.lun_eclipse_when(seed_jd)
        self.assertNotEqual(solar_flag, 0)
        self.assertNotEqual(lunar_flag, 0)
        self.assertAlmostEqual(
            result.solar_eclipses[0].maximum_jd, solar_times[0], places=9
        )
        self.assertAlmostEqual(
            result.lunar_eclipses[0].maximum_jd, lunar_times[0], places=9
        )
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_global_lunar_magnitudes_populated(self):
        result = EclipseFactory.search_global(start_year=2026, count=2)
        for event in result.lunar_eclipses:
            self.assertTrue(math.isfinite(event.magnitude_umbral))
            self.assertTrue(math.isfinite(event.magnitude_penumbral))

    def test_local_search_shape(self):
        result = EclipseFactory.search_from_location(
            lat=ROME_LAT, lng=ROME_LNG, start_year=2026, count=2
        )
        self.assertEqual(result.latitude, ROME_LAT)
        self.assertEqual(result.longitude, ROME_LNG)
        self.assertEqual(len(result.solar_eclipses), 2)
        self.assertEqual(len(result.lunar_eclipses), 2)
        for event in result.solar_eclipses:
            self.assertIn(event.type, SOLAR_KINDS)
            self.assertTrue(math.isfinite(event.magnitude))
            self.assertTrue(math.isfinite(event.obscuration))
            self.assertTrue(math.isfinite(event.sun_altitude))
            # Gamma/duration are global central-line properties: never local.
            self.assertIsNone(event.gamma)
            self.assertIsNone(event.duration_minutes)
        for event in result.lunar_eclipses:
            self.assertIn(event.type, LUNAR_KINDS)
            self.assertTrue(math.isfinite(event.magnitude_umbral))
            self.assertTrue(math.isfinite(event.magnitude_penumbral))

    def test_sidereal_block_keeps_times_shifts_longitudes(self):
        tropical = EclipseFactory.search_global(start_year=2026, count=1)
        sidereal = EclipseFactory.search_global(
            start_year=2026, count=1, zodiac_type="Sidereal", sidereal_mode="LAHIRI"
        )
        self.assertAlmostEqual(
            sidereal.solar_eclipses[0].maximum_jd,
            tropical.solar_eclipses[0].maximum_jd,
            places=9,
        )
        self.assertAlmostEqual(
            sidereal.lunar_eclipses[0].maximum_jd,
            tropical.lunar_eclipses[0].maximum_jd,
            places=9,
        )
        # The ~24-degree ayanamsha must move the reported longitudes.
        self.assertGreater(
            abs(
                sidereal.solar_eclipses[0].ecliptic_longitude
                - tropical.solar_eclipses[0].ecliptic_longitude
            ),
            20.0,
        )

    def test_validation_order_and_texts(self):
        with self.assertRaises(KerykeionException):
            EclipseFactory.search_from_location(lat=100.0, lng=ROME_LNG, start_year=2026)
        with self.assertRaises(KerykeionException):
            EclipseFactory.search_from_location(lat=ROME_LAT, lng=200.0, start_year=2026)
        with self.assertRaises(KerykeionException):
            EclipseFactory.search_global(start_year=2026, zodiac_type="Weird")
        with self.assertRaises(KerykeionException):
            EclipseFactory.search_global(start_year=2026, zodiac_type="Sidereal")
        with self.assertRaises(KerykeionException) as caught:
            EclipseFactory.search_global(
                start_year=2026, zodiac_type="Sidereal", sidereal_mode="USER"
            )
        self.assertIn("EclipseFactory does not accept", str(caught.exception))
        with self.assertRaises(KerykeionException):
            EclipseFactory.search_global(
                start_year=2026, zodiac_type="Sidereal", sidereal_mode="NOPE"
            )
        with self.assertRaises(ValueError):
            EclipseFactory.search_global(start_year=2026, count=-1)
        with self.assertRaises(ValueError):
            EclipseFactory.search_global(start_year=2026, count=1001)
        empty = EclipseFactory.search_global(start_year=2026, count=0)
        self.assertEqual(empty.solar_eclipses, [])
        self.assertEqual(empty.lunar_eclipses, [])

    def test_new_per_call_enrichment_operations(self):
        seed_jd = backend.ephe.julday(2026, 1, 1, 0.0, backend.ephe.GREG_CAL)
        lunar_hit = backend.ephe.lunar_eclipse(seed_jd)
        self.assertIsNotNone(lunar_hit)
        assert lunar_hit is not None
        umbral, penumbral = backend.ephe.lunar_eclipse_magnitudes(lunar_hit["time_maximum_jd"])
        self.assertTrue(math.isfinite(umbral))
        self.assertTrue(math.isfinite(penumbral))
        solar_hit = backend.ephe.solar_eclipse(seed_jd)
        self.assertIsNotNone(solar_hit)
        assert solar_hit is not None
        for value in (
            backend.ephe.solar_eclipse_saros(solar_hit["time_maximum_jd"]),
            backend.ephe.lunar_eclipse_saros(lunar_hit["time_maximum_jd"]),
        ):
            self.assertTrue(value is None or (isinstance(value, int) and value > 0))
        for value in (
            backend.ephe.solar_eclipse_gamma(solar_hit["time_maximum_jd"]),
            backend.ephe.solar_eclipse_duration_minutes(solar_hit["time_maximum_jd"]),
        ):
            self.assertTrue(value is None or math.isfinite(value))
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.lunar_eclipse_magnitudes(float("nan"))

    def test_closed_handle_refuses(self):
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            EclipseFactory.search_global(start_year=2026, count=1)
        with self.assertRaises(backend.EpheSessionClosedError):
            EclipseFactory.search_from_location(
                lat=ROME_LAT, lng=ROME_LNG, start_year=2026, count=1
            )
        backend.ephe.reopen()
        result = EclipseFactory.search_global(start_year=2026, count=1)
        self.assertEqual(len(result.solar_eclipses), 1)
        self.assertEqual(len(result.lunar_eclipses), 1)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        backend.ephe.select_leb(LEB_FILE)
        result = EclipseFactory.search_global(start_year=2026, count=1)
        self.assertEqual(len(result.solar_eclipses), 1)
        self.assertEqual(len(result.lunar_eclipses), 1)
        self.assertIn(result.solar_eclipses[0].type, SOLAR_KINDS)
        self.assertIn(result.lunar_eclipses[0].type, LUNAR_KINDS)
        self.assertTrue(math.isfinite(result.lunar_eclipses[0].magnitude_umbral))
        local = EclipseFactory.search_from_location(
            lat=ROME_LAT, lng=ROME_LNG, start_year=2026, count=1
        )
        self.assertEqual(len(local.solar_eclipses), 1)
        self.assertEqual(len(local.lunar_eclipses), 1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
