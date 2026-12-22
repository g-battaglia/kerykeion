"""Public timezone resolution with real host and package data."""

import importlib.util
import shutil
import tempfile
import unittest
import zoneinfo
from datetime import UTC, datetime
from pathlib import Path
from zoneinfo import ZoneInfo

from kerykeion.schemas import KerykeionException
from kerykeion.utilities.core import safe_timezone


class PublicHostTimezoneTests(unittest.TestCase):
    def setUp(self):
        self.host_paths = zoneinfo.TZPATH
        self.addCleanup(zoneinfo.reset_tzpath, self.host_paths)
        self.addCleanup(ZoneInfo.clear_cache)

    def assert_timezone_error(self, key):
        with self.assertRaises(KerykeionException) as caught:
            safe_timezone(key)
        self.assertIs(type(caught.exception), KerykeionException)

    def host_file(self, key):
        for directory in self.host_paths:
            candidate = Path(directory) / key
            if candidate.is_file():
                return candidate
        self.skipTest(f"host timezone file {key} is unavailable")

    def test_actual_host_historical_and_future_offsets(self):
        zone = safe_timezone("Europe/Rome")
        reference = ZoneInfo.no_cache("Europe/Rome")
        for year, month in [(1800, 1), (2026, 1), (2026, 7), (5000, 1), (5000, 7), (1, 1), (9999, 7)]:
            with self.subTest(year=year, month=month):
                instant = datetime(year, month, 1, tzinfo=UTC)
                actual, expected = (instant.astimezone(tz) for tz in (zone, reference))
                self.assertEqual(actual.utcoffset(), expected.utcoffset())
                self.assertEqual(actual.tzname(), expected.tzname())

    def test_explicit_path_order_reset_and_retained_timezone(self):
        with tempfile.TemporaryDirectory() as temporary:
            first, second = [Path(temporary) / name for name in ("first", "second")]
            for directory, source in ((first, "UTC"), (second, "Europe/Rome")):
                (directory / "Test").mkdir(parents=True)
                shutil.copyfile(self.host_file(source), directory / "Test" / "Zone")
            zoneinfo.reset_tzpath([str(first), str(second)])
            ZoneInfo.clear_cache()
            old = safe_timezone("Test/Zone")
            zoneinfo.reset_tzpath([str(second), str(first)])
            ZoneInfo.clear_cache()
            current = safe_timezone("Test/Zone")
            day = datetime(2026, 1, 1)
            self.assertEqual(old.utcoffset(day).total_seconds(), 0)
            self.assertEqual(current.utcoffset(day).total_seconds(), 3600)

    def test_missing_zone_with_empty_host_paths(self):
        zoneinfo.reset_tzpath([])
        ZoneInfo.clear_cache()
        self.assert_timezone_error("No_Package_Zone/Absent")

    def test_malformed_and_missing_keys_raise_public_error(self):
        for key in ("", "/UTC", "a/../b", "a/./b", "a//b", "a/", "../UTC",
                    "..", "../..", ".", "a\0b", "Missing/Zone", "Europe"):
            with self.subTest(key=key):
                self.assert_timezone_error(key)

    def test_invalid_selected_file_does_not_fall_back(self):
        with tempfile.TemporaryDirectory() as temporary:
            Path(temporary, "UTC").write_bytes(b"invalid TZif")
            zoneinfo.reset_tzpath([temporary, *self.host_paths])
            ZoneInfo.clear_cache()
            self.assert_timezone_error("UTC")

    def test_unreadable_selected_file_raises_public_error(self):
        with tempfile.TemporaryDirectory() as temporary:
            selected = Path(temporary, "Unreadable")
            selected.write_bytes(self.host_file("UTC").read_bytes())
            selected.chmod(0)
            try:
                try:
                    selected.read_bytes()
                except PermissionError:
                    pass
                else:
                    self.skipTest("host permits reading the mode-000 TZif fixture")
                zoneinfo.reset_tzpath([temporary])
                ZoneInfo.clear_cache()
                self.assert_timezone_error("Unreadable")
            finally:
                selected.chmod(0o600)

    def test_installed_package_fallback(self):
        zoneinfo.reset_tzpath([])
        ZoneInfo.clear_cache()
        if importlib.util.find_spec("tzdata") is None:
            self.assert_timezone_error("Europe/Rome")
            return
        instant = datetime(2026, 7, 1, tzinfo=UTC)
        expected = instant.astimezone(ZoneInfo.no_cache("Europe/Rome"))
        self.assertEqual(instant.astimezone(safe_timezone("Europe/Rome")), expected)


if __name__ == "__main__":
    unittest.main()
