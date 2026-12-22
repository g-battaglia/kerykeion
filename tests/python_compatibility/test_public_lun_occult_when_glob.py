"""Full raw global occultation, direction/filter protocols and native ownership."""

import inspect
from compatibility_paths import LEB_FILE as DATA
import unittest
from unittest.mock import patch

from failures import assert_raises_public
from raw_eclipse_sdk_support import compare_lib
from utc_sdk_support import backend

SEED = 2460310.5


class PublicGlobalOccultationTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        backend.ephe.reopen()

    def test_source_signature_and_all_native_times(self):
        signature = inspect.signature(backend.ephe.lun_occult_when_glob)
        self.assertEqual(list(signature.parameters),
                         ["tjdut", "body", "flags", "ecltype", "backwards"])
        self.assertEqual([signature.parameters[key].default
                          for key in ("flags", "ecltype", "backwards")], [2, 0, False])
        value = backend.ephe.lun_occult_when_glob(SEED, 3)
        self.assertIs(type(value), tuple)
        self.assertIs(type(value[0]), int)
        self.assertNotEqual(value[0], 0)
        self.assertIs(type(value[1]), tuple)
        self.assertEqual(len(value[1]), 10)
        self.assertTrue(all(type(word) is float for word in value[1]))
        self.assertGreater(value[1][0], SEED)
        self.assertLess(value[1][2], value[1][0])
        self.assertGreater(value[1][3], value[1][0])

    def test_one_try_miss_is_a_continuation_with_native_status(self):
        value = backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32768)
        self.assertEqual(value[0], 0)
        self.assertGreater(value[1][0], SEED)
        self.assertEqual(len(value[1]), 10)
        self.assertEqual(value[1][1:], (0.0,) * 9)

    def test_direction_strings_integer_bits_and_negative_solar_targets(self):
        forward = backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32768)
        self.assertEqual(backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32770), forward)
        previous = backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32769)
        self.assertLess(previous[1][0], SEED)
        solar = backend.ephe.lun_occult_when_glob(SEED, 0, backwards=32768)
        self.assertEqual(backend.ephe.lun_occult_when_glob(SEED, -77, backwards=32768), solar)
        self.assertEqual(backend.ephe.lun_occult_when_glob(SEED, 3, backwards=" BACKWARDS "),
                         backend.ephe.lun_occult_when_glob(SEED, 3, backwards=1))

    def test_source_ephemeris_mask_ignores_position_bits(self):
        value = backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32768)
        self.assertEqual(backend.ephe.lun_occult_when_glob(
            SEED, 3, 2 | 256 | 64 | 65536 | 32768 | 2048, backwards=32768), value)

    def test_invalid_target_filter_and_direction(self):
        operation = backend.ephe.lun_occult_when_glob
        assert_raises_public(backend.Error, lambda: operation(SEED, 1))
        for body, mask in ((3, 17), (3, 8), ("Spica", 32)):
            with self.subTest(body=body, mask=mask):
                assert_raises_public(backend.Error, lambda: operation(SEED, body, ecltype=mask))
        assert_raises_public(TypeError, lambda: operation(SEED, 3, backwards="sideways"))

    def test_complete_result_matches_independent_sdk(self):
        compare_lib(self, "lun_occult_when_glob", [(SEED, "Spica", 258, 4, 32769)])

    def test_star_catalog_errors_and_selected_swiss_are_native(self):
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.lun_occult_when_glob(SEED, "missing_star_unsupported", backwards=32768)
        self.assertIs(type(caught.exception), backend.StarNotFoundError)
        self.assertEqual(caught.exception.star_id, "missing_star_unsupported")
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()
            value = backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32768)
            self.assertEqual(len(value[1]), 10)
            self.assertIs(type(value[0]), int)

    def test_numeric_keys_and_illegal_body_preserve_source_fields(self):
        for body in (3.0, 3.5, 10000.5):
            with self.subTest(body=body):
                assert_raises_public(
                    TypeError,
                    lambda: backend.ephe.lun_occult_when_glob(SEED, body, backwards=32768),
                )
        with self.assertRaises(backend.IllegalBodyError) as caught:
            backend.ephe.lun_occult_when_glob(SEED, 99999, backwards=32768)
        error = caught.exception
        self.assertIs(type(error), backend.IllegalBodyError)
        self.assertIsInstance(error, backend.UnknownBodyError)
        self.assertIsInstance(error, ValueError)
        self.assertEqual(error.body_id, 99999)

    def test_global_event_lifecycle_and_chart_settings(self):
        value = backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32768)
        identity = backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI",
                                      perspective_type="Topocentric", topo=(80, -20, 100)):
            self.assertEqual(backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32768), value)
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32768)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.lun_occult_when_glob(SEED, 3, backwards=32768), value)

    def test_factory_uses_shared_raw_flags_times_and_absence(self):
        from kerykeion.occultations import OccultationFactory
        from kerykeion.schemas.exceptions import KerykeionException
        hits = [(4 | 8, (SEED + 2,) + (0.0,) * 9), (0, (SEED + 9,) + (0.0,) * 9)]
        with patch.object(backend.ephe, "lun_occult_when_glob", create=True, side_effect=hits) as raw:
            with patch.object(backend.ephe, "occultation_global", side_effect=AssertionError("wrong entry")):
                events = OccultationFactory().search_global(SEED, 3, count=3)
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].maximum_jd, SEED + 2)
        self.assertEqual(events[0].type, "Total")
        self.assertEqual(raw.call_args_list[0].args, (SEED, 3, 2, 0, False))
        self.assertEqual(raw.call_args_list[1].args, (SEED + 3, 3, 2, 0, False))
        failure = RuntimeError("original raw search failure")
        with patch.object(backend.ephe, "lun_occult_when_glob", create=True, side_effect=failure):
            assert_raises_public(KerykeionException, lambda: OccultationFactory().search_global(SEED, 3, count=1))


if __name__ == "__main__":
    unittest.main()
