"""Shared optional magnitude acquisition occurs inside the native star stage."""
import importlib.abc
import math
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError('Python astronomy is forbidden')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402


def birth(**overrides):
    values = dict(name='Magnitude caller', year=2023, month=6, day=15,
                  hour=14, minute=30, lng=12.5, lat=41.9, tz_str='Europe/Rome',
                  online=False, active_points=['Sun'], active_fixed_stars=['Sirius'])
    values.update(overrides)
    return AstrologicalSubjectFactory.from_birth_data(**values)


class SubjectMagnitudeTests(unittest.TestCase):
    def setUp(self):
        if backend.BACKEND_NAME == 'libephemeris':
            backend.ephe.select_leb(os.environ['KERYKEION_LEB_FILE'])
        else:
            backend.ephe.select_swiss()
            backend.ephe.set_ephe_path(os.environ.get(
                'SWISSEPH_EPHE_DIR', str(Path.home() / '.kerykeion/sweph')))
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.reset_ephemeris_session()

    def test_getter_failure_leaves_native_point_with_absent_magnitude(self):
        with patch.object(backend.ephe, 'fixstar2_mag', side_effect=RuntimeError('optional magnitude')) as getter:
            result = birth()
        self.assertEqual([call.args for call in getter.call_args_list], [('Sirius',)])
        self.assertEqual(len(result.fixed_stars), 1)
        point = result.fixed_stars[0]
        self.assertIsNone(point.magnitude)
        self.assertTrue(math.isfinite(point.abs_pos) and math.isfinite(point.declination))
        point.magnitude = 2.5
        self.assertEqual(point.magnitude, 2.5)

    def test_query_order_strip_dedup_and_live_native_execution(self):
        original = backend.ephe.fixstar2_mag
        nested_errors = []
        def read(query):
            with self.assertRaisesRegex(RuntimeError, 'Nested ephemeris_session') as caught:
                with backend.ephemeris_session():
                    pass
            nested_errors.append(caught.exception)
            return original(query)
        with patch.object(backend.ephe, 'fixstar2_mag', side_effect=read) as getter:
            result = birth(active_fixed_stars=[' Sirius ', 'Regulus', 'Sirius', '', 'Regulus'])
        self.assertEqual([call.args for call in getter.call_args_list], [('Sirius',), ('Regulus',)])
        self.assertEqual(len(nested_errors), 2)
        self.assertEqual([p.name for p in result.fixed_stars], ['Sirius', 'Regulus'])
        self.assertEqual([p.magnitude for p in result.fixed_stars],
                         [original(name)[0] for name in ('Sirius', 'Regulus')])

    def test_reader_sees_current_chart_mode_and_user_parameters(self):
        original = backend.ephe.fixstar2_mag
        expected = original('Sirius')[0]
        for options, mode in (({'zodiac_type': 'Tropical'}, 0),
                              ({'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'}, 1),
                              ({'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                                'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 23.5}, 255)):
            native = birth(**options)
            observed = []

            def read(query):
                observed.append(backend.ephe.get_sid_mode(full=True))
                return original(query)

            with patch.object(backend.ephe, 'fixstar2_mag', side_effect=read) as reader:
                result = birth(**options)
            reader.assert_called_once_with('Sirius')
            self.assertEqual(len(result.fixed_stars), 1)
            point = result.fixed_stars[0]
            self.assertEqual(point.magnitude, expected)
            self.assertEqual(point.abs_pos, native.fixed_stars[0].abs_pos)
            self.assertEqual(result.zodiac_type, options['zodiac_type'])
            self.assertEqual(observed, [(mode, options.get('custom_ayanamsa_t0', 0.0),
                                         options.get('custom_ayanamsa_ayan_t0', 0.0))])
            self.assertEqual(backend.ephe.get_sid_mode(full=True), (0, 0.0, 0.0))
            if mode == 255:
                self.assertEqual(result.custom_ayanamsa_t0, 2451545.0)
                self.assertEqual(result.custom_ayanamsa_ayan_t0, 23.5)

    def test_cancellation_propagates_and_owner_recovers(self):
        cancellation = KeyboardInterrupt('cancel metadata')
        with patch.object(backend.ephe, 'fixstar2_mag', side_effect=cancellation):
            with self.assertRaises(KeyboardInterrupt) as caught:
                birth()
        self.assertIs(caught.exception, cancellation)
        with backend.ephemeris_session() as flags:
            self.assertIs(type(flags), int)
        self.assertEqual(len(birth().fixed_stars), 1)


if __name__ == '__main__':
    unittest.main()
