"""Public Delta T arguments, original exceptions and native day units."""

import importlib.abc
import inspect
import math
import os
from pathlib import Path
import struct
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
JD = 2451545.0


class DeltatInvocationTests(unittest.TestCase):
    def setUp(self):
        if backend.BACKEND_NAME == "libephemeris":
            backend.ephe.select_leb(str(DATA))
            self.owner = _native.LebSession(str(DATA))
        else:
            backend.ephe.select_analytical()
            self.owner = _native.MoshierSession()

    def test_leb_free_call_and_unicode_admission(self):
        self.assertEqual(list(inspect.signature(backend.ephe.deltat).parameters), ["tjdut"])
        leb = backend.BACKEND_NAME == "libephemeris"
        for args, kwargs, expected in (
            ([], {}, "deltat() missing 1 required positional argument: 'tjdut'" if leb
             else "function missing required argument 'tjdut' (pos 1)"),
            ([JD], {"tjdut": JD}, "deltat() got multiple values for argument 'tjdut'" if leb
             else "function takes at most 1 argument (2 given)"),
            (["2451545.0"], {}, "must be real number, not str"),
        ):
            with self.subTest(args=args), self.assertRaises(TypeError) as caught:
                backend.ephe.deltat(*args, **kwargs)
            self.assertEqual(str(caught.exception), expected)
            self.assertIsNone(caught.exception.__context__)
            self.assertIsNone(caught.exception.__cause__)

    def test_swiss_required_day_count_and_scalar_errors(self):
        for args, kwargs in (([JD, JD], {}), ([], {"tjdut": JD, "bad": 1}), ([None], {})):
            with self.subTest(args=args), self.assertRaises(TypeError) as caught:
                backend.ephe.deltat(*args, **kwargs)
            self.assertIsNone(caught.exception.__context__)
            self.assertIsNone(caught.exception.__cause__)

    def test_original_scalar_exception_identity_notes_and_control_flow(self):
        for error_type in (RuntimeError, SystemExit):
            error = error_type("original day failure")
            error.add_note("original note")

            class FloatFailure:
                def __float__(self):
                    raise error

            with self.subTest(error_type=error_type), self.assertRaises(error_type) as caught:
                backend.ephe.deltat(FloatFailure())
            self.assertIs(caught.exception, error)
            notes = ["original note"]
            if backend.BACKEND_NAME == "libephemeris":
                notes.append("while processing 'tjdut'")
            self.assertEqual(error.__notes__, notes)

    def test_native_result_day_units_and_original_native_error(self):
        for day in (JD, 2460111.0208333335):
            actual = backend.ephe.deltat(tjdut=day)
            self.assertIs(type(actual), float)
            self.assertTrue(0.0 < actual < 1.0)
            self.assertEqual(struct.pack("!d", actual), struct.pack("!d", self.owner.deltat(day)))
        with self.assertRaises(_native.NativeCalculationError) as expected:
            self.owner.deltat(math.nan)
        with self.assertRaises(_native.NativeCalculationError) as actual:
            backend.ephe.deltat(math.nan)
        self.assertEqual(actual.exception.args, expected.exception.args)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.deltat(JD)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.deltat(JD), self.owner.deltat(JD))


if __name__ == "__main__":
    unittest.main()
