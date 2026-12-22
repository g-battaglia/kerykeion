"""Shared ephemeris namespace, optional lookup and house projections."""
import unittest
from unittest.mock import patch

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion.ephemeris_backend import backend


class NativeNamespaceTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_real_module_and_actual_missing_owner(self):
        self.assertEqual(backend.ephe.__name__, real_backend())
        for name in ('get_saros_number', 'sol_eclipse_max_time', 'calc_solar_eclipse_duration'):
            if real_backend() == "libephemeris":
                self.assertTrue(callable(getattr(backend.ephe, name)))
                continue
            self.assertFalse(hasattr(backend.ephe, name))
            with self.subTest(name=name), expect_public_failure(self, AttributeError):
                getattr(backend.ephe, name)

    def test_house_projections_use_the_same_public_namespace(self):
        from kerykeion.ephemeris_backend import ephe

        self.assertIs(ephe, backend.ephe)
        expected = ephe.houses_ex2(2451545., 41.9, 12.5)[:2]
        with patch.object(ephe, 'houses_ex2', side_effect=AssertionError('nested dispatch')) as override:
            self.assertEqual(ephe.houses_ex(2451545., 41.9, 12.5), expected)
            override.assert_not_called()

    def test_optional_patch_is_visible_without_claiming_native_support(self):
        native = getattr(backend.ephe, 'get_saros_number', None)
        marker = object()
        with patch.object(backend.ephe, 'get_saros_number', return_value=marker, create=True):
            self.assertIs(backend.ephe.get_saros_number(2451545.), marker)
        self.assertEqual(getattr(backend.ephe, 'get_saros_number', None), native)


if __name__ == '__main__':
    unittest.main()
