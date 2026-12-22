"""Complete fixed-instant native solar geography and explicit Swiss refusal."""
import importlib.abc
import inspect
import os
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from failures import assert_raises_public
from kerykeion.ephemeris_backend import backend
from test_public_native_geometry_default import exact_words

DATA = os.environ.get("KERYKEION_LEB_FILE")
SEED = 2460409.28


class PublicSolarWhereTests(unittest.TestCase):
    def setUp(self):
        if not DATA:
            self.skipTest("explicit local LEB file is required")
        backend.ephe.select_leb(DATA)

    def test_signature_complete_native_layout_and_central_character(self):
        sig = inspect.signature(backend.ephe.sol_eclipse_where)
        self.assertEqual(list(sig.parameters), ['tjdut', 'flags'])
        self.assertEqual(sig.parameters['flags'].default, 2)
        result = backend.ephe.sol_eclipse_where(SEED)
        self.assertIs(type(result), tuple)
        self.assertIs(type(result[0]), int)
        self.assertNotEqual(result[0], 0)
        for words, count in zip(result[1:], (10, 20)):
            self.assertIs(type(words), tuple)
            self.assertEqual(len(words), count)
            self.assertTrue(all(type(word) is float for word in words))
        self.assertEqual(result[1][2:], (0.0,) * 8)
        self.assertLess(result[2][3], 0.0)

    def test_quiet_instant_retains_closest_point_and_shadow_width(self):
        value = backend.ephe.sol_eclipse_where(2460310.5)
        self.assertEqual(value[0], 0)
        self.assertNotEqual(value[1][:2], (0.0, 0.0))
        self.assertNotEqual(value[2][3], 0.0)

    def test_ephemeris_flag_equivalence(self):
        actual = backend.ephe.sol_eclipse_where(SEED, 33026)
        expected = backend.ephe.sol_eclipse_where(SEED, 2)
        self.assertEqual(exact_words(actual), exact_words(expected))

    def test_invalid_flags_and_date(self):
        assert_raises_public(TypeError, lambda: backend.ephe.sol_eclipse_where(SEED, None))
        assert_raises_public(TypeError, lambda: backend.ephe.sol_eclipse_where("date"))

    def test_chart_observer_flag_independence_and_closed_owner(self):
        value = backend.ephe.sol_eclipse_where(SEED)
        with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI',
                                      perspective_type='Topocentric', topo=(80, -20, 1250)):
            self.assertEqual(backend.ephe.sol_eclipse_where(SEED, 65538), value)
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.sol_eclipse_where(SEED))
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.sol_eclipse_where(SEED), value)

    def test_swiss_complete_initialized_geography(self):
        if backend.BACKEND_NAME != "swisseph":
            self.skipTest("optional Swiss support is required")
        backend.ephe.select_analytical()
        kind, geography, attributes = backend.ephe.sol_eclipse_where(SEED, 4)
        self.assertIs(type(kind), int)
        self.assertEqual(len(geography), 10)
        self.assertEqual(len(attributes), 20)


if __name__ == '__main__':
    unittest.main()
