"""Selected source binding and complete native coordinate/rate transport."""
import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion import _native
from kerykeion.ephemeris_backend import backend

COORD = (45, 10, -2, 1, 0.1, -0.2)


class PublicCotransSpInvocationTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    @unittest.skipUnless(real_backend() == "libephemeris", "Lib invocation")
    def test_free_leb_binding_and_flat_split_shapes(self):
        rotate = backend.ephe.cotrans_sp
        with expect_public_failure(self, TypeError):
            rotate()
        flat = rotate(coord=COORD, eps_or_speed=23.44)
        split = rotate(coord=COORD[:3], eps_or_speed=COORD[3:], eps=23.44)
        self.assertIs(type(flat), tuple)
        self.assertEqual(len(flat), 6)
        self.assertEqual(tuple(type(item) for item in split), (tuple, tuple))
        self.assertEqual(flat, split[0] + split[1])

    @unittest.skipUnless(real_backend() == "swisseph", "Swiss invocation")
    def test_swiss_requires_eps_and_rejects_split_form(self):
        rotate = backend.ephe.cotrans_sp
        for args, kwargs in (
            ((), {}),
            ((COORD,), {"eps_or_speed": 23.44}),
            ((COORD, None), {}),
            ((COORD[:3], COORD[3:], 23.44), {}),
        ):
            with self.subTest(args=args, kwargs=kwargs), expect_public_failure(self, TypeError):
                rotate(*args, **kwargs)
        self.assertEqual(len(rotate(coord=COORD, eps=23.44)), 6)

    @unittest.skipUnless(real_backend() == "swisseph", "Swiss coordinate conversion")
    def test_swiss_refuses_nonnumeric_coordinate_and_rate(self):
        for index in (0, 2, 5):
            coord = list(COORD)
            coord[index] = "bad"
            with self.subTest(index=index), expect_public_failure(self, TypeError):
                backend.ephe.cotrans_sp(coord, 23.44)

    @unittest.skipUnless(real_backend() == "swisseph", "Swiss full geometry")
    def test_full_swiss_tuple_and_closed_lifecycle(self):
        ephe = backend.ephe
        expected = ephe.cotrans_sp(COORD, 23.44)
        ephe.close()
        result = ephe.cotrans_sp(COORD, 23.44)
        self.assertEqual(result, expected)
        self.assertEqual(tuple(type(item) for item in result), (float,) * 6)
        self.assertEqual(result[2], -2.0)
        with expect_public_failure(self, _native.NativeCalculationError):
            ephe.cotrans_sp(COORD, float("nan"))
        with expect_public_failure(self, backend.EpheSessionClosedError):
            ephe.calc_ut(2451545.0, 0)


if __name__ == "__main__":
    unittest.main()
