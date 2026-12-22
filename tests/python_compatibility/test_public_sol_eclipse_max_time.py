"""Raw native global/local maximum tuples and the shared optional gamma guard."""

import importlib.abc
import inspect
from compatibility_paths import LEB_FILE as DATA, real_backend, reset_selected_session
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
SEED = 2460409.28


class PublicSolarMaximumTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        reset_selected_session(backend)

    def test_signature_default_complete_global_and_local_words(self):
        sig = inspect.signature(backend.ephe.sol_eclipse_max_time)
        self.assertEqual(
            list(sig.parameters),
            ['jd_approx', 'lat', 'lon', 'altitude', 'search_range', 'flags'],
        )
        self.assertEqual(
            [p.default for p in list(sig.parameters.values())[1:]],
            [None, None, 0.0, 0.125, 2],
        )
        global_value = backend.ephe.sol_eclipse_max_time(SEED)
        local_value = backend.ephe.sol_eclipse_max_time(SEED, 32.7767, -96.797)
        for value in (global_value, local_value):
            self.assertIs(type(value), tuple)
            self.assertEqual(len(value), 2)
            self.assertTrue(all(type(word) is float for word in value))
        self.assertNotEqual(global_value, local_value)

    def test_raw_owner_identity_and_ignored_flags(self):
        """The selected image and both output words survive an inert flags argument."""
        maximum = backend.ephe.sol_eclipse_max_time
        inventory = backend.ephe.get_leb_inventory()
        expected = maximum(
            jd_approx=SEED, lat=32.7, lon=-96.8, altitude=1250.0, search_range=-0.125
        )
        actual = maximum(SEED, 32.7, -96.8, 1250, -0.125, None)
        self.assertEqual(tuple(map(float.hex, actual)), tuple(map(float.hex, expected)))
        self.assertEqual(backend.ephe.get_leb_inventory(), inventory)

    def test_xor_before_date_range_errors_and_swiss_absence(self):
        maximum = backend.ephe.sol_eclipse_max_time
        for site in ({'lat': 32.7}, {'lon': -96.8}):
            with self.assertRaises(ValueError) as caught:
                maximum(None, **site)
            self.assertEqual(
                caught.exception.args,
                (
                    'geopos: Both lat and lon must be provided, or neither for a global maximum',
                ),
            )
        for args, field in (
            ((None,), 'jd_approx'),
            ((SEED, None, None, 0, None), 'search_range'),
        ):
            with self.assertRaises(TypeError) as caught:
                maximum(*args)
            self.assertEqual(
                caught.exception.args, ('must be real number, not NoneType',)
            )
            self.assertEqual(
                caught.exception.__notes__, [f"while processing '{field}'"]
            )
        with self.assertRaises(ValueError) as caught:
            maximum(SEED, 32.7, -96.8, altitude=float('nan'))
        self.assertEqual(str(caught.exception), 'non-finite evaluation argument: NaN')
        if real_backend() == 'swisseph':
            backend.ephe.select_analytical()
            self.assertFalse(hasattr(backend.ephe, 'sol_eclipse_max_time'))

    def test_invalid_scalar_heights_refuse_before_geometry_acquisition(self):
        backend.ephe.close()
        for height in ('height', b'height', None, [10]):
            with self.subTest(height=height):
                with self.assertRaises(TypeError) as caught:
                    backend.ephe.sol_eclipse_max_time(
                        SEED, 32.7, -96.8, altitude=height
                    )
                self.assertEqual(
                    caught.exception.__notes__, ["while processing 'altitude'"]
                )
                self.assertTrue(backend.ephe.is_closed)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.sol_eclipse_max_time(SEED, 32.7, -96.8, altitude=10)

    def test_nonpositive_ranges_are_served_without_changing_source_interval(self):
        for radius in (0.0, -0.125):
            for site in ((None, None), (32.7767, -96.797)):
                value = backend.ephe.sol_eclipse_max_time(
                    SEED, *site, search_range=radius
                )
                self.assertEqual(len(value), 2)
                self.assertLessEqual(abs(value[0] - SEED), abs(radius))

    def test_clock_observer_chart_independence_and_lifecycle(self):
        value = backend.ephe.sol_eclipse_max_time(SEED, 32.7767, -96.797)
        with backend.ephemeris_session(
            zodiac_type='Sidereal',
            sidereal_mode='LAHIRI',
            perspective_type='Topocentric',
            topo=(80, -20, 1250),
        ):
            self.assertEqual(
                backend.ephe.sol_eclipse_max_time(SEED, 32.7767, -96.797), value
            )
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.sol_eclipse_max_time(SEED)
        backend.ephe.reopen()
        self.assertEqual(
            backend.ephe.sol_eclipse_max_time(SEED, 32.7767, -96.797), value
        )

    def test_factory_shared_raw_gamma_and_optional_guard(self):
        from kerykeion.eclipses.factory import EclipseFactory

        with patch.object(
            backend.ephe,
            'solar_eclipse_gamma',
            side_effect=AssertionError('legacy gamma'),
        ) as legacy:
            with patch.object(
                backend.ephe, 'sol_eclipse_max_time', return_value=(SEED, -0.1234567)
            ) as raw:
                (event,) = EclipseFactory.search_global(
                    start_year=2024, count=1
                ).solar_eclipses
            raw.assert_called_once_with(event.maximum_jd)
            self.assertEqual(event.gamma, -0.123457)
            self.assertIn('gamma', event.model_fields_set)
            with patch.object(backend.ephe, 'sol_eclipse_max_time', None):
                (absent,) = EclipseFactory.search_global(
                    start_year=2024, count=1
                ).solar_eclipses
            self.assertEqual(absent.maximum_jd, event.maximum_jd)
            self.assertIsNone(absent.gamma)
            self.assertNotIn('gamma', absent.model_fields_set)
        legacy.assert_not_called()


if __name__ == '__main__':
    unittest.main()
