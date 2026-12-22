"""Installed public retrograde-station checks, not full Python 1:1 acceptance.

Exercises ``RetrogradeStationFactory.from_iso_range`` / ``from_julian_day``
plus ``retrograde_periods_from_iso_range`` /
``retrograde_periods_from_julian_day`` through the installed wheel:
source-exact signatures/defaults, validation order and error texts, planet
subset/empty/inverted contracts, forward scans over the shared per-call
``calc_ut`` speeds with the weekly-bracket plus bisection solver, genuine
zero-speed filtering, chronological ordering, ISO datestamps, sign
enrichment, sidereal time-invariance with sign shift, clipped retrograde
periods, closed-handle lifecycle and explicit LEB serving. No Python
astronomy engine is imported; the analytical selection is explicitly
labeled, not default LibEphemeris parity. Remaining families (ingresses,
nodes, mundane aspects, transits) stay open.
"""

import argparse
import importlib.abc
import inspect
import math
import re
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest

from failures import expect_public_failure
from unittest.mock import patch

from pydantic import ValidationError


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
from kerykeion import RetrogradeStationFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, real_backend, select_real_backend
from kerykeion.retrograde_stations.factory import (  # noqa: E402
    RetrogradePeriodModel,
    RetrogradePeriodsCollectionModel,
    RetrogradeStationsCollectionModel,
    StationModel,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)
ISO_STAMP = re.compile(r"^-?\d{4,}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$")

PLANET_IDS = {
    "Mercury": 2,
    "Venus": 3,
    "Mars": 4,
    "Jupiter": 5,
    "Saturn": 6,
    "Uranus": 7,
    "Neptune": 8,
    "Pluto": 9,
    "Chiron": 15,
}


def leb_available():
    return Path(LEB_FILE).is_file()


def speed(jd, body):
    return float(backend.ephe.calc_ut(jd, body, 258)[0][3])


class PublicStationTests(unittest.TestCase):
    """Public station ingress scans through the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_export_surface_and_signatures(self):
        self.assertIs(kerykeion.RetrogradeStationFactory, RetrogradeStationFactory)
        self.assertIn("RetrogradeStationFactory", kerykeion.__all__)
        for entry in (
            RetrogradeStationFactory.from_iso_range,
            RetrogradeStationFactory.from_julian_day,
            RetrogradeStationFactory.retrograde_periods_from_iso_range,
            RetrogradeStationFactory.retrograde_periods_from_julian_day,
        ):
            params = inspect.signature(entry).parameters
            self.assertIsNone(params["planets"].default)
            self.assertEqual(params["zodiac_type"].default, "Tropical")
            self.assertIsNone(params["sidereal_mode"].default)
        # Lazy schema homes resolve to the landed models.
        from kerykeion.schemas import StationModel as LazySingle
        from kerykeion.schemas import RetrogradeStationsCollectionModel as LazyCollection
        from kerykeion.schemas import RetrogradePeriodModel as LazyPeriod
        from kerykeion.schemas import RetrogradePeriodsCollectionModel as LazyPeriods

        self.assertIs(LazySingle, StationModel)
        self.assertIs(LazyCollection, RetrogradeStationsCollectionModel)
        self.assertIs(LazyPeriod, RetrogradePeriodModel)
        self.assertIs(LazyPeriods, RetrogradePeriodsCollectionModel)

    def test_iso_scan_shape_and_ordering(self):
        result = RetrogradeStationFactory.from_iso_range("2026-01-01", "2026-12-31")
        self.assertIsInstance(result, RetrogradeStationsCollectionModel)
        self.assertTrue(result.stations)
        # Sun/Moon never station; defaults are the eight planets.
        self.assertTrue(all(st.planet not in ("Sun", "Moon") for st in result.stations))
        self.assertTrue(all(st.station_type in ("SR", "SD") for st in result.stations))
        jds = [st.julian_day for st in result.stations]
        self.assertEqual(jds, sorted(jds))
        self.assertTrue(result.start_jd < result.end_jd)
        self.assertTrue(all(result.start_jd <= jd <= result.end_jd for jd in jds))
        for st in result.stations:
            self.assertIsInstance(st, StationModel)
            self.assertRegex(st.iso_utc, ISO_STAMP)
            self.assertIn(st.planet, PLANET_IDS)
            self.assertIn(st.sign_num, range(12))
            self.assertTrue(0.0 <= st.degree < 30.0)
            self.assertTrue(0.0 <= st.ecliptic_longitude < 360.0)

    def test_hits_are_genuine_speed_zeros(self):
        result = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury"]
        )
        self.assertGreaterEqual(len(result.stations), 4)
        for st in result.stations:
            body = PLANET_IDS[st.planet]
            self.assertLessEqual(abs(speed(st.julian_day, body)), 0.01)
            # Motion reverses across the station: signs differ either side.
            self.assertLess(
                speed(st.julian_day - 0.5, body) * speed(st.julian_day + 0.5, body), 0.0
            )
            # SR turns direct->retrograde, SD the reverse.
            before = speed(st.julian_day - 0.5, body)
            self.assertEqual(st.station_type, "SR" if before > 0.0 else "SD")

    def test_planets_subset_and_empty(self):
        mercury = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury"]
        )
        self.assertTrue(mercury.stations)
        self.assertTrue(all(st.planet == "Mercury" for st in mercury.stations))
        dupes = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury", "Mercury"]
        )
        self.assertEqual(
            [st.julian_day for st in dupes.stations],
            [st.julian_day for st in mercury.stations],
        )
        # The missing Swiss asteroid file belongs to the Swiss configuration.
        if real_backend() == "swisseph":
            # Chiron is a valid native input with the available asteroid file.
            select_real_backend(backend.ephe)
            backend.ephe.set_ephe_path(backend.EPHE_DATA_PATH)
            chiron = RetrogradeStationFactory.from_iso_range(
                "2026-01-01", "2026-02-01", planets=["Chiron"])
            self.assertTrue(chiron.stations)
            self.assertTrue(all(st.planet == "Chiron" for st in chiron.stations))
            with TemporaryDirectory() as directory:
                missing = str(Path(directory) / "absent")
                with patch.object(backend, "EPHE_DATA_PATH", missing):
                    with self.assertRaises(KerykeionException) as caught:
                        RetrogradeStationFactory.from_iso_range(
                            "2026-01-01", "2026-02-01", planets=["Chiron"])
                self.assertEqual(
                    str(caught.exception),
                    "Station search failed at JD 2461041.50000: swisseph.calc_ut: "
                    f"SwissEph file 'seas_18.se1' not found in PATH '{missing}/'. "
                    "This usually means the date falls outside the available ephemeris range; "
                    "narrow the date range.",
                )
                self.assertEqual(len(backend.ephe.calc_ut(2461041.5, 15, 258)[0]), 6)
                backend.ephe.set_ephe_path(missing)
                self.assertEqual(
                    RetrogradeStationFactory.from_iso_range(
                        "2026-01-01", "2026-02-01", planets=["Chiron"]),
                    chiron,
                )
                with expect_public_failure(self, backend.Error):
                    backend.ephe.calc_ut(2461041.5, 15, 258)
            backend.ephe.set_ephe_path(backend.EPHE_DATA_PATH)
        empty = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=[]
        )
        self.assertEqual(empty.stations, [])
        inverted = RetrogradeStationFactory.from_julian_day(2461000.0, 2460000.0)
        self.assertEqual(inverted.stations, [])

    def test_date_only_end_widening(self):
        narrowed = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-06-01T00:00:00", planets=["Mercury"]
        )
        widened = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-06-01", planets=["Mercury"]
        )
        self.assertGreaterEqual(len(widened.stations), len(narrowed.stations))

    def test_iso_and_julian_day_agree(self):
        via_iso = RetrogradeStationFactory.from_iso_range(
            "2026-02-01T00:00:00", "2026-08-01T00:00:00", planets=["Mars"]
        )
        via_jd = RetrogradeStationFactory.from_julian_day(
            via_iso.start_jd, via_iso.end_jd, planets=["Mars"]
        )
        self.assertEqual(
            [st.julian_day for st in via_jd.stations],
            [st.julian_day for st in via_iso.stations],
        )

    def test_invalid_public_inputs(self):
        with expect_public_failure(self, ValueError):
            RetrogradeStationFactory.from_iso_range(
                "2026-01-01", "2026-12-31", planets=["bogus"]
            )
        with expect_public_failure(self, ValueError):
            RetrogradeStationFactory.from_julian_day(float("nan"), 2461000.0)
        with expect_public_failure(self, ValueError):
            RetrogradeStationFactory.from_julian_day(0.0, 1e12)
        with expect_public_failure(self, KerykeionException):
            RetrogradeStationFactory.from_iso_range("not-a-date", "2026-12-31")
        with expect_public_failure(self, KerykeionException):
            RetrogradeStationFactory.from_iso_range(
                "2026-01-01", "2026-12-31", zodiac_type="Weird"
            )
        with expect_public_failure(self, KerykeionException):
            RetrogradeStationFactory.from_iso_range(
                "2026-01-01", "2026-12-31", zodiac_type="Sidereal"
            )
        with expect_public_failure(self, KerykeionException):
            RetrogradeStationFactory.from_iso_range(
                "2026-01-01",
                "2026-12-31",
                zodiac_type="Sidereal",
                sidereal_mode="BOGUS",
            )
        with expect_public_failure(self, KerykeionException):
            RetrogradeStationFactory.from_iso_range(
                "2026-01-01", "2026-12-31", zodiac_type="Sidereal", sidereal_mode="USER"
            )

    def test_sidereal_times_match_tropical(self):
        tropical = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury"]
        )
        sidereal = RetrogradeStationFactory.from_iso_range(
            "2026-01-01",
            "2026-12-31",
            planets=["Mercury"],
            zodiac_type="Sidereal",
            sidereal_mode="LAHIRI",
        )
        self.assertEqual(len(sidereal.stations), len(tropical.stations))
        for trop, sid in zip(tropical.stations, sidereal.stations):
            self.assertEqual(sid.planet, trop.planet)
            self.assertEqual(sid.station_type, trop.station_type)
            self.assertAlmostEqual(sid.julian_day, trop.julian_day, places=5)

    def test_periods_shape_and_clipping(self):
        full = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury"]
        )
        srs = [st for st in full.stations if st.station_type == "SR"]
        self.assertTrue(srs)
        first_sr = srs[0]
        later_sd = next(
            st for st in full.stations if st.station_type == "SD" and st.julian_day > first_sr.julian_day
        )
        # Exact SR..SD span is one unclipped period.
        exact = RetrogradeStationFactory.retrograde_periods_from_julian_day(
            first_sr.julian_day, later_sd.julian_day, planets=["Mercury"]
        )
        self.assertEqual(len(exact.periods), 1)
        period = exact.periods[0]
        self.assertFalse(period.start_clipped)
        self.assertFalse(period.end_clipped)
        self.assertAlmostEqual(period.start_jd, first_sr.julian_day, places=5)
        self.assertAlmostEqual(period.end_jd, later_sd.julian_day, places=5)
        # Starting inside the retrograde span clips the start; ending inside clips the end.
        mid = (first_sr.julian_day + later_sd.julian_day) / 2.0
        clipped = RetrogradeStationFactory.retrograde_periods_from_julian_day(
            mid, later_sd.julian_day + 100.0, planets=["Mercury"]
        )
        self.assertTrue(clipped.periods)
        self.assertTrue(clipped.periods[0].start_clipped)
        self.assertAlmostEqual(clipped.periods[0].start_jd, mid, places=9)
        # In-range period boundaries are exactly the scanned station instants.
        stations = RetrogradeStationFactory.from_julian_day(
            full.start_jd, full.end_jd, planets=["Mercury"]
        ).stations
        periods = RetrogradeStationFactory.retrograde_periods_from_julian_day(
            full.start_jd, full.end_jd, planets=["Mercury"]
        ).periods
        station_jds = sorted(st.julian_day for st in stations)
        for per in periods:
            if not per.start_clipped:
                self.assertIn(per.start_jd, station_jds)
            if not per.end_clipped:
                self.assertIn(per.end_jd, station_jds)
            self.assertLess(per.start_jd, per.end_jd)
            self.assertRegex(per.start, ISO_STAMP)
            self.assertRegex(per.end, ISO_STAMP)

    def test_closed_handle_refusal_and_reopen(self):
        backend.ephe.close()
        try:
            with self.assertRaises(Exception) as ctx:
                RetrogradeStationFactory.from_iso_range("2026-01-01", "2026-03-01")
            self.assertIn("closed", str(ctx.exception).lower())
        finally:
            select_real_backend(backend.ephe)
        result = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-03-01", planets=["Mercury"]
        )
        self.assertIsInstance(result.stations, list)

    def test_leb_selection_serves(self):
        if not leb_available():
            self.skipTest("no approved LEB data installed")
        backend.ephe.select_leb(LEB_FILE)
        try:
            result = RetrogradeStationFactory.from_iso_range(
                "2026-01-01", "2026-12-31", planets=["Mercury"]
            )
        finally:
            select_real_backend(backend.ephe)
        self.assertGreaterEqual(len(result.stations), 4)
        backend.ephe.select_leb(LEB_FILE)
        try:
            for st in result.stations:
                self.assertLessEqual(abs(speed(st.julian_day, PLANET_IDS[st.planet])), 0.05)
        finally:
            select_real_backend(backend.ephe)

    def test_models_are_mutable_canonical(self):
        result = RetrogradeStationFactory.from_iso_range(
            "2026-01-01", "2026-12-31", planets=["Mercury"]
        )
        self.assertTrue(result.stations)
        st = result.stations[0]
        st.planet = st.planet
        with self.assertRaises(ValidationError):
            StationModel(
                planet=st.planet,
                station_type=st.station_type,
                julian_day=st.julian_day,
                iso_utc=st.iso_utc,
            )
        self.assertTrue(math.isfinite(result.start_jd))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--leb-file", default=LEB_FILE)
    args, remaining = parser.parse_known_args()
    LEB_FILE = args.leb_file
    unittest.main(argv=[sys.argv[0], *remaining], verbosity=2)
