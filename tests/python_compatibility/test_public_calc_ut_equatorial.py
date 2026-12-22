"""Selected-SDK equatorial position words and public named projection."""

import importlib.abc
import math
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402
from position_sdk_support import LEB_FILE, SWISS_PATH, assert_sdk_position, sdk_positions  # noqa: E402

JD = 2460111.0208333335
EQUATORIAL = 2048
HELIO = EQUATORIAL | 8
TOP = EQUATORIAL | 32768
SID = EQUATORIAL | 65536
TOPO = (11.0, 46.0, 100.0)
ORACLE_REQUESTS = [
    (body, base | frame, site)
    for body in (0, 1) for base in (2, 258)
    for frame, site in ((EQUATORIAL, None), (HELIO, None), (TOP, TOPO))
]
REQUESTS = [
    *ORACLE_REQUESTS,
    (2, 258 | HELIO, None),
    (1, 258 | TOP | 8, TOPO),
    (1, 258 | SID, None),
    (1, 2 | SID, None),
    (0, 258 | 512, None),
    (0, 258 | 1024, None),
]


class PublicCalcUtEquatorialTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lib = backend.BACKEND_NAME == "libephemeris"
        requests = REQUESTS if cls.lib else [(1, 258 | TOP, None), *REQUESTS]
        cls.expected = sdk_positions(JD, requests, analytical=not cls.lib)

    def setUp(self):
        if self.lib:
            backend.ephe.select_leb(LEB_FILE)
        else:
            backend.ephe.select_analytical()
            backend.ephe.set_ephe_path(SWISS_PATH)
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.reset_ephemeris_session()

    def assert_position(self, body, flags, topo=None):
        assert_sdk_position(self, self.expected[body, flags, topo],
                            lambda: backend.ephe.calc_ut(JD, body, flags, topo=topo))

    def test_flag_constants_match_source_numbers(self):
        self.assertEqual(backend.ephe.FLG_EQUATORIAL, 2048)

    def test_positional_equatorial_shape_and_exact_echo(self):
        result = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL)
        self.assertIsInstance(result, tuple)
        self.assertEqual(len(result), 2)
        position, returned = result
        self.assertEqual(len(position), 6)
        self.assertIsInstance(returned, int)
        self.assert_position(1, 258 | EQUATORIAL)
        for value in position:
            self.assertIsInstance(value, float)
            self.assertTrue(math.isfinite(value))

    def test_equatorial_words_are_physical_ranges(self):
        position, _ = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL)
        self.assertGreaterEqual(position[0], 0.0)
        self.assertLess(position[0], 360.0)
        self.assertGreaterEqual(position[1], -90.0)
        self.assertLessEqual(position[1], 90.0)
        self.assertGreater(position[2], 0.0)

    def test_no_speed_zeroes_speeds_like_source(self):
        position, _ = backend.ephe.calc_ut(JD, 1, 2 | EQUATORIAL)
        self.assert_position(1, 2 | EQUATORIAL)
        self.assertEqual(position[3:], (0.0, 0.0, 0.0))
        self.assert_position(1, 258 | EQUATORIAL)
        if self.lib:
            full, _ = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL)
            self.assertEqual(position[:3], full[:3])

    def test_equatorial_differs_from_ecliptic(self):
        equatorial = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL)
        ecliptic = backend.ephe.calc_ut(JD, 1, 258)
        self.assertNotEqual(equatorial[0][0], ecliptic[0][0])

    def test_matches_neutral_equatorial_read(self):
        flagged = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL)
        neutral = backend.ephe.equatorial(JD, 1)
        self.assertEqual(flagged[0][0], neutral["right_ascension"])
        self.assertEqual(flagged[0][1], neutral["declination"])

    def test_helio_equatorial_echo_and_center_sun(self):
        flags = 258 | HELIO
        self.assert_position(1, flags)
        self.assert_position(0, flags)
        sun, _ = backend.ephe.calc_ut(JD, 0, flags)
        self.assertEqual(sun, (0.0, 0.0, 0.0, 0.0, 0.0, 0.0))

    def test_helio_flag_wins_over_geocentric_session(self):
        flags = 258 | HELIO
        with backend.ephemeris_session():
            inside = backend.ephe.calc_ut(JD, 2, flags)
        self.assert_position(2, flags)
        self.assertEqual(inside, backend.ephe.calc_ut(JD, 2, flags))

    def test_topo_equatorial_exact_echo_and_observer_rule(self):
        flags = 258 | TOP
        result = backend.ephe.calc_ut(JD, 1, flags, topo=TOPO)
        self.assert_position(1, flags, TOPO)
        geo = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL)
        self.assertNotEqual(result[0][0], geo[0][0])
        if not self.lib:
            expected = self.expected[1, flags, None]
            self.assertEqual(expected, (
                "error", "swisseph.Error", "swisseph.calc_ut: geographic position has not been set",
            ))
            self.assert_position(1, flags)
            return
        suggestion = "set an observer (set_topo) before requesting FLG_TOPOCTR"
        with self.assertRaises(backend.ConfigurationError) as caught:
            backend.ephe.calc_ut(JD, 1, flags)
        self.assertEqual(vars(caught.exception), {
            "message": f"missing configuration 'observer_location': {suggestion}",
            "missing_config": "observer_location",
            "suggestion": suggestion,
        })

    def test_topo_observer_from_open_block(self):
        with backend.ephemeris_session(
                perspective_type="Topocentric", topo=TOPO):
            via_block = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL | backend.ephe.FLG_TOPOCTR)
        outside = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL | backend.ephe.FLG_TOPOCTR,
                                       topo=TOPO)
        self.assertEqual(via_block[0], outside[0])
        self.assertEqual(via_block[1], (outside[1]))

    def test_helio_topo_equatorial_reports_topo_frame(self):
        flags = 258 | TOP | backend.ephe.FLG_HELCTR
        result = backend.ephe.calc_ut(JD, 1, flags, topo=TOPO)
        self.assert_position(1, flags, TOPO)
        pure_topo = backend.ephe.calc_ut(JD, 1, 258 | TOP, topo=TOPO)
        self.assertEqual(result[0], pure_topo[0])

    def test_sidereal_equatorial_combos_preserve_native_outcomes(self):
        for flags in (258 | SID, 2 | SID):
            self.assert_position(1, flags)
        with backend.ephemeris_session(zodiac_type="Sidereal"):
            self.assert_position(1, 258 | EQUATORIAL)
            _, returned = backend.ephe.calc_ut(JD, 1, 258 | EQUATORIAL)
            self.assertFalse(returned & backend.ephe.FLG_SIDEREAL)

    def test_other_frame_bits_preserve_native_outcomes(self):
        for flag in (512, 1024):
            self.assert_position(0, 258 | flag)

    def test_no_alternate_engine_acquisition(self):
        before = backend.ephe.data_identity()
        backend.ephe.calc_ut(JD, 0, 258 | EQUATORIAL)
        backend.ephe.calc_ut(JD, 1, 2 | EQUATORIAL)
        after = backend.ephe.data_identity()
        self.assertEqual(before["engine"], after["engine"])
        self.assertFalse(any(
            name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_explicit_leb_selection_serves_equatorial_tuple(self):
        for body in (0, 1):
            for flags in (258 | EQUATORIAL, 2 | EQUATORIAL):
                values, returned = backend.ephe.calc_ut(JD, body, flags)
                self.assertEqual(len(values), 6)
                self.assertEqual(returned, self.expected[body, flags, None][1])

    def test_leb_equatorial_matches_pinned_oracle(self):
        for body, flags, site in ORACLE_REQUESTS:
            self.assert_position(body, flags, site)


if __name__ == "__main__":
    unittest.main()
