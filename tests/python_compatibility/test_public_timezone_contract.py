"""Public timezone results/errors without private namespace or cache emulation.

The legacy ISO-local fixture also observed fake constructors, live module aliases
and reference lifetimes. These are not public configuration seams. Retain the
actual utility's nominal return type, key, civil conversion and owned errors.
"""
from __future__ import annotations

import contextlib
from datetime import datetime, timezone
import io
import json
import logging
import os
from pathlib import Path
import sys
import unittest
import warnings
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT
from failures import qualified_exception_class
from installed_differential import snapshot_package_root

ROOT = Path(__file__).resolve().parents[2]
KEYS = ("UTC", "Europe/Rome", "America/New_York", "Invalid/Zone")
INSTANTS = ((2023, 6, 15, 14, 30), (2023, 11, 5, 5, 30),
            (2023, 11, 5, 6, 30), (2026, 1, 1, 0, 0))


def longitude_lmt_snapshot(core):
    """Observe the public wall-clock and instant conversions on real IANA zones."""
    zone = ZoneInfo("Europe/Rome")
    cases = (
        ("opening_lmt_east", datetime(1830, 1, 9, 12, 15, 16), 31.125),
        ("opening_lmt_west", datetime(1830, 1, 9, 12, 15, 16), -65.875),
        ("opening_lmt_half_second", datetime(1830, 1, 9, 12, 15, 16), 0.00625),
        ("named_rome_mean_time", datetime(1880, 3, 4, 16, 17, 35), 31.125),
        ("modern_winter", datetime(2026, 2, 16, 14, 20, 15, 900102), 31.125),
        ("spring_gap", datetime(2026, 3, 29, 2, 30), 31.125),
        ("autumn_fold", datetime(2026, 10, 25, 2, 30), 31.125),
    )

    def observe(call):
        try:
            value = call()
        except Exception as error:
            return {"error": qualified_exception_class(type(error))}
        return {
            "type": type(value).__module__ + "." + type(value).__qualname__,
            "civil": value.isoformat(),
            "fold": value.fold,
            "offset": str(value.utcoffset()),
            "name": value.tzname(),
            "zone_type": type(value.tzinfo).__module__ + "." + type(value.tzinfo).__qualname__,
            "zone_key": getattr(value.tzinfo, "key", None),
            "utc": value.astimezone(timezone.utc).isoformat(),
        }

    result = {}
    for label, wall, longitude in cases:
        instant = wall.replace(tzinfo=timezone.utc)
        result[label] = {
            "wall": [
                observe(lambda: core.localize_naive_with_longitude_lmt(
                    wall, zone, longitude=longitude, is_dst=flag,
                ))
                for flag in (None, False, True)
            ],
            "instant": observe(lambda: core.utc_to_local_with_longitude_lmt(
                instant, zone, longitude=longitude,
            )),
        }
    return result


def snapshot():
    """Observe actual public values and diagnostics; never compare cache identity."""
    from kerykeion.utilities import core

    result = {}
    logger = logging.getLogger("kerykeion")
    for key in KEYS:
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                logs.append([record.levelname, record.getMessage()])

        handler = Capture()
        logger.addHandler(handler)
        try:
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                try:
                    zone = core.safe_timezone(key)
                except Exception as error:
                    observation = {"error": qualified_exception_class(type(error))}
                else:
                    # The standard timezone object is independently used only to
                    # assert ordinary host-timezone semantics, not cache details.
                    assert isinstance(zone, ZoneInfo), "public timezone type differs"
                    reference = ZoneInfo(key)
                    converted = []
                    for fields in INSTANTS:
                        utc = datetime(*fields, tzinfo=timezone.utc)
                        local = utc.astimezone(zone)
                        required = utc.astimezone(reference)
                        observed = [local.isoformat(), local.fold,
                                    str(local.utcoffset()), str(local.dst())]
                        # Ambiguous cross-ZoneInfo datetime equality depends on
                        # cache identity. Compare the actual civil contract.
                        assert observed == [required.isoformat(), required.fold,
                                            str(required.utcoffset()), str(required.dst())]
                        converted.append(observed)
                    observation = {"type": type(zone).__module__ + "." + type(zone).__qualname__,
                                   "key": zone.key, "converted": converted}
                observation["warnings"] = [[type(item.message).__name__, str(item.message)]
                                           for item in caught]
                observation["logs"] = logs
                result[key] = observation
        finally:
            logger.removeHandler(handler)
    result["longitude_lmt"] = longitude_lmt_snapshot(core)
    return result


class PublicTimezoneContractTests(unittest.TestCase):
    def test_nominal_timezone_key_civil_values_and_invalid_key_match_source(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children

        outputs = run_children({
            "source": [str(SOURCE_PYTHON), "-B", str(Path(__file__).resolve()),
                       "--snapshot", str(SOURCE_ROOT)],
            "candidate": [sys.executable, "-B", str(Path(__file__).resolve()), "--snapshot"],
        }, dict(os.environ), parallel=False)
        expected, actual = (json.loads(outputs[name]) for name in ("source", "candidate"))
        self.assertEqual(tuple(expected), (*KEYS, "longitude_lmt"))
        self.assertEqual(tuple(actual), (*KEYS, "longitude_lmt"))
        self.assertEqual(expected["longitude_lmt"], actual["longitude_lmt"])
        self.assertEqual(len(expected["longitude_lmt"]), 7)
        self.assertEqual(expected["longitude_lmt"]["named_rome_mean_time"]["wall"][0]["name"], "RMT")
        self.assertIn("error", expected["longitude_lmt"]["autumn_fold"]["wall"][0])
        for key in KEYS:
            with self.subTest(key=key):
                self.assertEqual(expected[key], actual[key])
                if key == "Invalid/Zone":
                    self.assertEqual(expected[key]["error"], "kerykeion.schemas.exceptions.KerykeionException")
                else:
                    self.assertEqual(expected[key]["type"], "zoneinfo.ZoneInfo")
                    self.assertEqual(expected[key]["key"], key)
                    self.assertEqual(len(expected[key]["converted"]), len(INSTANTS))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import verify_source

        if len(sys.argv) > 2:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
            sys.path.insert(0, sys.argv[2])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            expected_package = Path(sys.argv[2]) if len(sys.argv) > 2 else snapshot_package_root(ROOT)
            assert Path(kerykeion.__file__).resolve().is_relative_to(expected_package.resolve())
            value = snapshot()
        if len(sys.argv) > 2:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
        print(json.dumps(value))
    else:
        unittest.main()
