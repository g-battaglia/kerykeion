"""Installed v1 catalog magnitude: query family, native tuple and static lifecycle."""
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


class PublicStarMagnitudeV1Tests(unittest.TestCase):
    def setUp(self):
        self.leb_file = os.environ.get('KERYKEION_LEB_FILE',
            str(Path.home() / '.libephemeris/leb/base_core.leb2'))
        backend.ephe.select_leb(self.leb_file)
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.ephe.select_leb(self.leb_file)
        backend.ephe.set_ephe_path(None)
        backend.reset_ephemeris_session()

    def test_source_signature_and_actual_native_tuple(self):
        self.assertEqual(list(inspect.signature(backend.ephe.fixstar_mag).parameters), ['star'])
        value = backend.ephe.fixstar_mag('Spica')
        self.assertIs(type(value), tuple)
        self.assertEqual(len(value), 2)
        self.assertIs(type(value[0]), float)
        self.assertIs(type(value[1]), str)
        self.assertTrue(value[1])

    def test_v1_prefix_alias_comma_and_number_rules(self):
        expected = backend.ephe.fixstar_mag('Sirius')
        for query in ('Dog Star', 'Siri', ',alCMa', 'Sirius,wrong', 'Sirius,',
                      ' S i r i u s '):
            with self.subTest(query=query):
                self.assertEqual(backend.ephe.fixstar_mag(query), expected)
        self.assertEqual(backend.ephe.fixstar_mag('1suffix'), backend.ephe.fixstar_mag('1'))
        self.assertEqual(backend.ephe.fixstar_mag('١'), backend.ephe.fixstar_mag('1'))
        for query, form in (('Sirius%', 'name'), ('wrong,alCMa', 'nomenclature'),
                             ('', 'empty'), ('0', 'sequential'), (',ALCMa', 'nomenclature')):
            with self.subTest(query=query):
                with self.assertRaises(backend.StarNotFoundError) as caught:
                    backend.ephe.fixstar_mag(query)
                self.assertEqual(caught.exception.star_id, query)
                self.assertEqual(caught.exception.search_type, form)
                self.assertIsInstance(caught.exception, backend.DataNotFoundError)
                self.assertIsInstance(caught.exception, backend.Error)

    def test_static_read_needs_no_image_position_or_v2_substitute(self):
        reference = backend.ephe.fixstar_mag('Sirius')
        backend.ephe.close()
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=AssertionError('UT position used')), \
             patch.object(backend.ephe, 'fixstar', side_effect=AssertionError('TT position used')), \
             patch.object(backend.ephe, 'fixstar2_mag', side_effect=AssertionError('v2 query substituted')):
            self.assertEqual(backend.ephe.fixstar_mag('Siri'), reference)
        self.assertTrue(backend.ephe.is_closed)

    def test_reset_mode_site_and_trace_do_not_change_metadata(self):
        reference = backend.ephe.fixstar_mag('Spica')
        backend.ephe.set_sid_mode(1)
        backend.ephe.set_topo(12.5, 41.9, 100)
        token = backend.ephe.start_tracing()
        try:
            before = backend.ephe.get_trace_results()
            self.assertEqual(backend.ephe.fixstar_mag('Spica'), reference)
            self.assertEqual(backend.ephe.get_trace_results(), before)
        finally:
            self.assertTrue(backend.ephe.reset_tracing(token))
        backend.ephe.close()
        self.assertEqual(backend.ephe.fixstar_mag('Spica'), reference)
        self.assertTrue(backend.ephe.is_closed)
        backend.reset_ephemeris_session()
        self.assertEqual(backend.ephe.fixstar_mag('Spica'), reference)

    def test_source_character_integer_and_original_error_protocols(self):
        for query, kind in ((None, TypeError), (1, TypeError), (b'Spica', TypeError)):
            with self.subTest(query=query):
                with self.assertRaises(kind):
                    backend.ephe.fixstar_mag(query)
        for query in ('²', '²%', '²,alVir'):
            with self.subTest(query=query):
                with self.assertRaises(backend.StarNotFoundError) as caught:
                    backend.ephe.fixstar_mag(query)
                self.assertEqual(caught.exception.star_id, query)
        with self.assertRaises(TypeError):
            backend.ephe.fixstar_mag(list('unknown'))

    def test_embedded_nul_remains_a_native_lib_catalog_miss(self):
        query = 'Spica\0'
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.fixstar_mag(query)
        error = caught.exception
        self.assertEqual(error.star_id, query)
        self.assertEqual(error.search_type, 'name')
        self.assertEqual(str(error), "fixed star not found: 'Spica\0' (search type 'name')")
        self.assertIsNone(error.__cause__)
        self.assertIsNone(error.__context__)

    def test_selected_swiss_catalog_absence_never_uses_leb_metadata(self):
        try:
            backend.ephe.select_analytical()
        except RuntimeError as error:
            self.assertEqual(str(error), "native Swiss backend is unavailable in this build")
            self.assertEqual(backend.ephe.selected_backend, "leb")
            return
        with tempfile.TemporaryDirectory() as directory:
            backend.ephe.set_ephe_path(directory)
            with self.assertRaisesRegex(backend.Error, 'sefstars.txt'):
                backend.ephe.fixstar_mag('Spica')
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.fixstar_mag('Spica')
        self.assertTrue(backend.ephe.is_closed)


if __name__ == '__main__':
    unittest.main()
