"""Full native heliacal visibility words and the shared raw factory call."""
import importlib.abc
import inspect
import sys
import unittest
from unittest.mock import patch

from compatibility_paths import LEB_FILE as DATA, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend
from kerykeion.heliacal import factory

SEED = 2460310.5
SITE = (12.5, 41.9, 0.0)
ATMO = factory.DEFAULT_ATMO
OBSERVER = factory.DEFAULT_OBSERVER


class PublicHeliacalUtTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_signature_complete_native_visibility_window(self):
        sig = inspect.signature(backend.ephe.heliacal_ut)
        self.assertEqual(list(sig.parameters), ['tjdut', 'geopos', 'atmo', 'observer', 'objname', 'eventtype', 'flags'])
        self.assertEqual(sig.parameters['flags'].default, 2)
        value = backend.ephe.heliacal_ut(SEED, SITE, ATMO, OBSERVER, 'Venus', 1)
        self.assertIs(type(value), tuple)
        self.assertEqual(len(value), 3)
        self.assertTrue(all(type(word) is float for word in value))
        self.assertGreater(value[0], 0.0)
        self.assertLessEqual(value[0], value[1])
        self.assertLessEqual(value[1], value[2])

    def test_native_event_and_reporting_metadata(self):
        for name, value in [('HELIACAL_RISING', 1), ('HELIACAL_SETTING', 2),
                            ('EVENING_FIRST', 3), ('MORNING_LAST', 4),
                            ('HELFLAG_OPTICAL_PARAMS', 512), ('HELFLAG_NO_DETAILS', 1024)]:
            self.assertIs(type(getattr(backend.ephe, name)), int)
            self.assertEqual(getattr(backend.ephe, name), value)

    def test_full_owner_identity_no_details_and_original_error(self):
        first, optimum, end = backend.ephe.heliacal_ut(
            SEED, SITE, ATMO, OBSERVER, 'Venus', 1, backend.ephe.HELFLAG_NO_DETAILS)
        self.assertGreater(first, SEED)
        self.assertEqual((optimum, end), (0.0, 0.0))
        with self.assertRaisesRegex(backend.Error, "Object 'NoSuchStar' not recognized"):
            backend.ephe.heliacal_ut(SEED, SITE, ATMO, OBSERVER, 'NoSuchStar', 1)

    def test_source_event_before_tuple_admission_and_moon_rule(self):
        with self.assertRaises(TypeError) as malformed:
            backend.ephe.heliacal_ut(None, None, None, None, 'Venus', 0)
        self.assertEqual(str(malformed.exception), 'must be real number, not NoneType')
        self.assertEqual(malformed.exception.__notes__, ["while processing 'tjdut'"])
        with self.assertRaises(backend.Error) as invalid:
            backend.ephe.heliacal_ut(SEED, (), (), (), 'NoSuchStar', 0)
        self.assertEqual(str(invalid.exception),
                         'heliacal_ut: Invalid event_type: 0. Use HELIACAL_RISING, HELIACAL_SETTING, EVENING_FIRST, or MORNING_LAST.')
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.heliacal_ut(SEED, SITE, ATMO, OBSERVER, 'Moon', 1)
        self.assertEqual(str(caught.exception), 'heliacal_ut: morning first (event type 1) does not exist for the Moon')

    def test_closed_owner(self):
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.heliacal_ut(SEED, SITE, ATMO, OBSERVER, 'Venus', 1)

    def test_factory_uses_raw_tuple_once_and_original_zero_guard(self):
        instance = factory.HeliacalFactory()
        marker = (SEED + 1.0, SEED + 1.1, SEED + 1.2)
        with patch.object(backend.ephe, 'heliacal_ut', create=True, return_value=marker) as raw, \
             patch.object(backend.ephe, 'heliacal', side_effect=AssertionError('legacy')):
            value = instance.next_heliacal_rising(SEED, 'Venus', SITE)
        raw.assert_called_once_with(SEED, SITE, ATMO, OBSERVER, 'Venus', 1, 0)
        self.assertEqual(value.julian_day, marker[0])
        with patch.object(backend.ephe, 'heliacal_ut', create=True, return_value=(0.0, 0.0, 0.0)):
            with self.assertRaisesRegex(factory.KerykeionException, "No heliacal rising found for 'Venus'") as caught:
                instance.next_heliacal_rising(SEED, 'Venus', SITE)
        self.assertIsInstance(caught.exception.__cause__, ValueError)
        self.assertEqual(str(caught.exception.__cause__),
                         'No heliacal event found for Venus (event type 1) in the search window.')


if __name__ == '__main__':
    unittest.main()
