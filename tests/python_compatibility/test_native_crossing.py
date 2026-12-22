"""Swiss crossing clocks, public options and handle lifecycle."""

import unittest

from compatibility_paths import real_backend
from failures import expect_public_failure

RAW = (
    "solcross_ut",
    "mooncross_ut",
    "mooncross_node_ut",
    "mooncross_node",
    "helio_cross_ut",
    "helio_cross",
    "solcross",
    "mooncross",
)

@unittest.skipUnless(real_backend() == "swisseph", "requires selected Swiss")
class NativeCrossingTests(unittest.TestCase):
    def setUp(self):
        from kerykeion.ephemeris_backend import backend
        self.backend = backend
        backend.ephe.select_analytical()

    def tearDown(self):
        self.backend.ephe.reopen()

    def test_all_eight_raw_methods_keep_clock_shapes(self):
        for name in RAW:
            method = getattr(self.backend.ephe, name)
            if name.startswith('mooncross_node'):
                result = method(2451545.,4)
                self.assertIs(type(result),tuple)
                self.assertEqual(len(result),3)
                self.assertTrue(all(type(value) is float for value in result))
            else:
                args = (2,90.,2451545.,4) if name.startswith('helio') else (90.,2451545.,4)
                self.assertIs(type(method(*args)),float)

    def test_swiss_forward_only_rejects_every_explicit_backwards_value(self):
        for name in RAW:
            if name.startswith('helio'):
                continue
            args = (2451545.,4) if name.startswith('mooncross_node') else (90.,2451545.,4)
            for value in [False, True, None]:
                with self.subTest(method=name,value=value):
                    with expect_public_failure(self, TypeError):
                        getattr(self.backend.ephe,name)(*args,backwards=value)

    def test_convenience_scope_keeps_public_fields_and_restores_active_configuration(self):
        backend = self.backend
        for options in [{}, {'zodiac_type':'Sidereal','sidereal_mode':'LAHIRI'},
                        {'zodiac_type':'Sidereal','sidereal_mode':'USER',
                         'custom_ayanamsa_t0':2451545.,'custom_ayanamsa_ayan_t0':23.5}]:
            with backend.ephemeris_session(**options):
                before = backend.ephe.current_config
                for method,args in [('solar_crossing',(2451545.,90.)),('lunar_crossing',(2451545.,90.)),
                                    ('heliocentric_crossing',(2451545.,2,90.))]:
                    self.assertIs(type(getattr(backend.ephe,method)(*args)),float)
                    self.assertEqual(backend.ephe.current_config,before)
        result = backend.ephe.lunar_node_crossing(2451545.)
        self.assertEqual(list(result),['julian_day','longitude','latitude'])
        self.assertTrue(all(type(value) is float for value in result.values()))

    def test_public_configuration_errors_and_closed_owner_stay_errors(self):
        from kerykeion import _native
        ephe = self.backend.ephe
        for options in [{'zodiac_type':'owned'}, {'perspective_type':'owned'},
                        {'sidereal_mode':'USER'}, {'sidereal_mode':'owned'},
                        {'perspective_type':'Topocentric'}]:
            with self.subTest(options=options):
                with expect_public_failure(self, ValueError):
                    ephe.solar_crossing(2451545.,90.,**options)
        for method,args in [('solar_crossing',(float('nan'),90.)),
                            ('lunar_crossing',(2451545.,float('nan'))),
                            ('heliocentric_crossing',(2451545.,9999,90.)),
                            ('lunar_node_crossing',(float('nan'),))]:
            with self.subTest(method=method):
                with expect_public_failure(self, _native.NativeCalculationError):
                    getattr(ephe,method)(*args)
        ephe.close()
        with expect_public_failure(self, self.backend.EpheSessionClosedError):
            ephe.solcross_ut(90.,2451545.,4)


if __name__ == '__main__':
    unittest.main()
