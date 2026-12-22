"""Public civil tuples, calendar inversion and input refusal."""

import importlib.abc
import inspect
import math
import os
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import expect_public_failure


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend

JD = 2451545.0
ENGINE = os.environ.get("KERYKEION_TEST_BACKEND", backend.BACKEND_NAME)


class RevjulInvocationTests(unittest.TestCase):
    @unittest.skipUnless(ENGINE == "libephemeris", "LibEphemeris argument contract")
    def test_lib_argument_refusals(self):
        for args, error_type in (
            ([], TypeError),
            ([None], TypeError),
            ([JD, 7], ValueError),
        ):
            with self.subTest(args=args), expect_public_failure(self, error_type):
                backend.ephe.revjul(*args)

    @unittest.skipUnless(ENGINE == "swisseph", "Swiss argument contract")
    def test_swiss_argument_refusals(self):
        for args, kwargs in (
            ([], {}),
            ([None], {}),
            ([JD, None], {}),
            ([JD], {"jd": JD}),
        ):
            with self.subTest(args=args), expect_public_failure(self, TypeError):
                backend.ephe.revjul(*args, **kwargs)

    def test_public_signature_and_native_tuple_when_closed(self):
        self.assertEqual(str(inspect.signature(backend.ephe.revjul)), "(jd, cal=1)")
        backend.ephe.close()
        try:
            result = backend.ephe.revjul(jd=JD, cal=1)
            self.assertEqual(result, (2000, 1, 1, 12.0))
            self.assertIs(type(result), tuple)
            self.assertEqual(tuple(map(type, result)), (int, int, int, float))
            with expect_public_failure(self, ValueError):
                backend.ephe.revjul(JD, 7)
            with expect_public_failure(self, ValueError):
                backend.ephe.revjul(math.inf, 1)

            day_after_midnight = float.fromhex("0x1.0000000000001p-1")
            hour_word = "0x0.0p+0" if ENGINE == "libephemeris" else "0x1.8000000000000p-49"
            for calendar, date in ((0, (-4712, 1, 2)), (1, (-4713, 11, 25))):
                with self.subTest(calendar=calendar):
                    result = backend.ephe.revjul(day_after_midnight, calendar)
                    self.assertEqual(result[:3], date)
                    self.assertEqual(result[3].hex(), hour_word)

                    # Admitted endpoints of the pinned Swiss half-open guard;
                    # failure cases call only the safe installed facade.
                    first = backend.ephe.julday(-2147483648, 1, 1, 0.0, calendar)
                    end = backend.ephe.julday(2147483647, 12, 31, 24.0, calendar)
                    self.assertEqual(backend.ephe.revjul(first, calendar), (-2147483648, 1, 1, 0.0))
                    result = backend.ephe.revjul(math.nextafter(end, -math.inf), calendar)
                    self.assertEqual(result[:3], (2147483647, 12, 31))
                    self.assertEqual(result[3].hex(), "0x1.7ff4000000000p+4")
                    error_type = OverflowError if ENGINE == "libephemeris" else ValueError
                    for outside in (math.nextafter(first, -math.inf), end, math.nextafter(end, math.inf)):
                        with self.subTest(outside=outside), expect_public_failure(self, error_type):
                            backend.ephe.revjul(outside, calendar)
        finally:
            backend.ephe.reopen()


if __name__ == "__main__":
    unittest.main()
