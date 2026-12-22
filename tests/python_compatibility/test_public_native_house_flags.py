"""Public raw house flags, canonical session mode and lower-g projections."""
import math
import sys
from pathlib import Path
import unittest
from kerykeion.ephemeris_backend import backend

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import real_backend, select_real_backend


class PublicNativeHouseFlagTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)
    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)
    def test_original_flags_keep_complete_public_native_shapes(self):
        for flags in [0,2,4,258,512,8192,65536]:
            with self.subTest(flags=flags):
                result=backend.ephe.houses_ex2(2451545.,41.9,12.5,b'P',flags)
                self.assertEqual([len(row) for row in result],[12,8,12,8])
                self.assertTrue(all(math.isfinite(value) for row in result for value in row))
    def test_user_sidereal_and_lowercase_sectors_preserve_source_shape(self):
        with backend.ephemeris_session(zodiac_type='Sidereal',sidereal_mode='USER',custom_ayanamsa_t0=2451545.,custom_ayanamsa_ayan_t0=23.5):
            full=backend.ephe.houses_ex2(2451545.,41.9,12.5,b'G',65536)
            lower=backend.ephe.houses_ex2(2451545.,41.9,12.5,b'g',65536)
            self.assertEqual(lower,(full[0][:12],full[1],full[2][:12],full[3]))
            self.assertEqual(backend.ephe.current_config.sidereal_mode,'USER')

if __name__=='__main__':
    unittest.main()
