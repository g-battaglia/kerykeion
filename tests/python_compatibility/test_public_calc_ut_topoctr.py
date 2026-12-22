"""Selected-SDK topocentric positions and public observer scoping."""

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
TOPOCTR = 32768
TOPO = (11.0, 46.0, 100.0)
ORACLE_FLAGS = (258 | TOPOCTR, 2 | TOPOCTR)
REQUESTS = [(body, flags, TOPO) for body in (0, 1) for flags in ORACLE_FLAGS]
REQUESTS += [(0, 258 | flag, None) for flag in (512, 1024)]
REQUESTS += [(1, 258 | TOPOCTR | flag, TOPO) for flag in (8, 65536)]
REQUESTS += [(2, 258 | TOPOCTR, TOPO)]


class PublicCalcUtTopoTests(unittest.TestCase):
    """Flag-selected topocentric frame, native flags, rates and session agreement."""

    @classmethod
    def setUpClass(cls):
        cls.lib = backend.BACKEND_NAME == "libephemeris"
        requests = REQUESTS if cls.lib else [(1, 258 | TOPOCTR, None), *REQUESTS]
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

    def assert_position(self, body, flags, topo=TOPO):
        assert_sdk_position(self, self.expected[body, flags, topo],
                            lambda: backend.ephe.calc_ut(JD, body, flags, topo=topo))

    def assert_missing_observer(self):
        if not self.lib:
            expected = self.expected[1, 258 | TOPOCTR, None]
            self.assertEqual(expected, (
                "error", "swisseph.Error", "swisseph.calc_ut: geographic position has not been set",
            ))
            assert_sdk_position(self, expected, lambda: backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR))
            return
        suggestion = "set an observer (set_topo) before requesting FLG_TOPOCTR"
        with self.assertRaises(backend.ConfigurationError) as caught:
            backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR)
        self.assertEqual(vars(caught.exception), {
            "message": f"missing configuration 'observer_location': {suggestion}",
            "missing_config": "observer_location",
            "suggestion": suggestion,
        })

    def test_flag_constants_match_source_numbers(self):
        self.assertEqual(backend.ephe.FLG_TOPOCTR, 32768)

    def test_positional_topo_shape_and_exact_echo(self):
        result = backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR, topo=TOPO)
        self.assertIsInstance(result, tuple)
        self.assertEqual(len(result), 2)
        position, returned = result
        self.assertEqual(len(position), 6)
        self.assertIsInstance(returned, int)
        self.assert_position(1, 258 | TOPOCTR)
        for value in position:
            self.assertIsInstance(value, float)
            self.assertTrue(math.isfinite(value))

    def test_no_speed_zeroes_speeds_like_source(self):
        position, _ = backend.ephe.calc_ut(JD, 1, 2 | TOPOCTR, topo=TOPO)
        self.assert_position(1, 2 | TOPOCTR)
        self.assertEqual(position[3:], (0.0, 0.0, 0.0))
        self.assert_position(1, 258 | TOPOCTR)
        if self.lib:
            full, _ = backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR, topo=TOPO)
            self.assertEqual(position[:3], full[:3])

    def test_topo_differs_from_geocentric(self):
        topo = backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR, topo=TOPO)
        geo = backend.ephe.calc_ut(JD, 1, 258)
        self.assertNotEqual(topo[0][0], geo[0][0])

    def test_missing_observer_fails_with_source_rule(self):
        self.assert_missing_observer()
        with backend.ephemeris_session():
            self.assert_missing_observer()

    def test_observer_from_open_block(self):
        with backend.ephemeris_session(
                perspective_type="Topocentric", topo=TOPO):
            via_block = backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR)
        outside = backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR, topo=TOPO)
        self.assertEqual(via_block[0], outside[0])
        self.assertEqual(via_block[1], (outside[1]))

    def test_matches_neutral_topo_session_read(self):
        flagged = backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR, topo=TOPO)
        with backend.ephemeris_session(
                perspective_type="Topocentric", topo=TOPO) as iflag:
            via_session = backend.ephe.calc_ut(JD, 1, iflag)
        self.assertEqual(flagged[0], via_session[0])
        self.assertEqual(via_session[1], (flagged[1]))

    def test_flag_wins_over_geocentric_session(self):
        with backend.ephemeris_session():
            inside = backend.ephe.calc_ut(JD, 2, 258 | TOPOCTR, topo=TOPO)
        outside = backend.ephe.calc_ut(JD, 2, 258 | TOPOCTR, topo=TOPO)
        self.assert_position(2, 258 | TOPOCTR)
        self.assertEqual(inside[0], outside[0])
        self.assertEqual(inside[1], (outside[1]))

    def test_flag_wins_over_geocentric_keyword(self):
        with backend.ephemeris_session():
            via_flag = backend.ephe.calc_ut(
                JD, 2, 258 | TOPOCTR, perspective_type="Apparent Geocentric",
                topo=TOPO)
        outside = backend.ephe.calc_ut(JD, 2, 258 | TOPOCTR, topo=TOPO)
        self.assertEqual(via_flag[0], outside[0])
        geo = backend.ephe.calc_ut(JD, 2, 258)
        self.assertNotEqual(via_flag[0][0], geo[0][0])

    def test_sidereal_topo_combo_echo_and_session_agreement(self):
        flags = 258 | TOPOCTR | backend.ephe.FLG_SIDEREAL
        result = backend.ephe.calc_ut(JD, 1, flags, topo=TOPO)
        self.assert_position(1, flags)
        with backend.ephemeris_session(
                zodiac_type="Sidereal", perspective_type="Topocentric",
                topo=TOPO) as iflag:
            via_session = backend.ephe.calc_ut(JD, 1, iflag)
        self.assertEqual(result[0], via_session[0])

    def test_helio_topo_combo_reports_topo_frame(self):
        flags = 258 | TOPOCTR | backend.ephe.FLG_HELCTR
        result = backend.ephe.calc_ut(JD, 1, flags, topo=TOPO)
        self.assert_position(1, flags)
        pure_topo = backend.ephe.calc_ut(JD, 1, 258 | TOPOCTR, topo=TOPO)
        self.assertEqual(result[0], pure_topo[0])

    def test_other_frame_bits_preserve_native_outcomes(self):
        for unserved in (512, 1024):
            self.assert_position(0, 258 | unserved, None)

    def test_no_alternate_engine_acquisition(self):
        before = backend.ephe.data_identity()
        backend.ephe.calc_ut(JD, 0, 258 | TOPOCTR, topo=TOPO)
        backend.ephe.calc_ut(JD, 1, 2 | TOPOCTR, topo=TOPO)
        after = backend.ephe.data_identity()
        self.assertEqual(before["engine"], after["engine"])
        self.assertFalse(any(
            name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_explicit_leb_selection_serves_topo_tuple(self):
        for body in (0, 1):
            for flags in ORACLE_FLAGS:
                values, returned = backend.ephe.calc_ut(JD, body, flags, topo=TOPO)
                self.assertEqual(len(values), 6)
                self.assertEqual(returned, self.expected[body, flags, TOPO][1])

    def test_leb_topo_matches_pinned_oracle(self):
        for body in (0, 1):
            for flags in ORACLE_FLAGS:
                self.assert_position(body, flags)


if __name__ == "__main__":
    unittest.main()
