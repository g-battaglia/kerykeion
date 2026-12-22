"""Direct TT positions retain native clocks, six words and actual flags."""
import importlib.abc
import inspect
import math
from compatibility_paths import LEB_FILE as DATA, reset_selected_session
import sys
import unittest
from unittest.mock import Mock, patch

class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris','swisseph','skyfield'}:
            raise AssertionError('forbidden Python astronomy import: '+fullname)
        return None
sys.meta_path.insert(0,RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend
JD=2451545.0

class PublicCalcTtTests(unittest.TestCase):
    def setUp(self):backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        reset_selected_session(backend)

    def test_signature_six_native_words_and_actual_tt_echo(self):
        sig=inspect.signature(backend.ephe.calc)
        self.assertEqual(list(sig.parameters),['tjdet','planet','flags'])
        self.assertEqual(sig.parameters['flags'].default,258)
        for flags in (0,2,258):
            value=backend.ephe.calc(JD,0,flags)
            self.assertIs(type(value),tuple)
            self.assertIs(type(value[0]),tuple)
            self.assertEqual(len(value[0]),6)
            self.assertTrue(all(type(word) is float for word in value[0]))
            self.assertEqual(value[1],flags)
            if not flags&256:self.assertEqual(value[0][3:],(0.0,0.0,0.0))
    def test_tt_is_distinct_from_ut_and_nutation_echo_is_preserved(self):
        tt=backend.ephe.calc(JD,0)[0]
        ut=backend.ephe.calc_ut(JD,0)[0]
        self.assertGreater(abs(tt[0]-ut[0]),1e-7)
        value=backend.ephe.calc(JD,-1,0)
        self.assertEqual(len(value[0]),6)
        self.assertEqual(value[1],0)
    def test_closed_owner_and_explicit_swiss_tt(self):
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):backend.ephe.calc(JD,0)
        backend.ephe.select_analytical()
        value=backend.ephe.calc(JD,0,260)
        self.assertEqual(len(value[0]),6)
        self.assertEqual(value[1]&7,4)
    def test_native_typed_observer_and_curated_body_errors(self):
        with self.assertRaises(backend.ConfigurationError) as caught:
            backend.ephe.calc(JD,0,258|32768)
        self.assertEqual(vars(caught.exception),{'message':'set_topo() must be called before FLG_TOPOCTR',
                                                'missing_config':None,'suggestion':None})
        with self.assertRaises(backend.UnknownBodyError) as caught:
            backend.ephe.calc(JD,999999)
        self.assertEqual(caught.exception.body_id,999999)
    def test_native_format_flag_metadata_and_radian_layout(self):
        self.assertEqual(backend.ephe.FLG_XYZ,4096)
        self.assertEqual(backend.ephe.FLG_RADIANS,8192)
        degrees=backend.ephe.calc(JD,0)[0]
        radians=backend.ephe.calc(JD,0,258|backend.ephe.FLG_RADIANS)[0]
        self.assertAlmostEqual(radians[0],math.radians(degrees[0]),places=14)
        self.assertAlmostEqual(radians[1],math.radians(degrees[1]),places=14)
        self.assertEqual(radians[2],degrees[2])

if __name__=='__main__':unittest.main()
