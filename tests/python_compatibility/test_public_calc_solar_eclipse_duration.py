"""Native central-line minutes and source guarded optional duration fields."""
import importlib.abc
import inspect
from compatibility_paths import LEB_FILE as DATA, reset_selected_session
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


# Install the guard before importing any part of the candidate package.
sys.meta_path.insert(0, RejectPythonAstronomy())
backend = importlib.import_module('kerykeion.ephemeris_backend.backend')

SEED = 2460409.28


class PublicSolarDurationTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        reset_selected_session(backend)

    def test_signature_quiet_total_annular_minutes(self):
        sig = inspect.signature(backend.ephe.calc_solar_eclipse_duration)
        self.assertEqual(list(sig.parameters), ['jd_max', 'flags'])
        self.assertEqual(sig.parameters['flags'].default, 2)
        for jd in (2451545.0, 2460310.5, 2459877.9583333335):
            value = backend.ephe.calc_solar_eclipse_duration(jd)
            self.assertIs(type(value), float)
            self.assertEqual(value, 0.0)
        for jd in (SEED, 2460232.25, 2461619.9166666665):
            value = backend.ephe.calc_solar_eclipse_duration(jd)
            self.assertIs(type(value), float)
            self.assertGreater(value, 0.0)
            self.assertLess(value, 20.0)

    def test_owner_raw_result_and_flag_transport(self):
        """Keep the central duration unrounded and pass only ephemeris-selection bits."""
        duration = backend.ephe.calc_solar_eclipse_duration
        expected = duration(SEED, 2)
        self.assertNotEqual(expected, round(expected, 4))
        for flags in (258, 33026, 65538):
            with self.subTest(flags=flags):
                self.assertEqual(duration(SEED, flags).hex(), expected.hex())

    def test_original_flag_admission_precedes_date_and_owner(self):
        """The typed entry converts the day, then flags, before acquiring the owner."""
        backend.ephe.close()
        for args, operand, message in (
            ((None, None), 'jd_max', 'must be real number, not NoneType'),
            (('date',), 'jd_max', 'must be real number, not str'),
            ((SEED, None), 'flags', "'NoneType' object cannot be interpreted as an integer"),
        ):
            with self.subTest(args=args):
                with self.assertRaises(TypeError) as caught:
                    backend.ephe.calc_solar_eclipse_duration(*args)
                self.assertEqual(str(caught.exception), message)
                self.assertEqual(caught.exception.__notes__, [f"while processing '{operand}'"])
                self.assertTrue(backend.ephe.is_closed)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.calc_solar_eclipse_duration(SEED, 2)

    def test_chart_observer_independence_flags_and_lifecycle(self):
        value = backend.ephe.calc_solar_eclipse_duration(SEED)
        with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI',
                                      perspective_type='Topocentric', topo=(80, -20, 1250)):
            self.assertEqual(backend.ephe.calc_solar_eclipse_duration(SEED, 65538), value)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.calc_solar_eclipse_duration(SEED)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.calc_solar_eclipse_duration(SEED), value)

    def test_shared_guard_uses_raw_once_and_preserves_rounding_nulls(self):
        """Distinguish a measured but nonpositive duration from an unavailable field."""
        from kerykeion.eclipses.factory import EclipseFactory

        for answer, expected, present in (
            (3.1234567, 3.1235, True), (0.0, None, True), (-1.0, None, True),
            (float('nan'), None, True), (None, None, False),
            (ValueError('optional duration failure'), None, False),
        ):
            with self.subTest(answer=answer):
                with (
                    patch.object(backend.ephe, 'calc_solar_eclipse_duration', return_value=answer) as raw,
                    patch.object(backend.ephe, 'solar_eclipse_duration_minutes') as legacy,
                ):
                    if isinstance(answer, Exception):
                        raw.side_effect = answer
                    event, = EclipseFactory.search_global(start_year=2024, count=1).solar_eclipses
                raw.assert_called_once_with(event.maximum_jd)
                legacy.assert_not_called()
                self.assertEqual(event.duration_minutes, expected)
                self.assertEqual('duration_minutes' in event.model_fields_set, present)

    def test_swiss_absence_and_explicit_shared_patch(self):
        """An explicit duration callback supplies the field absent from Swiss results."""
        from kerykeion.eclipses.factory import EclipseFactory

        backend.ephe.select_analytical()
        self.assertFalse(hasattr(backend.ephe, 'calc_solar_eclipse_duration'))
        with patch.object(backend.ephe, 'solar_eclipse_duration_minutes', side_effect=AssertionError('legacy')) as legacy:
            original, = EclipseFactory.search_global(start_year=2024, count=1).solar_eclipses
            self.assertIsNone(original.duration_minutes)
            self.assertNotIn('duration_minutes', original.model_fields_set)
            with patch.object(backend.ephe, 'calc_solar_eclipse_duration', create=True, return_value=2.5) as raw:
                patched, = EclipseFactory.search_global(start_year=2024, count=1).solar_eclipses
            self.assertEqual(patched.maximum_jd, original.maximum_jd)
            raw.assert_called_once_with(patched.maximum_jd)
            self.assertEqual(patched.duration_minutes, 2.5)
            self.assertIn('duration_minutes', patched.model_fields_set)
        legacy.assert_not_called()
        self.assertFalse(hasattr(backend.ephe, 'calc_solar_eclipse_duration'))


if __name__ == '__main__':
    unittest.main()
