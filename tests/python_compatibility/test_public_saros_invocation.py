"""Saros free-call admission and truthful optional native lookup metadata."""

import importlib.abc
from compatibility_paths import LEB_FILE as DATA, reset_selected_session
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(fullname)


# Install the guard before importing any part of the candidate package.
sys.meta_path.insert(0, RejectPythonAstronomy())
backend = importlib.import_module('kerykeion.ephemeris_backend.backend')

DAY = 2451545.0
OPTIONAL = ('get_saros_number', 'sol_eclipse_max_time', 'calc_solar_eclipse_duration')


class PublicSarosInvocationTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        reset_selected_session(backend)

    def test_free_errors_precede_original_type_and_catalog_admission(self):
        cases = [
            ([], {}, "get_saros_number() missing 1 required positional argument: 'jd_eclipse'"),
            ([], {'bad': 0}, "get_saros_number() got an unexpected keyword argument 'bad'"),
            ([DAY], {'jd_eclipse': DAY}, "get_saros_number() got multiple values for argument 'jd_eclipse'"),
            ([DAY, 'solar', 0], {}, 'get_saros_number() takes from 1 to 2 positional arguments but 3 were given'),
            ([DAY], {'bad': 0}, "get_saros_number() got an unexpected keyword argument 'bad'"),
            ([None, None], {'eclipse_type': 'solar'}, "get_saros_number() got multiple values for argument 'eclipse_type'"),
        ]
        for args, kwargs, message in cases:
            with self.subTest(args=args, kwargs=kwargs):
                with self.assertRaises(TypeError) as caught:
                    backend.ephe.get_saros_number(*args, **kwargs)
                self.assertEqual(str(caught.exception), message)
                self.assertIsNone(caught.exception.__context__)
                self.assertEqual(vars(caught.exception), {})

    def test_original_kind_callback_identity_before_date_and_closed_catalog(self):
        """Kinds are strings, not callbacks; the numeric day preserves conversion errors."""
        error = RuntimeError('original Saros day failure')
        error.add_note('original Saros note')

        class Kind(str):
            def lower(self):
                raise AssertionError('the catalog must read the string value')

        class Day:
            def __float__(self):
                raise error

        getter = backend.ephe.get_saros_number
        with self.assertRaisesRegex(ValueError, 'eclipse_type'):
            getter(Day(), Kind('unknown'))
        self.assertEqual(error.__notes__, ['original Saros note'])
        with self.assertRaises(RuntimeError) as caught:
            getter(jd_eclipse=Day(), eclipse_type=Kind('solar'))
        self.assertIs(caught.exception, error)
        self.assertEqual(error.__notes__, ['original Saros note', "while processing 'jd_eclipse'"])
        with self.assertRaises(TypeError) as caught:
            getter(jd_eclipse=None, eclipse_type=Kind('solar'))
        self.assertEqual(caught.exception.__notes__, ["while processing 'jd_eclipse'"])

        expected = getter(DAY, 'solar')
        backend.ephe.close()
        self.assertEqual(getter(jd_eclipse=DAY), expected)
        self.assertEqual(getter(DAY, Kind('SOLAR')), expected)
        self.assertTrue(backend.ephe.is_closed)

    def test_optional_errors_name_the_real_queried_owner_and_preserve_patches(self):
        """The selected handle and public search agree on absent Swiss metadata."""
        from kerykeion.eclipses.factory import EclipseFactory

        backend.ephe.select_analytical()
        args, kwargs = (), {}
        direct = (
            lambda: backend.ephe.get_saros_number(*args, **kwargs),
            lambda: backend.ephe.sol_eclipse_max_time(*args, **kwargs),
            lambda: backend.ephe.calc_solar_eclipse_duration(*args, **kwargs),
        )
        for name, read in zip(OPTIONAL, direct):
            with self.subTest(name=name), self.assertRaises(AttributeError) as caught:
                read()
            error = caught.exception
            self.assertEqual(error.name, name)
            self.assertIs(error.obj, backend.ephe)
            self.assertEqual(str(error), f"module '{backend.ephe.__name__}' has no attribute '{name}'")
            self.assertIsNone(getattr(backend.ephe, name, None))
            marker = object()
            with patch.object(backend.ephe, name, marker, create=True):
                self.assertIs(getattr(backend.ephe, name), marker)
            self.assertFalse(hasattr(backend.ephe, name))

        # A real search still needs the Swiss session. Missing catalog extensions
        # must not trigger legacy metadata lookups or explicitly populate nulls.
        with (
            patch.object(backend.ephe, 'solar_eclipse_saros') as solar_saros,
            patch.object(backend.ephe, 'lunar_eclipse_saros') as lunar_saros,
            patch.object(backend.ephe, 'solar_eclipse_gamma') as gamma,
            patch.object(backend.ephe, 'solar_eclipse_duration_minutes') as duration,
        ):
            result = EclipseFactory.search_global(start_year=2024, count=1)
        for lookup in (solar_saros, lunar_saros, gamma, duration):
            lookup.assert_not_called()
        solar, = result.solar_eclipses
        lunar, = result.lunar_eclipses
        for event, fields in ((solar, ('saros', 'inex', 'gamma', 'duration_minutes')), (lunar, ('saros', 'inex'))):
            for field in fields:
                with self.subTest(event=type(event).__name__, field=field):
                    self.assertIsNone(getattr(event, field))
                    self.assertNotIn(field, event.model_fields_set)


if __name__ == '__main__':
    unittest.main()
