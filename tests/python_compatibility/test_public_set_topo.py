"""Installed global observer storage, native geometry and source lifecycle."""
import importlib.abc
import inspect
from compatibility_paths import LEB_FILE
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

DATA = str(LEB_FILE)
JD = 2460111.0208333335
TOP = 32770


class PublicSetTopoTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(DATA)
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.reset_ephemeris_session()
        if backend.ephe.is_closed:
            backend.ephe.reopen()

    def assert_missing_observer(self):
        suggestion = "set an observer (set_topo) before requesting FLG_TOPOCTR"
        with self.assertRaises(backend.ConfigurationError) as caught:
            backend.ephe.calc_ut(JD, 1, TOP)
        self.assertEqual(vars(caught.exception), {
            "message": f"missing configuration 'observer_location': {suggestion}",
            "missing_config": "observer_location",
            "suggestion": suggestion,
        })

    def test_signature_default_none_and_configuration_without_data(self):
        signature = inspect.signature(backend.ephe.set_topo)
        self.assertEqual(list(signature.parameters), ['lon', 'lat', 'alt'])
        self.assertEqual(signature.parameters['alt'].default, 0.0)
        backend.ephe.close()
        self.assertIsNone(backend.ephe.set_topo(12.5, 41.9))

    def test_coordinate_error_order_attributes_and_source_family(self):
        with self.assertRaises(backend.ephe.CoordinateError) as caught:
            backend.ephe.set_topo(361, 91, 0)
        error = caught.exception
        self.assertIsInstance(error, backend.ephe.InputValidationError)
        self.assertIsInstance(error, backend.ephe.Error)
        self.assertEqual(error.coordinate_name, 'latitude')
        self.assertEqual((error.value, error.min_value, error.max_value), (91, -90.0, 90.0))
        message = 'invalid observer lat_deg: 91'
        self.assertEqual(str(error), message)
        self.assertEqual(error.args, (message,))
        self.assertEqual(repr(error),
            f'CoordinateError({message!r}, coordinate_name=\'latitude\', value=91.0, min_value=-90.0, max_value=90.0)')

    def test_nonfinite_coordinates_reject_before_changing_previous_site(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        baseline = backend.ephe.calc_ut(JD, 1, TOP)
        for lon, lat in [(float('nan'), 0), (0, float('nan')), (float('inf'), 0), (0, 91)]:
            with self.assertRaises(backend.ephe.CoordinateError):
                backend.ephe.set_topo(lon, lat)
        self.assertEqual(baseline, backend.ephe.calc_ut(JD, 1, TOP))

    def test_successive_global_sites_change_native_moon_and_keep_geo_data(self):
        identity = backend.ephe.data_identity()
        geocentric = backend.ephe.calc_ut(JD, 1, 258)
        backend.ephe.set_topo(12.5, 41.9, 100)
        rome = backend.ephe.calc_ut(JD, 1, TOP)
        backend.ephe.set_topo(-74, 40.7, 10)
        new_york = backend.ephe.calc_ut(JD, 1, TOP)
        self.assertNotEqual(rome[0][0], new_york[0][0])
        backend.ephe.set_topo(12.5, 41.9, 100)
        self.assertEqual(rome, backend.ephe.calc_ut(JD, 1, TOP))
        self.assertEqual(geocentric, backend.ephe.calc_ut(JD, 1, 258))
        self.assertEqual(identity, backend.ephe.data_identity())

    def test_global_longitude360_domain_and_stricter_session_domain(self):
        backend.ephe.set_topo(360, 0, -500)
        full_turn = backend.ephe.calc_ut(JD, 1, TOP)
        backend.ephe.set_topo(0, 0, -500)
        zero = backend.ephe.calc_ut(JD, 1, TOP)
        for a, b in zip(full_turn[0], zero[0]):
            self.assertLessEqual(abs(a - b), 1e-9)
        backend.ephe.set_topo(200, 10, 0)
        self.assertIsInstance(backend.ephe.calc_ut(JD, 1, TOP)[0][0], float)
        with self.assertRaisesRegex(ValueError, 'between -180 and 180'):
            with backend.ephemeris_session(perspective_type='Topocentric', topo=(200, 10, 0)):
                pass

    def test_global_setter_wins_in_session_and_exit_clears_it(self):
        with backend.ephemeris_session(perspective_type='Topocentric', topo=(12.5, 41.9, 100)):
            rome = backend.ephe.calc_ut(JD, 1, TOP)
            backend.ephe.set_topo(-74, 40.7, 10)
            self.assertNotEqual(rome, backend.ephe.calc_ut(JD, 1, TOP))
        self.assert_missing_observer()

    def test_explicit_convenience_site_is_scoped_and_restored_after_error(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        baseline = backend.ephe.calc_ut(JD, 1, TOP)
        other = backend.ephe.calc_ut(JD, 1, TOP, topo=(-74, 40.7, 10))
        self.assertNotEqual(baseline, other)
        self.assertEqual(baseline, backend.ephe.calc_ut(JD, 1, TOP))
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.calc_ut(JD, 1, TOP, topo=(400, 0, 0))
        self.assertEqual(caught.exception.args[0], "invalid_coordinates")
        self.assertEqual(baseline, backend.ephe.calc_ut(JD, 1, TOP))

    def test_shared_setter_patch_and_source_argument_shape(self):
        backend.ephe.set_topo(12.5, 41.9, 0.0)
        expected = backend.ephe.calc_ut(JD, 1, TOP)
        backend.reset_ephemeris_session()
        with backend.ephemeris_session(perspective_type='Topocentric', topo=(12.5, 41.9, -0.0)):
            self.assertEqual(backend.ephe.calc_ut(JD, 1, TOP), expected)
        self.assert_missing_observer()

    def test_closed_setter_effect_reopen_and_reset(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        baseline = backend.ephe.calc_ut(JD, 1, TOP)
        backend.ephe.close()
        backend.ephe.set_topo(12.5, 41.9, 100)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.calc_ut(JD, 1, TOP)
        backend.ephe.reopen()
        self.assertEqual(baseline, backend.ephe.calc_ut(JD, 1, TOP))
        backend.reset_ephemeris_session()
        self.assert_missing_observer()

    def test_raw_sidereal_topocentric_transport_uses_actual_site(self):
        backend.ephe.set_sid_mode(1)
        backend.ephe.set_topo(12.5, 41.9, 100)
        rome = backend.ephe.calc_ut(JD, 1, TOP | 65536)
        backend.ephe.set_topo(-74, 40.7, 10)
        other = backend.ephe.calc_ut(JD, 1, TOP | 65536)
        self.assertNotEqual(rome, other)
        self.assertEqual(other[1], TOP | 65536 | 64)

    def test_legacy_equatorial_preserves_global_and_explicit_site_precedence(self):
        backend.ephe.set_topo(200, 10, 0)
        first = backend.ephe.equatorial(JD, 1, perspective_type='Topocentric')
        other = backend.ephe.equatorial(JD, 1, perspective_type='Topocentric',
                                       topo=(12.5, 41.9, 100))
        self.assertNotEqual(first, other)
        self.assertEqual(first, backend.ephe.equatorial(JD, 1, perspective_type='Topocentric'))
        with backend.ephemeris_session(perspective_type='Topocentric', topo=(12.5, 41.9, 100)):
            initial = backend.ephe.equatorial(JD, 1)
            backend.ephe.set_topo(-74, 40.7, 10)
            self.assertNotEqual(initial, backend.ephe.equatorial(JD, 1))

    def test_real_scalar_height_errors_preserve_previous_site(self):
        baseline = (12.5, 41.9, 100.0)
        backend.ephe.set_topo(*baseline)
        expected = backend.ephe.calc_ut(JD, 1, TOP)
        for height in (None, '10', b'10', [10]):
            with self.subTest(height=height):
                with self.assertRaises(TypeError):
                    backend.ephe.set_topo(0, 0, height)
                self.assertEqual(backend.ephe.calc_ut(JD, 1, TOP), expected)
        with self.assertRaises(TypeError):
            backend.ephe.set_topo(0, '1', 0)
        self.assertEqual(backend.ephe.calc_ut(JD, 1, TOP), expected)

    def test_failed_session_admission_clears_prior_site(self):
        backend.ephe.set_topo(12.5, 41.9, 100)
        with self.assertRaises(ValueError):
            with backend.ephemeris_session(zodiac_type='invalid'):
                pass
        self.assert_missing_observer()


if __name__ == '__main__':
    unittest.main()
