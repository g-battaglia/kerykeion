"""Source extended-UT binding precedes the unchanged native result/clock leg."""

import importlib.abc
import inspect
import sys
import unittest
from compatibility_paths import LEB_FILE as DATA, real_backend, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend

JD = 2451545.0


class ExtendedUtInvocationTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def test_leb_free_binding_and_scalar_before_flag_error(self):
        backend.ephe.select_leb(str(DATA))
        for args, message, notes in (
            ([], "get_ayanamsa_ex_ut() missing 1 required positional argument: 'tjdut'", {}),
            ([JD, None], "'NoneType' object cannot be interpreted as an integer",
             {"__notes__": ["while processing 'flags'"]}),
            (["2451545.0", None], "must be real number, not str",
             {"__notes__": ["while processing 'tjdut'"]}),
        ):
            with self.subTest(args=args), self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa_ex_ut(*args)
            self.assertEqual(str(caught.exception), message)
            self.assertEqual(vars(caught.exception), notes)

    def test_swiss_required_flags_and_real_before_missing_flag(self):
        backend.ephe.select_analytical()
        for args, kwargs, message in (
            ([JD], {}, "function missing required argument 'flags' (pos 2)"),
            ([None], {}, "must be real number, not NoneType"),
            ([JD, None], {}, "'NoneType' object cannot be interpreted as an integer"),
            (
                [],
                {"tjdut": JD, "flags": 2, "bad": JD},
                "function takes at most 2 keyword arguments (3 given)",
            ),
        ):
            with self.subTest(args=args), self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa_ex_ut(*args, **kwargs)
            self.assertEqual(str(caught.exception), message)
            self.assertEqual(vars(caught.exception), {})

    def test_index_protocol_and_original_native_tuple_error_identity(self):
        select_real_backend(backend.ephe, analytical=True)
        error = RuntimeError("original index failure")
        calls = []

        class Index:
            def __index__(self):
                calls.append("flags")
                return 2

        class IndexFailure:
            def __index__(self):
                raise error

        operation = backend.ephe.get_ayanamsa_ex_ut
        self.assertEqual(operation(tjdut=JD, flags=Index()), operation(JD, 2))
        self.assertEqual(calls, ["flags"])
        with self.assertRaises(RuntimeError) as caught:
            operation(JD, IndexFailure())
        self.assertIs(caught.exception, error)
        signature = inspect.signature(operation)
        self.assertEqual(list(signature.parameters), ["tjdut", "flags"])
        self.assertEqual(signature.parameters["flags"].default, 0)
        if real_backend() == "libephemeris":
            self.assertEqual(operation(tjdut=JD), operation(JD, 0))

    def test_original_float_callback_precedes_flag_errors_on_both_engines(self):
        select_real_backend(backend.ephe, analytical=True)
        error = RuntimeError("original float failure")
        error.add_note("original float note")
        error.add_note("while processing 'value'")
        expected = list(error.__notes__)
        if real_backend() == "libephemeris":
            expected.append("while processing 'tjdut'")

        class FloatFailure:
            def __float__(self):
                raise error

        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.get_ayanamsa_ex_ut(FloatFailure(), "bad")
        self.assertIs(caught.exception, error)
        self.assertEqual(error.__notes__, expected)


if __name__ == "__main__":
    unittest.main()
