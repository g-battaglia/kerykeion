"""Source degree normalization preserves its snap boundary and numeric units."""

import inspect
import math
import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from utc_sdk_support import backend  # Installs the Python astronomy import guard first.


class PublicDegnormTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        backend.ephe.reopen()

    def test_signature_turns_and_positive_zero(self):
        self.assertEqual(list(inspect.signature(backend.ephe.degnorm).parameters), ["x"])
        for x, expected in ((45, 45.0), (-45, 315.0), (370, 10.0), (-370, 350.0),
                            (0.0, 0.0), (-0.0, 0.0), (-720.0, 0.0), (720, 0.0)):
            value = backend.ephe.degnorm(x=x)
            self.assertIs(type(value), float)
            self.assertEqual(value, expected)
            if expected == 0:
                # Lib snaps tiny inputs to +0 but retains a negative full turn's remainder.
                negative_turn = real_backend() == "libephemeris" and x == -720.0
                self.assertEqual(math.copysign(1.0, value), -1.0 if negative_turn else 1.0)

    def test_exclusive_snap_boundary_both_sides(self):
        below = math.nextafter(1e-13, 0.0)
        above = math.nextafter(1e-13, math.inf)
        for x in (below, -below, 5e-14, -5e-14):
            self.assertEqual(backend.ephe.degnorm(x), 0.0)
        for x in (1e-13, -1e-13, above, -above):
            self.assertNotEqual(backend.ephe.degnorm(x), 0.0)
            self.assertTrue(0.0 <= backend.ephe.degnorm(x) < 360.0)

    def test_nonfinite_values_remain_nan(self):
        for x in (math.nan, math.inf, -math.inf):
            self.assertTrue(math.isnan(backend.ephe.degnorm(x)))

    def test_nonnumeric_and_out_of_range_operands(self):
        for value in ("45", None):
            with self.subTest(value=value), expect_public_failure(self, TypeError):
                backend.ephe.degnorm(value)
        with expect_public_failure(self, OverflowError):
            backend.ephe.degnorm(10**1000)

    def test_invalid_call_shapes(self):
        with expect_public_failure(self, TypeError):
            backend.ephe.degnorm(bad=1.0)
        with expect_public_failure(self, TypeError):
            backend.ephe.degnorm(1.0, 2.0)

    def test_normalization_is_available_while_closed(self):
        backend.ephe.close()
        self.assertEqual(backend.ephe.degnorm(-10.0), 350.0)


if __name__ == "__main__":
    unittest.main()
