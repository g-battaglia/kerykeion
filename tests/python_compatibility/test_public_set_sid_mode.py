"""Installed numeric setter: actual native state, precedence and lifecycle.

All reference numbers remain ephemeral; Python astronomy imports are rejected.
"""
import importlib.abc
import inspect
import warnings
from pathlib import Path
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


class PublicSetSidModeTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(LEB_FILE))

    def tearDown(self):
        if hasattr(backend.ephe, 'set_sid_mode'):
            backend.ephe.set_sid_mode(0)
        if backend.ephe.is_closed:
            backend.ephe.reopen()

    def test_source_signature_and_none_return(self):
        sig = inspect.signature(backend.ephe.set_sid_mode)
        self.assertEqual(list(sig.parameters), ['mode', 't0', 'ayan_t0'])
        self.assertEqual(sig.parameters['t0'].default, 0.0)
        self.assertEqual(sig.parameters['ayan_t0'].default, 0.0)
        self.assertIsNone(backend.ephe.set_sid_mode(1))

    def test_lahiri_changes_actual_default_native_offset(self):
        backend.ephe.set_sid_mode(0)
        before = backend.ephe.get_ayanamsa_ut(2451545)
        backend.ephe.set_sid_mode(1)
        after = backend.ephe.get_ayanamsa_ut(2451545)
        self.assertNotEqual(before, after)

    def test_numeric_constants_and_unused_epoch_protocols(self):
        self.assertEqual(backend.ephe.SIDM_LAHIRI, 1)
        self.assertEqual(backend.ephe.SIDM_USER, 255)
        for bit, value in [('ECL_T0', 256), ('SSY_PLANE', 512), ('USER_UT', 1024),
                           ('ECL_DATE', 2048), ('NO_PREC_OFFSET', 4096), ('PREC_ORIG', 8192)]:
            self.assertEqual(getattr(backend.ephe, 'SIDBIT_' + bit), value)
        backend.ephe.set_sid_mode(1, 123.0, -0.0)
        self.assertEqual(backend.ephe.get_sid_mode(True), (1, 123.0, -0.0))
        for args in [(1, object(), 0.0), (1, 0.0, None)]:
            with self.assertRaises(TypeError):
                backend.ephe.set_sid_mode(*args)
        self.assertEqual(backend.ephe.get_sid_mode(True), (1, 123.0, -0.0))
        self.assertIsInstance(backend.ephe.get_ayanamsa_ut(2451545), float)
        for mode in [None, '1', 1.0]:
            with self.assertRaises(TypeError):
                backend.ephe.set_sid_mode(mode)
        self.assertEqual(backend.ephe.get_sid_mode(), 1)

    def test_user_tt_and_ut_epoch_bits_change_actual_native_values(self):
        jd = 2460111.0208333335
        backend.ephe.set_sid_mode(255, 2451545.0, 24.0)
        tt = backend.ephe.get_ayanamsa(jd)
        backend.ephe.set_sid_mode(255 | 1024, 2451545.0, 24.0)
        ut = backend.ephe.get_ayanamsa(jd)
        self.assertNotEqual(tt, ut)
        native = _native.LebSession(str(LEB_FILE))
        native.set_sid_mode(255 | 1024, 2451545.0, 24.0)
        self.assertEqual(backend.ephe.get_ayanamsa_ex(jd, 64), native.ayanamsa_ex_tt(jd, 64))
        self.assertEqual(backend.ephe.get_sid_mode(True), (255, 2451545.0, 24.0))

    def test_positions_houses_and_tropical_independence(self):
        jd = 2451545.0
        tropical = backend.ephe.calc_ut(jd, 0, 258)
        backend.ephe.set_sid_mode(0)
        first = backend.ephe.calc_ut(jd, 0, 65794)
        houses = backend.ephe.houses_ex(jd, 41.9, 12.5, b'P', 65536)
        identity = backend.ephe.data_identity()
        backend.ephe.set_sid_mode(1)
        second = backend.ephe.calc_ut(jd, 0, 65794)
        self.assertNotEqual(first[0][0], second[0][0])
        self.assertNotEqual(houses, backend.ephe.houses_ex(jd, 41.9, 12.5, b'P', 65536))
        self.assertEqual(tropical, backend.ephe.calc_ut(jd, 0, 258))
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.set_sid_mode(18)
        result = backend.ephe.nod_aps_ut(jd, 4, 1, 65538)
        self.assertEqual(tuple(map(len, result)), (6, 6, 6, 6))

    def test_direct_setter_wins_inside_session_and_exit_resets(self):
        jd = 2451545.0
        backend.ephe.set_sid_mode(1)
        lahiri = backend.ephe.get_ayanamsa_ut(jd)
        with backend.ephemeris_session(zodiac_type='Tropical'):
            self.assertEqual(backend.ephe.get_ayanamsa_ut(jd), lahiri)
        self.assertEqual(backend.ephe.get_sid_mode(), 0)
        with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
            self.assertEqual(backend.ephe.get_ayanamsa_ut(jd), lahiri)
            backend.ephe.set_sid_mode(0)
            self.assertNotEqual(backend.ephe.get_ayanamsa_ut(jd), lahiri)
            self.assertEqual(backend.ephe.get_sid_mode(), 0)
        self.assertEqual(backend.ephe.get_sid_mode(True), (0, 0.0, 0.0))
        with self.assertRaisesRegex(RuntimeError, 'abort'):
            with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
                raise RuntimeError('abort')
        self.assertEqual(backend.ephe.get_sid_mode(), 0)

    def test_explicit_named_keyword_is_one_call_override_even_on_failure(self):
        jd = 2451545.0
        backend.ephe.set_sid_mode(1)
        stored = backend.ephe.calc_ut(jd, 0, 65794)
        explicit = backend.ephe.calc_ut(jd, 0, 65794, sidereal_mode='FAGAN_BRADLEY')
        self.assertNotEqual(stored, explicit)
        self.assertEqual(stored, backend.ephe.calc_ut(jd, 0, 65794))
        with self.assertRaises(ValueError):
            backend.ephe.calc_ut(jd, 0, 65794, sidereal_mode='USER')
        self.assertEqual(stored, backend.ephe.calc_ut(jd, 0, 65794))

    def test_unknown_bits_warning_strip_and_closed_configuration(self):
        mode = (1 << 16) | 4096 | 1
        with warnings.catch_warnings(record=True) as seen:
            warnings.simplefilter('always')
            backend.ephe.set_sid_mode(mode)
        self.assertEqual(len(seen), 1)
        self.assertIs(seen[0].category, UserWarning)
        self.assertEqual(Path(seen[0].filename).name, Path(__file__).name)
        self.assertEqual(str(seen[0].message),
                         'SIDBIT projection flags 0x10000 are not supported in this version and were ignored')
        with self.assertRaises(OverflowError):
            backend.ephe.set_sid_mode(1 << 80)
        self.assertEqual(backend.ephe.get_sid_mode(), 1)
        with warnings.catch_warnings():
            warnings.simplefilter("error")
            with self.assertRaisesRegex(UserWarning, "0x10000"):
                backend.ephe.set_sid_mode(0x100ff, 2451545.0, 24.0)
        self.assertEqual(backend.ephe.get_sid_mode(True), (255, 2451545.0, 24.0))
        backend.ephe.set_sid_mode(1)
        self.assertEqual(backend.ephe.get_sid_mode(), 1)
        backend.ephe.close()
        self.assertEqual(backend.ephe.get_sid_mode(), 0)
        self.assertIsNone(backend.ephe.set_sid_mode(1))
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.get_ayanamsa_ut(2451545.0)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.get_sid_mode(), 1)
        backend.reset_ephemeris_session()
        self.assertEqual(backend.ephe.get_sid_mode(), 0)

    def test_failed_session_admission_clears_previous_global_mode(self):
        backend.ephe.set_sid_mode(1)
        with self.assertRaises(ValueError):
            with backend.ephemeris_session(zodiac_type='invalid'):
                pass
        self.assertEqual(backend.ephe.get_sid_mode(), 0)

    def test_unknown_base_is_stored_and_native_fallback_warns_at_read(self):
        jd = 2460111.0208333335
        operations = ((backend.ephe.get_ayanamsa, (jd,)),
                      (backend.ephe.get_ayanamsa_ut, (jd,)),
                      (backend.ephe.get_ayanamsa_ex, (jd, 64)),
                      (backend.ephe.get_ayanamsa_ex_ut, (jd, 64)))
        baseline = [calculate(*args) for calculate, args in operations]
        for mode in [-1, 47, 254]:
            backend.ephe.set_sid_mode(mode)
            self.assertEqual(backend.ephe.get_sid_mode(), mode)
            for (calculate, args), expected in zip(operations, baseline):
                with self.subTest(mode=mode, operation=calculate.__name__):
                    with warnings.catch_warnings(record=True) as seen:
                        warnings.simplefilter('always')
                        actual = calculate(*args)
                    self.assertEqual(actual, expected)
                    self.assertEqual(len(seen), 1)
                    self.assertIs(seen[0].category, UserWarning)
                    self.assertEqual(Path(seen[0].filename).name, Path(__file__).name)
                    self.assertEqual(str(seen[0].message),
                        f'unknown sidereal mode {mode} is not recognized; falling back to Fagan/Bradley (mode 0)')
            self.assertEqual(backend.ephe.get_ayanamsa_name(mode),
                             backend.ephe.get_ayanamsa_name(mode & 255))
            with warnings.catch_warnings():
                warnings.simplefilter("error")
                with self.assertRaisesRegex(UserWarning, f"unknown sidereal mode {mode}"):
                    backend.ephe.get_ayanamsa_ut(jd)
            self.assertEqual(backend.ephe.get_sid_mode(), mode)

    def test_session_cleanup_calls_shared_reset_once_for_all_exit_paths(self):
        for failed_admission, body_error in [(False, False), (True, False), (False, True)]:
            backend.ephe.set_sid_mode(1)
            try:
                with backend.ephemeris_session(
                    zodiac_type='invalid' if failed_admission else 'Tropical'
                ):
                    if body_error:
                        raise RuntimeError('body error')
            except (ValueError, RuntimeError):
                pass
            self.assertEqual(backend.ephe.get_sid_mode(), 0)

    def test_session_calls_shared_patchable_setter_and_preserves_its_effect(self):
        jd = 2460111.0208333335
        backend.ephe.set_sid_mode(1)
        lahiri = backend.ephe.get_ayanamsa_ut(jd)
        backend.reset_ephemeris_session()
        baseline = backend.ephe.get_ayanamsa_ut(jd)
        self.assertNotEqual(lahiri, baseline)
        with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
            self.assertEqual(backend.ephe.get_ayanamsa_ut(jd), lahiri)
        self.assertEqual(backend.ephe.get_ayanamsa_ut(jd), baseline)


if __name__ == '__main__':
    unittest.main()
