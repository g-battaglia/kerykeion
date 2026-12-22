"""Raw solar global contacts, source direction and shared factory ownership."""
import importlib.abc
import inspect
import os
import sys
import unittest
from unittest.mock import patch

class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None

sys.meta_path.insert(0, RejectPythonAstronomy())
from failures import assert_raises_public
from kerykeion.ephemeris_backend import backend
from test_public_native_geometry_default import exact_words
DATA = os.environ.get("KERYKEION_LEB_FILE")
SEED = 2460310.5

class PublicGlobalSolarTests(unittest.TestCase):
    def setUp(self):
        if not DATA:
            self.skipTest("explicit local LEB file is required")
        backend.ephe.select_leb(DATA)

    def test_signature_full_native_contacts_and_type(self):
        signature = inspect.signature(backend.ephe.sol_eclipse_when_glob)
        self.assertEqual(list(signature.parameters), ['tjdut', 'flags', 'ecltype', 'backwards'])
        self.assertEqual([signature.parameters[key].default for key in ('flags','ecltype','backwards')],
                         [2, 0, False])
        value = backend.ephe.sol_eclipse_when_glob(SEED)
        self.assertIs(type(value), tuple)
        self.assertIs(type(value[0]), int)
        self.assertIs(type(value[1]), tuple)
        self.assertEqual(len(value[1]), 10)
        self.assertTrue(all(type(word) is float for word in value[1]))
        self.assertNotEqual(value[0], 0)
        self.assertGreater(value[1][0], SEED)
        self.assertLess(value[1][2], value[1][0])
        self.assertGreater(value[1][3], value[1][0])

    def test_direction_integer_truthiness_and_strings(self):
        later = backend.ephe.sol_eclipse_when_glob(SEED, backwards=" forward ")
        earlier = backend.ephe.sol_eclipse_when_glob(SEED, backwards=2)
        self.assertLess(earlier[1][0], SEED)
        self.assertGreater(later[1][0], SEED)

    def test_direction_and_one_try_flag_equivalence(self):
        for direction, backward in ((False, False), (0, False), (True, True),
                                    (2, True), (32768, True), (-2, True),
                                    ("forward", False), (" BACKWARDS ", True), ("", False), ("1", True)):
            with self.subTest(direction=direction):
                actual = backend.ephe.sol_eclipse_when_glob(SEED, 33026, 4, direction)
                expected = backend.ephe.sol_eclipse_when_glob(SEED, 258, 4, backward)
                self.assertEqual(exact_words(actual), exact_words(expected))

    def test_invalid_flags_direction_and_filters(self):
        assert_raises_public(TypeError, lambda: backend.ephe.sol_eclipse_when_glob(SEED, flags=None))
        for value in ("sideways", 3.5, None):
            with self.subTest(backwards=value):
                assert_raises_public(TypeError, lambda: backend.ephe.sol_eclipse_when_glob(SEED, backwards=value))
        for mask in (17, 34):
            with self.subTest(mask=mask):
                assert_raises_public(backend.Error, lambda: backend.ephe.sol_eclipse_when_glob(SEED, ecltype=mask))

    def test_swiss_complete_contact_times(self):
        if backend.BACKEND_NAME != "swisseph":
            self.skipTest("optional Swiss support is required")
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(os.environ["SWISSEPH_EPHE_DIR"])
        value = backend.ephe.sol_eclipse_when_glob(SEED)
        self.assertEqual(len(value[1]), 10)
        self.assertIs(type(value[0]), int)

    def test_unicode_date_retains_source_safe_scalar_error(self):
        assert_raises_public(TypeError, lambda: backend.ephe.sol_eclipse_when_glob('invalid-date'))

    def test_none_date_retains_source_arithmetic_operand_error(self):
        assert_raises_public(TypeError, lambda: backend.ephe.sol_eclipse_when_glob(None))

    def test_filter_modes_lifecycle_and_data_identity(self):
        value = backend.ephe.sol_eclipse_when_glob(SEED, ecltype=4)
        self.assertTrue(value[0] & 4)
        identity = backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI',
                                      perspective_type='Topocentric', topo=(80,-20,100)):
            self.assertEqual(backend.ephe.sol_eclipse_when_glob(SEED, ecltype=4), value)
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.close()
        assert_raises_public(backend.EpheSessionClosedError, lambda: backend.ephe.sol_eclipse_when_glob(SEED))
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.sol_eclipse_when_glob(SEED, ecltype=4), value)

    def test_factory_shared_raw_flags_zero_guard_and_ten_day_cursor(self):
        from kerykeion.eclipses import EclipseFactory

        hits = [(4 | 8, (SEED + 2,) + (0.0,) * 9),
                (0, (SEED + 15,) + (0.0,) * 9), (0, (0.0,) * 10)]
        with (patch.object(backend.ephe, "sol_eclipse_when_glob", side_effect=hits) as raw,
              patch.object(backend.ephe, "lun_eclipse_when", return_value=(0, (0.0,) * 10)),
              patch.object(backend.ephe, "solar_eclipse", side_effect=AssertionError("legacy search entry")),
              patch.object(backend.ephe, "calc_ut", return_value=((42.25, 0., 1., 0., 0., 0.), 65794)) as position):
            result = EclipseFactory.search_global(start_year=2024, count=3, zodiac_type="Sidereal", sidereal_mode="LAHIRI")
        events = result.solar_eclipses
        self.assertEqual([event.type for event in events], ["total", "unknown"])
        self.assertEqual([call.args for call in raw.call_args_list],
                         [(SEED, 2), (SEED + 12, 2), (SEED + 25, 2)])
        self.assertEqual(position.call_args_list[0].args, (SEED + 2, 0, 65794))
        self.assertEqual(events[0].ecliptic_longitude, 42.25)

    def test_factory_preserves_search_failure_cause(self):
        from kerykeion.eclipses import EclipseFactory
        from kerykeion.schemas.exceptions import KerykeionException

        failure = RuntimeError("original raw eclipse search failure")
        with (patch.object(backend.ephe, "sol_eclipse_when_glob", side_effect=failure),
              patch.object(backend.ephe, "lun_eclipse_when", return_value=(0, (0.0,) * 10)),
              patch.object(backend.ephe, "solar_eclipse", side_effect=AssertionError("legacy search entry"))):
            assert_raises_public(KerykeionException, lambda: EclipseFactory.search_global(start_year=2024, count=1))

if __name__ == '__main__':
    unittest.main()
