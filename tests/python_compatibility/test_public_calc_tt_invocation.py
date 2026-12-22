"""Public TT arguments, original conversion errors and closed-session behavior."""

import importlib.abc
import inspect
from compatibility_paths import LEB_FILE as DATA, reset_selected_session
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402



class PublicCalcTtInvocationTests(unittest.TestCase):
    def tearDown(self):
        reset_selected_session(backend)

    def test_selected_missing_default_and_operand_errors(self):
        for engine in ("leb", "analytical"):
            if engine == "leb":
                backend.ephe.select_leb(str(DATA))
            else:
                backend.ephe.select_analytical()
            with self.assertRaises(TypeError) as caught:
                backend.ephe.calc()
            self.assertIn("tjdet", str(caught.exception))
            parameters = inspect.signature(backend.ephe.calc).parameters
            self.assertEqual(tuple(parameters), ("tjdet", "planet", "flags"))
            self.assertEqual(parameters["flags"].default, 258)
            self.assertEqual(
                backend.ephe.calc(2451545, 0),
                backend.ephe.calc(tjdet=2451545, planet=0, flags=258),
            )
            self.assertEqual(
                backend.ephe.calc(2451545, planet=0),
                backend.ephe.calc(2451545, 0, 258),
            )

    def test_original_full_native_tuple_and_refusal(self):
        for engine in ("leb", "analytical"):
            if engine == "leb":
                backend.ephe.select_leb(str(DATA))
            else:
                backend.ephe.select_analytical()
            value = backend.ephe.calc(2451545, 0)
            self.assertIs(type(value), tuple)
            self.assertEqual(len(value), 2)
            self.assertIs(type(value[0]), tuple)
            self.assertEqual(len(value[0]), 6)
            self.assertTrue(all(type(word) is float for word in value[0]))
            self.assertIs(type(value[1]), int)
            backend.ephe.close()
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.calc(2451545, 0)
            self.assertTrue(backend.ephe.is_closed)
            backend.ephe.reopen()
            self.assertEqual(backend.ephe.calc(2451545, 0), value)

    def test_original_real_callback_error_keeps_identity_and_notes(self):
        class Refuse:
            def __float__(self):
                raise failure

        for engine in ("leb", "analytical"):
            if engine == "leb":
                backend.ephe.select_leb(str(DATA))
            else:
                backend.ephe.select_analytical()
            failure = RuntimeError("original day refusal")
            failure.add_note("original day note")
            with self.assertRaises(RuntimeError) as caught:
                backend.ephe.calc(Refuse(), 0)
            self.assertIs(caught.exception, failure)
            self.assertEqual(failure.__notes__[0], "original day note")

    def test_swiss_integer_errors_precede_native_read(self):
        backend.ephe.select_analytical()
        backend.ephe.close()
        for args, kwargs in [
            ([2451545, 0], {"flags": 2**65}),
            ([2451545, 2**40], {}),
            ([2451545, -(2**40)], {}),
        ]:
            with self.subTest(args=args, kwargs=kwargs):
                with self.assertRaises(OverflowError):
                    backend.ephe.calc(*args, **kwargs)
                self.assertTrue(backend.ephe.is_closed)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.calc(2451545, 0)


if __name__ == "__main__":
    unittest.main()
