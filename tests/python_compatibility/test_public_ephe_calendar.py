"""Installed shared-boundary calendar checks.

Exercises the session-free ``ephe.julday`` / ``ephe.revjul`` conversion
pair with the Swiss-compatible ``JUL_CAL`` / ``GREG_CAL`` flags through
the installed wheel: exact day-count anchors, calendar round trips,
backend overflow normalization, unknown-flag refusal and conversion
with no open session. The byte-identical utilities facade (``civil_jd``,
``jd_to_iso_datetime``) calls this pair, so these checks also cover the
pure-Python technique path. No Python astronomy engine is imported;
calendar math reads no ephemeris, which is not default LibEphemeris
parity.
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
from kerykeion.ephemeris_backend.backend import ephe  # noqa: E402


class PublicEpheCalendarTests(unittest.TestCase):
    """Shared-boundary calendar conversion preserves backend semantics."""

    def test_source_default_noon_and_gregorian_calendar(self):
        self.assertEqual(ephe.julday(2000, 1, 1), ephe.julday(2000, 1, 1, 12.0, 1))
        self.assertEqual(ephe.revjul(2451545.0), ephe.revjul(2451545.0, 1))

    def test_source_cal_and_jd_keywords(self):
        value = ephe.julday(year=-550, month=10, day=7, hour=12.0, cal=0)
        self.assertEqual(value, ephe.julday(-550, 10, 7, 12.0, 0))
        self.assertEqual(ephe.revjul(jd=value, cal=0), ephe.revjul(value, 0))

    def test_source_defaults_are_session_free(self):
        ephe.close()
        try:
            self.assertEqual(ephe.julday(2000, 1, 1), 2451545.0)
            self.assertEqual(ephe.revjul(2451545.0), (2000, 1, 1, 12.0))
        finally:
            ephe.reopen()

    def test_calendar_flags_match_swiss_values(self):
        self.assertEqual(ephe.JUL_CAL, 0)
        self.assertEqual(ephe.GREG_CAL, 1)

    def test_gregorian_anchors(self):
        self.assertAlmostEqual(ephe.julday(2000, 1, 1, 12.0, ephe.GREG_CAL), 2451545.0, places=6)
        self.assertAlmostEqual(ephe.julday(1, 1, 1, 12.0, ephe.GREG_CAL), 1721426.0, places=6)
        year, month, day, hour = ephe.revjul(2451545.0, ephe.GREG_CAL)
        self.assertEqual((year, month, day), (2000, 1, 1))
        self.assertAlmostEqual(hour, 12.0, places=6)

    def test_gregorian_round_trip(self):
        jd = ephe.julday(2023, 6, 15, 14.5, ephe.GREG_CAL)
        year, month, day, hour = ephe.revjul(jd, ephe.GREG_CAL)
        self.assertEqual((year, month, day), (2023, 6, 15))
        self.assertAlmostEqual(hour, 14.5, places=6)

    def test_julian_bce_round_trip(self):
        jd = ephe.julday(-550, 10, 7, 12.0, ephe.JUL_CAL)
        year, month, day, hour = ephe.revjul(jd, ephe.JUL_CAL)
        self.assertEqual((year, month, day), (-550, 10, 7))
        self.assertAlmostEqual(hour, 12.0, places=6)

    def test_overflowing_day_rolls_forward(self):
        rolled = ephe.julday(2023, 2, 29, 12.0, ephe.GREG_CAL)
        direct = ephe.julday(2023, 3, 1, 12.0, ephe.GREG_CAL)
        self.assertAlmostEqual(rolled, direct, places=9)

    def test_unknown_flag_is_refused(self):
        with self.assertRaises(ValueError):
            ephe.julday(2023, 6, 15, 12.0, 7)
        with self.assertRaises(ValueError):
            ephe.revjul(2451545.0, 7)

    def test_conversion_needs_no_open_session(self):
        ephe.close()
        try:
            self.assertAlmostEqual(ephe.julday(2000, 1, 1, 12.0, ephe.GREG_CAL), 2451545.0, places=6)
            year, _, _, _ = ephe.revjul(2451545.0, ephe.GREG_CAL)
            self.assertEqual(year, 2000)
        finally:
            ephe.reopen()


if __name__ == "__main__":
    unittest.main()
