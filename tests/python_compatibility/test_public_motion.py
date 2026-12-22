"""Installed public motion-classification checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.motion`` ingress through the installed
wheel: export surface, pin doctest answers, band/threshold boundaries,
sampler trend rules, unknown-body/None handling and sampler gating outside
the stationary band. No Python astronomy engine is imported; the classifier
is pure speed arithmetic, which is not default LibEphemeris parity.
Remaining families (primary directions and the other mapped families)
stay open.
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
import kerykeion.motion  # noqa: E402
from kerykeion.motion import (  # noqa: E402
    FAST_FRACTION,
    MEAN_DAILY_MOTION_DEGREES,
    SLOW_FRACTION,
    STATIONARY_FRACTION,
    classify_motion_state,
)
from kerykeion.motion.state import (  # noqa: E402
    STATION_TREND_DELTA_DAYS,
    classify_motion_state as direct_classify,
)


class PublicMotionTests(unittest.TestCase):
    """Public motion ingress preserves the pinned classifier contract."""

    def test_export_surface(self):
        self.assertIs(kerykeion.motion.classify_motion_state, classify_motion_state)
        self.assertIs(direct_classify, classify_motion_state)
        self.assertEqual(
            list(kerykeion.motion.__all__),
            [
                "MEAN_DAILY_MOTION_DEGREES",
                "classify_motion_state",
                "STATIONARY_FRACTION",
                "SLOW_FRACTION",
                "FAST_FRACTION",
                "MotionState",
            ],
        )
        self.assertEqual(STATIONARY_FRACTION, 0.05)
        self.assertEqual(SLOW_FRACTION, 0.8)
        self.assertEqual(FAST_FRACTION, 1.2)
        self.assertEqual(STATION_TREND_DELTA_DAYS, 1.0)
        self.assertEqual(
            MEAN_DAILY_MOTION_DEGREES,
            {
                "Sun": 0.9856,
                "Moon": 13.176,
                "Mercury": 1.383,
                "Venus": 1.2,
                "Mars": 0.524,
                "Jupiter": 0.083,
                "Saturn": 0.033,
                "Uranus": 0.012,
                "Neptune": 0.006,
                "Pluto": 0.004,
            },
        )

    def test_pin_doctest_answers(self):
        self.assertEqual(classify_motion_state("Mercury", -0.5), "retrograde")
        self.assertEqual(classify_motion_state("Mercury", 0.05), "stationary")
        self.assertEqual(
            classify_motion_state("Mercury", 0.05, speed_sampler=lambda days: -0.1),
            "stationary_retrograde",
        )
        self.assertEqual(
            classify_motion_state("Mercury", -0.05, speed_sampler=lambda days: 0.1),
            "stationary_direct",
        )
        self.assertEqual(classify_motion_state("Moon", 14.5), "average")

    def test_none_and_unknown_bodies(self):
        self.assertIsNone(classify_motion_state("Mercury", None))
        self.assertIsNone(classify_motion_state("True_North_Lunar_Node", 0.05))
        self.assertIsNone(classify_motion_state("Regulus", 0.0))
        self.assertIsNone(classify_motion_state("First_House", 1.0))
        self.assertIsNone(classify_motion_state("Chiron", 0.1))

    def test_stationary_band_brackets_zero(self):
        mean = MEAN_DAILY_MOTION_DEGREES["Mercury"]
        band = mean * STATIONARY_FRACTION
        # Creeping backwards inside the band is still a station, not retrograde.
        self.assertEqual(classify_motion_state("Mercury", -0.05), "stationary")
        self.assertEqual(
            classify_motion_state("Mercury", -(band * 0.99)), "stationary"
        )
        # Exactly on the edge falls through to the slow arm.
        self.assertEqual(classify_motion_state("Mercury", band), "slow")
        self.assertEqual(classify_motion_state("Mercury", -band), "retrograde")

    def test_slow_average_fast_thresholds(self):
        self.assertEqual(classify_motion_state("Venus", 0.5), "slow")
        self.assertEqual(classify_motion_state("Venus", 1.0), "average")
        self.assertEqual(classify_motion_state("Venus", 1.5), "fast")
        # Boundary values stay on the average side (strict comparisons).
        self.assertEqual(classify_motion_state("Venus", 0.96), "average")
        self.assertEqual(classify_motion_state("Venus", 1.44), "average")

    def test_sampler_trend_directions(self):
        seen = []

        def falling(days):
            seen.append(days)
            return -0.1

        self.assertEqual(
            classify_motion_state("Mercury", 0.05, speed_sampler=falling),
            "stationary_retrograde",
        )
        self.assertEqual(seen, [STATION_TREND_DELTA_DAYS])

        def rising(days):
            return 0.1

        self.assertEqual(
            classify_motion_state("Mercury", -0.05, speed_sampler=rising),
            "stationary_direct",
        )

    def test_sampler_absent_none_or_unchanged(self):
        self.assertEqual(classify_motion_state("Mercury", 0.05), "stationary")
        self.assertEqual(
            classify_motion_state("Mercury", 0.05, speed_sampler=lambda days: None),
            "stationary",
        )
        self.assertEqual(
            classify_motion_state("Mercury", 0.05, speed_sampler=lambda days: 0.05),
            "stationary",
        )

    def test_sampler_ignored_outside_band(self):
        # A clearly retrograde speed never consults the sampler.
        def boom(days):
            raise AssertionError("sampler must not run outside the band")

        self.assertEqual(
            classify_motion_state("Mercury", -0.5, speed_sampler=boom), "retrograde"
        )
        self.assertEqual(
            classify_motion_state("Venus", 1.5, speed_sampler=boom), "fast"
        )

    def test_sun_moon_ordinary_speeds(self):
        self.assertEqual(classify_motion_state("Sun", 0.9856), "average")
        self.assertEqual(classify_motion_state("Sun", 1.3), "fast")
        self.assertEqual(classify_motion_state("Moon", 13.176), "average")
        self.assertEqual(classify_motion_state("Moon", 15.9), "fast")
        self.assertEqual(classify_motion_state("Moon", 5.0), "slow")

    def test_real_subject_speeds_stay_in_literal(self):
        from kerykeion import AstrologicalSubjectFactory

        subject = AstrologicalSubjectFactory.from_birth_data(
            "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False,
        )
        valid = {
            "retrograde", "stationary", "stationary_retrograde",
            "stationary_direct", "slow", "fast", "average",
        }
        for name in subject.active_points:
            point = getattr(subject, name.lower(), None)
            if point is None or not hasattr(point, "speed"):
                continue
            if name not in MEAN_DAILY_MOTION_DEGREES:
                self.assertIsNone(classify_motion_state(name, point.speed))
                continue
            state = classify_motion_state(name, point.speed)
            self.assertIn(state, valid)


if __name__ == "__main__":
    unittest.main()
