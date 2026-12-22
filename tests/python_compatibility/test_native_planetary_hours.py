"""Typed planetary-hour declarations, result boundaries and public settings."""

import ast
import importlib
from pathlib import Path
import subprocess
import unittest
from datetime import date, datetime, timedelta, timezone
from unittest.mock import patch

from compatibility_paths import SOURCE_REPOSITORY

ROOT = Path(__file__).resolve().parents[2]
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"


class NativePlanetaryHours(unittest.TestCase):
    def test_public_declarations_match_source(self):
        def declarations(text):
            tree = ast.parse(text)
            nodes = [*tree.body, *[
                node for parent in tree.body if isinstance(parent, ast.ClassDef)
                for node in parent.body
            ]]
            return {node.name: (ast.dump(node.args), ast.dump(node.returns), ast.get_docstring(node))
                    for node in nodes if isinstance(node, ast.FunctionDef) and not node.name.startswith("_")}
        for name in ["factory", "utils"]:
            source = subprocess.check_output([
                "git", "-C", SOURCE_REPOSITORY, "show",
                PIN + ":kerykeion/planetary_hours/" + name + ".py",
            ], text=True)
            current = (ROOT / "python/kerykeion/planetary_hours" / f"{name}.py").read_text()
            self.assertEqual(declarations(source), declarations(current))
            self.assertFalse(any(isinstance(node, ast.FunctionDef) and node.name.startswith("_")
                                 for node in ast.walk(ast.parse(current))))

    def test_three_public_entries_delegate_typed_arguments(self):
        from kerykeion import _native
        from kerykeion.planetary_hours import factory, utils
        sentinel, raw = object(), object()
        cases = [
            ("planetary_hours_weekday", lambda: utils.weekday_ruler(raw)),
            ("planetary_hours_build", lambda: utils.build_hours(raw, raw, raw, raw)),
            ("planetary_hours_from_datetime", lambda: factory.PlanetaryHoursFactory.from_datetime(
                raw, raw, raw, raw, latitude=raw, longitude=raw, tz_str=raw)),
        ]
        for name, call in cases:
            with self.subTest(name=name), patch.object(_native, name, return_value=sentinel):
                self.assertIs(call(), sentinel)
        self.assertNotIn("_civil_day_beside", vars(factory))

    def test_table_endpoints_and_shared_boundaries_keep_public_aliases(self):
        from kerykeion.planetary_hours.utils import build_hours
        sunrise = datetime(2000, 1, 1, 6, tzinfo=timezone.utc)
        sunset = sunrise + timedelta(hours=12, microseconds=17)
        next_sunrise = sunrise + timedelta(days=1, microseconds=31)
        hours = build_hours(sunrise, sunset, next_sunrise, "Saturn")
        self.assertEqual(len(hours), 24)
        self.assertIs(hours[0].start, sunrise)
        self.assertIs(hours[11].end, sunset)
        self.assertIs(hours[12].start, sunset)
        self.assertIs(hours[-1].end, next_sunrise)
        for left, right in zip(hours, hours[1:]):
            self.assertIs(left.end, right.start)
        self.assertEqual(hours[0].model_fields_set, {"index", "ruler", "is_diurnal", "start", "end"})

    def test_public_rulership_tables_are_read_at_each_entry(self):
        from kerykeion.planetary_hours import utils
        sunrise = datetime(2000, 1, 1, 6, tzinfo=timezone.utc)
        with patch.object(utils, "HOURS_PER_HALF", 3), patch.object(utils, "CHALDEAN_ORDER", tuple(reversed(utils.CHALDEAN_ORDER))):
            hours = utils.build_hours(sunrise, sunrise + timedelta(hours=12), sunrise + timedelta(days=1), "Saturn")
        self.assertEqual(len(hours), 6)
        self.assertEqual([h.ruler for h in hours], ["Saturn", "Moon", "Mercury", "Venus", "Sun", "Mars"])
        with patch.object(utils, "WEEKDAY_RULER", ("Sun",) * 7):
            self.assertEqual(utils.weekday_ruler(date(2000, 1, 1)), "Sun")


if __name__ == "__main__":
    unittest.main()
