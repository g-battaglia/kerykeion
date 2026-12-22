"""Selected calendar invocation and the signed civil field domain."""

import importlib.abc
import inspect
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

ENGINE = os.environ.get("KERYKEION_TEST_BACKEND", backend.BACKEND_NAME)


class JuldayInvocationTests(unittest.TestCase):
    @unittest.skipUnless(ENGINE == "libephemeris", "LibEphemeris argument contract")
    def test_lib_argument_refusals(self):
        for args in (
            (),
            (None, 1, 1),
            (2000, None, 1),
            (2000, 1, 1, None),
        ):
            with self.subTest(args=args), expect_public_failure(self, TypeError):
                backend.ephe.julday(*args)

    def test_signed_components_normalize_and_fractional_components_refuse(self):
        for args, expected in (
            ((2000, 0, 1), (1999, 12, 1)),
            ((2000, 13, 1), (2001, 1, 1)),
            ((2000, 1, -1), (1999, 12, 30)),
            ((2000, 1, 256), (2000, 9, 12)),
        ):
            with self.subTest(args=args):
                self.assertEqual(backend.ephe.julday(*args).hex(), backend.ephe.julday(*expected).hex())
        for args in ((2000.5, 1, 1), (2000, 1.5, 1), (2000, 1, 1.5)):
            with self.subTest(args=args), expect_public_failure(self, TypeError):
                backend.ephe.julday(*args)
        self.assertEqual(backend.ephe.julday(2000, 1, 1, 12.5), 2451545.0 + 0.5 / 24.0)

    @unittest.skipUnless(ENGINE == "swisseph", "Swiss argument contract")
    def test_swiss_argument_refusals(self):
        for args, kwargs in (
            ([], {}),
            ([2000.5, 1, 1], {}),
            ([2000, 1, 1], {"year": 2000}),
            ([2000, 1, 1], {"gregflag": 0}),
        ):
            with self.subTest(args=args, kwargs=kwargs), expect_public_failure(self, TypeError):
                backend.ephe.julday(*args, **kwargs)

    def test_public_signature_and_julian_day_when_closed(self):
        backend.ephe.close()
        try:
            self.assertEqual(str(inspect.signature(backend.ephe.julday)),
                             "(year, month, day, hour=12.0, cal=1)")
            self.assertEqual(backend.ephe.julday(year=2000, month=1, day=1), 2451545.0)
        finally:
            backend.ephe.reopen()


if __name__ == "__main__":
    unittest.main()
