"""Public typed node/apsis routes, complete vectors and convenience fields."""
import math
import unittest
from compatibility_paths import select_real_backend
from failures import expect_public_failure
from kerykeion import _native
from kerykeion.ephemeris_backend import backend


class NativeNodesFacadeTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_raw_methods_keep_four_six_word_vectors(self):
        for name in ['nod_aps', 'nod_aps_ut']:
            method = getattr(backend.ephe, name)
            for model in [1, 2]:
                result = method(2451545., 4, model, 260)
                self.assertIs(type(result), tuple)
                self.assertEqual(len(result), 4)
                self.assertTrue(all(type(row) is tuple and len(row) == 6 for row in result))
                self.assertTrue(all(type(value) is float for row in result for value in row))

    def test_convenience_keeps_method_and_canonical_fields(self):
        for model in ['mean', 'osculating']:
            result = backend.ephe.nodes(2451545., 4, model)
            self.assertEqual(list(result), ['body', 'point', 'method', 'ascending_longitude',
                'descending_longitude', 'perihelion_longitude', 'aphelion_longitude'])
            self.assertEqual((result['body'], result['point'], result['method']), (4, 'Mars', model))
            self.assertTrue(all(math.isfinite(result[name]) for name in list(result)[3:]))
        for day, body, model in [(float('nan'), 0, 'unknown'), (2451545., 0, 'mean'),
                                  (2451545., 9999, 'mean'), (2451545., 4, 'unknown')]:
            with expect_public_failure(self, _native.NativeCalculationError):
                backend.ephe.nodes(day, body, model)


if __name__ == '__main__':
    unittest.main()
