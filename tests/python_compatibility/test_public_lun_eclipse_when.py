"""Raw lunar global contacts, source filter/direction and shared factory calls."""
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

class PublicGlobalLunarTests(unittest.TestCase):
    def setUp(self):
        if not DATA:
            self.skipTest("explicit local LEB file is required")
        backend.ephe.select_leb(DATA)

    def test_signature_actual_type_and_full_native_contacts(self):
        signature=inspect.signature(backend.ephe.lun_eclipse_when)
        self.assertEqual(list(signature.parameters),['tjdut','flags','ecltype','backwards'])
        self.assertEqual([signature.parameters[key].default for key in ('flags','ecltype','backwards')],[2,0,False])
        status,times=backend.ephe.lun_eclipse_when(SEED)
        self.assertIs(type(status),int);self.assertIs(type(times),tuple)
        self.assertNotEqual(status,0);self.assertEqual(len(times),10)
        self.assertTrue(all(type(word) is float for word in times))
        self.assertGreater(times[0],SEED)
        self.assertLess(times[6],times[0]);self.assertGreater(times[7],times[0])
        self.assertEqual((times[1],times[8],times[9]),(0.0,0.0,0.0))

    def test_direction_and_filter_equivalence(self):
        for direction, backward in ((False, False), (0, False), (True, True),
                                    (2, True), (32768, True), (-2, True),
                                    ("forward", False), (" BACKWARDS ", True), ("", False), ("1", True)):
            with self.subTest(direction=direction):
                actual = backend.ephe.lun_eclipse_when(SEED, 33026, 0, direction)
                expected = backend.ephe.lun_eclipse_when(SEED, 258, 84, backward)
                self.assertEqual(exact_words(actual), exact_words(expected))

        for mask, expected_mask in ((3, 84), (7, 4), (12, 4), (40 | 64, 64), (8 | 1024, 84)):
            with self.subTest(mask=mask):
                self.assertTrue(backend.ephe.lun_eclipse_when(SEED, ecltype=mask) ==
                                backend.ephe.lun_eclipse_when(SEED, 2, expected_mask, False),
                                "normalized lunar type mask changed the result")

    def test_invalid_flags_direction_and_annular_filter(self):
        assert_raises_public(TypeError, lambda: backend.ephe.lun_eclipse_when(SEED, None))
        assert_raises_public(TypeError, lambda: backend.ephe.lun_eclipse_when(SEED, backwards="sideways"))
        for mask in (8, 32, 40, 43):
            with self.subTest(mask=mask):
                assert_raises_public(backend.Error, lambda: backend.ephe.lun_eclipse_when(SEED, ecltype=mask))

    def test_type_filters_and_integer_backward_search_are_native(self):
        for mask in (4,16,64):
            value=backend.ephe.lun_eclipse_when(SEED,ecltype=mask)
            self.assertTrue(value[0]&mask)
            self.assertGreater(value[1][0],SEED)
        previous=backend.ephe.lun_eclipse_when(SEED,backwards=2)
        self.assertLess(previous[1][0],SEED)
        ordinary=backend.ephe.lun_eclipse_when(SEED)
        self.assertEqual(backend.ephe.lun_eclipse_when(SEED,32770),ordinary)

    def test_swiss_complete_phase_times(self):
        if backend.BACKEND_NAME != "swisseph":
            self.skipTest("optional Swiss support is required")
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(os.environ["SWISSEPH_EPHE_DIR"])
        value=backend.ephe.lun_eclipse_when(SEED)
        self.assertEqual(len(value[1]),10);self.assertIs(type(value[0]),int)

    def test_chart_settings_lifecycle_and_data_identity(self):
        value=backend.ephe.lun_eclipse_when(SEED)
        identity=backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type='Sidereal',sidereal_mode='LAHIRI',
                                      perspective_type='Topocentric',topo=(80,-20,100)):
            self.assertEqual(backend.ephe.lun_eclipse_when(SEED),value)
        self.assertEqual(backend.ephe.data_identity(),identity)
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.lun_eclipse_when(SEED))
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.lun_eclipse_when(SEED),value)

    def test_none_date_retains_source_full_moon_operand_error(self):
        for direction in (False, True):
            with self.subTest(backwards=direction):
                assert_raises_public(TypeError, lambda: backend.ephe.lun_eclipse_when(None, backwards=direction))

    def test_factory_raw_flags_time_zero_guard_enrichment_and_cursor(self):
        from kerykeion.eclipses import EclipseFactory

        hits = [(4 | 16 | 64, (SEED + 2,) + (0.0,) * 9),
                (0, (SEED + 15,) + (0.0,) * 9), (0, (0.0,) * 10)]
        with (patch.object(backend.ephe, "lun_eclipse_when", side_effect=hits) as raw,
              patch.object(backend.ephe, "sol_eclipse_when_glob", return_value=(0, (0.0,) * 10)),
              patch.object(backend.ephe, "lunar_eclipse", side_effect=AssertionError("legacy search entry")),
              patch.object(backend.ephe, "calc_ut", return_value=((42.25, 0., 1., 0., 0., 0.), 65794)) as position):
            result = EclipseFactory.search_global(start_year=2024, count=3, zodiac_type="Sidereal", sidereal_mode="LAHIRI")
        events = result.lunar_eclipses
        self.assertEqual([event.type for event in events], ["total", "unknown"])
        self.assertEqual([call.args for call in raw.call_args_list],
                         [(SEED, 2, 0), (SEED + 12, 2, 0), (SEED + 25, 2, 0)])
        self.assertEqual(position.call_args_list[0].args, (SEED + 2, 1, 65794))
        self.assertEqual(events[0].ecliptic_longitude, 42.25)

    def test_factory_preserves_original_raw_search_cause(self):
        from kerykeion.eclipses import EclipseFactory
        from kerykeion.schemas.exceptions import KerykeionException

        failure = RuntimeError("original raw eclipse search failure")
        with (patch.object(backend.ephe, "lun_eclipse_when", side_effect=failure),
              patch.object(backend.ephe, "sol_eclipse_when_glob", return_value=(0, (0.0,) * 10)),
              patch.object(backend.ephe, "lunar_eclipse", side_effect=AssertionError("legacy search entry"))):
            assert_raises_public(KerykeionException, lambda: EclipseFactory.search_global(start_year=2024, count=1))

if __name__=='__main__':unittest.main()
