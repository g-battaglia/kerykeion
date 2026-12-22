"""Installed complete native geography and heliacal transport, no Python engine."""
import unittest

from compatibility_paths import SWISS_DIR
from kerykeion.ephemeris_backend import backend


class NativeFullOutputTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(SWISS_DIR)

    def tearDown(self):
        backend.ephe.set_ephe_path(None)
        backend.ephe.select_analytical()

    def check_geometry(self, result):
        self.assertIs(type(result), tuple)
        self.assertEqual(len(result), 3)
        self.assertIs(type(result[0]), int)
        for words, count in zip(result[1:], (10, 20)):
            self.assertIs(type(words), tuple)
            self.assertEqual(len(words), count)
            self.assertTrue(all(type(v) is float for v in words))

    def test_solar_full_quiet_and_active_native_buffers(self):
        for jd in (2451545.0, 2460409.28):
            with self.subTest(jd=jd):
                self.check_geometry(backend.ephe.sol_eclipse_where(jd, 2))

    def test_occultation_full_body_native_buffers(self):
        for jd in (2451545.0, 2460409.28):
            with self.subTest(jd=jd):
                self.check_geometry(backend.ephe.lun_occult_where(jd, 0, 2))

    def test_heliacal_fifty_initialized_native_words(self):
        words = backend.ephe.heliacal_pheno_ut(2451545.0, (0, 45, 0),
            (1013.25, 15, 40, 0), (36, 1, 0, 0, 0, 0), 'Venus', 1, 2)
        self.assertIs(type(words), tuple)
        self.assertEqual(len(words), 50)
        self.assertTrue(all(type(v) is float for v in words))


if __name__ == '__main__':
    unittest.main()
