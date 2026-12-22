"""Installed body-name metadata: actual selected labels and source protocols."""
import importlib.abc
import inspect
from compatibility_paths import LEB_FILE as DATA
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



class PublicPlanetNameTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        backend.ephe.select_leb(str(DATA))

    def test_signature_and_all_native_name_families(self):
        self.assertEqual(list(inspect.signature(backend.ephe.get_planet_name).parameters), ['planet'])
        for body, name in ((0, 'Sun'), (10, 'mean Node'), (47, 'Poseidon'),
                           (46, 'Vulcanus'), (56, 'Selena/White Moon'),
                           (10001, 'Ceres'), (12060, 'Chiron'), (15145, 'Pholus'),
                           (11181, 'Lilith'), (146199, 'Eris'),
                           (9001, 'Io'), (9501, 'Io'), (9606, 'Titan')):
            with self.subTest(body=body):
                result = backend.ephe.get_planet_name(body)
                self.assertIs(type(result), str)
                self.assertEqual(result, name)
        self.assertEqual(backend.ephe.get_planet_name(planet=1), 'Moon')

    def test_source_hash_equality_fractional_and_nonfinite_precedence(self):
        self.assertEqual(backend.ephe.get_planet_name(False), 'Sun')
        self.assertEqual(backend.ephe.get_planet_name(True), 'Moon')
        for body in (-1, 23, 999, 10000, 10005, 9505):
            self.assertEqual(backend.ephe.get_planet_name(body), '')
        for body in (0.0, 0j, 10001.0, 11181.5, 9501.0, 9501.5,
                     float('nan'), float('-inf'), float('inf')):
            with self.subTest(body=body), self.assertRaises(TypeError) as caught:
                backend.ephe.get_planet_name(body)
            self.assertEqual(caught.exception.__notes__, ["while processing 'planet'"])
        with self.assertRaises(OverflowError) as caught:
            backend.ephe.get_planet_name(2**80)
        self.assertEqual(caught.exception.__notes__, ["while processing 'planet'"])

    def test_original_hash_and_integer_errors_are_not_replaced(self):
        for body in ([], {}, set(), None, '0', b'0', 2j):
            with self.subTest(body=body), self.assertRaises(TypeError) as caught:
                backend.ephe.get_planet_name(body)
            self.assertEqual(caught.exception.__notes__, ["while processing 'planet'"])
        failure = RuntimeError('original index failure')
        class BadIndex:
            def __index__(self):
                raise failure
        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.get_planet_name(BadIndex())
        self.assertIs(caught.exception, failure)

    def test_closed_metadata_uses_no_image_clock_position_or_trace(self):
        token = backend.ephe.start_tracing()
        try:
            backend.ephe.get_planet_name(146199)
            backend.ephe.get_planet_name(9501)
            self.assertEqual(backend.ephe.get_trace_results(), {})
        finally:
            backend.ephe.reset_tracing(token)
        backend.ephe.close()
        self.assertTrue(backend.ephe.is_closed)
        with patch.object(backend.ephe, 'calc_ut', side_effect=AssertionError('position acquired')), \
             patch.object(backend.ephe, 'deltat', side_effect=AssertionError('clock acquired')):
            self.assertEqual(backend.ephe.get_planet_name(146199), 'Eris')
            self.assertEqual(backend.ephe.get_planet_name(9501), 'Io')
            self.assertEqual(backend.ephe.get_planet_name(0), 'Sun')
        self.assertTrue(backend.ephe.is_closed)

    def test_exotic_labels_come_from_native_metadata_transport(self):
        self.assertEqual(backend.ephe.get_planet_name(11181), 'Lilith')
        self.assertEqual(backend.ephe.get_planet_name(146199), 'Eris')
        self.assertEqual(backend.ephe.get_planet_name(99999), '')

    def test_selected_swiss_keeps_actual_labels_and_closed_state(self):
        backend.ephe.select_analytical()
        self.assertEqual(backend.ephe.get_planet_name(0), 'Sun')
        self.assertEqual(backend.ephe.get_planet_name(46), 'Vulkanus')
        self.assertEqual(backend.ephe.get_planet_name(999), '')
        self.assertEqual(backend.ephe.get_planet_name(23), '')
        self.assertEqual(backend.ephe.get_planet_name(99999), '')
        self.assertEqual(backend.ephe.get_planet_name(9501), '')
        backend.ephe.close()
        self.assertEqual(backend.ephe.get_planet_name(1), 'Moon')
        self.assertTrue(backend.ephe.is_closed)
        with self.assertRaises(TypeError) as caught:
            backend.ephe.get_planet_name(1.0)
        self.assertEqual(vars(caught.exception), {})
        for value, message in ((2**31, 'signed integer is greater than maximum'),
                               (-2**31-1, 'signed integer is less than minimum')):
            with self.assertRaises(OverflowError) as caught:
                backend.ephe.get_planet_name(value)
            self.assertEqual(str(caught.exception), message)

    def test_occultation_names_are_read_before_even_an_empty_scan(self):
        from kerykeion import OccultationFactory
        factory = OccultationFactory()
        failure = RuntimeError('original name lookup failure')
        for search, args in ((factory.search_global, (2451545.0, 'Venus')),
                             (factory.search_local, (2451545.0, 'Venus', 41.9, 12.5))):
            with patch.object(backend.ephe, 'get_planet_name', side_effect=failure, create=True) as read:
                with self.assertRaises(RuntimeError) as caught:
                    search(*args, count=0)
            self.assertIs(caught.exception, failure)
            read.assert_called_once_with(3)

    def test_occultation_models_keep_the_shared_name_getter_result(self):
        from kerykeion import OccultationFactory
        factory = OccultationFactory()
        for search, args, transport, value in (
            (factory.search_global, (2451545.0, 3), 'lun_occult_when_glob',
             (4, (2451545.0,) + (0.0,) * 9)),
            (factory.search_local, (2451545.0, 3, 41.9, 12.5), 'lun_occult_when_loc',
             (4, (2451545.0,) + (0.0,) * 9, (0.0,) * 20)),
        ):
            with patch.object(backend.ephe, 'get_planet_name', return_value='shared name marker', create=True) as read, \
                 patch.object(backend.ephe, transport, return_value=value):
                result = search(*args, count=1)
            self.assertEqual(result[0].planet_name, 'shared name marker')
            read.assert_called_once_with(3)


if __name__ == '__main__':
    unittest.main()
