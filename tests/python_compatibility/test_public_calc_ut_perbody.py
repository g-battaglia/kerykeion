"""Raw per-body positions against the configured native SDK."""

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
TOPO = (11.0, 46.0, 100.0)
HELCTR, TRUEPOS, EQUATORIAL, BARYCTR, TOPOCTR, SIDEREAL = 8, 16, 2048, 16384, 32768, 65536
FULL_BODIES = range(10)
NODE_APSIDES_BODIES = (10, 11, 12, 13)
GEO_SHAPES = (258, 2, 258 | SIDEREAL, 258 | TRUEPOS, 258 | TOPOCTR, 258 | EQUATORIAL)
CENTER_SHAPES = (258 | HELCTR, 258 | BARYCTR)
FLAG_SHAPES = (*GEO_SHAPES, *CENTER_SHAPES)
CORRECTION_FLAGS = (258 | 64, 258 | 512, 258 | 1024, 258 | 1536)


def requests(bodies, masks):
    return [(body, flags, TOPO if flags & TOPOCTR else None)
            for body in bodies for flags in masks]


class PublicCalcUtPerBodyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lib = backend.BACKEND_NAME == "libephemeris"
        file_requests = (requests(FULL_BODIES, FLAG_SHAPES)
                         + requests(NODE_APSIDES_BODIES, FLAG_SHAPES)
                         + requests((2,), CORRECTION_FLAGS))
        cls.file = sdk_positions(JD, file_requests)
        cls.analytical = cls.file if cls.lib else sdk_positions(JD, file_requests, analytical=True)

    def setUp(self):
        if self.lib:
            backend.ephe.select_leb(LEB_FILE)
        else:
            backend.ephe.select_swiss()
            backend.ephe.set_ephe_path(SWISS_PATH)
        backend.reset_ephemeris_session()
        self.addCleanup(backend.reset_ephemeris_session)

    def use_analytical_if_swiss(self):
        if not self.lib:
            backend.ephe.select_analytical()
            backend.ephe.set_ephe_path(SWISS_PATH)

    def assert_positions(self, expected, cases):
        for request in cases:
            body, flags, topo = request
            with self.subTest(body=body, flags=flags):
                assert_sdk_position(self, expected[request],
                                    lambda: backend.ephe.calc_ut(JD, body, flags, topo=topo))

    def test_served_mask_still_covers_only_routed_bits(self):
        for name, value in {
            "FLG_SWIEPH": 2,
            "FLG_HELCTR": HELCTR, "FLG_TRUEPOS": TRUEPOS, "FLG_SPEED": 256,
            "FLG_EQUATORIAL": EQUATORIAL, "FLG_BARYCTR": BARYCTR,
            "FLG_TOPOCTR": TOPOCTR, "FLG_SIDEREAL": SIDEREAL,
        }.items():
            with self.subTest(name=name):
                self.assertEqual(getattr(backend.ephe, name), value)

    def test_analytical_echo_exact_for_full_bodies(self):
        self.use_analytical_if_swiss()
        for request in requests(FULL_BODIES, (*GEO_SHAPES, 258 | HELCTR)):
            body, flags, topo = request
            with self.subTest(body=body, flags=flags):
                result = backend.ephe.calc_ut(JD, body, flags, topo=topo)
                assert_sdk_position(self, self.analytical[request], lambda: result)
                self.assertEqual(len(result[0]), 6)
                self.assertTrue(all(isinstance(word, float) and math.isfinite(word) for word in result[0]))

    def test_analytical_barycentric_preserves_native_errors(self):
        self.use_analytical_if_swiss()
        cases = requests((0, 2, 5), (258 | BARYCTR,))
        if not self.lib:
            for case in cases:
                self.assertEqual(self.analytical[case][0], "error")
        self.assert_positions(self.analytical, cases)

    def test_no_speed_zeroes_speeds_for_every_full_body(self):
        self.use_analytical_if_swiss()
        self.assert_positions(self.analytical, requests(FULL_BODIES, (258, 2)))
        for body in FULL_BODIES:
            slow, _ = backend.ephe.calc_ut(JD, body, 2)
            self.assertEqual(slow[3:], (0.0, 0.0, 0.0), f"body={body}")

    def test_flag_wins_samples_match_neutral_session_reads(self):
        self.use_analytical_if_swiss()
        for body, flags, perspective, topo in (
                (2, 258 | HELCTR, "Heliocentric", None),
                (3, 258 | TRUEPOS, "True Geocentric", None),
                (5, 258 | TOPOCTR, "Topocentric", TOPO)):
            flagged = backend.ephe.calc_ut(JD, body, flags, topo=topo)
            with backend.ephemeris_session(perspective_type=perspective, topo=topo) as iflag:
                via_session = backend.ephe.calc_ut(JD, body, iflag)
            self.assertEqual(flagged, via_session, f"body={body} flags={flags:#x}")

    def test_equatorial_words_match_neutral_equatorial_read(self):
        self.use_analytical_if_swiss()
        for body in (0, 4, 8):
            position, _ = backend.ephe.calc_ut(JD, body, 258 | EQUATORIAL)
            neutral = backend.ephe.equatorial(JD, body)
            self.assertEqual(position[:2], (neutral["right_ascension"], neutral["declination"]))

    def test_original_correction_bits_preserve_native_outcomes(self):
        self.use_analytical_if_swiss()
        self.assert_positions(self.analytical, requests((2,), CORRECTION_FLAGS))

    def test_no_alternate_engine_acquisition(self):
        before = backend.ephe.data_identity()
        for body in FULL_BODIES:
            backend.ephe.calc_ut(JD, body, 258)
        self.assertEqual(before["engine"], backend.ephe.data_identity()["engine"])
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_file_echo_exact_for_full_bodies(self):
        self.assert_positions(self.file, requests(FULL_BODIES, FLAG_SHAPES))

    def test_node_apsides_center_flags_retain_native_zero_positions(self):
        cases = requests(NODE_APSIDES_BODIES, CENTER_SHAPES)
        self.assert_positions(self.file, cases)
        for body, flags, _ in cases:
            self.assertEqual(backend.ephe.calc_ut(JD, body, flags)[0], (0.0,) * 6)

    def test_file_node_apsides_geocentric_shapes_serve(self):
        self.assert_positions(self.file, requests(NODE_APSIDES_BODIES, GEO_SHAPES))

    def test_original_pass_set_matches_pinned_sdk(self):
        cases = requests((0, 1, 2, 3, 4, 5, 6, 8), FLAG_SHAPES)
        cases += requests((10, 12), GEO_SHAPES[:-1])
        self.assert_positions(self.file, cases)

    def test_original_bounded_cases_match_pinned_sdk(self):
        cases = requests((7, 9), FLAG_SHAPES)
        cases += requests((10, 12), (258 | EQUATORIAL,))
        cases += requests((13,), GEO_SHAPES)
        self.assert_positions(self.file, cases)


if __name__ == "__main__":
    unittest.main()
