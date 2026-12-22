"""Native signed-radian differences preserve public order and closed-handle behavior."""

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


class PublicDifrad2nTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        backend.ephe.reopen()

    def test_signature_signed_half_turn_and_native_units(self):
        self.assertEqual(list(inspect.signature(backend.ephe.difrad2n).parameters),['p1', 'p2'])
        self.assertEqual(backend.ephe.difrad2n(1.0, 0.0), 1.0)
        self.assertEqual(backend.ephe.difrad2n(-1.0, 0.0), -1.0)
        self.assertEqual(backend.ephe.difrad2n(math.pi, 0.0), -math.pi)
        expected = 0.0 if real_backend() == "swisseph" else 1e-14
        self.assertEqual(backend.ephe.difrad2n(1e-14, 0.0), expected)

    def test_difference_is_available_while_closed(self):
        self.assertEqual(backend.ephe.difrad2n(1.0, 0.25), 0.75)
        backend.ephe.close()
        self.assertEqual(backend.ephe.difrad2n(1.0, 0.0), 1.0)

    def test_nonfinite_angles_and_nonnumeric_refusals(self):
        operation = backend.ephe.difrad2n
        self.assertTrue(math.isnan(operation(math.inf, 0.0)))
        for args in ((None, 0.0), (0.0, None)):
            with self.subTest(args=args), expect_public_failure(self, TypeError):
                operation(*args)

    def test_keyword_arguments_and_invalid_call_shapes(self):
        operation = backend.ephe.difrad2n
        self.assertEqual(operation(p1=1.0, p2=0.0), 1.0)
        for args, kwargs in (((), {}), ((), {"bad": 1.0}), ((0.0, 1.0, 2.0), {})):
            with self.subTest(args=args, kwargs=kwargs), expect_public_failure(self, TypeError):
                operation(*args, **kwargs)


if __name__ == "__main__":
    unittest.main()
