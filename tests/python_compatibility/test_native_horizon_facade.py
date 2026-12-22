"""Public typed horizon facade values, state and ordinary validation controls."""
import inspect
import math
import unittest
from kerykeion import _native
from kerykeion.ephemeris_backend import backend


class TypedHorizonFacadeTests(unittest.TestCase):
    def setUp(self):backend.ephe.select_analytical()
    def tearDown(self):backend.ephe.select_analytical()

    def test_raw_signatures_defaults_and_complete_status_layout(self):
        for name,keys,defaults in [
            ('rise_trans',['tjdut','body','rsmi','geopos','atpress','attemp','flags'],[0.0,0.0,2]),
            ('gauquelin_sector',['tjdut','body','method','geopos','atpress','attemp','flags'],[0.0,0.0,32770]),
        ]:
            signature=inspect.signature(getattr(backend.ephe,name))
            self.assertEqual(list(signature.parameters),keys)
            self.assertEqual([signature.parameters[key].default for key in keys[-3:]],defaults)
        for event in (1,2,4,8):
            result=backend.ephe.rise_trans(2451545.,0,event,(12.5,41.9,0.))
            self.assertIs(type(result),tuple);self.assertIs(type(result[1]),tuple)
            self.assertEqual(result[0],0);self.assertEqual(len(result[1]),10)
            self.assertGreater(result[1][0],2451545.)
        absent=backend.ephe.rise_trans(2451545.,0,1,(12.5,89.,0.))
        self.assertEqual(absent,( -2,(0.,)*10))

    def test_raw_arrays_and_fractional_sectors_use_the_existing_native_services(self):
        native=_native.MoshierSession()
        for flags in (2,4):
            for method in range(6):
                actual=backend.ephe.gauquelin_sector(2451545.,1,method,(12.5,41.9,123.),900.,-5.,flags)
                expected = native.gauquelin_sector(
                    julian_day=2451545., body=1, method=method, geopos=(12.5, 41.9, 123.),
                    pressure=900., temperature=-5., flags=flags,
                )
                self.assertTrue(actual==expected,'native Gauquelin result changed')
        for flag in (0,1,7):
            args=(2451545.,flag,(12.5,41.9,123.),900.,-5.)
            actual=backend.ephe.azalt(*args,(270.,10.,1.))
            expected=native.azalt(*args,(270.,10.))
            self.assertTrue(actual==expected,'native horizon projection changed')
        ordinary=backend.ephe.azalt(2451545.,1,(12.5,41.9,123.),900.,-5.,(270.,10.,1.))
        self.assertTrue(ordinary==backend.ephe.azalt(2451545.,1,(12.5,41.9,123.,'unused'),900.,-5.,(270.,10.,1.,'unused')))

    def test_physical_conveniences_share_the_existing_typed_services(self):
        native=_native.MoshierSession();day=2461188.5
        self.assertTrue(backend.ephe.equatorial(day,1)==native.equatorial(day,1))
        self.assertTrue(backend.ephe.sun_altitude(day,41.9,12.5)==native.sun_altitude(day,41.9,12.5))
        for rising in (True,False):
            for kind in ('civil','nautical','astronomical'):
                self.assertTrue(backend.ephe.twilight_crossing(day,kind,rising,41.9,12.5)==native.twilight_crossing(day,kind,rising,41.9,12.5))
        for transit in (False,True):
            value=backend.ephe.rise_set(day,1,41.9,12.5,include_transit=transit)
            expected=native.rise_set(day,1,41.9,12.5,include_transit=transit)
            self.assertTrue(value==expected,'native rise/set summary changed')
            if not transit:self.assertIsNone(value['transit_jd'])
        self.assertTrue(backend.ephe.meridian_transit(day,1,41.9,12.5)==native.meridian_transit(day,1,41.9,12.5))

    def test_frame_inheritance_applies_only_to_the_equatorial_view(self):
        day=2461188.5;site=(12.5,41.9,100.)
        plain=backend.ephe.equatorial(day,1)
        explicit=backend.ephe.equatorial(day,1,perspective_type='Topocentric',topo=site)
        raw=backend.ephe.rise_trans(day,1,1,site)
        with backend.ephemeris_session(perspective_type='Topocentric',topo=site):
            self.assertTrue(backend.ephe.equatorial(day,1)==explicit)
            self.assertTrue(backend.ephe.equatorial(day,1,perspective_type='Apparent Geocentric')==plain)
            self.assertTrue(backend.ephe.rise_trans(day,1,1,site)==raw)
        self.assertTrue(explicit!=plain,'topocentric equatorial result ignored observer')

    def test_validation_and_closed_state_remain_real_errors(self):
        with self.assertRaisesRegex(_native.NativeCalculationError,'requires the topo'):
            backend.ephe.equatorial(2451545.,1,perspective_type='Topocentric')
        with self.assertRaisesRegex(ValueError,'Unknown perspective_type'):
            backend.ephe.equatorial(2451545.,1,perspective_type='unknown')
        for args in [(float('nan'),0,41.9,12.5),(2451545.,999,41.9,12.5),(2451545.,0,100.,12.5)]:
            with self.assertRaises(_native.NativeCalculationError):backend.ephe.rise_set(*args)
        for method in ('rise_trans','gauquelin_sector'):
            for site in ((),(12.5,41.9)):
                with self.assertRaises(ValueError):getattr(backend.ephe,method)(2451545.,0,1,site)
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.azalt(float('nan'),0,(12.5,41.9,0.),0.,0.,(270.,10.,1.))
        calls=[lambda:backend.ephe.rise_trans(2451545.,0,1,(12.5,41.9,0.)),
               lambda:backend.ephe.gauquelin_sector(2451545.,0,0,(12.5,41.9,0.)),
               lambda:backend.ephe.azalt(2451545.,1,(12.5,41.9,0.),0.,0.,(270.,10.,1.)),
               lambda:backend.ephe.equatorial(2451545.,1),
               lambda:backend.ephe.sun_altitude(2451545.,41.9,12.5),
               lambda:backend.ephe.twilight_crossing(2451545.,'civil',True,41.9,12.5),
               lambda:backend.ephe.rise_set(2451545.,1,41.9,12.5),
               lambda:backend.ephe.meridian_transit(2451545.,1,41.9,12.5)]
        backend.ephe.close()
        for call in calls:
            with self.assertRaises(backend.EpheSessionClosedError):call()
        backend.ephe.reopen()
        self.assertTrue(math.isfinite(backend.ephe.sun_altitude(2451545.,41.9,12.5)))


if __name__=='__main__':unittest.main()
