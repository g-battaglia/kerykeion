"""True-geocentric raw and scoped position results against the selected SDK."""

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
TRUEPOS = 16
SITE = (12.5, 41.9, 100.0)
BASE_FLAGS = (258 | TRUEPOS, 2 | TRUEPOS, 258 | TRUEPOS | 65536, 258 | TRUEPOS | 2048)
REQUESTS = [(body, flags, None) for body in (0, 1) for flags in BASE_FLAGS]
REQUESTS += [(1, 258 | TRUEPOS | flag, SITE if flag == 32768 else None)
             for flag in (8, 16384, 32768)]
REQUESTS += [(0, 258 | flag, None) for flag in (512, 1024)]

class PublicCalcUtTrueposTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lib = backend.BACKEND_NAME == "libephemeris"
        cls.expected = sdk_positions(JD, REQUESTS, analytical=not cls.lib)

    def setUp(self):
        if self.lib:
            backend.ephe.select_leb(LEB_FILE)
        else:
            backend.ephe.select_analytical()
            backend.ephe.set_ephe_path(SWISS_PATH)
        backend.reset_ephemeris_session()

    def assert_sdk_position(self, body, flags, topo=None):
        assert_sdk_position(self, self.expected[body, flags, topo],
                            lambda: backend.ephe.calc_ut(JD, body, flags, topo=topo))

    def test_flag_constants_match_source_numbers(self):
        self.assertEqual(backend.ephe.FLG_TRUEPOS, 16)
        self.assertEqual((backend.ephe.FLG_HELCTR, backend.ephe.FLG_BARYCTR,
                          backend.ephe.FLG_TOPOCTR, backend.ephe.FLG_EQUATORIAL,
                          backend.ephe.FLG_SIDEREAL), (8, 16384, 32768, 2048, 65536))

    def test_positional_true_shape_and_truthful_echo(self):
        result = backend.ephe.calc_ut(JD, 1, 258 | TRUEPOS)
        self.assertIsInstance(result, tuple)
        self.assertEqual(len(result), 2)
        position, returned = result
        self.assertEqual(len(position), 6)
        self.assertIsInstance(returned, int)
        self.assert_sdk_position(1, 258 | TRUEPOS)
        for value in position:
            self.assertIsInstance(value, float)
            self.assertTrue(math.isfinite(value))
        self.assertIs(type(position), tuple)

    def test_no_speed_zeroes_speeds_like_source(self):
        result = backend.ephe.calc_ut(JD, 1, 2 | TRUEPOS)
        position, _ = result
        self.assert_sdk_position(1, 2 | TRUEPOS)
        self.assertEqual((position[3], position[4], position[5]),
                         (0.0, 0.0, 0.0))
        self.assert_sdk_position(1, 258 | TRUEPOS)

    def test_true_differs_from_apparent(self):
        true = backend.ephe.calc_ut(JD, 1, 258 | TRUEPOS)
        apparent = backend.ephe.calc_ut(JD, 1, 258)
        self.assertNotEqual(true[0][0], apparent[0][0])

    def test_matches_neutral_true_session_read(self):
        flagged = backend.ephe.calc_ut(JD, 1, 258 | TRUEPOS)
        with backend.ephemeris_session(
                perspective_type="True Geocentric") as iflag:
            via_session = backend.ephe.calc_ut(JD, 1, iflag)
        self.assertEqual(flagged[0], via_session[0])
        self.assertEqual(via_session[1], (flagged[1]))

    def test_flag_wins_over_apparent_session(self):
        with backend.ephemeris_session():
            inside = backend.ephe.calc_ut(JD, 2, 258 | TRUEPOS)
        outside = backend.ephe.calc_ut(JD, 2, 258 | TRUEPOS)
        self.assertEqual(inside[0], outside[0])
        self.assertEqual(inside[1], (outside[1]))

    def test_flag_wins_over_apparent_keyword(self):
        with backend.ephemeris_session():
            via_flag = backend.ephe.calc_ut(
                JD, 2, 258 | TRUEPOS,
                perspective_type="Apparent Geocentric")
        outside = backend.ephe.calc_ut(JD, 2, 258 | TRUEPOS)
        self.assertEqual(via_flag[0], outside[0])
        apparent = backend.ephe.calc_ut(JD, 2, 258)
        self.assertNotEqual(via_flag[0][0], apparent[0][0])

    def test_true_center_combos_preserve_native_outcomes(self):
        for combo in (backend.ephe.FLG_HELCTR, backend.ephe.FLG_BARYCTR,
                      backend.ephe.FLG_TOPOCTR):
            self.assert_sdk_position(1, 258 | TRUEPOS | combo, SITE if combo == 32768 else None)

    def test_sidereal_true_combo_echo_and_session_agreement(self):
        flags = 258 | TRUEPOS | backend.ephe.FLG_SIDEREAL
        result = backend.ephe.calc_ut(JD, 1, flags)
        self.assert_sdk_position(1, flags)
        with backend.ephemeris_session(
                zodiac_type="Sidereal",
                perspective_type="True Geocentric") as iflag:
            via_session = backend.ephe.calc_ut(JD, 1, iflag)
        self.assertEqual(result[0], via_session[0])

    def test_equatorial_true_composes(self):
        flags = 258 | TRUEPOS | backend.ephe.FLG_EQUATORIAL
        result = backend.ephe.calc_ut(JD, 1, flags)
        position, _ = result
        self.assert_sdk_position(1, flags)
        self.assertEqual(len(position), 6)
        neutral = backend.ephe.equatorial(
            JD, 1, perspective_type="True Geocentric")
        self.assertEqual(position[0], neutral["right_ascension"])
        self.assertEqual(position[1], (neutral["declination"]))

    def test_other_frame_bits_preserve_native_outcomes(self):
        for unserved in (512, 1024):
            self.assert_sdk_position(0, 258 | unserved)

    def test_no_alternate_engine_acquisition(self):
        before = backend.ephe.data_identity()
        backend.ephe.calc_ut(JD, 0, 258 | TRUEPOS)
        backend.ephe.calc_ut(JD, 1, 2 | TRUEPOS)
        after = backend.ephe.data_identity()
        self.assertEqual(before["engine"], after["engine"])
        self.assertFalse(any(
            name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_leb_true_shape_and_truthful_echo(self):
        if not self.lib:
            self.assertEqual(backend.ephe.data_identity()["engine"], "swiss")
        self.assert_sdk_position(1, 258 | TRUEPOS)
        with backend.ephemeris_session(perspective_type="True Geocentric") as flags:
            self.assertEqual(backend.ephe.calc_ut(JD, 1, flags),
                             backend.ephe.calc_ut(JD, 1, 258 | TRUEPOS))

    def test_leb_true_matches_pinned_oracle(self):
        for body in (0, 1):
            for flags in BASE_FLAGS:
                with self.subTest(body=body, flags=flags):
                    self.assert_sdk_position(body, flags)


if __name__ == "__main__":
    unittest.main()
