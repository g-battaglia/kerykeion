"""Subject stars preserve public callback order, warnings and recovery."""
import importlib.abc
import importlib
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import call, patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError('Python astronomy is forbidden')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from compatibility_paths import real_backend, select_real_backend  # noqa: E402
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402


def birth(**overrides):
    values = dict(name='Raw subject stars', year=2023, month=6, day=15,
                  hour=14, minute=30, lng=12.5, lat=41.9, tz_str='Europe/Rome',
                  online=False, active_points=['Sun'], active_fixed_stars=['Sirius'])
    values.update(overrides)
    return AstrologicalSubjectFactory.from_birth_data(**values)


def star_callbacks():
    """Use the native LEB pair or supply the catalog-independent Swiss fixture."""
    if real_backend() == 'libephemeris':
        return backend.ephe.fixstar_ut, backend.ephe.fixstar2_mag

    def position(query, jd, flags):
        return (105.0, -14.0, 1.0, 0.001, 0.0, 0.0), query, flags

    def magnitude(query):
        return -1.46, query

    return position, magnitude


class SubjectStarPositionTests(unittest.TestCase):
    def setUp(self):
        if real_backend() == 'libephemeris':
            backend.ephe.select_leb(Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True))
        else:
            select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        backend.reset_ephemeris_session()
        select_real_backend(backend.ephe, analytical=True)

    def test_ecliptic_failure_warns_and_omits_without_metadata_read(self):
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=RuntimeError('raw ecliptic')) as getter, \
             patch.object(backend.ephe, 'fixstar2_mag') as magnitude, \
             self.assertLogs('kerykeion.astrological_subject.factory', level='WARNING') as log:
            result = birth()
        self.assertEqual(len(getter.call_args_list), 1)
        magnitude.assert_not_called()
        self.assertEqual(result.fixed_stars, [])
        self.assertEqual(log.records[0].getMessage(), 'Could not calculate Sirius (Sirius) position: raw ecliptic')

    def test_equatorial_failure_omits_only_that_star(self):
        original, original_magnitude = star_callbacks()
        def read(query, jd, flags):
            if query == 'Sirius' and flags & backend.ephe.FLG_EQUATORIAL:
                raise ValueError('raw equatorial')
            return original(query, jd, flags)
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=read) as getter, \
             patch.object(backend.ephe, 'fixstar2_mag', wraps=original_magnitude) as magnitude, \
             self.assertLogs('kerykeion.astrological_subject.factory', level='WARNING'):
            result = birth(active_fixed_stars=['Sirius', 'Regulus'])
        self.assertEqual(len(getter.call_args_list), 4)
        self.assertEqual([c.args for c in magnitude.call_args_list], [('Regulus',)])
        self.assertEqual([p.name for p in result.fixed_stars], ['Regulus'])

    def test_pair_masks_order_modes_and_one_live_executor(self):
        original, mag = star_callbacks()
        for mode in ({'zodiac_type': 'Tropical'},
                     {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'},
                     {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                      'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 23.5}):
            calls = []
            def read(query, jd, flags):
                calls.append((query, flags))
                return original(query, jd, flags)
            def metadata(query):
                calls.append((query, 'mag'))
                return mag(query)
            with patch.object(backend.ephe, 'fixstar_ut', side_effect=read), \
                 patch.object(backend.ephe, 'fixstar2_mag', side_effect=metadata):
                result = birth(active_fixed_stars=[' Sirius ', 'Regulus', 'Sirius', '', 'Regulus'], **mode)
            mask = 258 | (backend.ephe.FLG_SIDEREAL if mode['zodiac_type'] == 'Sidereal' else 0)
            eq = (mask & ~backend.ephe.FLG_SIDEREAL) | backend.ephe.FLG_EQUATORIAL
            self.assertEqual(calls, [(n, f) for n in ('Sirius', 'Regulus') for f in (mask, eq, 'mag')])
            self.assertEqual([p.name for p in result.fixed_stars], ['Sirius', 'Regulus'])

    def test_absent_trace_keeps_source_and_precision_absent(self):
        position, magnitude = star_callbacks()
        with (patch.object(backend.ephe, 'fixstar_ut', wraps=position),
              patch.object(backend.ephe, 'fixstar2_mag', wraps=magnitude),
              patch.object(backend.ephe, 'start_tracing', side_effect=AttributeError('no trace')),
              patch.object(backend.ephe, 'get_trace_results') as read):
            result = birth()
        read.assert_not_called()
        self.assertIsNone(result.fixed_stars[0].source)
        self.assertIsNone(result.fixed_stars[0].precision_class)

    def test_mixed_trace_keeps_source_absent_and_restores_parent(self):
        position, magnitude = star_callbacks()
        token = backend.ephe.start_tracing()
        try:
            backend.ephe.calc_ut(2451545.0, 0)
            parent = backend.ephe.get_trace_results()
            with (patch.object(backend.ephe, 'fixstar_ut', wraps=position),
                  patch.object(backend.ephe, 'fixstar2_mag', wraps=magnitude),
                  patch.object(backend.ephe, 'get_trace_results', side_effect=[{1: 'LEB', 2: 'SPK'}, {}]) as read):
                result = birth()
            self.assertEqual(read.call_args_list, [call(), call()])
            self.assertIsNone(result.fixed_stars[0].source)
            self.assertIsNone(result.fixed_stars[0].precision_class)
            self.assertEqual(backend.ephe.get_trace_results(), parent)
        finally:
            backend.ephe.reset_tracing(token)

    def test_raw_cancellation_propagates_and_owner_recovers(self):
        error = KeyboardInterrupt('raw cancellation')
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=error):
            with self.assertRaises(KeyboardInterrupt) as caught:
                birth()
        self.assertIs(caught.exception, error)
        self.assertIsNone(backend.ephe.current_config)
        original, magnitude = star_callbacks()
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=original), \
             patch.object(backend.ephe, 'fixstar2_mag', side_effect=magnitude):
            self.assertEqual([star.name for star in birth().fixed_stars], ['Sirius'])

    def test_short_native_tuples_preserve_optional_fields_and_zero_speed(self):
        original, magnitude = star_callbacks()
        def read(query, jd, flags):
            place, name, actual = original(query, jd, flags)
            return place[:1], name, actual
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=read), \
             patch.object(backend.ephe, 'fixstar2_mag', side_effect=magnitude):
            point = birth().fixed_stars[0]
        self.assertIsNone(point.ecliptic_latitude)
        self.assertIsNone(point.declination)
        self.assertEqual(point.speed, 0.0)
        point.magnitude = 2.5
        self.assertEqual(point.magnitude, 2.5)

    def test_unknown_unique_trace_label_is_preserved_without_promotion(self):
        position, magnitude = star_callbacks()
        events = []

        def read_position(*args):
            events.append("position")
            return position(*args)

        def read_magnitude(*args):
            events.append("magnitude")
            return magnitude(*args)

        def read_trace():
            if "star trace" in events:
                events.append("planetary trace")
                return {}
            events.append("star trace")
            return {1: "custom-native-provider", 2: "custom-native-provider"}

        with (patch.object(backend.ephe, 'fixstar_ut', side_effect=read_position),
              patch.object(backend.ephe, 'fixstar2_mag', side_effect=read_magnitude),
              patch.object(backend.ephe, 'get_trace_results', side_effect=read_trace)):
            point = birth().fixed_stars[0]
        self.assertEqual(events, ["position", "position", "magnitude", "star trace", "planetary trace"])
        self.assertEqual(point.source, 'custom-native-provider')
        self.assertEqual(point.precision_class, 'numerical-model')
        self.assertIsNone(point.source_reviewed)

    def test_star_precision_follows_declared_source_labels(self):
        position, magnitude = star_callbacks()
        cases = (
            ('LEB', 'ephemeris'), ('Skyfield', 'ephemeris'), ('Spk', 'ephemeris'),
            ('AnalyticalX', 'analytical'), ('KeplerianX', 'approximate'),
            ('ASSIST', 'numerical-model'), ('Derived', 'numerical-model'),
            ('mixed', 'numerical-model'), ('☀', 'numerical-model'),
        )
        with (patch.object(backend.ephe, 'fixstar_ut', wraps=position),
              patch.object(backend.ephe, 'fixstar2_mag', wraps=magnitude),
              patch.object(backend.ephe, 'get_trace_results') as trace):
            for label, precision in cases:
                with self.subTest(label=label):
                    trace.return_value = {1: label, 2: label}
                    subject = birth()
                    point, = subject.fixed_stars
                    self.assertEqual(point.source, label)
                    self.assertEqual(point.precision_class, precision)
                    serialized, = subject.model_dump()['fixed_stars']
                    self.assertEqual(serialized['source'], label)
                    self.assertEqual(serialized['precision_class'], precision)

    def test_swiss_empty_catalog_warning_repeats_at_native_stage(self):
        factory = importlib.import_module('kerykeion.astrological_subject.factory')
        select_real_backend(backend.ephe, analytical=True)
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=RuntimeError('missing catalog')) as getter, \
             self.assertLogs(factory.logger.name, level='WARNING') as log:
            self.assertEqual(birth().fixed_stars, [])
            self.assertEqual(birth().fixed_stars, [])
        self.assertEqual(getter.call_count, 2)
        messages = [r.getMessage() for r in log.records]
        omission = 'Could not calculate Sirius (Sirius) position: missing catalog'
        if real_backend() == 'swisseph':
            self.assertEqual(messages[::2], [omission, omission])
            self.assertEqual(len(messages), 4)
            self.assertIn('Only 0 of 1 requested fixed stars', messages[1])
            self.assertEqual(messages[1], messages[3])
        else:
            self.assertEqual(messages, [omission, omission])

    def test_logger_abort_keeps_original_exception_and_stops_next_star(self):
        factory = importlib.import_module('kerykeion.astrological_subject.factory')
        error = _native.NativeCalculationError('logger abort')
        with patch.object(backend.ephe, 'fixstar_ut', side_effect=RuntimeError('raw place')) as getter, \
             patch.object(factory.logger, 'warning', side_effect=error):
            with self.assertRaises(_native.NativeCalculationError) as caught:
                birth(active_fixed_stars=['Sirius', 'Regulus'])
        self.assertIs(caught.exception, error)
        self.assertEqual(len(getter.call_args_list), 1)
        self.assertIsNone(backend.ephe.current_config)

    def test_star_callback_can_reenter_raw_owner_and_preserve_outer_result(self):
        position, magnitude = star_callbacks()
        calls = []
        failure = KeyboardInterrupt('outer star cancellation')
        arguments = (2451545.0, 0, backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED)
        expected = backend.ephe.calc_ut(*arguments)

        def read(query, day, flags):
            calls.append((query, flags))
            if query == 'Sirius' and not flags & backend.ephe.FLG_EQUATORIAL:
                self.assertEqual(backend.ephe.calc_ut(*arguments), expected)
            return position(query, day, flags)

        def cancel(query, day, flags):
            read(query, day, flags)
            raise failure

        with (patch.object(backend.ephe, 'fixstar_ut', side_effect=cancel),
              patch.object(backend.ephe, 'fixstar2_mag', wraps=magnitude),
              self.assertRaises(KeyboardInterrupt) as caught):
            birth()
        self.assertIs(caught.exception, failure)
        self.assertEqual([query for query, _ in calls], ['Sirius'])
        self.assertIsNone(backend.ephe.current_config)

        calls.clear()
        with (patch.object(backend.ephe, 'fixstar_ut', side_effect=read),
              patch.object(backend.ephe, 'fixstar2_mag', wraps=magnitude)):
            point, = birth().fixed_stars
        self.assertEqual([query for query, _ in calls], ['Sirius', 'Sirius'])
        self.assertFalse(calls[0][1] & backend.ephe.FLG_EQUATORIAL)
        self.assertTrue(calls[1][1] & backend.ephe.FLG_EQUATORIAL)
        self.assertEqual(point.name, 'Sirius')
        self.assertIsNone(backend.ephe.current_config)


if __name__ == '__main__':
    unittest.main()
