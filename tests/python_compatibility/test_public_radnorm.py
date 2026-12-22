"""Pure radian normalization preserves source snap, native selection and errors."""

import inspect
import math
import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from utc_sdk_support import backend  # Installs the Python astronomy import guard first.


class PublicRadnormTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        backend.ephe.reopen()

    def test_signature_radian_wrap_and_snap_boundary(self):
        self.assertEqual(list(inspect.signature(backend.ephe.radnorm).parameters),['x'])
        self.assertEqual(backend.ephe.radnorm(-math.pi / 4), 7 * math.pi / 4)
        self.assertEqual(backend.ephe.radnorm(-1e-14), 0.0)
        self.assertGreater(backend.ephe.radnorm(-1e-13), 0.0)
        expected = -0.0 if real_backend() == "libephemeris" else 0.0
        self.assertEqual(backend.ephe.radnorm(-math.tau).hex(), expected.hex())
        self.assertEqual(backend.ephe.radnorm(-0.0).hex(), (0.0).hex())

    def test_normalization_is_available_while_closed(self):
        backend.ephe.close()
        self.assertEqual(backend.ephe.radnorm(1.0), 1.0)

    def test_nonfinite_values_and_nonnumeric_refusals(self):
        for value in (math.inf, math.nan):
            self.assertTrue(math.isnan(backend.ephe.radnorm(value)))
        for value in ("1", None):
            with self.subTest(value=value), expect_public_failure(self, TypeError):
                backend.ephe.radnorm(value)

    def test_keyword_arguments_and_invalid_call_shapes(self):
        normalize = backend.ephe.radnorm
        self.assertEqual(normalize(x=1.0), 1.0)
        for args, kwargs in (((), {"bad": 1.0}), ((1.0, 2.0), {}),
                             ((), {"x": 1.0, "bad": 2.0})):
            with self.subTest(args=args, kwargs=kwargs), expect_public_failure(self, TypeError):
                normalize(*args, **kwargs)


if __name__ == "__main__":
    unittest.main()
