"""Invocation contracts and scalar admission through the actual native facade."""

import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion import _native
from kerykeion.ephemeris_backend import backend


class CotransInvocationTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    @unittest.skipUnless(real_backend() == "libephemeris", "Lib invocation")
    def test_leb_required_arguments_and_distance_value(self):
        with expect_public_failure(self, TypeError):
            backend.ephe.cotrans()
        with expect_public_failure(self, TypeError):
            backend.ephe.cotrans((45, 10, 2), None)
        self.assertEqual(backend.ephe.cotrans((45, 10, 2), 23.44)[2], 2)

    @unittest.skipUnless(real_backend() == "swisseph", "Swiss invocation")
    def test_swiss_requires_coordinates_and_obliquity(self):
        for args in ((), ((45, 10, 2),), ((45, 10, 2), None)):
            with self.subTest(args=args), expect_public_failure(self, TypeError):
                backend.ephe.cotrans(*args)

    @unittest.skipUnless(real_backend() == "swisseph", "Swiss coordinate conversion")
    def test_swiss_refuses_nonnumeric_longitude(self):
        with expect_public_failure(self, TypeError):
            backend.ephe.cotrans(("45", 10, 2), 23.44)

    @unittest.skipUnless(real_backend() == "swisseph", "Swiss full geometry")
    def test_full_swiss_tuple_distance_and_closed_lifecycle(self):
        ephe = backend.ephe
        coord = (45, 10, -2)
        expected = ephe.cotrans(coord, 23.44)
        ephe.close()
        result = ephe.cotrans(coord, 23.44)
        self.assertEqual(result, expected)
        self.assertEqual(tuple(type(word) for word in result), (float, float, float))
        self.assertEqual(result[2], -2.0)
        with expect_public_failure(self, _native.NativeCalculationError):
            ephe.cotrans((float("nan"), 10, -2), 23.44)
        with expect_public_failure(self, backend.EpheSessionClosedError):
            ephe.calc_ut(2451545.0, 0)


if __name__ == "__main__":
    unittest.main()
