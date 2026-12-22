"""Free solar-extension admission before unchanged native event acquisition."""

import importlib.abc
import os
import sys
import unittest
from kerykeion import _native


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402

DATA = os.environ.get("KERYKEION_LEB_FILE")
DAY = 2451545.0


class PublicSolarExtensionInvocationTests(unittest.TestCase):
    def setUp(self):
        if not DATA:
            self.skipTest("explicit local LEB file is required")
        backend.ephe.select_leb(DATA)

    def test_maximum_free_errors_before_observer_and_date_admission(self):
        cases = [
            ([], {}),
            ([], {'bad': 0}),
            ([DAY], {'jd_approx': DAY}),
            ([DAY, None, None, 0.0, 0.125, 2, 0], {}),
            ([None], {'bad': 0}),
            ([None, 32.7], {'lat': None}),
        ]
        backend.ephe.close()
        for args, kwargs in cases:
            with self.subTest(args=args, kwargs=kwargs), self.assertRaises(TypeError) as caught:
                backend.ephe.sol_eclipse_max_time(*args, **kwargs)
            self.assertIsNone(caught.exception.__context__)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.sol_eclipse_max_time(DAY)

    def test_duration_free_errors_before_flags_and_date_admission(self):
        cases = [
            ([], {}),
            ([], {'bad': 0}),
            ([DAY], {'jd_max': DAY}),
            ([DAY, 2, 0], {}),
            ([None], {'bad': 0}),
            ([None, None], {'flags': 2}),
        ]
        backend.ephe.close()
        for args, kwargs in cases:
            with self.subTest(args=args, kwargs=kwargs), self.assertRaises(TypeError) as caught:
                backend.ephe.calc_solar_eclipse_duration(*args, **kwargs)
            self.assertIsNone(caught.exception.__context__)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.calc_solar_eclipse_duration(DAY)

    def test_maximum_original_defaults_and_inert_global_objects(self):
        unused = object()
        owner = _native.LebSession(DATA)
        expected = owner.sol_eclipse_max_time(DAY, None, 0.125)
        actual = backend.ephe.sol_eclipse_max_time(jd_approx=DAY, altitude=unused, flags=unused)
        self.assertEqual(tuple(map(float.hex, actual)), tuple(map(float.hex, expected)))

    def test_duration_original_flag_callback_before_date_and_native_return(self):
        class Flags:
            def __and__(self, other):
                raise AssertionError("arbitrary bitwise protocol executed")

        backend.ephe.close()
        with self.assertRaises(TypeError):
            backend.ephe.calc_solar_eclipse_duration(jd_max=None, flags=Flags())
        with self.assertRaises(TypeError):
            backend.ephe.calc_solar_eclipse_duration(jd_max=DAY, flags=Flags())
        backend.ephe.reopen()
        owner = _native.LebSession(DATA)
        self.assertEqual(backend.ephe.calc_solar_eclipse_duration(jd_max=DAY).hex(),
                         owner.calc_solar_eclipse_duration(DAY, 2).hex())

    def test_nonfinite_maximum_preserves_the_native_evaluation_error(self):
        """The solver can evaluate NaN even when given an infinite day or radius."""
        maximum = backend.ephe.sol_eclipse_max_time
        site = dict(jd_approx=DAY, lat=32.7, lon=-96.8, altitude=1250.0, search_range=0.125)
        inventory = backend.ephe.get_leb_inventory()
        for field in site:
            for value, label in ((float('nan'), 'NaN'), (float('inf'), 'inf'), (float('-inf'), '-inf')):
                with self.subTest(field=field, value=value):
                    with self.assertRaises(ValueError) as caught:
                        maximum(**(site | {field: value}))
                    reported = 'NaN' if field in ('jd_approx', 'search_range') else label
                    self.assertEqual(caught.exception.args, (f'non-finite evaluation argument: {reported}',))
                    self.assertIsNone(caught.exception.__cause__)
                    self.assertIsNone(caught.exception.__context__)
        self.assertEqual(backend.ephe.get_leb_inventory(), inventory)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            maximum(DAY, lat=32.7, lon=-96.8, altitude=float('nan'))

    def test_maximum_conversion_errors_name_the_operand_before_acquisition(self):
        """All five numerical operands use the same named conversion boundary."""
        site = dict(jd_approx=DAY, lat=32.7, lon=-96.8, altitude=1250.0, search_range=0.125)
        backend.ephe.close()
        for field in site:
            with self.subTest(field=field):
                with self.assertRaises(TypeError) as caught:
                    backend.ephe.sol_eclipse_max_time(**(site | {field: 'invalid'}))
                self.assertEqual(getattr(caught.exception, '__notes__', []), [f"while processing '{field}'"])
                self.assertTrue(backend.ephe.is_closed)

    def test_local_height_uses_real_numeric_protocol_before_owner_acquisition(self):
        class Height:
            def __float__(self):
                return 1250.0

        owner = _native.LebSession(DATA)
        actual = backend.ephe.sol_eclipse_max_time(jd_approx=DAY, lat=32.7, lon=-96.8, altitude=Height())
        expected = owner.sol_eclipse_max_time(DAY, (-96.8, 32.7, 1250.0), 0.125)
        self.assertEqual(tuple(map(float.hex, actual)), tuple(map(float.hex, expected)))
        failure = RuntimeError('original height failure')
        failure.add_note('original height note')

        class Refuse:
            def __float__(self):
                raise failure

        backend.ephe.close()
        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.sol_eclipse_max_time(DAY, lat=32.7, lon=-96.8, altitude=Refuse())
        self.assertIs(caught.exception, failure)
        self.assertEqual(failure.__notes__, ['original height note', "while processing 'altitude'"])


if __name__ == '__main__':
    unittest.main()
