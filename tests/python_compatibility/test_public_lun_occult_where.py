"""Fixed-instant occultation geography/circumstances over the native LEB owner."""

import inspect
from compatibility_paths import LEB_FILE as DATA
import unittest

from failures import assert_raises_public
from raw_eclipse_sdk_support import compare_lib
from utc_sdk_support import backend

DATE = 2460409.26


class PublicOccultationWhereTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        backend.ephe.reopen()

    def test_source_signature_and_complete_native_geographic_attribute_layout(self):
        signature = inspect.signature(backend.ephe.lun_occult_where)
        self.assertEqual(list(signature.parameters), ['tjdut','body','flags'])
        self.assertEqual(signature.parameters['body'].default,0)
        self.assertEqual(signature.parameters['flags'].default,2)
        value = backend.ephe.lun_occult_where(DATE)
        self.assertIs(type(value),tuple)
        self.assertIs(type(value[0]),int)
        for values,size in zip(value[1:],(10,20)):
            self.assertIs(type(values),tuple)
            self.assertEqual(len(values),size)
            self.assertTrue(all(type(word) is float for word in values))
        self.assertNotEqual(value[0],0)
        self.assertEqual(value[1][2:],(0.0,)*8)
        self.assertLess(value[2][3],0)

    def test_quiet_instant_preserves_actual_geography_and_circumstances(self):
        value = backend.ephe.lun_occult_where(2460310.5,0)
        self.assertEqual(value[0],0)
        self.assertTrue(any(word != 0 for word in value[1][:2]))
        self.assertTrue(any(word != 0 for word in value[2]))

    def test_negative_sun_and_integer_star_keys_keep_source_dispatch(self):
        value = backend.ephe.lun_occult_where(DATE,0)
        self.assertEqual(backend.ephe.lun_occult_where(DATE,-77),value)
        self.assertEqual(backend.ephe.lun_occult_where(DATE,1000001),
                         backend.ephe.lun_occult_where(DATE,'Regulus'))
        assert_raises_public(TypeError, lambda: backend.ephe.lun_occult_where(DATE, 1000001.0))

    def test_source_scalar_body_errors_and_original_stored_channel_refusal(self):
        assert_raises_public(TypeError, lambda: backend.ephe.lun_occult_where('invalid-date',3))
        assert_raises_public(TypeError, lambda: backend.ephe.lun_occult_where(DATE,[]))
        backend.ephe.select_leb_directory(DATA.parent,'base')
        with self.assertRaises(backend.IllegalBodyError) as caught:
            backend.ephe.lun_occult_where(DATE,10001)
        self.assertIs(type(caught.exception), backend.IllegalBodyError)
        self.assertEqual(caught.exception.body_id,10001)

    def test_complete_result_matches_independent_sdk(self):
        # The stellar and numeric producers handle the same flags differently.
        compare_lib(self, "lun_occult_where", [(DATE, "Spica", 100002), (DATE, 3, 100002)],
                    filter_errors=(1,))

    def test_moon_and_missing_star_are_rejected(self):
        assert_raises_public(backend.Error, lambda: backend.ephe.lun_occult_where(DATE, 1))
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.lun_occult_where(DATE,'missing_star_unsupported')
        self.assertIs(type(caught.exception), backend.StarNotFoundError)
        self.assertEqual(caught.exception.star_id,'missing_star_unsupported')

    def test_topocentric_geography_preserves_the_native_observer_error(self):
        ephe = backend.ephe
        suggestion = "set an observer (set_topo) before requesting FLG_TOPOCTR"
        for body in (0, 3):
            with self.subTest(body=body):
                with self.assertRaises(ephe.Error) as caught:
                    ephe.lun_occult_where(tjdut=2460310.5, body=body, flags=32770)
                self.assertIs(type(caught.exception), ephe.ConfigurationError)
                self.assertEqual(caught.exception.missing_config, "observer_location")
                self.assertEqual(caught.exception.suggestion, suggestion)
                self.assertEqual(
                    str(caught.exception), f"missing configuration 'observer_location': {suggestion}"
                )

    def test_chart_settings_are_inert_and_original_selection_survives(self):
        value=backend.ephe.lun_occult_where(DATE,3)
        identity=backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type='Sidereal',sidereal_mode='LAHIRI',
                                      perspective_type='Topocentric',topo=(80,-20,100)):
            self.assertEqual(backend.ephe.lun_occult_where(DATE, 3, 2), value)
            with self.assertRaisesRegex(backend.Error, r"unsupported calculation flag combination \(flags 100002\)"):
                backend.ephe.lun_occult_where(DATE, 3, 100002)
        self.assertEqual(backend.ephe.data_identity(),identity)

    def test_closed_owner_refuses_until_reopened(self):
        value=backend.ephe.lun_occult_where(DATE,0)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.lun_occult_where(DATE,0)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.lun_occult_where(DATE,0),value)

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires native Swiss")
    def test_swiss_complete_initialized_geography(self):
        backend.ephe.select_analytical()
        kind, geography, attributes = backend.ephe.lun_occult_where(DATE, 0)
        self.assertIs(type(kind), int)
        self.assertEqual(len(geography), 10)
        self.assertEqual(len(attributes), 20)


if __name__ == '__main__':
    unittest.main()
