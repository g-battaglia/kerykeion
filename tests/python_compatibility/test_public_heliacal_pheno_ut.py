"""Raw fifty-word heliacal phenomena, explicit site and complete layout limits."""
import importlib.abc
import inspect
import sys
import unittest

from compatibility_paths import LEB_FILE as DATA, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError('forbidden Python astronomy import: ' + fullname)
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend

SEED = 2460310.5
SITE = (12.5, 41.9, 0.0)
ATMO = (1013.25, 15.0, 40.0, 0.0)
OBSERVER = (36.0, 1.0, 0.0, 0.0, 0.0, 0.0)


class PublicHeliacalPhenoUtTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        if backend.BACKEND_NAME == "libephemeris" and backend.ephe.selected_backend != "leb":
            backend.ephe.select_leb(str(DATA))
        else:
            select_real_backend(backend.ephe, analytical=True)

    def test_complete_native_geometry_window_and_signature(self):
        sig = inspect.signature(backend.ephe.heliacal_pheno_ut)
        self.assertEqual(list(sig.parameters), ['tjdut', 'geopos', 'atmo', 'observer', 'objname', 'eventtype', 'flags'])
        self.assertEqual(sig.parameters['flags'].default, 2)
        words = backend.ephe.heliacal_pheno_ut(SEED, SITE, ATMO, OBSERVER, 'Venus', 1)
        self.assertIs(type(words), tuple)
        self.assertEqual(len(words), 50)
        self.assertTrue(all(type(word) is float for word in words))
        self.assertEqual(words[6], words[0] - words[4])
        self.assertEqual(words[7], words[2] - words[4])
        self.assertEqual(words[19], words[2] - words[0])
        self.assertEqual(words[23], words[21] - words[22])
        self.assertTrue(all(word == 0.0 for word in words[28:]))

    def test_original_owner_tuple_and_error_identity(self):
        words = backend.ephe.heliacal_pheno_ut(SEED, SITE, ATMO, OBSERVER, 'Sun', 1)
        self.assertIs(type(words), tuple)
        self.assertEqual(len(words), 50)
        with self.assertRaisesRegex(backend.Error, "Object 'NoSuchStar' not recognized"):
            backend.ephe.heliacal_pheno_ut(SEED, SITE, ATMO, OBSERVER, 'NoSuchStar', 1)

    def test_site_admission_precedes_event_and_closed_owner(self):
        with self.assertRaises(TypeError) as caught:
            backend.ephe.heliacal_pheno_ut(SEED, None, None, None, 'Venus', 0)
        self.assertEqual(str(caught.exception), "'None' is not an instance of 'Sequence'")
        self.assertEqual(caught.exception.__notes__, ["while processing 'geopos'"])
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.heliacal_pheno_ut(SEED, SITE, ATMO, OBSERVER, 'Venus', 1)
        backend.ephe.reopen()
        self.assertEqual(len(backend.ephe.heliacal_pheno_ut(SEED, SITE, ATMO, OBSERVER, 'Venus', 1)), 50)

    def test_swiss_complete_initialized_fifty_word_layout(self):
        backend.ephe.select_analytical()
        result = backend.ephe.heliacal_pheno_ut(SEED, SITE, ATMO, OBSERVER, 'Venus', 1, 4)
        self.assertIs(type(result), tuple)
        self.assertEqual(len(result), 50)
        self.assertTrue(all(type(word) is float for word in result))


if __name__ == '__main__':
    unittest.main()
