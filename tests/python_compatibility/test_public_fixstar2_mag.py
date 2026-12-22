"""Installed v2 magnitude metadata, query grammar and owner-independent LEB reads."""
import importlib.abc
import inspect
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402


class PublicStarMagnitudeTests(unittest.TestCase):
    def setUp(self):
        self.leb_file = os.environ.get('KERYKEION_LEB_FILE',
            str(Path.home() / '.libephemeris/leb/base_core.leb2'))
        backend.ephe.select_leb(self.leb_file)
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.ephe.select_leb(self.leb_file)
        backend.ephe.set_ephe_path(None)
        backend.reset_ephemeris_session()

    def test_source_signature_and_native_metadata_tuple(self):
        self.assertEqual(list(inspect.signature(backend.ephe.fixstar2_mag).parameters), ['star'])
        value = backend.ephe.fixstar2_mag('Spica')
        self.assertIs(type(value), tuple)
        self.assertEqual(len(value), 2)
        self.assertIs(type(value[0]), float)
        self.assertIs(type(value[1]), str)
        self.assertTrue(value[1])

    def test_no_bound_position_owner_or_date_needed_even_closed(self):
        backend.ephe.close()
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=AssertionError('position used')), \
             patch.object(backend.ephe, 'star', side_effect=AssertionError('legacy dict used')):
            self.assertTrue(backend.ephe.fixstar2_mag('Sirius')[1])
        self.assertTrue(backend.ephe.is_closed)
        backend.reset_ephemeris_session()
        self.assertTrue(backend.ephe.fixstar2_mag('Sirius')[1])

    def test_v2_rules_and_typed_misses(self):
        expected = backend.ephe.fixstar2_mag('Sirius')
        for query in ('Dog Star', ',alCMa', 'wrong,alCMa', 'Sirius%'):
            self.assertEqual(backend.ephe.fixstar2_mag(query), expected)
        self.assertEqual(backend.ephe.fixstar2_mag('1suffix'), backend.ephe.fixstar2_mag('1'))
        for query, kind in (('Siri', 'name'), ('Sirius,wrong', 'nomenclature'),
                            ('unknown%', 'wildcard'), ('', 'empty'), ('0', 'sequential')):
            with self.subTest(query=query):
                with self.assertRaises(backend.ephe.StarNotFoundError) as error:
                    backend.ephe.fixstar2_mag(query)
                self.assertEqual(error.exception.star_id, query)
                self.assertEqual(error.exception.search_type, kind)
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.fixstar2_mag('²')
        self.assertEqual(caught.exception.star_id, '²')
        self.assertEqual(caught.exception.search_type, 'name')

    def test_embedded_nul_remains_a_native_lib_catalog_miss(self):
        query = 'Spica\0'
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.fixstar2_mag(query)
        error = caught.exception
        self.assertEqual(error.star_id, query)
        self.assertEqual(error.search_type, 'name')
        self.assertEqual(str(error), "fixed star not found: 'Spica\0' (search type 'name')")
        self.assertIsNone(error.__cause__)
        self.assertIsNone(error.__context__)

    def test_selected_analytical_catalog_absence_never_uses_leb_metadata(self):
        try:
            backend.ephe.select_analytical()
        except RuntimeError as error:
            self.assertEqual(str(error), "native Swiss backend is unavailable in this build")
            self.assertEqual(backend.ephe.selected_backend, "leb")
            return
        with tempfile.TemporaryDirectory() as directory:
            backend.ephe.set_ephe_path(directory)
            with self.assertRaisesRegex(backend.Error, 'sefstars.txt'):
                backend.ephe.fixstar2_mag('Spica')
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.fixstar2_mag('Spica')
        self.assertTrue(backend.ephe.is_closed)


if __name__ == '__main__':
    unittest.main()
