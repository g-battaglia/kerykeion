"""Sidereal position flags, session selection and exact SDK position words."""

import importlib.abc
import math
import os
import sys
import unittest
from pathlib import Path


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion import _native  # noqa: E402
from position_sdk_support import assert_sdk_position, sdk_positions  # noqa: E402

JD = 2460111.0208333335
SIDEREAL = 65536
LEB_FILE = os.environ.get("KERYKEION_LEB_FILE", "")


def leb_available():
    return bool(LEB_FILE) and Path(LEB_FILE).is_file()


class PublicCalcUtSiderealTests(unittest.TestCase):
    """Flag-selected sidereal frame, echo, speeds and session agreement."""

    def setUp(self):
        if backend.BACKEND_NAME == "libephemeris":
            if not leb_available():
                self.skipTest("explicit local LEB file is required")
            backend.ephe.select_leb(LEB_FILE)
            self.native = _native.LebSession(LEB_FILE)
        else:
            backend.ephe.select_analytical()
            self.native = _native.MoshierSession()

    def raw_position(self, body, flags):
        if isinstance(self.native, _native.LebSession):
            return self.native.calc_ut_raw(JD, body, flags)
        record = self.native.calc_ut_native_info(JD, body, (flags & ~7) | 4)
        return record["values"], record["flags"]

    def assert_position(self, actual, expected):
        self.assertEqual(actual[1], expected[1])
        self.assertTrue(tuple(map(float.hex, actual[0])) == tuple(map(float.hex, expected[0])),
                        "complete native position words differ")

    def test_flag_constants_match_source_numbers(self):
        self.assertEqual(backend.ephe.FLG_SIDEREAL, 65536)
        self.assertEqual(backend.ephe.FLG_NONUT, 64)

    def test_positional_sidereal_shape_and_truthful_echo(self):
        result = backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
        self.assertIsInstance(result, tuple)
        self.assertEqual(len(result), 2)
        position, returned = result
        self.assertEqual(len(position), 6)
        self.assertIsInstance(returned, int)
        self.assert_position(result, self.raw_position(0, 258 | SIDEREAL))
        for value in position:
            self.assertIsInstance(value, float)
            self.assertTrue(math.isfinite(value))
        self.assertIs(type(position), tuple)

    def test_no_speed_zeroes_speeds_like_source(self):
        result = backend.ephe.calc_ut(JD, 0, 2 | SIDEREAL)
        position, returned = result
        self.assert_position(result, self.raw_position(0, 2 | SIDEREAL))
        self.assertEqual((position[3], position[4], position[5]),
                         (0.0, 0.0, 0.0))
        full = backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
        self.assert_position(full, self.raw_position(0, 258 | SIDEREAL))

    def test_moon_keyword_flags(self):
        result = backend.ephe.calc_ut(
            JD, 1, flags=258 | backend.ephe.FLG_SIDEREAL)
        position, returned = result
        self.assert_position(result, self.raw_position(1, 258 | SIDEREAL))
        self.assertEqual(len(position), 6)
        self.assertTrue(all(math.isfinite(v) for v in position))

    def test_sidereal_frame_applies_ayanamsa_offset(self):
        tropical = backend.ephe.calc_ut(JD, 0, 258)
        sidereal = backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
        delta = (tropical[0][0] - sidereal[0][0]) % 360.0
        self.assertGreater(delta, 20.0)
        self.assertLess(delta, 30.0)

    def test_matches_neutral_sidereal_session_read(self):
        flagged = backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
        with backend.ephemeris_session(zodiac_type="Sidereal") as iflag:
            via_session = backend.ephe.calc_ut(JD, 0, iflag)
        self.assertEqual(flagged[0], via_session[0])
        self.assertEqual(via_session[1], (flagged[1]))

    def test_flag_wins_over_tropical_session(self):
        with backend.ephemeris_session():
            inside = backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
        outside = backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
        self.assertEqual(inside[0], outside[0])
        self.assertEqual(inside[1], (outside[1]))

    def test_session_ayanamsa_mode_is_reused(self):
        with backend.ephemeris_session(
                zodiac_type="Sidereal", sidereal_mode="LAHIRI") as iflag:
            via_flag = backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
            via_session = backend.ephe.calc_ut(JD, 0, iflag)
        self.assertEqual(via_flag[0], via_session[0])
        default = backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
        self.assertNotEqual(via_flag[0][0], default[0][0])

    def test_user_mode_without_params_still_explicit(self):
        with self.assertRaises(ValueError):
            backend.ephe.calc_ut(
                JD, 0, 258 | SIDEREAL, sidereal_mode="USER")

    def test_other_frame_bits_preserve_native_outcomes(self):
        for frame in (512, 1024):
            flags = 258 | frame
            self.assert_position(backend.ephe.calc_ut(JD, 0, flags), self.raw_position(0, flags))

    def test_no_alternate_engine_acquisition(self):
        before = backend.ephe.data_identity()
        backend.ephe.calc_ut(JD, 0, 258 | SIDEREAL)
        backend.ephe.calc_ut(JD, 1, 2 | SIDEREAL)
        after = backend.ephe.data_identity()
        self.assertEqual(before["engine"], after["engine"])
        self.assertFalse(any(
            name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_sidereal_tuple(self):
        backend.ephe.select_leb(LEB_FILE)
        owner = _native.LebSession(LEB_FILE)
        for body in (0, 1):
            for flags in (258 | SIDEREAL, 2 | SIDEREAL):
                result = backend.ephe.calc_ut(JD, body, flags)
                position, returned = result
                self.assertEqual(returned, flags | 64)
                self.assertEqual(len(position), 6)
                self.assert_position(result, owner.calc_ut_raw(JD, body, flags))

    @unittest.skipUnless(backend.BACKEND_NAME == "libephemeris" and leb_available()
                         and os.environ.get("KERYKEION_SOURCE_PYTHON")
                         and os.environ.get("KERYKEION_TEST_SDK_NATIVE_SHA256"),
                         "explicit LEB file and admitted SDK interpreter required")
    def test_leb_sidereal_matches_pinned_oracle(self):
        requests = tuple((body, flags, None) for body in (0, 1)
                         for flags in (258 | SIDEREAL, 2 | SIDEREAL))
        expected = sdk_positions(JD, requests, engine="libephemeris")
        for body, flags, site in requests:
            with self.subTest(body=body, flags=flags):
                assert_sdk_position(self, expected[(body, flags, site)],
                                    lambda: backend.ephe.calc_ut(JD, body, flags))


if __name__ == "__main__":
    unittest.main()
