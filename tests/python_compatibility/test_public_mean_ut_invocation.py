"""Mean-UT invocation retains source errors and the original native clock leg."""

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


class PublicMeanUtInvocationTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def test_leb_free_binding_and_original_scalar_errors(self):
        backend.ephe.select_leb(str(DATA))
        with self.assertRaisesRegex(TypeError, "missing 1 required positional argument: 'tjdut'"):
            backend.ephe.get_ayanamsa_ut()
        for value in (None, "not-a-day", "2451545.0"):
            with self.subTest(value=value), self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa_ut(value)
            self.assertEqual(str(caught.exception), f"must be real number, not {type(value).__name__}")
            self.assertEqual(vars(caught.exception), {"__notes__": ["while processing 'tjdut'"]})

    def test_swiss_slot_errors_and_scalar_note_admission(self):
        backend.ephe.select_analytical()
        for args, kwargs, message in (
            ([], {"bad": JD}, "function missing required argument 'tjdut' (pos 1)"),
            (
                [],
                {"tjdut": None, "bad": JD},
                "function takes at most 1 keyword argument (2 given)",
            ),
            ([None], {}, "must be real number, not NoneType"),
            (["2451545.0"], {}, "must be real number, not str"),
        ):
            with (
                self.subTest(args=args, kwargs=kwargs),
                self.assertRaises(TypeError) as caught,
            ):
                backend.ephe.get_ayanamsa_ut(*args, **kwargs)
            self.assertEqual(str(caught.exception), message)
            self.assertEqual(vars(caught.exception), {})

    def test_original_native_ut_result_error_and_keyword_are_preserved(self):
        select_real_backend(backend.ephe, analytical=True)
        expected = backend.ephe.get_ayanamsa_ut(JD)
        with patch.object(backend.ephe, "get_ayanamsa_ex_ut", side_effect=AssertionError("unexpected public route")):
            self.assertEqual(backend.ephe.get_ayanamsa_ut(tjdut=JD), expected)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.get_ayanamsa_ut(tjdut=JD)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.get_ayanamsa_ut(tjdut=JD), expected)

    def test_original_swiss_float_failure_keeps_its_notes_and_identity(self):
        backend.ephe.select_analytical()
        marker = RuntimeError("original float failure")
        marker.add_note("original float note")
        marker.add_note("while processing 'value'")

        class FloatFailure:
            def __float__(self):
                raise marker

        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.get_ayanamsa_ut(FloatFailure())
        self.assertIs(caught.exception, marker)
        self.assertEqual(
            vars(caught.exception),
            {"__notes__": ["original float note", "while processing 'value'"]},
        )


if __name__ == "__main__":
    unittest.main()
