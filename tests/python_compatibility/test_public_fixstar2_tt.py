"""Installed direct-TT v2 star entry: source signature and complete native tuple shape."""
import importlib.abc
import inspect
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402


class PublicFixstar2TtTests(unittest.TestCase):
    def setUp(self):
        path = os.environ.get("KERYKEION_LEB_FILE", str(Path.home() / ".libephemeris/leb/base_core.leb2"))
        backend.ephe.select_leb(path)
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.ephe.reopen()
        backend.reset_ephemeris_session()

    def test_source_signature_and_default(self):
        signature = inspect.signature(backend.ephe.fixstar2)
        self.assertEqual(list(signature.parameters), ['star', 'tjdet', 'flags'])
        self.assertEqual(signature.parameters['flags'].default, 2)

    def test_complete_six_word_tuple_resolved_identity_and_native_flag_type(self):
        result = backend.ephe.fixstar2('Spica', 2451545.0, 2)
        self.assertIs(type(result), tuple)
        self.assertEqual(len(result), 3)
        self.assertIs(type(result[0]), tuple)
        self.assertEqual(len(result[0]), 6)
        self.assertTrue(all(isinstance(word, float) for word in result[0]))
        self.assertIs(type(result[1]), str)
        self.assertTrue(result[1])
        self.assertIs(type(result[2]), int)

    def test_v2_exact_alias_comma_sorted_numeric_and_wildcard_forms(self):
        reference = backend.ephe.fixstar2('Sirius', 2451545.0)
        for name in ('sirius', 'S i r i u s', 'Dog Star', ',alCMa', 'ignored,alCMa', 'Sir%'):
            with self.subTest(name=name):
                self.assertEqual(backend.ephe.fixstar2(name, 2451545.0), reference)
        numeric = backend.ephe.fixstar2('1suffix', 2451545.0)
        self.assertEqual(numeric, backend.ephe.fixstar2('1', 2451545.0))
        for name, form in (('', 'empty'), ('Siri', 'name'), ('Sirius,wrong', 'nomenclature'), ('0', 'sequential')):
            with self.subTest(name=name):
                with self.assertRaises(backend.StarNotFoundError) as caught:
                    backend.ephe.fixstar2(name, 2451545.0)
                self.assertEqual(caught.exception.star_id, name)
                self.assertEqual(caught.exception.search_type, form)

    def test_character_iterable_miss_keeps_v2_native_message_and_original_input(self):
        query = list('unknown')
        with self.assertRaises(TypeError):
            backend.ephe.fixstar2(query, 2451545.0)
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.fixstar2('unknown', 2451545.0)
        self.assertIn('unknown', caught.exception.message)
        self.assertEqual(caught.exception.star_id, 'unknown')
        self.assertEqual(caught.exception.search_type, 'name')

    def test_full_rates_native_flag_normalization_and_legacy_independence(self):
        with patch.object(backend.ephe, 'star', side_effect=AssertionError('legacy star used')), \
             patch.object(backend.ephe, 'fixstar_ut', side_effect=AssertionError('v1 substituted')), \
             patch.object(backend.ephe, 'fixstar2_ut', side_effect=AssertionError('TT passed through UT')):
            plain = backend.ephe.fixstar2('Spica', 2451545.0, 0)
            moving = backend.ephe.fixstar2('Spica', 2451545.0, 258)
            speed3 = backend.ephe.fixstar2('Spica', 2451545.0, 130)
        self.assertEqual(plain[0][3:], (0.0, 0.0, 0.0))
        self.assertTrue(any(word != 0.0 for word in moving[0][3:]))
        self.assertEqual(plain[2], 0)
        self.assertEqual(speed3[0], moving[0])
        self.assertEqual(speed3[2], 130)
        for flag, expected in ((3, 3), (7, 7), (6, 6), (10, 10),
                               (16394, 16394), (65538, 65538)):
            with self.subTest(flag=flag):
                self.assertEqual(backend.ephe.fixstar2('Spica', 2451545.0, flag)[2], expected)

    def test_retained_mode_topo_source_and_lifecycle(self):
        plain = backend.ephe.fixstar2('Sirius', 2451545.0, 65538)
        backend.ephe.set_sid_mode(1)
        lahiri = backend.ephe.fixstar2('Sirius', 2451545.0, 65538)
        self.assertNotEqual(plain[0][0], lahiri[0][0])
        with self.assertRaisesRegex(backend.Error, 'call set_topo'):
            backend.ephe.fixstar2('Sirius', 2451545.0, 32770)
        backend.ephe.set_topo(12.5, 41.9, 100)
        top = backend.ephe.fixstar2('Sirius', 2451545.0, 32770)
        self.assertEqual(top[2], 32770)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.fixstar2('Sirius', 2451545.0)
        # Closing clears calculation state; setters remain usable while closed.
        backend.ephe.set_topo(12.5, 41.9, 100)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.fixstar2('Sirius', 2451545.0, 32770), top)
        backend.reset_ephemeris_session()
        self.assertEqual(backend.ephe.fixstar2('Sirius', 2451545.0, 65538), plain)
        try:
            backend.ephe.select_analytical()
        except RuntimeError as error:
            self.assertEqual(str(error), "native Swiss backend is unavailable in this build")
            self.assertEqual(backend.ephe.selected_backend, "leb")
            return
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.fixstar2('Sirius', 2451545.0)
        self.assertIn("sefstars.txt", str(caught.exception))

    def test_source_character_and_flag_errors_and_rejected_numeric_grammar(self):
        for query, error in ((None, TypeError), (1, TypeError), (b'Spica', TypeError)):
            with self.subTest(query=query):
                with self.assertRaises(error):
                    backend.ephe.fixstar2(query, 2451545.0)
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.fixstar2('²', 2451545.0)
        self.assertEqual(caught.exception.star_id, '²')
        self.assertEqual(caught.exception.search_type, 'name')
        with self.assertRaises(TypeError):
            backend.ephe.fixstar2('Spica', 2451545.0, '2')

    def test_native_success_trace_and_failed_lookup_do_not_fabricate_sources(self):
        token = backend.ephe.start_tracing()
        try:
            backend.ephe.fixstar2('Spica', 2451545.0)
            actual = backend.ephe.get_trace_results()
            self.assertTrue(actual)
            self.assertEqual(set(actual.values()), {'LEB'})
            with self.assertRaises(backend.ephe.StarNotFoundError):
                backend.ephe.fixstar2('unknown star', 2451545.0)
            self.assertEqual(backend.ephe.get_trace_results(), actual)
        finally:
            self.assertTrue(backend.ephe.reset_tracing(token))

    def test_legacy_explicit_named_mode_still_overrides_the_global_selection(self):
        backend.ephe.set_sid_mode(0)
        explicit = backend.ephe.star(2451545.0, 'Sirius',
                                     zodiac_type='Sidereal', sidereal_mode='LAHIRI')
        self.assertEqual(backend.ephe.get_sid_mode(), 0)
        backend.ephe.set_sid_mode(1)
        selected = backend.ephe.star(2451545.0, 'Sirius', zodiac_type='Sidereal',
                                     sidereal_mode='LAHIRI')
        self.assertEqual(explicit, selected)
        default = backend.ephe.star(2451545.0, 'Sirius', zodiac_type='Sidereal')
        fagan = backend.ephe.star(2451545.0, 'Sirius', zodiac_type='Sidereal',
                                  sidereal_mode='FAGAN_BRADLEY')
        self.assertEqual(default, fagan)
        self.assertNotEqual(default["longitude"], explicit["longitude"])
        self.assertEqual(backend.ephe.get_sid_mode(), 1)


if __name__ == '__main__':
    unittest.main()
