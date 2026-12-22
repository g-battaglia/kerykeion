"""Installed public vedic-nakshatra checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.vedic`` ingress through the installed
wheel: export surface, table identity, dasha-lord cycle, boundary
behavior, the full 108-quarter domain and consistency with the served
sidereal factory enrichment. No Python astronomy engine is imported; the
divider is pure sidereal-longitude arithmetic, which is not default
LibEphemeris parity. Remaining families (context, primary directions and
the other mapped families) stay open.
"""

import importlib.abc
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion.vedic  # noqa: E402
from kerykeion.vedic import calculate_nakshatra  # noqa: E402
from kerykeion.vedic.nakshatra_data import (  # noqa: E402
    NAKSHATRA_SPAN,
    NAKSHATRAS,
    PADA_SPAN,
    get_dasha_lord,
)
from kerykeion.vedic.nakshatra_utils import (  # noqa: E402
    calculate_nakshatra as direct_calculate,
)


class PublicVedicTests(unittest.TestCase):
    """Public vedic ingress preserves the pinned nakshatra contract."""

    def test_export_surface(self):
        self.assertIs(kerykeion.vedic.calculate_nakshatra, calculate_nakshatra)
        self.assertIs(direct_calculate, calculate_nakshatra)
        self.assertEqual(list(kerykeion.vedic.__all__), ["calculate_nakshatra"])

    def test_result_keys(self):
        self.assertEqual(
            set(calculate_nakshatra(0.0)),
            {"nakshatra", "nakshatra_number", "nakshatra_pada", "nakshatra_lord"},
        )

    def test_table_identity(self):
        self.assertEqual(len(NAKSHATRAS), 27)
        self.assertEqual(NAKSHATRAS[0][0], "Ashwini")
        self.assertEqual(NAKSHATRAS[-1][0], "Revati")
        self.assertEqual(NAKSHATRA_SPAN, 360.0 / 27.0)
        self.assertEqual(PADA_SPAN, NAKSHATRA_SPAN / 4.0)
        self.assertEqual(
            [get_dasha_lord(i) for i in range(9)],
            ["Ketu", "Venus", "Sun", "Moon", "Mars",
             "Rahu", "Jupiter", "Saturn", "Mercury"],
        )
        # The Vimsottari sequence repeats three times over the 27 mansions.
        self.assertEqual(get_dasha_lord(9), "Ketu")
        self.assertEqual(get_dasha_lord(18), "Ketu")
        self.assertEqual(get_dasha_lord(26), "Mercury")
        # Python modulo wraps negative indices like the pin.
        self.assertEqual(get_dasha_lord(-1), "Mercury")
        self.assertEqual(get_dasha_lord(-9), "Ketu")

    def test_pinned_answers(self):
        self.assertEqual(
            calculate_nakshatra(0.0),
            {"nakshatra": "Ashwini", "nakshatra_number": 1,
             "nakshatra_pada": 1, "nakshatra_lord": "Ketu"},
        )
        self.assertEqual(
            calculate_nakshatra(45.0),
            {"nakshatra": "Rohini", "nakshatra_number": 4,
             "nakshatra_pada": 2, "nakshatra_lord": "Moon"},
        )
        self.assertEqual(
            calculate_nakshatra(-10.0),
            {"nakshatra": "Revati", "nakshatra_number": 27,
             "nakshatra_pada": 2, "nakshatra_lord": "Mercury"},
        )

    def test_exact_boundary_takes_next_pada(self):
        # The 108-quarter mapping keeps name and pada consistent at exactly
        # representable boundaries: 20.0 deg opens Bharani pada 3, not pada 2.
        self.assertEqual(
            calculate_nakshatra(20.0),
            {"nakshatra": "Bharani", "nakshatra_number": 2,
             "nakshatra_pada": 3, "nakshatra_lord": "Venus"},
        )

    def test_circle_wrap(self):
        self.assertEqual(calculate_nakshatra(360.0), calculate_nakshatra(0.0))

    def test_full_quarter_domain(self):
        # Every one of the 108 padas maps to its own mansion and quarter.
        for quarter in range(108):
            with self.subTest(quarter=quarter):
                result = calculate_nakshatra((quarter + 0.5) * 360.0 / 108.0)
                self.assertEqual(result["nakshatra"], NAKSHATRAS[quarter // 4][0])
                self.assertEqual(result["nakshatra_number"], quarter // 4 + 1)
                self.assertEqual(result["nakshatra_pada"], quarter % 4 + 1)
                self.assertEqual(result["nakshatra_lord"], get_dasha_lord(quarter // 4))

    def test_no_ayanamsa_applied(self):
        # The divider takes the longitude it is given: a tropical longitude
        # passed in is divided as if it were sidereal, unchanged.
        tropical = 100.0
        self.assertEqual(calculate_nakshatra(tropical)["nakshatra_number"], 8)
        self.assertEqual(
            calculate_nakshatra(tropical), calculate_nakshatra(tropical % 360.0)
        )

    def test_sidereal_subject_matches_divider(self):
        from kerykeion import AstrologicalSubjectFactory

        subject = AstrologicalSubjectFactory.from_birth_data(
            "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False,
            zodiac_type="Sidereal", calculate_nakshatra=True,
        )
        seen = 0
        for name in subject.active_points:
            point = getattr(subject, name.lower(), None)
            if point is None or not hasattr(point, "abs_pos"):
                continue
            if getattr(point, "nakshatra", None) is None:
                continue
            expected = calculate_nakshatra(point.abs_pos)
            self.assertEqual(point.nakshatra, expected["nakshatra"])
            self.assertEqual(point.nakshatra_number, expected["nakshatra_number"])
            self.assertEqual(point.nakshatra_pada, expected["nakshatra_pada"])
            self.assertEqual(point.nakshatra_lord, expected["nakshatra_lord"])
            seen += 1
        self.assertGreater(seen, 0)


if __name__ == "__main__":
    unittest.main()
