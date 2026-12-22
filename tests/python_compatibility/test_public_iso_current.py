"""Installed ISO and current-time factories with deterministic GeoNames inputs."""

import importlib.abc
import inspect
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from iso_current_support import cached_geonames, current_at_local_time  # noqa: E402
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import AstrologicalSubjectModel  # noqa: E402
from tests.python_compatibility.failures import assert_raises_public  # noqa: E402


class PublicIsoCurrentTests(unittest.TestCase):
    """ISO and current-time ingress over complete explicit locations."""

    def test_iso_signature_defaults(self):
        parameters = inspect.signature(AstrologicalSubjectFactory.from_iso_utc_time).parameters
        self.assertEqual(parameters["tz_str"].default, "Etc/GMT")
        self.assertIs(parameters["online"].default, True)
        self.assertEqual(parameters["geonames_username"].default, "century.boy")

    def test_current_signature_defaults(self):
        parameters = inspect.signature(AstrologicalSubjectFactory.from_current_time).parameters
        self.assertEqual(parameters["name"].default, "Now")
        self.assertIsNone(parameters["tz_str"].default)
        self.assertIs(parameters["online"].default, True)

    def test_iso_offline_agrees_with_birth_data(self):
        iso = AstrologicalSubjectFactory.from_iso_utc_time(
            name="ISO",
            iso_utc_time="2023-06-15T12:30:00Z",
            lng=12.5,
            lat=41.9,
            tz_str="Europe/Rome",
            online=False,
            active_points=["Sun", "Moon"],
        )
        birth = AstrologicalSubjectFactory.from_birth_data(
            name="ISO",
            year=2023,
            month=6,
            day=15,
            hour=14,
            minute=30,
            lng=12.5,
            lat=41.9,
            tz_str="Europe/Rome",
            online=False,
            active_points=["Sun", "Moon"],
        )
        self.assertIsInstance(iso, AstrologicalSubjectModel)
        self.assertEqual(iso.model_dump(), birth.model_dump())
        self.assertEqual(iso.iso_formatted_local_datetime, "2023-06-15T14:30:00+02:00")

    def test_iso_z_and_offset_spellings_agree(self):
        first = AstrologicalSubjectFactory.from_iso_utc_time(
            name="ISO",
            iso_utc_time="2023-06-15T12:30:00Z",
            lng=12.5,
            lat=41.9,
            tz_str="Europe/Rome",
            online=False,
            active_points=["Sun", "Moon"],
        )
        second = AstrologicalSubjectFactory.from_iso_utc_time(
            name="ISO",
            iso_utc_time="2023-06-15T12:30:00+00:00",
            lng=12.5,
            lat=41.9,
            tz_str="Europe/Rome",
            online=False,
            active_points=["Sun", "Moon"],
        )
        self.assertEqual(first.model_dump(), second.model_dump())

    def test_iso_malformed_stamp_is_rejected(self):
        assert_raises_public(
            KerykeionException,
            lambda: AstrologicalSubjectFactory.from_iso_utc_time(
                name="ISO",
                iso_utc_time="not-a-timestamp",
                lng=12.5,
                lat=41.9,
                tz_str="Europe/Rome",
                online=False,
            ),
        )

    def test_iso_online_city_search_resolves_coordinates(self):
        with cached_geonames():
            iso = AstrologicalSubjectFactory.from_iso_utc_time(
                name="ISO",
                iso_utc_time="2023-06-15T12:30:00Z",
                city="Rome",
                nation="IT",
                tz_str="Europe/Rome",
                online=True,
                geonames_username="custom-user",
                active_points=["Sun", "Moon"],
            )
        # 12:30 UTC is 14:30 in Rome (+02:00 DST); fetched centroid wins.
        # City/nation stay the caller's (forwarded downstream like the source).
        expected = AstrologicalSubjectFactory.from_birth_data(
            name="ISO",
            year=2023,
            month=6,
            day=15,
            hour=14,
            minute=30,
            city="Rome",
            nation="IT",
            lng=12.4964,
            lat=41.9028,
            tz_str="Europe/Rome",
            online=False,
            active_points=["Sun", "Moon"],
        )
        self.assertEqual(iso.model_dump(), expected.model_dump())

    def test_iso_online_explicit_coordinates_skip_lookup(self):
        with cached_geonames(payload=None, coordinates=None) as cache:
            iso = AstrologicalSubjectFactory.from_iso_utc_time(
                name="ISO", iso_utc_time="2023-06-15T12:30:00Z",
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=True,
                active_points=["Sun", "Moon"],
            )
            self.assertEqual(list(cache.iterdir()), [])
        self.assertAlmostEqual(iso.lng, 12.5)

    def test_current_offline_uses_captured_instant(self):
        subject, local = current_at_local_time(
            self, name="Now", lng=12.5, lat=41.9, tz_str="Europe/Rome",
            online=False, active_points=["Sun", "Moon"],
        )
        expected = AstrologicalSubjectFactory.from_birth_data(
            name="Now", year=local.year, month=local.month, day=local.day,
            hour=local.hour, minute=local.minute, seconds=local.second,
            lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
            active_points=["Sun", "Moon"],
        )
        self.assertEqual(subject.model_dump(), expected.model_dump())

    def test_current_online_city_search_resolves_timezone(self):
        with cached_geonames():
            subject, local = current_at_local_time(
                self, name="Now", city="Rome", nation="IT", online=True,
                geonames_username="custom-user", active_points=["Sun", "Moon"],
            )
        self.assertEqual(subject.tz_str, "Europe/Rome")
        expected = AstrologicalSubjectFactory.from_birth_data(
            name="Now", year=local.year, month=local.month, day=local.day,
            hour=local.hour, minute=local.minute, seconds=local.second,
            city="Rome", nation="IT", lng=12.4964, lat=41.9028,
            tz_str="Europe/Rome", online=False, active_points=["Sun", "Moon"],
        )
        self.assertEqual(subject.model_dump(), expected.model_dump())

    def test_current_online_bare_coordinates_use_timezone_lookup(self):
        with cached_geonames(payload=None, coordinates=("41.9", "12.5")):
            subject, _ = current_at_local_time(
                self, name="Now", lng=12.5, lat=41.9, online=True,
                geonames_username="custom-user", active_points=["Sun", "Moon"],
            )
        self.assertEqual(subject.tz_str, "Europe/Rome")
        self.assertEqual((subject.lat, subject.lng), (41.9, 12.5))


if __name__ == "__main__":
    unittest.main()
