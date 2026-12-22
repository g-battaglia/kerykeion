"""Raw local occultation: complete native outputs and shared source callers."""

import inspect
from pathlib import Path
from compatibility_paths import LEB_FILE as DATA, SWISS_DIR
import unittest
from unittest.mock import patch

from failures import assert_raises_public
from raw_eclipse_sdk_support import compare_lib
from utc_sdk_support import backend

SEED = 2460310.5
SITE = (12.5, 41.9, 0)


class PublicLocalOccultationTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        backend.ephe.reopen()

    def test_signature_and_complete_native_contact_attribute_tuples(self):
        signature = inspect.signature(backend.ephe.lun_occult_when_loc)
        self.assertEqual(list(signature.parameters), ["tjdut", "body", "geopos", "flags", "backwards"])
        self.assertEqual([signature.parameters[key].default for key in ("flags", "backwards")], [2, False])
        value = backend.ephe.lun_occult_when_loc(SEED, 3, SITE)
        self.assertIs(type(value), tuple)
        self.assertIs(type(value[0]), int)
        self.assertNotEqual(value[0], 0)
        for values, size in zip(value[1:], (10, 20)):
            self.assertIs(type(values), tuple)
            self.assertEqual(len(values), size)
            self.assertTrue(all(type(word) is float for word in values))
        self.assertLess(value[1][1], value[1][0])
        self.assertGreater(value[1][4], value[1][0])
        self.assertGreater(value[1][0], SEED)
        self.assertGreater(value[2][0], 0)

    def test_single_try_miss_preserves_native_continuation_and_attributes(self):
        value = backend.ephe.lun_occult_when_loc(SEED, 3, SITE, backwards=32768)
        self.assertEqual(value[0], 0)
        self.assertGreater(value[1][0], SEED)
        self.assertEqual(value[1][1:], (0.0,) * 9)
        self.assertEqual(value[2], (0.0,) * 20)
        previous = backend.ephe.lun_occult_when_loc(SEED, 3, SITE, backwards=32769)
        self.assertLess(previous[1][0], SEED)

    def test_raw_owner_receives_original_site_altitude_masks_and_direction(self):
        case = (SEED, "Spica", (12.5, 41.9, 1250.0, 99), 258, 32769)
        compare_lib(self, "lun_occult_when_loc", [case])
        self.assertEqual(backend.ephe.lun_occult_when_loc(*case),
                         backend.ephe.lun_occult_when_loc(SEED, "Spica", case[2][:3], 2, 32769))

    def test_integer_fixed_star_and_empty_query_dispatch_use_native_catalogue(self):
        operation = backend.ephe.lun_occult_when_loc
        self.assertEqual(operation(SEED, 1000001, SITE, backwards=32768),
                         operation(SEED, "Regulus", SITE, backwards=32768))
        with self.assertRaises(backend.StarNotFoundError) as caught:
            operation(SEED, "", SITE, backwards=32768)
        self.assertEqual(caught.exception.star_id, "")
        self.assertEqual(caught.exception.search_type, "empty")
        assert_raises_public(TypeError, lambda: operation(SEED, 1000001.0, SITE, backwards=32768))

    def test_invalid_target_observer_and_direction(self):
        operation = backend.ephe.lun_occult_when_loc
        assert_raises_public(backend.Error, lambda: operation(SEED, 1, SITE))
        assert_raises_public(ValueError, lambda: operation(SEED, 3, (1, 2)))
        assert_raises_public(TypeError, lambda: operation(SEED, [], SITE))
        assert_raises_public(TypeError, lambda: operation(SEED, 3, (None, None, None)))
        assert_raises_public(TypeError, lambda: operation(SEED, 3, SITE, backwards="sideways"))

    def test_negative_sun_and_inert_chart_settings(self):
        solar = backend.ephe.lun_occult_when_loc(SEED, 0, SITE, backwards=32768)
        self.assertEqual(backend.ephe.lun_occult_when_loc(SEED, -77, SITE, backwards=32768), solar)
        value = backend.ephe.lun_occult_when_loc(SEED, 3, SITE, backwards=32768)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI",
                                      perspective_type="Topocentric", topo=(80, -20, 100)):
            self.assertEqual(backend.ephe.lun_occult_when_loc(SEED, 3, SITE, 2, 32768), value)
            # The SDK consumes ONE_TRY before checking the remaining calculation flags.
            with self.assertRaisesRegex(backend.Error, r"unsupported calculation flag combination \(flags 67234\)"):
                backend.ephe.lun_occult_when_loc(SEED, 3, SITE, 100002, 32768)

    def test_star_error_and_owner_lifecycle(self):
        with self.assertRaises(backend.StarNotFoundError) as caught:
            backend.ephe.lun_occult_when_loc(SEED, "missing_star_unsupported", SITE, backwards=32768)
        self.assertIs(type(caught.exception), backend.StarNotFoundError)
        self.assertEqual(caught.exception.star_id, "missing_star_unsupported")
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.lun_occult_when_loc(SEED, 3, SITE, backwards=32768)
        backend.ephe.reopen()
        self.assertEqual(len(backend.ephe.lun_occult_when_loc(SEED, 3, SITE, backwards=32768)[2]), 20)

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires native Swiss")
    def test_explicit_swiss_owner_preserves_full_native_result(self):
        backend.ephe.select_analytical()
        value = backend.ephe.lun_occult_when_loc(SEED, 3, SITE, backwards=32768)
        self.assertIs(type(value[0]), int)
        self.assertEqual(len(value[1]), 10)
        self.assertEqual(len(value[2]), 20)

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires native Swiss")
    def test_swiss_source_diameter_disc_fractions_cap_at_unity(self):
        backend.ephe.select_analytical()
        path = Path(SWISS_DIR)
        for name in ("sepl_18.se1", "semo_18.se1"):
            self.assertTrue((path / name).is_file(), "existing requested-source data required")
        backend.ephe.set_ephe_path(str(path))
        value = backend.ephe.lun_occult_when_loc(SEED, 3, SITE)
        self.assertNotEqual(value[0], 0)
        self.assertGreater(value[2][0], 0)
        self.assertLessEqual(value[2][0], 1)
        self.assertLessEqual(value[2][2], 1)
        self.assertGreater(value[2][1], 1)

    def test_factory_uses_shared_raw_contacts_flags_cursor_and_original_failure(self):
        from kerykeion.occultations import OccultationFactory
        from kerykeion.schemas.exceptions import KerykeionException
        hits = [(4 | 8, (SEED + 2,) + (0.0,) * 9, (0.0,) * 20),
                (0, (SEED + 9,) + (0.0,) * 9, (0.0,) * 20)]
        with patch.object(backend.ephe, "lun_occult_when_loc", create=True, side_effect=hits) as raw:
            with patch.object(backend.ephe, "occultation_local", side_effect=AssertionError("wrong entry")):
                events = OccultationFactory().search_local(SEED, 3, 41.9, 12.5, count=3)
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].maximum_jd, SEED + 2)
        self.assertEqual(events[0].type, "Total")
        self.assertEqual(raw.call_args_list[0].args, (SEED, 3, SITE, 2, False))
        self.assertEqual(raw.call_args_list[1].args, (SEED + 3, 3, SITE, 2, False))
        failure = RuntimeError("original raw local failure")
        with patch.object(backend.ephe, "lun_occult_when_loc", create=True, side_effect=failure):
            assert_raises_public(KerykeionException, lambda: OccultationFactory().search_local(SEED, 3, 41.9, 12.5, count=1))


if __name__ == "__main__":
    unittest.main()
