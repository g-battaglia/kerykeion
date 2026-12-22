"""Full native lunar circumstances, quiet output and shared magnitude guard."""
import importlib.abc
import inspect
import os
import sys
import unittest
from unittest.mock import Mock, patch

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

class PublicLunarHowTests(unittest.TestCase):
    def setUp(self):
        if not DATA:
            self.skipTest("explicit local LEB file is required")
        backend.ephe.select_leb(DATA)

    def test_signature_quiet_filled_attributes_and_negative_penumbral_magnitude(self):
        sig=inspect.signature(backend.ephe.lun_eclipse_how)
        self.assertEqual(list(sig.parameters),['tjdut','geopos','flags'])
        self.assertEqual(sig.parameters['flags'].default,2)
        status,attrs=backend.ephe.lun_eclipse_how(SEED,SITE)
        self.assertIs(type(status),int);self.assertEqual(status,0)
        self.assertIs(type(attrs),tuple);self.assertEqual(len(attrs),20)
        self.assertTrue(all(type(word) is float for word in attrs))
        self.assertLess(attrs[1],0.0)
        self.assertNotEqual(attrs[4:7],(0.0,0.0,0.0))
        self.assertEqual(attrs[8],attrs[0])

    def test_ephemeris_flag_and_observer_equivalence(self):
        actual = backend.ephe.lun_eclipse_how(SEED, [12.5, 41.9, 0.0, 99.0], 33026)
        expected = backend.ephe.lun_eclipse_how(SEED, SITE, 2)
        self.assertEqual(exact_words(actual), exact_words(expected))

    def test_invalid_flags_site_and_date(self):
        assert_raises_public(TypeError, lambda: backend.ephe.lun_eclipse_how(SEED, SITE, None))
        assert_raises_public(ValueError, lambda: backend.ephe.lun_eclipse_how(SEED, []))
        for date in ("invalid-date", None):
            with self.subTest(date=date):
                assert_raises_public(TypeError, lambda: backend.ephe.lun_eclipse_how(date, SITE))
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.lun_eclipse_how(SEED, SITE))

    def test_swiss_complete_circumstances(self):
        if backend.BACKEND_NAME != "swisseph":
            self.skipTest("optional Swiss support is required")
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(os.environ["SWISSEPH_EPHE_DIR"])
        value=backend.ephe.lun_eclipse_how(SEED,SITE)
        self.assertIs(type(value[0]),int);self.assertEqual(len(value[1]),20)

    def test_native_event_observer_clock_lifecycle_and_chart_independence(self):
        maximum=backend.ephe.lun_eclipse_when(SEED)[1][0]
        baseline=backend.ephe.lun_eclipse_how(maximum,SITE)
        self.assertGreater(baseline[1][1],0.0)
        identity=backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type='Sidereal',sidereal_mode='LAHIRI',
                                      perspective_type='Topocentric',topo=(80,-20,100)):
            self.assertEqual(backend.ephe.lun_eclipse_how(maximum,SITE),baseline)
        self.assertEqual(backend.ephe.data_identity(),identity)
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.lun_eclipse_how(maximum,SITE))
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.lun_eclipse_how(maximum,SITE),baseline)

    def test_factory_shared_guard_zero_status_short_attributes_and_original_flags(self):
        from kerykeion.eclipses import EclipseFactory

        maximum = SEED + 2
        lunar_hit = (64, (maximum,) + (0.0,) * 9)
        solar_stop = (0, (0.0,) * 10)

        for attrs, expected in (((-0.1234567, 1.2345678), (-0.123457, 1.234568)),
                                ((), (None, None)), ((0.25,), (0.25, None))):
            with self.subTest(attrs=attrs):
                with (patch.object(backend.ephe, "sol_eclipse_when_glob", return_value=solar_stop),
                      patch.object(backend.ephe, "lun_eclipse_when", return_value=lunar_hit),
                      patch.object(backend.ephe, "lun_eclipse_how", return_value=(0, attrs)) as raw,
                      patch.object(backend.ephe, "lunar_eclipse_magnitudes",
                                   side_effect=AssertionError("legacy magnitude entry")) as legacy):
                    event, = EclipseFactory.search_global(start_year=2024, count=1).lunar_eclipses
                self.assertEqual((event.magnitude_umbral, event.magnitude_penumbral), expected)
                raw.assert_called_once_with(maximum, (0.0, 0.0, 0.0), 2)
                legacy.assert_not_called()

    def test_factory_optional_absence_and_failure_do_not_use_legacy(self):
        from kerykeion.eclipses import EclipseFactory

        maximum = SEED + 2
        lunar_hit = (64, (maximum,) + (0.0,) * 9)
        solar_stop = (0, (0.0,) * 10)

        for how in (None, Mock(side_effect=RuntimeError("optional failure"))):
            with self.subTest(absent=how is None):
                with (patch.object(backend.ephe, "sol_eclipse_when_glob", return_value=solar_stop),
                      patch.object(backend.ephe, "lun_eclipse_when", return_value=lunar_hit),
                      patch.object(backend.ephe, "lun_eclipse_how", how),
                      patch.object(backend.ephe, "lunar_eclipse_magnitudes",
                                   side_effect=AssertionError("legacy magnitude entry")) as legacy):
                    event, = EclipseFactory.search_global(start_year=2024, count=1).lunar_eclipses
                self.assertIsNone(event.magnitude_umbral)
                self.assertIsNone(event.magnitude_penumbral)
                self.assertNotIn("magnitude_umbral", event.model_fields_set)
                self.assertNotIn("magnitude_penumbral", event.model_fields_set)
                legacy.assert_not_called()

if __name__=='__main__':unittest.main()
