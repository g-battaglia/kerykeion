"""Native radian midpoints preserve raw arc choice and closed-handle behavior."""

import importlib.abc
import inspect
import math
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend
from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure


class PublicRadianMidpointTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        backend.ephe.reopen()

    def test_signature_seam_opposition_and_raw_arc_order(self):
        self.assertEqual(list(inspect.signature(backend.ephe.rad_midp).parameters),['x', 'y'])
        self.assertEqual(backend.ephe.rad_midp(0.0, 1.0), 0.5)
        self.assertEqual(backend.ephe.rad_midp(math.pi, 0.0), 1.5 * math.pi)
        self.assertEqual(backend.ephe.rad_midp(2 * math.tau, 0.0), 0.0)
        if real_backend() == "libephemeris":
            self.assertEqual(backend.ephe.rad_midp(0.0, -1e-13), 0.0)

    def test_midpoint_is_available_while_closed(self):
        backend.ephe.close()
        self.assertEqual(backend.ephe.rad_midp(0.0, 1.0), 0.5)

    def test_nonfinite_angles_and_nonnumeric_refusals(self):
        operation = backend.ephe.rad_midp
        self.assertTrue(math.isnan(operation(math.inf, 0.0)))
        for args in ((None, 0.0), (0.0, None)):
            with self.subTest(args=args), expect_public_failure(self, TypeError):
                operation(*args)

    def test_keyword_arguments_and_invalid_call_shapes(self):
        operation = backend.ephe.rad_midp
        self.assertEqual(operation(x=0.0, y=1.0), 0.5)
        for args, kwargs in (
            ((), {}),
            ((), {"bad": 1.0}),
            ((0.0, 1.0, 2.0), {}),
            ((), {"x": 0.0, "y": 1.0, "bad": 2.0}),
        ):
            with self.subTest(args=args, kwargs=kwargs), expect_public_failure(self, TypeError):
                operation(*args, **kwargs)


if __name__ == "__main__":
    unittest.main()
