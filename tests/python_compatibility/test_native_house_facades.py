"""Swiss house arrays, public configuration and polar fallback."""

import unittest

from compatibility_paths import real_backend
from failures import expect_public_failure

@unittest.skipUnless(real_backend() == "swisseph", "requires selected Swiss")
class NativeHouseFacadeTests(unittest.TestCase):
    def setUp(self):
        from kerykeion.ephemeris_backend import backend
        self.backend=backend
        backend.ephe.select_analytical()

    def tearDown(self):
        self.backend.ephe.reopen()

    def test_raw_pair_and_complete_arrays_are_identical_projections(self):
        ephe=self.backend.ephe
        for system in [b'P',b'W',b'O',b'G',b'g',b'I',b'i']:
            with self.subTest(system=system):
                arrays=ephe.houses_ex2(2451545.,41.9,12.5,system)
                pair=ephe.houses_ex(2451545.,41.9,12.5,system)
                plain=ephe.houses(2451545.,41.9,12.5,system)
                self.assertEqual(pair,arrays[:2])
                self.assertEqual(plain,pair)
                self.assertEqual([len(v) for v in arrays],[36,8,36,8] if system==b'G' else [12,8,12,8])
                self.assertTrue(all(type(row) is tuple for row in arrays))
        for explicit in [0,None]:
            with expect_public_failure(self, TypeError):
                ephe.houses(2451545.,41.9,12.5,b'P',explicit)

    def test_ring_uses_existing_typed_polar_policy_and_session_configuration(self):
        ephe=self.backend.ephe
        ring=ephe.houses_ring(2451545.,41.9,12.5)
        self.assertIsNone(ring['polar_fallback'])
        with self.backend.ephemeris_session(zodiac_type='Sidereal',sidereal_mode='LAHIRI'):
            before=ephe.current_config
            inherited=ephe.houses_ring(2451545.,41.9,12.5)
            explicit=ephe.houses_ring(2451545.,41.9,12.5,zodiac_type='Tropical')
            self.assertEqual(ephe.current_config,before)
        self.assertNotEqual(inherited['cusps'],ring['cusps'])
        self.assertEqual(explicit['cusps'],ring['cusps'])
        for strategy,used in [('substitute_system','O'),('clamp_latitude','P')]:
            polar=ephe.houses_ring(2451545.,78.,15.,context='Owned',polar_strategy=strategy)
            self.assertEqual(polar['effective_house_system'],used)
            self.assertEqual(polar['polar_fallback']['strategy'],strategy)
            self.assertEqual(polar['polar_fallback']['latitude'],78.)

    def test_invalid_kerykeion_configuration_and_closed_owner_are_preserved(self):
        from kerykeion import _native
        ephe=self.backend.ephe
        for options in [{'zodiac_type':'owned'},{'sidereal_mode':'USER'},
                        {'sidereal_mode':'owned'},{'perspective_type':'Topocentric'},
                        {'polar_strategy':'owned'}]:
            with self.subTest(options=options),expect_public_failure(self, ValueError):
                ephe.houses_ring(2451545.,41.9,12.5,**options)
        for selector in [b'',b'PP','PP',None]:
            with self.subTest(selector=selector),expect_public_failure(self, TypeError):
                ephe.houses_ex(2451545.,41.9,12.5,selector)
        with expect_public_failure(self, _native.NativeCalculationError):
            ephe.houses(2451545.,78.,15.)
        ephe.close()
        for method in ['houses','houses_ex','houses_ex2']:
            with self.subTest(method=method),expect_public_failure(self, self.backend.EpheSessionClosedError):
                getattr(ephe,method)(2451545.,41.9,12.5)


if __name__=='__main__':
    unittest.main()
