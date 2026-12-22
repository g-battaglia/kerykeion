"""Public local-clock values, warnings and timezone resources."""

import importlib.util
import shutil
import tempfile
import unittest
import zoneinfo
from datetime import UTC, datetime
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from kerykeion.utilities import core


class NativeClockDefaultTests(unittest.TestCase):
    def setUp(self):
        self.old_paths = zoneinfo.TZPATH

    def tearDown(self):
        zoneinfo.reset_tzpath(self.old_paths)
        zoneinfo.ZoneInfo.clear_cache()

    def test_default_native_host_now_between_source_clock_bounds(self):
        files = (Path(directory) / "Europe/Rome" for directory in self.old_paths)
        rome = next((path for path in files if path.is_file()), None)
        if rome is None:
            self.skipTest("host Europe/Rome timezone is unavailable")

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "Scope").mkdir()
            shutil.copyfile(rome, root / "Scope/Zone")
            zoneinfo.reset_tzpath([str(root)])
            zoneinfo.ZoneInfo.clear_cache()
            self.assert_public_clock("Scope/Zone", zoneinfo.ZoneInfo("Scope/Zone"))

    def test_missing_or_malformed_default_zone_warns_then_native_utc(self):
        for key in ["../bad", "Missing/Zone", ""]:
            with self.subTest(key=key), patch.object(core.logger, "warning") as warning:
                self.assert_public_clock(key, UTC)
                self.assertEqual(warning.call_count, int(bool(key)))

    def test_default_live_package_fallback(self):
        zoneinfo.reset_tzpath([])
        zoneinfo.ZoneInfo.clear_cache()
        reference = UTC if importlib.util.find_spec("tzdata") is None else zoneinfo.ZoneInfo("Europe/Rome")
        self.assert_public_clock("Europe/Rome", reference)

    def assert_public_clock(self, key, reference):
        before = datetime.now(UTC).astimezone(reference).replace(tzinfo=None)
        actual = core.resolve_subject_local_now(SimpleNamespace(tz_str=key))
        after = datetime.now(UTC).astimezone(reference).replace(tzinfo=None)
        self.assertIs(type(actual), datetime)
        self.assertIsNone(actual.tzinfo)
        self.assertLessEqual(before, actual)
        self.assertLessEqual(actual, after)
