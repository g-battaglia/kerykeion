"""Full native solar circumstances, quiet output and explicit observer."""
import importlib.abc
import inspect
import os
import sys
import unittest

class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self,fullname,path=None,target=None):
        if fullname.partition('.')[0] in {'libephemeris','swisseph','skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None
sys.meta_path.insert(0,RejectPythonAstronomy())
from failures import assert_raises_public
from kerykeion.ephemeris_backend import backend
from test_public_native_geometry_default import exact_words
DATA = os.environ.get("KERYKEION_LEB_FILE")
SEED=2460310.5
SITE=(12.5,41.9,0.0)

class PublicSolarHowTests(unittest.TestCase):
    def setUp(self):
        if not DATA:
            self.skipTest("explicit local LEB file is required")
        backend.ephe.select_leb(DATA)

    def test_signature_quiet_zeroed_attributes_and_retained_horizon(self):
        sig=inspect.signature(backend.ephe.sol_eclipse_how)
        self.assertEqual(list(sig.parameters),['tjdut','geopos','flags'])
        self.assertEqual(sig.parameters['flags'].default,2)
        status,attrs=backend.ephe.sol_eclipse_how(SEED,SITE)
        self.assertIs(type(status),int);self.assertEqual(status,0)
        self.assertIs(type(attrs),tuple);self.assertEqual(len(attrs),20)
        self.assertTrue(all(type(word) is float for word in attrs))
        self.assertTrue(all(attrs[i]==0.0 for i in (0,1,2,3,8,9,10)))
        self.assertNotEqual(attrs[4:7],(0.0,0.0,0.0))
        self.assertNotEqual(attrs[7],0.0)

    def test_ephemeris_flag_and_observer_equivalence(self):
        actual = backend.ephe.sol_eclipse_how(SEED, [12.5, 41.9, 0.0, 99.0], 33026)
        expected = backend.ephe.sol_eclipse_how(SEED, SITE, 2)
        self.assertEqual(exact_words(actual), exact_words(expected))

    def test_invalid_flags_site_and_date(self):
        assert_raises_public(TypeError, lambda: backend.ephe.sol_eclipse_how(SEED, SITE, None))
        assert_raises_public(ValueError, lambda: backend.ephe.sol_eclipse_how(SEED, []))
        for date in ("invalid-date", None):
            with self.subTest(date=date):
                assert_raises_public(TypeError, lambda: backend.ephe.sol_eclipse_how(date, SITE))
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.sol_eclipse_how(SEED, SITE))

    def test_swiss_complete_circumstances(self):
        if backend.BACKEND_NAME != "swisseph":
            self.skipTest("optional Swiss support is required")
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(os.environ["SWISSEPH_EPHE_DIR"])
        value=backend.ephe.sol_eclipse_how(SEED,SITE)
        self.assertIs(type(value[0]),int);self.assertEqual(len(value[1]),20)

    def test_native_event_observer_clock_lifecycle_and_chart_independence(self):
        maximum=2460409.28
        site=(-96.797,32.7767,0.0)
        baseline=backend.ephe.sol_eclipse_how(maximum,site)
        self.assertGreater(baseline[0],0)
        self.assertGreater(baseline[1][1],0.0)
        identity=backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type='Sidereal',sidereal_mode='LAHIRI',
                                      perspective_type='Topocentric',topo=(80,-20,100)):
            self.assertEqual(backend.ephe.sol_eclipse_how(maximum,site),baseline)
        self.assertEqual(backend.ephe.data_identity(),identity)
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.sol_eclipse_how(maximum,site))
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.sol_eclipse_how(maximum,site),baseline)

if __name__=='__main__':unittest.main()
