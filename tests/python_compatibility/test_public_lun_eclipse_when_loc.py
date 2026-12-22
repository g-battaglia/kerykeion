"""Raw local lunar times/circumstances and source shared factory caller."""
import importlib.abc
import inspect
import os
import sys
import unittest
from unittest.mock import patch

class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self,fullname,path=None,target=None):
        if fullname.partition('.')[0] in {'libephemeris','swisseph','skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None

sys.meta_path.insert(0,RejectPythonAstronomy())
from failures import assert_raises_public
from kerykeion.ephemeris_backend import backend
from test_public_native_geometry_default import exact_words
DATA = os.environ.get("KERYKEION_LEB_FILE")
SEED=2460310.5
SITE=(12.5,41.9,0.0)

class PublicLocalLunarTests(unittest.TestCase):
    def setUp(self):
        if not DATA:
            self.skipTest("explicit local LEB file is required")
        backend.ephe.select_leb(DATA)

    def test_signature_all_times_attributes_and_actual_visibility(self):
        signature=inspect.signature(backend.ephe.lun_eclipse_when_loc)
        self.assertEqual(list(signature.parameters),['tjdut','geopos','flags','backwards'])
        self.assertEqual([signature.parameters[key].default for key in ('flags','backwards')],[2,False])
        value=backend.ephe.lun_eclipse_when_loc(SEED,SITE)
        self.assertIs(type(value),tuple)
        self.assertIs(type(value[0]),int)
        self.assertNotEqual(value[0],0)
        self.assertEqual((len(value[1]),len(value[2])),(10,20))
        self.assertTrue(all(type(word) is float for word in value[1]+value[2]))
        self.assertGreater(value[1][0],SEED)
        self.assertTrue(value[0]&128)
        self.assertEqual(value[1][1],0.0)
        self.assertGreater(value[2][1],0.0)
        if value[0]&64:
            self.assertEqual(value[2][0],0.0)

    def test_direction_and_flag_equivalence(self):
        for direction, backward in ((False, False), (0, False), (True, True),
                                    (2, True), (32768, True), (-2, True),
                                    ("forward", False), (" BACKWARDS ", True), ("", False), ("1", True)):
            with self.subTest(direction=direction):
                actual = backend.ephe.lun_eclipse_when_loc(SEED, SITE, 33026, direction)
                expected = backend.ephe.lun_eclipse_when_loc(SEED, SITE, 258, backward)
                self.assertEqual(exact_words(actual), exact_words(expected))

    def test_invalid_flags_site_and_direction(self):
        assert_raises_public(TypeError, lambda: backend.ephe.lun_eclipse_when_loc(SEED, SITE, None))
        assert_raises_public(TypeError, lambda: backend.ephe.lun_eclipse_when_loc(SEED, SITE, backwards="sideways"))
        assert_raises_public(ValueError, lambda: backend.ephe.lun_eclipse_when_loc(SEED, [12, 41]))
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.lun_eclipse_when_loc(SEED, SITE))

    def test_swiss_complete_observer_results(self):
        if backend.BACKEND_NAME != "swisseph":
            self.skipTest("optional Swiss support is required")
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(os.environ["SWISSEPH_EPHE_DIR"])
        value=backend.ephe.lun_eclipse_when_loc(SEED,SITE)
        self.assertEqual((len(value[1]),len(value[2])),(10,20))
        self.assertEqual(value[1][1],0.0)
        self.assertTrue(all(type(word) is float for word in value[1]+value[2]))
        self.assertGreater(value[2][1],0.0)
        self.assertGreater(value[2][6],0.0)

    def test_height_direction_lifecycle_and_chart_site_independence(self):
        value=backend.ephe.lun_eclipse_when_loc(SEED,SITE)
        identity=backend.ephe.data_identity()
        previous=backend.ephe.lun_eclipse_when_loc(SEED,SITE,backwards=2)
        self.assertLess(previous[1][0],SEED)
        high=backend.ephe.lun_eclipse_when_loc(SEED,(12.5,41.9,1250.0))
        self.assertNotEqual(value[2],high[2])
        with backend.ephemeris_session(zodiac_type='Sidereal',sidereal_mode='LAHIRI',
                                      perspective_type='Topocentric',topo=(80,-20,100)):
            self.assertEqual(backend.ephe.lun_eclipse_when_loc(SEED,SITE),value)
        self.assertEqual(backend.ephe.data_identity(),identity)
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.lun_eclipse_when_loc(SEED,SITE))
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.lun_eclipse_when_loc(SEED,SITE),value)

    def test_date_preserves_source_visible_window_addition(self):
        for direction in (False, True):
            for date in ("invalid-date", None):
                with self.subTest(backwards=direction, date=date):
                    assert_raises_public(TypeError, lambda: backend.ephe.lun_eclipse_when_loc(date, SITE, backwards=direction))

    def test_factory_raw_visibility_time_zero_cursor_and_short_attributes(self):
        from kerykeion.eclipses import EclipseFactory

        hits = [(4 | 16 | 64, (SEED + 2,) + (0.0,) * 9, (0.5,)),
                (0, (SEED + 15,) + (0.0,) * 9, (0.5, 0.9, 0.4, 0.0, 50.0, 20.123456)), (0, (0.0,) * 10, ())]
        with (patch.object(backend.ephe, "lun_eclipse_when_loc", side_effect=hits) as raw,
              patch.object(backend.ephe, "sol_eclipse_when_loc", return_value=(0, (0.0,) * 10, ())),
              patch.object(backend.ephe, "lunar_eclipse_local", side_effect=AssertionError("legacy search entry")),
              patch.object(backend.ephe, "calc_ut", return_value=((42.25, 0., 1., 0., 0., 0.), 65794)) as position):
            result = EclipseFactory.search_from_location(SITE[1], SITE[0], start_year=2024, count=3, zodiac_type="Sidereal", sidereal_mode="LAHIRI")
        events = result.lunar_eclipses
        self.assertEqual([event.type for event in events], ["total", "unknown"])
        self.assertEqual([call.args for call in raw.call_args_list],
                         [(SEED, SITE, 2), (SEED + 12, SITE, 2), (SEED + 25, SITE, 2)])
        self.assertEqual(position.call_args_list[0].args, (SEED + 2, 1, 65794))
        self.assertEqual(events[0].ecliptic_longitude, 42.25)

        self.assertEqual(events[0].magnitude_umbral, 0.5)
        self.assertIsNone(events[0].magnitude_penumbral)
        self.assertEqual(events[1].magnitude_penumbral, 0.9)

    def test_factory_preserves_local_search_cause(self):
        from kerykeion.eclipses import EclipseFactory
        from kerykeion.schemas.exceptions import KerykeionException

        failure = RuntimeError("original raw eclipse search failure")
        with (patch.object(backend.ephe, "lun_eclipse_when_loc", side_effect=failure),
              patch.object(backend.ephe, "sol_eclipse_when_loc", return_value=(0, (0.0,) * 10, ())),
              patch.object(backend.ephe, "lunar_eclipse_local", side_effect=AssertionError("legacy search entry"))):
            assert_raises_public(KerykeionException, lambda: EclipseFactory.search_from_location(SITE[1], SITE[0], start_year=2024, count=1))

if __name__=='__main__':unittest.main()
