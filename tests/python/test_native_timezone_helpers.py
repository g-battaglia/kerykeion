"""Application-only timezone parity over immutable source and host tzinfo objects."""

import inspect
import logging
import subprocess
import unittest
import zoneinfo
from datetime import UTC, datetime, timedelta, timezone, tzinfo
from pathlib import Path
from unittest.mock import patch

from kerykeion.utilities import core as candidate
from oracle_inputs import oracle_repository

PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"


def load_oracle():
    """Read the immutable source commit without importing its astronomy backend."""
    source = subprocess.check_output(
        ["git", "show", f"{PIN}:kerykeion/utilities/core.py"],
        cwd=oracle_repository(),
        text=True,
    )
    namespace = {"__name__": "oracle_timezone", "__package__": "kerykeion.utilities"}
    exec(compile(source, "immutable-source/utilities/core.py", "exec"), namespace)  # noqa: S102 — immutable source oracle
    return type("Oracle", (), namespace)


def canonical(value):
    """Keep source datetime fields, canonical boundary classes, offsets and fold."""
    if isinstance(value, datetime):
        return (
            value.isoformat(),
            value.fold,
            value.utcoffset(),
            value.tzname(),
            type(value.tzinfo),
        )
    return value


def observe(function, *args, **kwargs):
    """Capture exact observable result/error and source log messages."""
    logs = []
    logger = logging.getLogger("kerykeion.utilities")
    with patch.object(logger, "info", side_effect=logs.append):
        try:
            value = function(*args, **kwargs)
        except (
            ValueError,
            OverflowError,
            TypeError,
            OSError,
            candidate.KerykeionException,
        ) as error:
            return ("error", type(error), str(error), logs)
        else:
            return ("value", canonical(value), logs)


class NativeTimezoneHelperTests(unittest.TestCase):
    """Compare application rules with identical timezone objects and data."""

    @classmethod
    def setUpClass(cls):
        cls.oracle = load_oracle()

    def compare(self, name, *args, **kwargs):
        self.assertEqual(
            observe(self.oracle.__dict__[name], *args, **kwargs),
            observe(getattr(candidate, name), *args, **kwargs),
        )

    def test_scoped_host_transition_matrix(self):
        cases = [
            ("Europe/Rome", "2026-03-29T02:30:00"),
            ("Europe/Rome", "2026-10-25T02:30:00"),
            ("America/New_York", "2026-03-08T02:30:00"),
            ("America/New_York", "2026-11-01T01:30:00"),
            ("Europe/Dublin", "2026-03-29T01:30:00"),
            ("Europe/Dublin", "2026-10-25T01:30:00"),
            ("Australia/Lord_Howe", "2026-04-05T01:45:00"),
            ("Australia/Lord_Howe", "2026-10-04T02:15:00"),
            ("Pacific/Apia", "2011-12-30T12:00:00"),
            ("Europe/Rome", "1893-10-31T23:55:00"),
            ("Australia/Adelaide", "1899-05-01T00:05:00"),
            ("Europe/Rome", "5000-03-30T02:30:00"),
        ]
        for key, text in cases:
            wall, zone = datetime.fromisoformat(text), zoneinfo.ZoneInfo(key)
            for name in [
                "is_nonexistent",
                "is_ambiguous",
            ]:
                with self.subTest(key=key, wall=text, operation=name):
                    self.compare(name, wall, zone)
            for is_dst in [None, False, True, 0, 1, "summer"]:
                with self.subTest(key=key, wall=text, is_dst=is_dst):
                    self.compare("localize_naive", wall, zone, is_dst=is_dst)

    def test_boundaries_fixed_and_caller_services(self):
        for wall in [datetime.min, datetime.max, datetime(2026, 1, 1, fold=1)]:
            for zone in [
                timezone(timedelta(hours=5, minutes=30)),
                zoneinfo.ZoneInfo("Europe/Rome"),
            ]:
                for name in [
                    "is_nonexistent",
                    "is_ambiguous",
                    "localize_naive",
                ]:
                    with self.subTest(wall=wall, zone=zone, operation=name):
                        self.compare(name, wall, zone)

    def test_lmt_named_history_rounding_and_errors(self):
        for key in ["Europe/Rome", "Europe/Paris", "America/New_York", "Asia/Kolkata"]:
            zone = zoneinfo.ZoneInfo(key)
            for year in [1800, 1890, 2026]:
                for longitude in [
                    12.5,
                    -73.25,
                    0.5 / 240,
                    1.5 / 240,
                    -1.5 / 240,
                    359.9,
                ]:
                    with self.subTest(key=key, year=year, longitude=longitude):
                        self.compare(
                            "localize_naive_with_longitude_lmt",
                            datetime(year, 1, 1),
                            zone,
                            longitude=longitude,
                        )
                        self.compare(
                            "utc_to_local_with_longitude_lmt",
                            datetime(year, 1, 1, tzinfo=UTC),
                            zone,
                            longitude=longitude,
                        )


    def test_scoped_signatures_and_delegate_guard(self):
        for name in [
            "is_nonexistent",
            "is_ambiguous",
            "localize_naive",
            "localize_naive_with_longitude_lmt",
            "utc_to_local_with_longitude_lmt",
        ]:
            function = getattr(candidate, name)
            self.assertEqual(
                inspect.signature(function),
                inspect.signature(self.oracle.__dict__[name]),
            )
            self.assertEqual(function.__doc__, self.oracle.__dict__[name].__doc__)

    def test_safe_timezone_keeps_public_type_offsets_and_errors(self):
        for key in ["UTC", "Europe/Rome", "America/New_York"]:
            source = self.oracle.__dict__["safe_timezone"](key)
            native = candidate.safe_timezone(key)
            self.assertIs(type(native), type(source))
            self.assertEqual(native.key, source.key)
            for year in [1800, 2026, 5000]:
                self.assertEqual(
                    canonical(datetime(year, 1, 1, tzinfo=native)),
                    canonical(datetime(year, 1, 1, tzinfo=source)),
                )
        for key in [None, "", "Missing/Zone", "../bad", "/absolute"]:
            self.compare("safe_timezone", key)

    def test_overridden_and_opaque_timezone_protocols_are_refused(self):
        # The typed compatibility contract excludes arbitrary tzinfo protocols and opaque third-party state.
        class CustomZone(tzinfo):
            def utcoffset(self, value):
                raise AssertionError("custom timezone calculation must not run")

            def tzname(self, value):
                raise AssertionError("custom timezone calculation must not run")

        with Path(zoneinfo.TZPATH[0], "Europe/Rome").open("rb") as stream:
            keyless = zoneinfo.ZoneInfo.from_file(stream)
        for zone in [CustomZone(), keyless]:
            for function in [candidate.is_nonexistent, candidate.is_ambiguous, candidate.localize_naive]:
                with self.subTest(function=function.__name__, zone=type(zone)), self.assertRaisesRegex(TypeError, "timezone|ZoneInfo"):
                    function(datetime(2026, 1, 1), zone)
