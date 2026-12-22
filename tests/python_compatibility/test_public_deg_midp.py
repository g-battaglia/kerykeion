"""Native degree midpoints preserve raw arc choice and closed-handle behavior."""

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
from compatibility_paths import select_real_backend
from failures import expect_public_failure


class PublicDegreeMidpointTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        backend.ephe.reopen()

    def test_signature_seam_opposition_and_raw_arc_order(self):
        self.assertEqual(list(inspect.signature(backend.ephe.deg_midp).parameters),['x1', 'x2'])
        self.assertEqual(backend.ephe.deg_midp(350.0, 10.0), 0.0)
        self.assertEqual(backend.ephe.deg_midp(180.0, 0.0), 270.0)
        self.assertEqual(backend.ephe.deg_midp(720.0, 0.0), 0.0)
        self.assertLess(abs(backend.ephe.deg_midp(-1e-12, 179.999999999999)-90.0), 1e-9)

    def test_midpoint_is_available_while_closed(self):
        backend.ephe.close()
        self.assertEqual(backend.ephe.deg_midp(350.0, 10.0), 0.0)

    def test_nonfinite_angles_and_nonnumeric_refusals(self):
        operation = backend.ephe.deg_midp
        self.assertTrue(math.isnan(operation(math.inf, 0.0)))
        for args in ((None, 0.0), (0.0, None)):
            with self.subTest(args=args), expect_public_failure(self, TypeError):
                operation(*args)

    def test_keyword_arguments_and_invalid_call_shapes(self):
        operation = backend.ephe.deg_midp
        self.assertEqual(operation(x1=0.0, x2=90.0), 45.0)
        for args, kwargs in (((), {}), ((), {"bad": 1.0}), ((0.0, 1.0, 2.0), {})):
            with self.subTest(args=args, kwargs=kwargs), expect_public_failure(self, TypeError):
                operation(*args, **kwargs)


if __name__ == "__main__":
    unittest.main()
