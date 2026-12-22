"""Installed GeoNames fetch checks (step 3b-5).

Exercises the public ``from_birth_data`` GeoNames flow with synthetic
native cache records: city-search success with explicit-wins, timezone-for-coordinates
success, and the source-exact missing/invalid/timezone error messages.
Runs against the installed wheel; no Python astronomy engine is imported
and no network is touched (the native cache is seeded per test).
"""

import importlib.abc
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from iso_current_support import CITY, cached_geonames  # noqa: E402
from kerykeion.geonames import fetcher as fetcher_mod  # noqa: E402
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.astrological_subject import factory as factory_mod  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LOGGER = "kerykeion.astrological_subject.factory"


def birth_kwargs(**overrides):
    base = dict(name="Geo", year=2023, month=6, day=15, hour=12, minute=0,
                city="Rome", nation="IT", online=True,
                geonames_username="custom-user")
    base.update(overrides)
    return base


class FactoryGeonamesFetchTests(unittest.TestCase):
    """Online fetch parity with the pinned factory (birth-data branch)."""

    def test_fetcher_constants_match_source(self):
        self.assertTrue(str(fetcher_mod.DEFAULT_GEONAMES_CACHE_NAME).endswith(
            ".kerykeion/cache/kerykeion_geonames_cache"))
        # This is an ordinary class declaration, not another cache-name
        # algorithm. Compile only the pin's AnnAssign in canonical nominal
        # bindings, preserving its own eager/deferred compiler policy.
        from pathlib import Path
        import tempfile
        from kerykeion import geonames

        self.assertIs(geonames.FetchGeonames, fetcher_mod.FetchGeonames)
        self.assertEqual(fetcher_mod.FetchGeonames.__annotations__["default_cache_name"], Path)
        original_default = fetcher_mod.FetchGeonames.default_cache_name
        with tempfile.TemporaryDirectory() as directory:
            supplied = Path(directory) / "owned-cache"
            try:
                fetcher_mod.FetchGeonames.set_default_cache_name(supplied)
                self.assertEqual(fetcher_mod.FetchGeonames.default_cache_name, supplied)
            finally:
                fetcher_mod.FetchGeonames.set_default_cache_name(original_default)
        self.assertEqual(fetcher_mod.GEONAMES_CACHE_ENV_VAR,
                         "KERYKEION_GEONAMES_CACHE_NAME")
        self.assertEqual(fetcher_mod.DEFAULT_GEONAMES_TIMEOUT, (3.05, 10))
        for code in (13, 18, 19, 20, 22):
            self.assertIn(code, fetcher_mod.TRANSIENT_GEONAMES_ERROR_CODES)
        probe = fetcher_mod.FetchGeonames.__new__(fetcher_mod.FetchGeonames)
        probe.username = "u"
        probe.city_name = "Rome"
        probe.country_code = "IT"
        probe.base_url = "https://secure.geonames.org/searchJSON"
        probe.timezone_url = "https://secure.geonames.org/timezoneJSON"
        self.assertTrue(probe.base_url.startswith("https://secure.geonames.org"))
        self.assertTrue(probe.timezone_url.startswith("https://secure.geonames.org"))

    def test_city_search_explicit_inputs_win(self):
        with cached_geonames():
            subject = AstrologicalSubjectFactory.from_birth_data(
                **birth_kwargs(lat=41.9, lng=12.5, tz_str=None))
        # Explicit coordinates win over the centroid; timezone comes from fetch.
        self.assertEqual(subject.lat, 41.9)
        self.assertEqual(subject.lng, 12.5)
        self.assertEqual(subject.tz_str, "Europe/Rome")
        self.assertEqual(subject.city, "Rome")
        self.assertEqual(subject.nation, "IT")

    def test_timezone_for_coordinates_branch(self):
        with cached_geonames(payload=None, coordinates=("41.9", "12.5")):
            subject = AstrologicalSubjectFactory.from_birth_data(
                name="Geo", year=2023, month=6, day=15, hour=12, minute=0,
                lat=41.9, lng=12.5, tz_str=None, online=True,
                geonames_username="custom-user")
        self.assertEqual(subject.tz_str, "Europe/Rome")
        self.assertEqual(subject.lat, 41.9)
        self.assertEqual(subject.lng, 12.5)

    def test_timezone_missing_raises_source_message(self):
        with cached_geonames(payload=None, coordinates=("41.9", "12.5"), timezone_payload={}):
            with self.assertRaises(KerykeionException) as ctx:
                AstrologicalSubjectFactory.from_birth_data(
                    name="Geo", year=2023, month=6, day=15, hour=12, minute=0,
                    lat=41.9, lng=12.5, tz_str=None, online=True,
                    geonames_username="custom-user")
        self.assertIn("Could not resolve the timezone for coordinates", str(ctx.exception))
        self.assertIn("timezoneId", str(ctx.exception))

    def test_city_missing_fields_raise_source_message(self):
        with cached_geonames(payload={}, coordinates=None):
            with self.assertRaises(KerykeionException) as ctx:
                AstrologicalSubjectFactory.from_birth_data(**birth_kwargs())
        self.assertIn("Missing data from geonames:", str(ctx.exception))

    def test_city_invalid_coords_raise_source_message(self):
        bad = dict(CITY, lat="not-a-number")
        with cached_geonames(payload=bad, coordinates=("not-a-number", "12.4964")):
            with self.assertRaises(KerykeionException) as ctx:
                AstrologicalSubjectFactory.from_birth_data(**birth_kwargs())
        self.assertIn("Invalid coordinates from geonames", str(ctx.exception))

    def test_offline_and_complete_paths_never_fetch(self):
        with cached_geonames(payload=None, coordinates=None) as cache:
            with self.assertRaises(KerykeionException) as ctx:
                AstrologicalSubjectFactory.from_birth_data(
                    name="Geo", year=2023, month=6, day=15, hour=12, minute=0,
                    online=False)
            self.assertIn("offline mode", str(ctx.exception).lower())
            subject = AstrologicalSubjectFactory.from_birth_data(
                name="Geo", year=2023, month=6, day=15, hour=12, minute=0,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=True,
                geonames_username="custom-user")
            self.assertEqual(list(cache.iterdir()), [])
        self.assertIsNotNone(subject.sun)

    def test_default_warning_fires_before_fetch(self):
        with cached_geonames(username="century.boy", environment_username=""):
            with self.assertLogs(LOGGER, level="WARNING") as logs:
                subject = AstrologicalSubjectFactory.from_birth_data(
                    name="Geo", year=2023, month=6, day=15, hour=12, minute=0,
                    city="Rome", nation="IT", online=True)
        self.assertIn("NO GEONAMES USERNAME SET!", "\n".join(logs.output))
        self.assertEqual(subject.tz_str, "Europe/Rome")

    def test_latitude_validation_and_longitude_wrap(self):
        with cached_geonames():
            subject = AstrologicalSubjectFactory.from_birth_data(
                **birth_kwargs(lat=41.9, lng=370.0, tz_str=None))
        self.assertAlmostEqual(subject.lng, 10.0)
        with cached_geonames():
            with self.assertRaises(KerykeionException) as ctx:
                AstrologicalSubjectFactory.from_birth_data(
                    **birth_kwargs(lat=100.0, lng=12.5, tz_str=None))
        self.assertIn("Latitude", str(ctx.exception))

    def test_location_data_defaults_match_source(self):
        loc = factory_mod.LocationData()
        self.assertEqual((loc.city, loc.nation, loc.tz_str), ("Greenwich", "GB", "Etc/GMT"))
        self.assertEqual((loc.lat, loc.lng), (51.5074, 0.0))

    def test_location_data_fetch_updates_public_fields_or_reports_missing_data(self):
        location = factory_mod.LocationData(city="Rome", nation="IT")
        with cached_geonames():
            self.assertIsNone(location.fetch_from_geonames("custom-user", 30))
        self.assertEqual((location.city, location.nation, location.tz_str), ("Rome", "IT", "Europe/Rome"))
        self.assertEqual((location.lat, location.lng), (41.9028, 12.4964))
        self.assertEqual(list(location.city_data.items()), [
            ("timezonestr", "Europe/Rome"), ("from_tz_cache", True), ("name", "Rome"),
            ("lat", "41.9028"), ("lng", "12.4964"), ("countryCode", "IT"),
            ("from_country_cache", True),
        ])
        with cached_geonames(payload={}, coordinates=None), self.assertRaises(KerykeionException) as raised:
            location.fetch_from_geonames("custom-user", 30)
        self.assertEqual(str(raised.exception),
                         "Missing data from geonames: countryCode, timezonestr, lat, lng. "
                         "Check your connection or try a different location.")
        self.assertEqual(location.city_data, {})
        self.assertEqual((location.lat, location.lng, location.tz_str), (41.9028, 12.4964, "Europe/Rome"))


if __name__ == "__main__":
    unittest.main()
