"""Raw native house position radians retain degree-rate tuples and owner errors."""
import importlib.abc
import math
from compatibility_paths import LEB_FILE as DATA, reset_selected_session
import sys
import unittest

class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self,fullname,path=None,target=None):
        if fullname.partition('.')[0] in {'libephemeris','swisseph','skyfield'}:
            raise AssertionError('forbidden Python astronomy import: '+fullname)
        return None
sys.meta_path.insert(0,RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend
JD=2460111.0208333335

class PublicHouseRadiansTests(unittest.TestCase):
    def tearDown(self):
        reset_selected_session(backend)

    def test_leb_complete_positions_convert_and_degree_rates_retain_identity_values(self):
        backend.ephe.select_leb(str(DATA))
        for system in (b'P',b'G'):
            degree=backend.ephe.houses_ex2(JD,41.9,12.5,system)
            radians=backend.ephe.houses_ex2(JD,41.9,12.5,system,backend.ephe.FLG_RADIANS)
            for before,after in zip(degree[:2],radians[:2]):
                self.assertEqual(len(before),len(after))
                for x,y in zip(before,after):self.assertAlmostEqual(math.radians(x),y,places=14)
            self.assertEqual(degree[2:],radians[2:])
            self.assertEqual(backend.ephe.houses_ex(JD,41.9,12.5,system,8192),radians[:2])
    def test_sidereal_and_closed_owner(self):
        backend.ephe.select_leb(str(DATA));backend.ephe.set_sid_mode(1)
        deg=backend.ephe.houses_ex2(JD,41.9,12.5,b'P',65536)
        rad=backend.ephe.houses_ex2(JD,41.9,12.5,b'P',65536|8192)
        self.assertEqual(deg[2:],rad[2:])
        self.assertAlmostEqual(math.radians(deg[0][0]),rad[0][0],places=14)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):backend.ephe.houses_ex2(JD,41.9,12.5,b'P',8192)

if __name__=='__main__':unittest.main()
