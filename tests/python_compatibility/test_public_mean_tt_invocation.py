"""Mean-TT invocation retains direct native timescale and explicit None limit."""

import importlib.abc
import sys
import unittest
from unittest.mock import patch

from compatibility_paths import LEB_FILE as DATA, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend

JD = 2451545.0


class PublicMeanTtInvocationTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def test_leb_free_binding_and_source_unicode_errors(self):
        backend.ephe.select_leb(str(DATA))
        with self.assertRaisesRegex(TypeError, "missing 1 required positional argument: 'tjdet'"):
            backend.ephe.get_ayanamsa()
        for value in (None, "not-a-day", "2451545.0"):
            with self.subTest(value=value), self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa(value)
            self.assertEqual(str(caught.exception), f"must be real number, not {type(value).__name__}")
            self.assertEqual(vars(caught.exception), {"__notes__": ["while processing 'tjdet'"]})

    def test_swiss_binding_and_original_float_error_notes(self):
        backend.ephe.select_analytical()
        with self.assertRaises(TypeError) as caught:
            backend.ephe.get_ayanamsa(bad=None)
        self.assertEqual(
            str(caught.exception), "function missing required argument 'tjdet' (pos 1)"
        )
        marker = RuntimeError("original float failure")
        marker.add_note("original float note")
        marker.add_note("while processing 'value'")

        class FloatFailure:
            def __float__(self):
                raise marker

        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.get_ayanamsa(FloatFailure())
        self.assertIs(caught.exception, marker)
        self.assertEqual(
            vars(caught.exception),
            {"__notes__": ["original float note", "while processing 'value'"]},
        )

    def test_native_direct_tt_leg_and_source_none_limit_are_preserved(self):
        select_real_backend(backend.ephe, analytical=True)
        expected = backend.ephe.get_ayanamsa(JD)
        with patch.object(backend.ephe, "get_ayanamsa_ut", side_effect=AssertionError("unexpected public route")):
            self.assertEqual(backend.ephe.get_ayanamsa(tjdet=JD), expected)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.get_ayanamsa(tjdet=JD)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.get_ayanamsa(tjdet=JD), expected)



if __name__ == "__main__":
    unittest.main()
