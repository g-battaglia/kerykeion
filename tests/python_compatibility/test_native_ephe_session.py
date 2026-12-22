"""Typed public session routes and native configuration ownership."""
import dataclasses
import unittest

from compatibility_paths import LEB_FILE, real_backend
from failures import expect_public_failure
from kerykeion.ephemeris_backend import backend


class NativeSessionTests(unittest.TestCase):
    def setUp(self):
        if real_backend() == "libephemeris":
            backend.ephe.select_leb(LEB_FILE)
        else:
            backend.ephe.select_analytical()

    def tearDown(self):
        backend.reset_ephemeris_session()

    def test_current_configuration_is_a_canonical_public_snapshot(self):
        self.assertIsNone(backend.ephe.current_config)
        with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI',
                                       perspective_type='Topocentric', topo=(12.5, 41.9, 10.),
                                       ephe_path='/synthetic/snapshot') as flags:
            self.assertEqual(flags, 258 | 65536 | 32768)
            current = backend.ephe.current_config
            self.assertIs(type(current), backend.EphemerisSessionConfig)
            self.assertEqual(dataclasses.asdict(current), {
                'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI',
                'custom_ayanamsa_t0': None, 'custom_ayanamsa_ayan_t0': None,
                'perspective_type': 'Topocentric', 'topo': (12.5, 41.9, 10.),
                'ephe_path': '/synthetic/snapshot'})
            with self.assertRaises(dataclasses.FrozenInstanceError):
                current.zodiac_type = 'Tropical'
            with expect_public_failure(self, RuntimeError):
                with backend.ephemeris_session():
                    self.fail('nested session admitted')
        self.assertIsNone(backend.ephe.current_config)
        self.assertEqual(current.topo, (12.5, 41.9, 10.))
        with backend.ephemeris_session() as flags:
            self.assertEqual(flags, 258)
        self.assertIsNone(backend.ephe.current_config)

    def test_exception_cleanup_leaves_the_same_native_owner_usable(self):
        with expect_public_failure(self, ValueError):
            with backend.ephemeris_session():
                raise ValueError('application refusal')
        self.assertIsNone(backend.ephe.current_config)
        self.assertFalse(backend.ephe.is_closed)
        with backend.ephemeris_session() as flags:
            self.assertEqual(flags, 258)
        with backend.ephemeris_trace() as token:
            if real_backend() == "libephemeris":
                self.assertIs(type(token), int)
            else:
                self.assertIsNone(token)


if __name__ == '__main__':
    unittest.main()
