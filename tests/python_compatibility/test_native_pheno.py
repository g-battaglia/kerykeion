"""Public typed phenomena routes, shapes and convenience admission."""
import math
import unittest
from compatibility_paths import LEB_FILE, real_backend
from failures import expect_public_failure
from kerykeion import _native
from kerykeion.ephemeris_backend import backend


class NativePhenoTests(unittest.TestCase):
    def setUp(self):
        if real_backend() == 'swisseph':
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(LEB_FILE))

    def test_raw_methods_keep_twenty_float_words(self):
        for name in ['pheno', 'pheno_ut']:
            method = getattr(backend.ephe, name)
            result = method(2451545., 1, 4)
            self.assertIs(type(result), tuple)
            self.assertEqual(len(result), 20)
            self.assertTrue(all(type(value) is float for value in result))

    def test_convenience_keeps_canonical_fields(self):
        result = backend.ephe.phenomena(2451545., 3)
        self.assertEqual(list(result), ['body', 'point', 'phase_angle', 'phase',
            'elongation', 'apparent_diameter', 'apparent_magnitude'])
        self.assertEqual((result['body'], result['point']), (3, 'Venus'))
        self.assertTrue(all(math.isfinite(result[name]) for name in list(result)[2:]))
        for day, body in [(float('nan'), 9999), (2451545., 9999)]:
            with expect_public_failure(self, _native.NativeCalculationError):
                backend.ephe.phenomena(day, body)


if __name__ == '__main__':
    unittest.main()
