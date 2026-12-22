"""Public rotation, numeric distance, and handle lifecycle."""

import inspect
import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion import _native
from kerykeion.ephemeris_backend import backend


class PublicCotransTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    def test_source_signature_tuple_and_obliquity_sign(self):
        rotate = backend.ephe.cotrans
        self.assertEqual(tuple(inspect.signature(rotate).parameters), ("coord", "eps"))
        result = rotate(coord=(90.0, 0.0, 1), eps=-23.44)
        self.assertIs(type(result), tuple)
        radial_type = int if real_backend() == "libephemeris" else float
        self.assertEqual(tuple(type(word) for word in result), (float, float, radial_type))
        self.assertGreater(result[1], 0.0)
        self.assertLess(rotate((90.0, 0.0, 1), 23.44)[1], 0.0)

    def test_angles_and_numeric_distance(self):
        rotate = backend.ephe.cotrans
        angles = rotate((45.0, 10.0, 1.0), 23.44)[:2]
        if real_backend() == "libephemeris":
            for distance in (0, -2.0):
                result = rotate((45.0, 10.0, distance), 23.44)
                self.assertEqual(result[:2], angles)
                self.assertEqual(result[2], distance)
                self.assertIs(type(result[2]), type(distance))
        else:
            with expect_public_failure(self, TypeError):
                rotate((45.0, 10.0, "distance marker"), 23.44)
            self.assertEqual(rotate((45.0, 10.0, -2), 23.44)[2], -2.0)

    def test_selected_engine_data_identity_and_closed_session_free_read(self):
        ephe = backend.ephe
        identity = ephe.data_identity()
        selected = ephe.selected_backend
        coord = (45.0, 10.0, 1.0)
        expected = ephe.cotrans(coord, 23.44)
        ephe.close()
        self.assertEqual(ephe.cotrans(coord, 23.44), expected)
        with expect_public_failure(self, backend.EpheSessionClosedError):
            ephe.calc_ut(2451545.0, 0)
        ephe.reopen()
        self.assertEqual(ephe.selected_backend, selected)
        self.assertEqual(ephe.data_identity(), identity)

    def test_coordinate_refusals(self):
        rotate = backend.ephe.cotrans
        short = IndexError if real_backend() == "libephemeris" else TypeError
        for coord, error in (((), short), ((1.0, 2.0), short), (None, TypeError)):
            with self.subTest(coord=coord), expect_public_failure(self, error):
                rotate(coord, 23.44)
        with expect_public_failure(self, _native.NativeCalculationError):
            rotate((float("nan"), 10.0, 1.0), 23.44)


if __name__ == "__main__":
    unittest.main()
