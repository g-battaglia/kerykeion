"""Direct TT full phenomena transport, ordering and real native owner behavior."""
import importlib.abc
import inspect
import math
import sys
import unittest
import warnings
from unittest.mock import patch

from compatibility_paths import LEB_FILE as DATA, real_backend
from phenomena_sdk_support import assert_native_phenomena

class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError('forbidden Python astronomy import: ' + fullname)
        return None
sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend
JD = 2451545.0

class PublicPhenoTtTests(unittest.TestCase):
    def setUp(self): backend.ephe.select_leb(str(DATA))
    def tearDown(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))
    def test_signature_full_twenty_words_and_tt_clock(self):
        sig = inspect.signature(backend.ephe.pheno)
        self.assertEqual(list(sig.parameters), ['tjdet', 'planet', 'flags'])
        self.assertEqual(sig.parameters['flags'].default, 2)
        for body in (0, 1, 2, 3):
            values = backend.ephe.pheno(JD, body)
            self.assertIs(type(values), tuple)
            self.assertEqual(len(values), 20)
            self.assertTrue(all(type(word) is float for word in values))
        self.assertGreater(abs(backend.ephe.pheno(JD, 1)[2] - backend.ephe.pheno_ut(JD, 1)[2]), 1e-7)
        self.assertGreater(backend.ephe.pheno(JD, 1)[5], 0.0)
    def test_original_owner_transport_and_error_identity(self):
        with patch.object(backend.ephe, "pheno_ut", side_effect=AssertionError("UT facade")):
            assert_native_phenomena(
                self, backend.ephe, backend.Error, "pheno", ("libephemeris",),
                [(JD, 3, 18), (JD, 9999, 2)],
            )
    def test_native_degenerate_first_and_inert_frame_flags(self):
        for body in (14, -1):
            values = backend.ephe.pheno(JD, body, 2)
            self.assertEqual(len(values), 20)
            if body == -1:
                self.assertTrue(all(math.isnan(word) for word in values[:3]))
                self.assertEqual(values[3:], (0.0,) * 17)
            else:
                self.assertEqual(values, (0.0, 0.0, 0.0, 180.0) + (0.0,) * 16)
        plain = backend.ephe.pheno(JD, 3)
        for flags in (66, 16386, 65538, 2050, 4098, 8194):
            self.assertEqual(backend.ephe.pheno(JD, 3, flags), plain)
        with backend.ephemeris_session(perspective_type='Topocentric', topo=(12.5, 41.9, 100)):
            top = backend.ephe.pheno(JD, 1, 32770)
        self.assertNotEqual(top[3], backend.ephe.pheno(JD, 1)[3])
    def test_none_tt_warning_order_precedes_source_operand_error(self):
        for policy in ("always", "error"):
            with self.subTest(policy=policy), warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter(policy)
                with self.assertRaisesRegex(TypeError, "^must be real number, not NoneType$") as error:
                    backend.ephe.pheno(None, 0)
            self.assertEqual(error.exception.__notes__, ["while processing 'tjdet'"])
            self.assertEqual(caught, [])
    def test_selected_owner_identity_closed_and_explicit_swiss(self):
        before = backend.ephe.data_identity()
        backend.ephe.pheno(JD, 2)
        self.assertEqual(before, backend.ephe.data_identity())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError): backend.ephe.pheno(JD, 2)
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.reopen()
        values = backend.ephe.pheno(JD, 2, 4)
        self.assertEqual(len(values), 20)
        self.assertGreater(values[0], 0.0)

if __name__ == '__main__': unittest.main()
