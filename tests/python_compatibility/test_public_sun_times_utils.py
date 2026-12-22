"""Installed public sun-times-utils checks, not full Python 1:1 acceptance.

Exercises the importable ``kerykeion.sun_times.utils`` sun-event engine
through the installed wheel: module presence (absent before this slice),
single-implementation identity with the factory's engine, backend-free
fast paths (timezone/date/Julian validation) and end-to-end agreement
between direct engine calls and ``SunTimesFactory.from_date`` over the
shared per-call boundary. No Python astronomy engine is imported; the
selected native Swiss backend supplies the calculations.
"""

import ast
import importlib
import importlib.abc
import sys
from pathlib import Path
from zoneinfo import ZoneInfo
import unittest
from unittest.mock import patch

from tests.python_compatibility.test_public_factory_import_aliases import source_tree


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
from kerykeion import SunTimesFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.sun_times import utils as sun_utils  # noqa: E402
from kerykeion.sun_times import factory as sun_factory  # noqa: E402
from kerykeion.sun_times.utils import compute_sun_events, compute_twilight_events  # noqa: E402


ROME = dict(latitude=41.9028, longitude=12.4964, tz_str="Europe/Rome")


class PublicSunTimesUtilsTests(unittest.TestCase):
    """The utils sun-event engine as an importable, shared implementation."""



    def test_utils_module_surface(self):
        module = importlib.import_module("kerykeion.sun_times.utils")
        self.assertIs(module, sun_utils)
        original = source_tree("kerykeion/sun_times/utils.py")
        self.assertFalse(any(
            isinstance(node, ast.Assign)
            and any(isinstance(target, ast.Name) and target.id == "__all__"
                    for target in node.targets)
            for node in original.body
        ))
        self.assertNotIn("__all__", vars(module))
        imported = {}
        exec("from kerykeion.sun_times.utils import *", imported)
        declarations = {node.name for node in original.body
                        if isinstance(node, ast.FunctionDef)}
        for name in ("compute_sun_events", "compute_twilight_events",
                     "resolve_timezone", "localize_datetime",
                     "local_midnight_julian_day", "julian_day_to_utc"):
            self.assertIn(name, declarations)
            self.assertIs(imported[name], getattr(module, name))
            self.assertTrue(callable(getattr(module, name)), name)

    def test_single_shared_implementation(self):
        # The factory must consume the utils engine, not a vendored fork:
        # both module attributes are the same function object.
        self.assertIs(sun_factory.compute_sun_events, compute_sun_events)
        self.assertIs(sun_factory.compute_twilight_events, compute_twilight_events)
        self.assertIs(sun_factory.resolve_timezone, sun_utils.resolve_timezone)
        self.assertIs(sun_factory.localize_datetime, sun_utils.localize_datetime)
        self.assertIs(sun_factory.julian_day_to_utc, sun_utils.julian_day_to_utc)
        self.assertIs(sun_factory.SunEvents, sun_utils.SunEvents)
        self.assertIs(sun_factory.TwilightEvents, sun_utils.TwilightEvents)


    def test_backend_free_fast_paths_need_no_backend(self):
        # Timezone/date/Julian validation refuses before any ephemeris read.
        with self.assertRaises(KerykeionException):
            sun_utils.resolve_timezone("Bad/Zone")
        rome = ZoneInfo("Europe/Rome")
        with self.assertRaises(KerykeionException):
            sun_utils.localize_datetime(2026, 2, 30, tz=rome)
        with self.assertRaises(KerykeionException):
            sun_utils.local_midnight_julian_day(2026, 2, 30, rome)
        with self.assertRaises(KerykeionException):
            sun_utils.julian_day_to_utc(float("nan"))

    def test_engine_agrees_with_factory(self):
        tz = ZoneInfo(ROME["tz_str"])
        events = compute_sun_events(2026, 5, 28, ROME["latitude"], ROME["longitude"], tz)
        twilight = compute_twilight_events(2026, 5, 28, ROME["latitude"], ROME["longitude"], tz)
        model = SunTimesFactory.from_date(2026, 5, 28, **ROME)
        # Same instants through both entry points: one engine, no fork.
        self.assertEqual(model.sunrise, events.sunrise)
        self.assertEqual(model.sunset, events.sunset)
        self.assertEqual(model.solar_noon, events.solar_noon)
        self.assertEqual(model.day_length, events.day_length)
        self.assertEqual(model.civil_dawn, twilight.civil_dawn)
        self.assertEqual(model.civil_dusk, twilight.civil_dusk)
        self.assertEqual(model.nautical_dawn, twilight.nautical_dawn)
        self.assertEqual(model.nautical_dusk, twilight.nautical_dusk)
        self.assertEqual(model.astronomical_dawn, twilight.astronomical_dawn)
        self.assertEqual(model.astronomical_dusk, twilight.astronomical_dusk)
        self.assertIsNotNone(model.sunrise)
        self.assertLess(model.sunrise, model.solar_noon)
        self.assertLess(model.solar_noon, model.sunset)



class PublicSunTimesTimezoneDelegateTests(unittest.TestCase):
    """The direct timezone wrapper needs no ephemeris selection or calculation."""

    def test_resolve_timezone_default_uses_native_raw_input_and_result(self):
        core = importlib.import_module("kerykeion.utilities.core")
        raw_key = object()
        result = object()
        self.assertIs(sun_utils.safe_timezone, core.safe_timezone)
        with patch.object(kerykeion._native, "sun_times_resolve_zone",
                          return_value=result) as native:
            actual = sun_utils.resolve_timezone(raw_key)
        self.assertIs(actual, result)
        native.assert_called_once_with(key=raw_key)
        self.assertIs(native.call_args.kwargs["key"], raw_key)

    def test_resolve_timezone_none_keeps_library_error(self):
        with self.assertRaisesRegex(KerykeionException, 'Unknown timezone: None'):
            sun_utils.resolve_timezone(None)

    def test_resolve_timezone_native_failure_has_no_fallback(self):
        core = importlib.import_module("kerykeion.utilities.core")
        raw_key = object()
        marker = ValueError("native timezone entry disabled")
        cause = LookupError("original native cause")
        context = RuntimeError("original native context")
        marker.__cause__ = cause
        marker.__context__ = context
        marker.add_note("native timezone note")
        with patch.object(kerykeion._native, "sun_times_resolve_zone",
                          side_effect=marker) as native, patch.object(
                              core, "ZoneInfo",
                              side_effect=AssertionError("Python timezone fallback"),
                          ) as constructor:
            with self.assertRaises(ValueError) as caught:
                sun_utils.resolve_timezone(raw_key)
        native.assert_called_once_with(key=raw_key)
        constructor.assert_not_called()
        self.assertIs(caught.exception, marker)
        self.assertEqual(marker.args, ("native timezone entry disabled",))
        self.assertIs(marker.__cause__, cause)
        self.assertIs(marker.__context__, context)
        self.assertTrue(marker.__suppress_context__)
        self.assertEqual(marker.__notes__, ["native timezone note"])



if __name__ == "__main__":
    unittest.main()
