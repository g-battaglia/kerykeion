"""Typed solar-day public delegates and captured raw callback ownership."""

import ast
import dataclasses
from pathlib import Path
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from zoneinfo import ZoneInfo

from compatibility_paths import SOURCE_REPOSITORY

ROOT = Path(__file__).resolve().parents[2]
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"


class NativeSunTimes(unittest.TestCase):
    def test_public_declarations_are_exact(self):
        def declarations(text):
            tree = ast.parse(text)
            nodes = [*tree.body, *[
                node for parent in tree.body if isinstance(parent, ast.ClassDef)
                for node in parent.body
            ]]
            return {
                node.name: (ast.dump(node.args), ast.dump(node.returns), ast.get_docstring(node))
                for node in nodes
                if isinstance(node, ast.FunctionDef) and not node.name.startswith("_")
            }

        for name in ["factory", "utils"]:
            source = subprocess.check_output([
                "git", "-C", SOURCE_REPOSITORY, "show",
                PIN + ":kerykeion/sun_times/" + name + ".py",
            ], text=True)
            current = (ROOT / "python/kerykeion/sun_times" / f"{name}.py").read_text()
            self.assertEqual(declarations(source), declarations(current))
            self.assertFalse(any(
                isinstance(node, ast.FunctionDef) and node.name.startswith("_")
                for node in ast.walk(ast.parse(current))
            ))

    def test_every_public_entry_is_a_typed_delegate(self):
        from kerykeion import _native
        from kerykeion.sun_times import factory, utils

        marker = object()
        calls = [
            ("sun_times_from_date", lambda: factory.SunTimesFactory.from_date(
                2000, 1, 1, latitude=0., longitude=0., tz_str="UTC")),
            ("sun_times_resolve_zone", lambda: utils.resolve_timezone("UTC")),
            ("sun_times_localize", lambda: utils.localize_datetime(
                2000, 1, 1, tz=ZoneInfo("UTC"))),
            ("sun_times_midnight", lambda: utils.local_midnight_julian_day(
                2000, 1, 1, ZoneInfo("UTC"))),
            ("sun_times_utc", lambda: utils.julian_day_to_utc(2451544.5)),
            ("sun_times_events", lambda: utils.compute_sun_events(
                2000, 1, 1, 0., 0., ZoneInfo("UTC"))),
            ("sun_times_twilight", lambda: utils.compute_twilight_events(
                2000, 1, 1, 0., 0., ZoneInfo("UTC"))),
        ]
        for name, call in calls:
            with self.subTest(name=name), patch.object(_native, name, return_value=marker):
                self.assertIs(call(), marker)

    def test_public_solar_records_keep_their_declared_frozen_types(self):
        from kerykeion.sun_times import utils

        self.assertTrue(dataclasses.is_dataclass(utils.SunEvents))
        self.assertTrue(dataclasses.is_dataclass(utils.TwilightEvents))
        self.assertEqual([f.name for f in dataclasses.fields(utils.SunEvents)], [
            "sunrise", "sunset", "solar_noon", "day_length", "is_polar_day", "is_polar_night",
        ])
        self.assertTrue(utils.SunEvents.__dataclass_params__.frozen)
        self.assertTrue(utils.TwilightEvents.__dataclass_params__.frozen)

    def test_pure_civil_conversions_do_not_use_ephemeris_calendar(self):
        from kerykeion.ephemeris_backend import backend
        from kerykeion.sun_times import utils

        def forbidden(*args, **kwargs):
            raise AssertionError("the public civil utility is ephemeris-free")

        with patch.object(backend, "ephe", SimpleNamespace(julday=forbidden, revjul=forbidden)):
            self.assertEqual(utils.local_midnight_julian_day(2000, 1, 1, ZoneInfo("UTC")), 2451544.5)
            self.assertEqual(utils.julian_day_to_utc(2451544.5).isoformat(), "2000-01-01T00:00:00+00:00")

    def test_unhandled_twilight_callback_keeps_original_error(self):
        from kerykeion.ephemeris_backend import backend
        from kerykeion.sun_times import utils

        original = KeyError("owned twilight failure")

        def unavailable(*args, **kwargs):
            raise original

        provider = SimpleNamespace(
            rise_trans=unavailable, set_ephe_path=lambda path: None,
            julday=backend.ephe.julday, revjul=backend.ephe.revjul,
        )
        with patch.object(backend, "ephe", provider):
            with self.assertRaises(KeyError) as caught:
                utils.compute_twilight_events(2000, 1, 1, 0., 0., ZoneInfo("UTC"))
        self.assertIs(caught.exception, original)


if __name__ == "__main__":
    unittest.main()
