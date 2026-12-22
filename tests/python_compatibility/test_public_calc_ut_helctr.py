"""Selected-SDK heliocentric position and public configuration contract."""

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
HELCTR = 8
ORACLE_FLAGS = (258 | HELCTR, 2 | HELCTR)
REQUESTS = [(body, flags, None) for body in (0, 1) for flags in ORACLE_FLAGS]
REQUESTS += [(0, 258 | flag, None) for flag in (512, 1024)]
REQUESTS += [(1, 258 | HELCTR | 65536, None), (2, 258 | HELCTR, None)]


class PublicCalcUtHelioTests(unittest.TestCase):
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

    def assert_position(self, body, flags, topo=None):
        assert_sdk_position(self, self.expected[body, flags, topo],
                            lambda: backend.ephe.calc_ut(JD, body, flags, topo=topo))

    def test_flag_constants_match_source_numbers(self):
        self.assertEqual(backend.ephe.FLG_HELCTR, 8)
        self.assertEqual(backend.ephe.FLG_ASTROMETRIC, 1536)

    def test_positional_helio_shape_and_truthful_echo(self):
        result = backend.ephe.calc_ut(JD, 1, 258 | HELCTR)
        self.assertIsInstance(result, tuple)
        self.assertEqual(len(result), 2)
        position, returned = result
        self.assertEqual(len(position), 6)
        self.assertIsInstance(returned, int)
        self.assert_position(1, 258 | HELCTR)
        for value in position:
            self.assertIsInstance(value, float)
            self.assertTrue(math.isfinite(value))

    def test_no_speed_zeroes_speeds_like_source(self):
        position, _ = backend.ephe.calc_ut(JD, 1, 2 | HELCTR)
        self.assert_position(1, 2 | HELCTR)
        self.assertEqual((position[3], position[4], position[5]),
                         (0.0, 0.0, 0.0))
        self.assert_position(1, 258 | HELCTR)
        if self.lib:
            self.assertEqual(position[:3], backend.ephe.calc_ut(JD, 1, 258 | HELCTR)[0][:3])

    def test_mercury_keyword_flags(self):
        result = backend.ephe.calc_ut(
            JD, 2, flags=258 | backend.ephe.FLG_HELCTR)
        position, _ = result
        self.assert_position(2, 258 | HELCTR)
        self.assertEqual(len(position), 6)
        self.assertTrue(all(math.isfinite(v) for v in position))

    def test_helio_geometry_is_sun_centered(self):
        sun = backend.ephe.calc_ut(JD, 0, 258 | HELCTR)
        self.assertEqual(sun[0], (0.0, 0.0, 0.0, 0.0, 0.0, 0.0))
        moon = backend.ephe.calc_ut(JD, 1, 258 | HELCTR)
        self.assertGreater(moon[0][2], 0.9)
        self.assertLess(moon[0][2], 1.1)
        mercury = backend.ephe.calc_ut(JD, 2, 258 | HELCTR)
        self.assertLess(mercury[0][2], 0.5)

    def test_matches_neutral_helio_session_read(self):
        flagged = backend.ephe.calc_ut(JD, 1, 258 | HELCTR)
        with backend.ephemeris_session(perspective_type="Heliocentric") as iflag:
            via_session = backend.ephe.calc_ut(JD, 1, iflag)
        self.assertEqual(flagged[0], via_session[0])
        self.assertEqual(via_session[1], (flagged[1]))

    def test_flag_wins_over_geocentric_session(self):
        with backend.ephemeris_session():
            inside = backend.ephe.calc_ut(JD, 2, 258 | HELCTR)
        outside = backend.ephe.calc_ut(JD, 2, 258 | HELCTR)
        self.assertEqual(inside[0], outside[0])
        self.assertEqual(inside[1], (outside[1]))

    def test_flag_wins_over_geocentric_keyword(self):
        with backend.ephemeris_session():
            via_flag = backend.ephe.calc_ut(
                JD, 2, 258 | HELCTR, perspective_type="Apparent Geocentric")
        outside = backend.ephe.calc_ut(JD, 2, 258 | HELCTR)
        self.assertEqual(via_flag[0], outside[0])
        geo = backend.ephe.calc_ut(JD, 2, 258)
        self.assertNotEqual(via_flag[0][0], geo[0][0])

    def test_sidereal_helio_combo_echo_and_session_agreement(self):
        flags = 258 | HELCTR | backend.ephe.FLG_SIDEREAL
        result = backend.ephe.calc_ut(JD, 1, flags)
        self.assert_position(1, flags)
        with backend.ephemeris_session(
                zodiac_type="Sidereal",
                perspective_type="Heliocentric") as iflag:
            via_session = backend.ephe.calc_ut(JD, 1, iflag)
        self.assertEqual(result[0], via_session[0])

    def test_other_frame_bits_preserve_native_outcomes(self):
        for unserved in (512, 1024):
            self.assert_position(0, 258 | unserved)

    def test_no_alternate_engine_acquisition(self):
        before = backend.ephe.data_identity()
        backend.ephe.calc_ut(JD, 0, 258 | HELCTR)
        backend.ephe.calc_ut(JD, 1, 2 | HELCTR)
        after = backend.ephe.data_identity()
        self.assertEqual(before["engine"], after["engine"])
        self.assertFalse(any(
            name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_explicit_leb_selection_serves_helio_tuple(self):
        for body in (0, 1):
            for flags in ORACLE_FLAGS:
                self.assert_position(body, flags)

    def test_leb_helio_matches_pinned_oracle(self):
        for body in (0, 1):
            for flags in ORACLE_FLAGS:
                self.assert_position(body, flags)


if __name__ == "__main__":
    unittest.main()
