"""Public observer input, selected native geometry and callback identity."""

import importlib.abc
import os
from pathlib import Path
import struct
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402

DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
JD = 2460111.0208333335
TOP = 32768 | 258


class PublicTopoInvocationTests(unittest.TestCase):
    def setUp(self):
        if backend.BACKEND_NAME == "libephemeris":
            backend.ephe.select_leb(str(DATA))
        else:
            backend.ephe.select_analytical()
        backend.reset_ephemeris_session()

    def position(self, **kwargs):
        values, flags = backend.ephe.calc_ut(JD, 1, TOP, **kwargs)
        return struct.pack("!6d", *values), flags

    def test_selected_missing_calls_use_original_free_or_c_error(self):
        message = ("missing .*'lon' and 'lat'" if backend.BACKEND_NAME == "libephemeris"
                   else "missing required argument 'lon'")
        with self.assertRaisesRegex(TypeError, message) as caught:
            backend.ephe.set_topo()
        self.assertIsNone(caught.exception.__context__)

    def test_default_height_and_keywords_store_original_units_without_calculation(self):
        backend.ephe.close()
        self.assertIsNone(backend.ephe.set_topo(12.5, 41.9))
        self.assertTrue(backend.ephe.is_closed)
        backend.ephe.reopen()
        self.assertEqual(self.position(), self.position(topo=(12.5, 41.9, 0.0)))
        zero_height = self.position()
        self.assertIsNone(backend.ephe.set_topo(lon=12.5, lat=41.9, alt=-20))
        self.assertEqual(self.position(), self.position(topo=(12.5, 41.9, -20.0)))
        self.assertNotEqual(self.position(), zero_height)

    def test_swiss_real_callbacks_run_before_keyword_checks_and_keep_failure_identity(self):
        failure = RuntimeError("original longitude failure")
        failure.add_note("original observer note")
        calls = []

        class Refuse:
            def __float__(self):
                calls.append("longitude")
                raise failure

        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.set_topo(Refuse(), lat=0)
        self.assertIs(caught.exception, failure)
        self.assertEqual(calls, ["longitude"])
        notes = ["original observer note"]
        if backend.BACKEND_NAME == "libephemeris":
            notes.append("while processing 'lon'")
        self.assertEqual(failure.__notes__, notes)
        with self.assertRaises(TypeError):
            backend.ephe.set_topo(0, lat=0, bad=0)

    def test_swiss_parser_stores_finite_source_coordinates_without_leb_range_admission(self):
        if backend.BACKEND_NAME == "swisseph":
            self.assertIsNone(backend.ephe.set_topo(361, 91, 0))
        else:
            with self.assertRaises(backend.CoordinateError) as caught:
                backend.ephe.set_topo(361, 91, 0)
            self.assertEqual(caught.exception.coordinate_name, "latitude")

    def test_original_system_exit_does_not_mutate_observer(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        baseline = self.position()
        failure = SystemExit("original observer exit")
        failure.add_note("original note")

        class Refuse:
            def __float__(self):
                raise failure

        with self.assertRaises(SystemExit) as caught:
            backend.ephe.set_topo(Refuse(), 0, 0)
        self.assertIs(caught.exception, failure)
        notes = ["original note"]
        if backend.BACKEND_NAME == "libephemeris":
            notes.append("while processing 'lon'")
        self.assertEqual(failure.__notes__, notes)
        self.assertEqual(self.position(), baseline)

    def test_numeric_protocols_and_numpy_free_scalar_admission(self):
        import builtins

        class Real:
            def __float__(self):
                return -20.0

        class Index:
            def __index__(self):
                return 12

        original_import = builtins.__import__

        def admitted_import(name, *args, **kwargs):
            if name.partition(".")[0] in {"numpy", "erfa", "skyfield"}:
                raise AssertionError("observer configuration imported numerical Python")
            return original_import(name, *args, **kwargs)

        with patch("builtins.__import__", admitted_import):
            self.assertIsNone(backend.ephe.set_topo(Index(), 41.9, Real()))
            self.assertEqual(self.position(), self.position(topo=(12.0, 41.9, -20.0)))
            self.assertIsNone(backend.ephe.set_topo(0, False, -0.0))
            self.assertEqual(self.position(), self.position(topo=(0.0, 0.0, -0.0)))


if __name__ == "__main__":
    unittest.main()
