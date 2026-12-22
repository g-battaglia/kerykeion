"""Check the Lib catalog and optional Saros fields on public eclipse results."""

import importlib.abc
import inspect
import sys
import unittest
from unittest.mock import call, patch

from compatibility_paths import LEB_FILE as DATA, reset_selected_session


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


# Install the guard before importing any part of the candidate package.
sys.meta_path.insert(0, RejectPythonAstronomy())
backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
SEED = 2460409.28


class PublicSarosTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        reset_selected_session(backend)

    def test_signature_default_integer_and_case_insensitive_type(self):
        getter = backend.ephe.get_saros_number
        sig = inspect.signature(getter)
        self.assertEqual(list(sig.parameters), ['jd_eclipse', 'eclipse_type'])
        self.assertEqual(sig.parameters['eclipse_type'].default, 'solar')
        self.assertIs(type(getter(SEED)), int)
        self.assertGreater(getter(SEED), 0)
        self.assertEqual(getter(SEED, 'SOLAR'), getter(SEED))
        self.assertGreater(getter(2460394.5, 'LUNAR'), 0)

    def test_original_type_before_date_and_nonfinite_errors(self):
        """The kind precedes scalar conversion; nonfinite days are not catalog misses."""
        from kerykeion import _native

        getter = backend.ephe.get_saros_number
        for kind in (None, 3, 'unknown', ' solar '):
            with self.subTest(kind=kind):
                with self.assertRaises(ValueError) as caught:
                    getter(None, kind)
                self.assertEqual(str(caught.exception), f"eclipse_type must be 'solar' or 'lunar', got {kind!r}")
        for day in (None, 'date', complex(SEED, 1)):
            with self.subTest(day=day):
                with self.assertRaises(TypeError) as caught:
                    getter(day)
                self.assertEqual(str(caught.exception), f'must be real number, not {type(day).__name__}')
                self.assertEqual(caught.exception.__notes__, ["while processing 'jd_eclipse'"])
        for day in (float('nan'), float('inf'), float('-inf')):
            with self.subTest(day=day):
                with self.assertRaises(_native.NativeCalculationError) as caught:
                    getter(day)
                self.assertEqual(caught.exception.args, ('invalid_configuration', 'Saros catalog date must be finite', []))

    def test_source_swiss_guard_is_absent(self):
        self.assertTrue(callable(getattr(backend.ephe, 'get_saros_number', None)))
        backend.ephe.select_analytical()
        self.assertIsNone(getattr(backend.ephe, 'get_saros_number', None))

    def test_catalog_metadata_needs_no_open_owner_or_position_acquisition(self):
        """A catalog lookup neither reopens the session nor emits position records."""
        ephe = backend.ephe
        getter = ephe.get_saros_number
        baseline = getter(SEED)
        token = ephe.start_tracing()
        try:
            self.assertEqual(getter(SEED), baseline)
            self.assertEqual(ephe.get_trace_results(), {})
        finally:
            ephe.reset_tracing(token)
        ephe.close()
        self.assertEqual(getter(SEED), baseline)
        self.assertTrue(ephe.is_closed)
        ephe.reopen()
        self.assertEqual(getter(SEED), baseline)

    def test_patchability_can_explicitly_supply_an_optional_swiss_getter(self):
        backend.ephe.select_analytical()
        with patch.object(backend.ephe, 'get_saros_number', create=True, return_value=1234) as raw:
            self.assertEqual(backend.ephe.get_saros_number(SEED), 1234)
        raw.assert_called_once_with(SEED)
        self.assertFalse(hasattr(backend.ephe, 'get_saros_number'))

    def check_factory_series(self, answer, expected):
        """Check both event kinds, their exact lookup days and field presence."""
        from kerykeion.eclipses.factory import EclipseFactory

        with (
            patch.object(backend.ephe, 'get_saros_number', return_value=answer) as raw,
            patch.object(backend.ephe, 'solar_eclipse_saros') as solar_legacy,
            patch.object(backend.ephe, 'lunar_eclipse_saros') as lunar_legacy,
        ):
            if isinstance(answer, Exception):
                raw.side_effect = answer
            report = EclipseFactory.search_global(start_year=2024, count=1)
        solar_legacy.assert_not_called()
        lunar_legacy.assert_not_called()
        solar, = report.solar_eclipses
        lunar, = report.lunar_eclipses
        self.assertEqual(raw.call_args_list, [call(solar.maximum_jd, 'solar'), call(lunar.maximum_jd, 'lunar')])
        for event in (solar, lunar):
            self.assertEqual(event.saros, expected)
            self.assertEqual('saros' in event.model_fields_set, expected is not None)
            self.assertIsNone(event.inex)
            self.assertNotIn('inex', event.model_fields_set)

    def test_factory_uses_shared_guard_and_preserves_nonpositive_absence(self):
        for answer, expected in (('1234', 1234), (0, None), (-99999999, None)):
            with self.subTest(answer=answer):
                self.check_factory_series(answer, expected)

    def test_factory_optional_absence_and_error_never_use_legacy(self):
        for answer in (None, ValueError('catalog unavailable')):
            with self.subTest(answer=answer):
                self.check_factory_series(answer, None)


if __name__ == '__main__':
    unittest.main()
