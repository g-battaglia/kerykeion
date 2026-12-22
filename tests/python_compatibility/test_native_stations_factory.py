"""Public typed station routes, callback errors and canonical declarations."""
import ast
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

from kerykeion import RetrogradeStationFactory as Factory, _native
from kerykeion.ephemeris_backend import backend
from compatibility_paths import SOURCE_REPOSITORY, select_real_backend
from kerykeion.retrograde_stations import factory
from kerykeion.schemas.exceptions import KerykeionException

ROOT = Path(__file__).resolve().parents[2]
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
PATH = "python/kerykeion/retrograde_stations/factory.py"
START = 2451544.5


class NativeStationTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_selected_owner_is_opened_once_and_closed_state_is_preserved(self):
        # Selecting an engine is lazy. A typed search must bind that selection,
        # and a second search must use it without changing its public lifetime.
        for _ in range(2):
            result = Factory.from_julian_day(START, START + 1, ["Mercury"])
            self.assertIs(type(result), factory.RetrogradeStationsCollectionModel)
        backend.ephe.close()
        with self.assertRaisesRegex(Exception, "closed"):
            Factory.from_julian_day(START, START + 1, ["Mercury"])
        select_real_backend(backend.ephe)
        self.assertIs(type(Factory.from_julian_day(START, START + 1, ["Mercury"])),
                      factory.RetrogradeStationsCollectionModel)

    def test_public_entries_delegate_to_native(self):
        for method, name, args in (
            (Factory.from_julian_day, "stations_from_julian_day", (START, START + 6)),
            (Factory.retrograde_periods_from_julian_day, "stations_periods_from_julian_day", (START, START + 6)),
            (Factory.from_iso_range, "stations_from_iso_range", ("2000-01-01", "2000-01-07")),
            (Factory.retrograde_periods_from_iso_range, "stations_periods_from_iso_range", ("2000-01-01", "2000-01-07")),
        ):
            signal = RuntimeError("station native entry required")
            with self.subTest(method=method.__name__), patch.object(_native, name, side_effect=signal):
                with self.assertRaises(RuntimeError) as raised:
                    method(*args, planets=[])
                self.assertIs(raised.exception, signal)

    def test_callback_errors_keep_original_cause_and_scope_cleanup(self):
        for error in (ValueError("supplied speed unavailable"), KeyboardInterrupt("station cancelled")):
            error.add_note("caller station note")
            with self.subTest(error=type(error).__name__), patch.object(backend.ephe, "calc_ut", side_effect=error):
                with self.assertRaises(KerykeionException if isinstance(error, Exception) else KeyboardInterrupt) as raised:
                    Factory.from_julian_day(START, START + 6, ["Mercury"])
                if isinstance(error, Exception):
                    self.assertIs(raised.exception.__cause__, error)
                    self.assertIs(raised.exception.__context__, error)
                    self.assertIn(str(error), str(raised.exception))
                else:
                    self.assertIs(raised.exception, error)
                self.assertEqual(error.__notes__, ["caller station note"])
            with patch.object(backend.ephe, "calc_ut", return_value=((42.0, 0.0, 1.0, 1.0, 0.0, 0.0), 258)):
                self.assertEqual(Factory.from_julian_day(START, START + 6, ["Mercury"]).stations, [])

    def test_cleanup_callback_is_observed_with_builtin_position_calls(self):
        resets = []
        with patch.object(backend.ephe, "reset_session", lambda: resets.append(True), create=True):
            Factory.from_julian_day(START, START + 1, ["Mercury"])
        self.assertEqual(resets, [True])

    def test_tropical_speed_mask_and_sidereal_position_use_the_same_provider(self):
        calls = []
        def position(day, body, flags):
            calls.append((day, body, flags))
            return (42.0, 0.0, 1.0, START + 3 - day, 0.0, 0.0), flags
        with patch.object(backend.ephe, "calc_ut", position):
            value = Factory.from_julian_day(START, START + 6, ["Mercury"], "Sidereal", "LAHIRI")
        self.assertEqual(len(value.stations), 1)
        station = value.stations[0]
        self.assertEqual(station.station_type, "SR")
        self.assertEqual(station.julian_day, START + 3)
        self.assertEqual(station.sign, "Tau")
        self.assertEqual(calls[-1], (START + 3, 2, 258 | 65536))
        self.assertTrue(all(flags == 258 for _, _, flags in calls[:-1]))
        self.assertIs(type(value), factory.RetrogradeStationsCollectionModel)
        self.assertIs(type(station), factory.StationModel)
        self.assertEqual(station.model_fields_set, set(factory.StationModel.model_fields))
        station.degree = 5.0
        self.assertEqual(station.degree, 5.0)

    def test_canonical_models_signatures_and_docstrings_match_source(self):
        source = ast.parse(subprocess.check_output([
            "git", "-C", SOURCE_REPOSITORY, "show",
            PIN + ":kerykeion/retrograde_stations/factory.py",
        ], text=True))
        current = ast.parse((ROOT / PATH).read_text())
        declarations = lambda tree: {node.name: node for node in tree.body if isinstance(node, ast.ClassDef)}
        expected, actual = declarations(source), declarations(current)
        for name in ("StationModel", "RetrogradeStationsCollectionModel", "RetrogradePeriodModel", "RetrogradePeriodsCollectionModel"):
            self.assertEqual(ast.dump(expected[name], include_attributes=False), ast.dump(actual[name], include_attributes=False))
        methods = lambda cls: {node.name: node for node in cls.body if isinstance(node, ast.FunctionDef) and not node.name.startswith("_")}
        expected, actual = methods(expected["RetrogradeStationFactory"]), methods(actual["RetrogradeStationFactory"])
        self.assertEqual(set(expected), set(actual))
        for name in expected:
            self.assertEqual(ast.dump(expected[name].args), ast.dump(actual[name].args))
            self.assertEqual(ast.dump(expected[name].returns), ast.dump(actual[name].returns))
            self.assertEqual(ast.get_docstring(expected[name], clean=False), ast.get_docstring(actual[name], clean=False))


if __name__ == "__main__":
    unittest.main()
