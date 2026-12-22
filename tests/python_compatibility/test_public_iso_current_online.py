"""Installed ISO and current-time GeoNames branches with a synthetic cache."""

import importlib.abc
import inspect
import logging
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from iso_current_support import CITY, cached_geonames, current_at_local_time  # noqa: E402
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from tests.python_compatibility.failures import assert_raises_public  # noqa: E402

LOGGER = "kerykeion.astrological_subject.factory"


class IsoOnlineBranchTests(unittest.TestCase):
    """Online city-search parity with the pinned factory (ISO branch)."""

    def test_iso_fetch_uses_city_nation_and_username(self):
        with cached_geonames():
            subject = AstrologicalSubjectFactory.from_iso_utc_time(
                name="ISO", iso_utc_time="2023-06-15T12:30:00Z",
                city="Rome", nation="IT", tz_str="Europe/Rome",
                online=True, geonames_username="custom-user",
                active_points=["Sun", "Moon"])
        self.assertEqual((subject.city, subject.nation), ("Rome", "IT"))
        self.assertEqual((subject.lat, subject.lng), (41.9028, 12.4964))

    def test_iso_partial_explicit_wins_over_centroid(self):
        with cached_geonames():
            iso = AstrologicalSubjectFactory.from_iso_utc_time(
                name="ISO", iso_utc_time="2023-06-15T12:30:00Z",
                city="Rome", nation="IT", tz_str="Europe/Rome",
                online=True, geonames_username="custom-user", lng=-74.0,
                active_points=["Sun", "Moon"])
        self.assertAlmostEqual(iso.lng, -74.0)
        self.assertAlmostEqual(iso.lat, 41.9028)

    def test_iso_missing_payload_fields_refuse(self):
        with cached_geonames(city="Nowhere", nation="GB", payload={"name": "Nowhere"}, coordinates=None):
            assert_raises_public(
                KerykeionException,
                lambda: AstrologicalSubjectFactory.from_iso_utc_time(
                    name="ISO", iso_utc_time="2023-06-15T12:30:00Z",
                    city="Nowhere", tz_str="Europe/Rome",
                    online=True, geonames_username="custom-user"),
            )

        invalid = dict(CITY, lat="north")
        with cached_geonames(payload=invalid, coordinates=("north", "12.4964")):
            for factory, arguments in (
                (AstrologicalSubjectFactory.from_iso_utc_time,
                 {"iso_utc_time": "2023-06-15T12:30:00Z", "tz_str": "Europe/Rome"}),
                (AstrologicalSubjectFactory.from_current_time, {}),
            ):
                with self.subTest(factory=factory.__name__):
                    assert_raises_public(
                        ValueError,
                        lambda: factory(name="Geo", city="Rome", nation="IT", online=True,
                                        geonames_username="custom-user", **arguments),
                    )

    def test_iso_default_username_warns_then_fetches(self):
        arguments = dict(name="ISO", iso_utc_time="2023-06-15T12:30:00Z",
                         city="Rome", nation="IT", tz_str="Europe/Rome",
                         online=True, active_points=["Sun", "Moon"])
        with cached_geonames(username="century.boy"):
            with self.assertLogs(LOGGER, level="WARNING") as logs:
                iso = AstrologicalSubjectFactory.from_iso_utc_time(**arguments)
            with self.assertNoLogs(LOGGER, level="WARNING"):
                quiet = AstrologicalSubjectFactory.from_iso_utc_time(
                    **arguments, suppress_geonames_warning=True)
        self.assertEqual(len(logs.records), 1)
        self.assertIn("NO GEONAMES USERNAME SET!", logs.records[0].getMessage())
        self.assertAlmostEqual(iso.lat, 41.9028)
        self.assertEqual(iso, quiet)

        marker = RuntimeError("stop before GeoNames lookup")
        current = dict(city="Rome", nation="IT", online=True, active_points=["Sun", "Moon"])
        for factory, kwargs in (
            (AstrologicalSubjectFactory.from_iso_utc_time, arguments),
            (AstrologicalSubjectFactory.from_current_time, current),
        ):
            with self.subTest(factory=factory.__name__):
                with cached_geonames(username="century.boy", payload=None, coordinates=None) as cache:
                    with patch.object(logging.getLogger(LOGGER), "warning", side_effect=marker) as warning:
                        with self.assertRaises(RuntimeError) as raised:
                            factory(**kwargs)
                    self.assertIs(raised.exception, marker)
                    warning.assert_called_once()
                    self.assertEqual(list(cache.iterdir()), [])

    def test_iso_has_no_cache_ttl_parameter_like_source(self):
        iso_params = inspect.signature(
            AstrologicalSubjectFactory.from_iso_utc_time).parameters
        birth_params = inspect.signature(
            AstrologicalSubjectFactory.from_birth_data).parameters
        self.assertIn("cache_expire_after_days", birth_params)
        self.assertNotIn("cache_expire_after_days", iso_params)


class CurrentOnlineBranchTests(unittest.TestCase):
    """Online fetch parity with the pinned factory (current-time branch)."""

    def test_current_city_search_fills_zone_and_centroid(self):
        with cached_geonames():
            now_subject = AstrologicalSubjectFactory.from_current_time(
                name="Now", city="Rome", nation="IT",
                online=True, geonames_username="custom-user",
                active_points=["Sun", "Moon"])
        self.assertEqual(now_subject.tz_str, "Europe/Rome")
        self.assertAlmostEqual(now_subject.lat, 41.9028)
        self.assertAlmostEqual(now_subject.lng, 12.4964)

    def test_current_missing_zone_payload_refuses(self):
        with cached_geonames(city="Nowhere", nation="GB", payload={"name": "Nowhere"}, coordinates=None):
            assert_raises_public(
                KerykeionException,
                lambda: AstrologicalSubjectFactory.from_current_time(
                    name="Now", city="Nowhere", online=True,
                    geonames_username="custom-user"),
            )

    def test_current_bare_coordinates_missing_timezone_refuses(self):
        with cached_geonames(payload=None, coordinates=("41.9", "12.5"), timezone_payload={}):
            assert_raises_public(
                KerykeionException,
                lambda: AstrologicalSubjectFactory.from_current_time(
                    name="Now", lng=12.5, lat=41.9,
                    online=True, geonames_username="custom-user"),
            )

    def test_current_complete_location_skips_lookup(self):
        with cached_geonames(payload=None, coordinates=None) as cache:
            subject, _ = current_at_local_time(
                self, name="Now", lng=12.5, lat=41.9, tz_str="Europe/Rome",
                online=True, geonames_username="custom-user", active_points=["Sun", "Moon"],
            )
            self.assertEqual(list(cache.iterdir()), [])
        self.assertEqual(subject.tz_str, "Europe/Rome")

    def test_current_has_no_cache_ttl_parameter_like_source(self):
        current_params = inspect.signature(
            AstrologicalSubjectFactory.from_current_time).parameters
        self.assertNotIn("cache_expire_after_days", current_params)


if __name__ == "__main__":
    unittest.main()
