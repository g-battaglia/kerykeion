"""Source session manager yields the actual compatibility input flag word."""

import importlib.abc
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from compatibility_paths import select_real_backend
from kerykeion.ephemeris_backend import backend  # noqa: E402


class PublicSessionFlagsTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_default_yields_source_integer_flag_word(self):
        with backend.ephemeris_session() as flags:
            self.assertIs(type(flags), int)
            self.assertEqual(flags, 258)
            self.assertEqual(len(backend.ephe.calc_ut(2451545, 0, flags)[0]), 6)
        self.assertIsNone(backend.ephe.current_config)

    def test_source_perspective_bits_compose_with_sidereal(self):
        for perspective, bit in [('Apparent Geocentric', 0), ('True Geocentric', 16),
                                 ('Heliocentric', 8), ('Barycentric', 16384),
                                 ('Topocentric', 32768), ('Selenocentric', 0),
                                 ('Mercurycentric', 0), ('Venuscentric', 0),
                                 ('Marscentric', 0), ('Jupitercentric', 0),
                                 ('Saturncentric', 0)]:
            kwargs = dict(zodiac_type='Sidereal', sidereal_mode='LAHIRI',
                          perspective_type=perspective)
            if perspective == 'Topocentric': kwargs['topo'] = (12.5, 41.9, 100)
            with backend.ephemeris_session(**kwargs) as flags:
                self.assertIs(type(flags), int)
                self.assertEqual(flags, 258 | bit | 65536)
        self.assertIsNone(backend.ephe.current_config)



if __name__ == '__main__':
    unittest.main()
