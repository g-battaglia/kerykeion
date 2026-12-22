"""Public coordinate/rate rotation forms and position results."""
import inspect
import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion import _native
from kerykeion.ephemeris_backend import backend


class PublicCotransSpTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    def test_source_signature_shapes_and_direction(self):
        rotate = backend.ephe.cotrans_sp
        signature = inspect.signature(rotate)
        self.assertEqual(tuple(signature.parameters), ("coord", "eps_or_speed", "eps"))
        self.assertIsNone(signature.parameters["eps"].default)
        coord = (90, 0, 1, 1, 0.1, 0)
        if real_backend() == "libephemeris":
            flat = rotate(coord=coord, eps_or_speed=-23.44)
            split = rotate(coord=coord[:3], eps_or_speed=coord[3:], eps=-23.44)
            self.assertIs(type(split), tuple)
            self.assertTrue(all(type(part) is tuple and len(part) == 3 for part in split))
            self.assertEqual(flat, split[0] + split[1])
        else:
            flat = rotate(coord=coord, eps=-23.44)
        self.assertIs(type(flat), tuple)
        self.assertEqual(len(flat), 6)
        self.assertTrue(all(type(word) is float for word in flat))
        self.assertGreater(flat[1], 0.0)
        self.assertLess(rotate(coord, 23.44)[1], 0.0)

    @unittest.skipUnless(real_backend() == "libephemeris", "Lib scalar conversion")
    def test_radial_and_rate_float_coercion(self):
        rotate = backend.ephe.cotrans_sp
        self.assertEqual(
            rotate(("45", "10", "-2", "1", ".1", "-.2"), "23.44"),
            rotate((45, 10, -2, 1, 0.1, -0.2), 23.44),
        )
        for radius in (0, -2, "3"):
            value = rotate((45, 10, radius, 1, 0.1, "-.2"), 23.44)
            self.assertEqual(value[2], float(radius))
            self.assertEqual(value[5], -0.2)
            self.assertIs(type(value[2]), float)

    def test_selected_engine_and_closed_session_free_read(self):
        ephe = backend.ephe
        selected = ephe.selected_backend
        identity = ephe.data_identity()
        coord = (45, 10, 0, 1, 0.1, -0.2)
        before = ephe.cotrans_sp(coord, 23.44)
        ephe.close()
        self.assertEqual(ephe.cotrans_sp(coord, 23.44), before)
        with expect_public_failure(self, backend.EpheSessionClosedError):
            ephe.calc_ut(2451545.0, 0)
        ephe.reopen()
        self.assertEqual(ephe.selected_backend, selected)
        self.assertEqual(ephe.data_identity(), identity)
        if real_backend() == "libephemeris":
            reflected = ephe.cotrans_sp((-10, 120, 1, 1, 0.1, 0), 0)
            for value, expected in zip(reflected, (170, 60, 1, 1, -0.1, 0), strict=True):
                self.assertAlmostEqual(value, expected, delta=1e-9)
            self.assertEqual(ephe.cotrans_sp((270, 90, 1, 0.1, 0.2, 0), 0)[4], 0.0)

    def test_coordinate_and_obliquity_refusals(self):
        rotate = backend.ephe.cotrans_sp
        lib = real_backend() == "libephemeris"
        short = IndexError if lib else TypeError
        for args, error in (
            (((), 23.44), short),
            (((1, 2, 3), 23.44), short),
            ((None, 23.44), TypeError),
            (((1, 2, 3), (), 23.44), short),
            (((45, 10, 1, 1, 0.1, 0), "bad epsilon"), ValueError if lib else TypeError),
        ):
            with self.subTest(args=args), expect_public_failure(self, error):
                rotate(*args)
        with expect_public_failure(self, _native.NativeCalculationError):
            rotate((45, 10, 1, float("nan"), 0.1, 0), 23.44)


if __name__ == "__main__":
    unittest.main()
