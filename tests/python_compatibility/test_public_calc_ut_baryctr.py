"""Selected-SDK barycentric position and public configuration contract."""

import importlib.abc
import math
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402
from position_sdk_support import LEB_FILE, SWISS_PATH, assert_sdk_position, sdk_positions  # noqa: E402

JD = 2460111.0208333335
BARYCTR = 16384
TOPO = (12.5, 41.9, 100.0)
ORACLE_FLAGS = (258 | BARYCTR, 2 | BARYCTR, 258 | BARYCTR | 65536, 258 | BARYCTR | 8)
REQUESTS = [(body, flags, None) for body in (0, 1) for flags in ORACLE_FLAGS]
REQUESTS += [(0, 258 | flag, None) for flag in (512, 1024)]
REQUESTS += [(1, 258 | BARYCTR | 32768, TOPO), (1, 258 | BARYCTR | 2048, None)]


class PublicCalcUtBaryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lib = backend.BACKEND_NAME == "libephemeris"
        cls.expected = sdk_positions(JD, REQUESTS, analytical=False)

    def setUp(self):
        if self.lib:
            backend.ephe.select_leb(LEB_FILE)
        else:
            backend.ephe.select_swiss()
            backend.ephe.set_ephe_path(SWISS_PATH)
        backend.reset_ephemeris_session()

    def assert_position(self, body, flags, topo=None):
        assert_sdk_position(self, self.expected[body, flags, topo],
                            lambda: backend.ephe.calc_ut(JD, body, flags, topo=topo))

    def test_flag_constants_match_source_numbers(self):
        self.assertEqual(backend.ephe.FLG_BARYCTR, 16384)
        self.assertEqual(backend.ephe.FLG_ASTROMETRIC, 1536)

    def test_analytical_bary_preserves_native_error(self):
        flags = 258 | BARYCTR
        if self.lib:
            self.assert_position(1, flags)
            return
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(SWISS_PATH)
        expected = sdk_positions(JD, [(1, flags, None)], analytical=True)[1, flags, None]
        assert_sdk_position(self, expected, lambda: backend.ephe.calc_ut(JD, 1, flags))
        with backend.ephemeris_session(perspective_type="Barycentric") as scoped:
            assert_sdk_position(self, expected, lambda: backend.ephe.calc_ut(JD, 1, scoped))

    def test_positional_bary_shape_and_truthful_echo(self):
        result = backend.ephe.calc_ut(JD, 1, 258 | BARYCTR)
        self.assertIsInstance(result, tuple)
        self.assertEqual(len(result), 2)
        position, returned = result
        self.assertEqual(len(position), 6)
        self.assertIsInstance(returned, int)
        self.assert_position(1, 258 | BARYCTR)
        for value in position:
            self.assertIsInstance(value, float)
            self.assertTrue(math.isfinite(value))

    def test_no_speed_zeroes_speeds_like_source(self):
        position, _ = backend.ephe.calc_ut(JD, 1, 2 | BARYCTR)
        self.assert_position(1, 2 | BARYCTR)
        self.assertEqual((position[3], position[4], position[5]),
                         (0.0, 0.0, 0.0))
        self.assert_position(1, 258 | BARYCTR)
        if self.lib:
            self.assertEqual(position[:3], backend.ephe.calc_ut(JD, 1, 258 | BARYCTR)[0][:3])

    def test_bary_differs_from_geocentric(self):
        bary = backend.ephe.calc_ut(JD, 1, 258 | BARYCTR)
        geo = backend.ephe.calc_ut(JD, 1, 258)
        self.assertNotEqual(bary[0][0], geo[0][0])

    def test_matches_neutral_bary_session_read(self):
        flagged = backend.ephe.calc_ut(JD, 1, 258 | BARYCTR)
        with backend.ephemeris_session(
                perspective_type="Barycentric") as iflag:
            via_session = backend.ephe.calc_ut(JD, 1, iflag)
        self.assertEqual(flagged[0], via_session[0])
        self.assertEqual(via_session[1], flagged[1])

    def test_flag_wins_over_geocentric_session(self):
        with backend.ephemeris_session():
            inside = backend.ephe.calc_ut(JD, 2, 258 | BARYCTR)
        outside = backend.ephe.calc_ut(JD, 2, 258 | BARYCTR)
        self.assertEqual(inside[0], outside[0])
        self.assertEqual(inside[1], outside[1])

    def test_flag_wins_over_geocentric_keyword(self):
        with backend.ephemeris_session():
            via_flag = backend.ephe.calc_ut(
                JD, 2, 258 | BARYCTR,
                perspective_type="Apparent Geocentric")
        outside = backend.ephe.calc_ut(JD, 2, 258 | BARYCTR)
        self.assertEqual(via_flag[0], outside[0])
        geo = backend.ephe.calc_ut(JD, 2, 258)
        self.assertNotEqual(via_flag[0][0], geo[0][0])

    def test_bary_wins_over_helio_combo(self):
        flags = 258 | BARYCTR | backend.ephe.FLG_HELCTR
        result = backend.ephe.calc_ut(JD, 1, flags)
        self.assert_position(1, flags)
        pure_bary = backend.ephe.calc_ut(JD, 1, 258 | BARYCTR)
        self.assertEqual(result[0], pure_bary[0])

    def test_sidereal_bary_combo_echo_and_session_agreement(self):
        flags = 258 | BARYCTR | backend.ephe.FLG_SIDEREAL
        result = backend.ephe.calc_ut(JD, 1, flags)
        self.assert_position(1, flags)
        with backend.ephemeris_session(
                zodiac_type="Sidereal",
                perspective_type="Barycentric") as iflag:
            via_session = backend.ephe.calc_ut(JD, 1, iflag)
        self.assertEqual(result[0], via_session[0])

    def test_topo_bary_combo_reports_topo_frame(self):
        flags = 258 | BARYCTR | backend.ephe.FLG_TOPOCTR
        result = backend.ephe.calc_ut(JD, 1, flags, topo=TOPO)
        self.assert_position(1, flags, TOPO)
        pure_topo = backend.ephe.calc_ut(
            JD, 1, 258 | backend.ephe.FLG_TOPOCTR, topo=TOPO)
        self.assertEqual(result[0], pure_topo[0])

    def test_equatorial_bary_composes(self):
        flags = 258 | BARYCTR | backend.ephe.FLG_EQUATORIAL
        result = backend.ephe.calc_ut(JD, 1, flags)
        position, _ = result
        self.assert_position(1, flags)
        self.assertEqual(len(position), 6)
        neutral = backend.ephe.equatorial(
            JD, 1, perspective_type="Barycentric")
        self.assertEqual(position[0], neutral["right_ascension"])
        self.assertEqual(position[1], neutral["declination"])

    def test_other_frame_bits_preserve_native_outcomes(self):
        for unserved in (512, 1024):
            self.assert_position(0, 258 | unserved)

    def test_no_alternate_engine_acquisition(self):
        before = backend.ephe.data_identity()
        backend.ephe.calc_ut(JD, 0, 258 | BARYCTR)
        backend.ephe.calc_ut(JD, 1, 2 | BARYCTR)
        after = backend.ephe.data_identity()
        self.assertEqual(before["engine"], after["engine"])

        self.assertFalse(any(
            name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_leb_bary_matches_pinned_oracle(self):
        for body in (0, 1):
            for flags in ORACLE_FLAGS:
                self.assert_position(body, flags)


if __name__ == "__main__":
    unittest.main()
