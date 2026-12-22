"""Installed batch boundary: native values, source branches and atomic trace publication."""
import importlib.abc
import inspect
from compatibility_paths import LEB_FILE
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


class PublicBatchStarTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(LEB_FILE))
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.reset_ephemeris_session()
        backend.ephe.reopen()

    def test_signature_defaults_keyword_only_skip_and_ordered_full_native_tuples(self):
        signature = inspect.signature(backend.ephe.batch_fixstars_ut)
        self.assertEqual(list(signature.parameters), ['stars', 'tjdut', 'flags', 'skip_errors'])
        self.assertEqual(signature.parameters['flags'].default, 2)
        self.assertIs(signature.parameters['skip_errors'].default, False)
        self.assertEqual(signature.parameters['skip_errors'].kind,
                         inspect.Parameter.KEYWORD_ONLY)
        names = ['Sirius', 'Spica', 'Sirius']
        expected = tuple(backend.ephe.fixstar_ut(name, 2451545.0, 258) for name in names)
        result = backend.ephe.batch_fixstars_ut(names, 2451545.0, 258)
        self.assertIs(type(result), tuple)
        self.assertEqual(len(result), len(names))
        self.assertEqual(result, expected)
        for slot in result:
            self.assertIs(type(slot), tuple)
            self.assertIs(type(slot[0]), tuple)
            self.assertEqual(len(slot[0]), 6)
            self.assertIs(type(slot[1]), str)
            self.assertIs(type(slot[2]), int)

    def test_star_coverage_keeps_the_rejected_earth_sample(self):
        ephe = backend.ephe
        coverage = ephe.get_body_coverage(14, 2451545.0)
        day = coverage['jd_start'] - 1.0
        for method in (ephe.fixstar_ut, ephe.fixstar2_ut, ephe.fixstar, ephe.fixstar2):
            with self.subTest(method=method.__name__):
                with self.assertRaises(ephe.Error) as caught:
                    method('Spica', day, 258)
                error = caught.exception
                self.assertIs(type(error), ephe.EphemerisRangeError)
                self.assertIsInstance(error, ephe.CalculationError)
                self.assertEqual(error.body_id, 14)
                self.assertEqual((error.start_jd, error.end_jd),
                                 (coverage['jd_start'], coverage['jd_end']))
                self.assertLess(error.requested_jd, error.start_jd)
                # UT calls sample the Earth at a converted instant; TT uses the supplied day.
                self.assertEqual(error.requested_jd != day, method.__name__.endswith('_ut'))
                self.assertEqual(error.args, (error.message,))
                self.assertIn(f'JD {error.requested_jd} outside range', error.message)

    def test_unavailable_star_slots_do_not_publish_trace_records(self):
        ephe = backend.ephe
        day = ephe.get_body_coverage(14, 2451545.0)['jd_start'] - 1.0
        ephe.set_topo(12.5, 41.9, 100.0)
        ephe.set_sid_mode(20)
        names = ['Spica', 'Regulus']
        token = ephe.start_tracing()
        try:
            ephe.fixstar_ut('Sirius', 2451545.0)
            before = ephe.get_trace_results()
            self.assertTrue(before)
            # Fast, topocentric and fixed-epoch paths use different batch services.
            for flags in (258, 33026, 65794):
                with self.subTest(flags=flags, skip_errors=False):
                    with self.assertRaises(ephe.EphemerisRangeError) as caught:
                        ephe.batch_fixstars_ut(names, day, flags)
                    self.assertEqual(caught.exception.body_id, 14)
                    self.assertNotEqual(caught.exception.requested_jd, day)
                    self.assertEqual(ephe.get_trace_results(), before)
                with self.subTest(flags=flags, skip_errors=True):
                    result = ephe.batch_fixstars_ut(names, day, flags, skip_errors=True)
                    self.assertEqual(result, (None, None))
                    self.assertEqual(ephe.get_trace_results(), before)
        finally:
            self.assertTrue(ephe.reset_tracing(token))

    def test_partial_slots_first_typed_error_and_integer_refusal(self):
        names = ['unknown', 'Spica', '', 'Sirius']
        result = backend.ephe.batch_fixstars_ut(names, 2451545.0, skip_errors=True)
        self.assertEqual(len(result), len(names))
        self.assertIsNone(result[0])
        self.assertIsNone(result[2])
        self.assertEqual(result[1], backend.ephe.fixstar_ut('Spica', 2451545.0))
        self.assertEqual(result[3], backend.ephe.fixstar_ut('Sirius', 2451545.0))
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.batch_fixstars_ut(names, 2451545.0)
        self.assertEqual(caught.exception.star_id, 'unknown')
        self.assertEqual(caught.exception.search_type, 'name')
        self.assertEqual(
            backend.ephe.batch_fixstars_ut(['Spica', '²'], 2451545.0, skip_errors=True),
            (backend.ephe.fixstar_ut('Spica', 2451545.0), None),
        )
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.batch_fixstars_ut(['Spica', '²'], 2451545.0)
        self.assertEqual(caught.exception.star_id, '²')
        self.assertEqual(caught.exception.search_type, 'name')

    def test_empty_all_missing_and_fast_argument_order_before_native_clock(self):
        # Source fast resolution returns before acquiring a clock when no star
        # resolved; an empty sequence does not validate its unused Julian Day.
        self.assertEqual(backend.ephe.batch_fixstars_ut([], float('nan')), ())
        self.assertEqual(backend.ephe.batch_fixstars_ut(['unknown', ''], float('nan'),
                                                     skip_errors=True), (None, None))
        with self.assertRaises(backend.StarNotFoundError):
            backend.ephe.batch_fixstars_ut(['Spica', 'unknown'], float('nan'))
        with self.assertRaises(TypeError):
            backend.ephe.batch_fixstars_ut([], 2451545.0, '2')
        with self.assertRaises(TypeError):
            backend.ephe.batch_fixstars_ut(iter(['Spica']), 2451545.0)

    def test_fast_path_does_not_use_public_single_or_v2_getter(self):
        expected = backend.ephe.fixstar_ut('Spica', 2451545.0)
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=AssertionError('public delegate used')), \
             patch.object(backend.ephe, 'fixstar2_ut', side_effect=AssertionError('v2 grammar used')):
            self.assertEqual(backend.ephe.batch_fixstars_ut(['Spica'], 2451545.0), (expected,))

    def test_topocentric_and_fixed_epoch_internal_entries_ignore_public_aliases(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        original = backend.ephe.fixstar_ut
        for mode, flags in ((0, 32770), (20, 65538), (256, 65538)):
            backend.ephe.set_sid_mode(mode)
            expected = tuple(original(name, 2451545.0, flags) for name in ('Spica', 'Sirius'))
            with patch.object(backend.ephe, 'fixstar_ut', side_effect=AssertionError('public alias used')) as acquire, \
                 patch.object(backend.ephe, 'get_sid_mode', side_effect=AssertionError('public mode alias used')):
                actual = backend.ephe.batch_fixstars_ut(('Spica', 'Sirius'), 2451545.0, flags)
            self.assertEqual(actual, expected)
            self.assertFalse(acquire.called)

    def test_batch_abort_publishes_no_partial_trace_in_both_paths(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        for flags in (2, 32770):
            with self.subTest(flags=flags):
                token = backend.ephe.start_tracing()
                try:
                    backend.ephe.fixstar_ut('Sirius', 2451545.0)
                    before = backend.ephe.get_trace_results()
                    with self.assertRaises(backend.StarNotFoundError):
                        backend.ephe.batch_fixstars_ut(['Spica', 'unknown'], 2451545.0, flags)
                    self.assertEqual(backend.ephe.get_trace_results(), before)
                    result = backend.ephe.batch_fixstars_ut(['Spica', 'unknown'], 2451545.0,
                                                           flags, skip_errors=True)
                    self.assertIsNotNone(result[0])
                    self.assertIsNone(result[1])
                    after = backend.ephe.get_trace_results()
                    self.assertGreater(len(after), len(before))
                    self.assertEqual(set(after.values()), {'LEB'})
                finally:
                    self.assertTrue(backend.ephe.reset_tracing(token))

    def test_actual_v1_query_identity_and_original_iterable_error_fields(self):
        expected = backend.ephe.fixstar_ut('Sirius', 2451545.0)
        result = backend.ephe.batch_fixstars_ut(
            ['Siri', 'Dog Star', 'Sirius,wrong', ',alCMa'], 2451545.0,
        )
        self.assertEqual(result, (expected,) * 4)
        self.assertEqual(backend.ephe.batch_fixstars_ut(['Sirius%'], 2451545.0,
                                                     skip_errors=True), (None,))
        original = 'unknown'
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.batch_fixstars_ut([original], 2451545.0)
        self.assertEqual(caught.exception.star_id, original)
        self.assertEqual(caught.exception.search_type, 'name')
        self.assertEqual(str(caught.exception),
                         f"fixed star not found: '{original}' (search type 'name')")
        with self.assertRaises(TypeError):
            backend.ephe.batch_fixstars_ut([list('Sirius')], 2451545.0)

    def test_closed_position_refusal_reset_and_selected_swiss_absence(self):
        expected = backend.ephe.fixstar_ut('Spica', 2451545.0)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.batch_fixstars_ut(['Spica'], 2451545.0)
        backend.reset_ephemeris_session()
        self.assertTrue(backend.ephe.is_closed)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.batch_fixstars_ut(['Spica'], 2451545.0), (expected,))
        try:
            backend.ephe.select_analytical()
        except RuntimeError as error:
            self.assertEqual(str(error), 'native Swiss backend is unavailable in this build')
            self.assertEqual(backend.ephe.batch_fixstars_ut(['Spica'], 2451545.0), (expected,))
        else:
            with self.assertRaises(AttributeError):
                backend.ephe.batch_fixstars_ut(['Spica'], 2451545.0)

    def test_substituted_public_alias_does_not_change_internal_result_or_trace(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        original = backend.ephe.fixstar_ut
        token = backend.ephe.start_tracing()
        try:
            expected = original('Spica', 2451545.0, 32770)
            source_query_trace = backend.ephe.get_trace_results()
        finally:
            backend.ephe.reset_tracing(token)
        token = backend.ephe.start_tracing()
        try:
            def substituted(query, jd, flags):
                return original('Sirius', jd, flags)
            with patch.object(backend.ephe, 'fixstar_ut', side_effect=substituted):
                result = backend.ephe.batch_fixstars_ut(['Spica'], 2451545.0, 32770)
            self.assertTrue(result == (expected,), 'the source internal entry must survive alias replacement')
            self.assertTrue(backend.ephe.get_trace_results() == source_query_trace,
                            'source trace associates original query ID with actual native source')
        finally:
            backend.ephe.reset_tracing(token)

    def test_rejected_iterable_keeps_parent_trace_and_owner(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        token = backend.ephe.start_tracing()
        try:
            backend.ephe.calc_ut(2451545.0, 0, 2)
            before = backend.ephe.get_trace_results()

            def invalid_sequence():
                self.fail('the declared sequence boundary must not consume an iterator')
                yield 'Spica'

            with self.assertRaises(TypeError):
                backend.ephe.batch_fixstars_ut(
                    invalid_sequence(), 2451545.0, 32770, skip_errors=True,
                )
            self.assertEqual(backend.ephe.get_trace_results(), before)
            self.assertEqual(set(before), {0})
            backend.ephe.batch_fixstars_ut(['Spica'], 2451545.0, 32770)
            self.assertEqual(len(backend.ephe.get_trace_results()), 2)
        finally:
            backend.ephe.reset_tracing(token)


if __name__ == '__main__':
    unittest.main()
