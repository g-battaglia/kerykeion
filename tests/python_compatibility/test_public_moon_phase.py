"""Installed public moon-phase overview checks.

Exercises the public ``MoonPhaseDetailsFactory.from_subject`` ingress
through the installed wheel: export surface, ordinary-subject overview
shape, phase-metric agreement with the subject's own lunar phase,
surrounding major-phase windows, global eclipse moments, local
rise/set/transit instants, Sun-distance position, zodiac snapshot,
location block and mutable canonical models. No Python astronomy
engine is imported; ephemeris reads drive the shared native per-call
operations on the explicitly selected native Swiss session.
"""

import importlib.abc
import inspect
import math
import sys
import unittest
from datetime import datetime
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import (  # noqa: E402
    AstrologicalSubjectFactory,
    MoonPhaseDetailsFactory,
)
from kerykeion.moon_phase_details.factory import (  # noqa: E402
    SYNODIC_MONTH_DAYS,
    MoonPhaseDetailsFactory as DirectFactory,
)
from kerykeion.schemas.models import MoonPhaseOverviewModel  # noqa: E402


SOLAR_TYPE_TEXTS = {
    "Total Solar Eclipse",
    "Hybrid Solar Eclipse",
    "Annular Solar Eclipse",
    "Partial Solar Eclipse",
    "Solar Eclipse",
}
LUNAR_TYPE_TEXTS = {
    "Total Lunar Eclipse",
    "Partial Lunar Eclipse",
    "Penumbral Lunar Eclipse",
    "Lunar Eclipse",
}


def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Jane", 1990, 6, 15, 12, 0, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicMoonPhaseTests(unittest.TestCase):
    """Public moon-phase overview ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.moon_phase_details
        self.assertIs(kerykeion.MoonPhaseDetailsFactory, kerykeion.moon_phase_details.MoonPhaseDetailsFactory)
        self.assertIs(kerykeion.MoonPhaseDetailsFactory, DirectFactory)
        self.assertEqual(list(kerykeion.moon_phase_details.__all__), ["MoonPhaseDetailsFactory"])
        self.assertIn("MoonPhaseDetailsFactory", kerykeion.__all__)
        self.assertTrue(inspect.ismethod(MoonPhaseDetailsFactory.from_subject))
        params = inspect.signature(MoonPhaseDetailsFactory.from_subject).parameters
        self.assertIn("subject", params)
        self.assertNotEqual(params["subject"].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertEqual(params["using_default_location"].default, False)
        self.assertEqual(params["location_precision"].default, 0)
        for name in ("using_default_location", "location_precision"):
            self.assertEqual(params[name].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertAlmostEqual(SYNODIC_MONTH_DAYS, 29.530588853)

    def test_ordinary_overview_shape(self):
        model = MoonPhaseDetailsFactory.from_subject(rome_subject())
        self.assertIsInstance(model, MoonPhaseOverviewModel)
        self.assertIsInstance(model.timestamp, int)
        self.assertIn("1990", model.datestamp)
        self.assertIsNotNone(model.sun)
        self.assertIsNotNone(model.moon)
        self.assertIsNotNone(model.location)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_phase_metrics_agree_with_subject(self):
        subject = rome_subject()
        model = MoonPhaseDetailsFactory.from_subject(subject)
        phase = subject.lunar_phase
        expected_fraction = float(phase.degrees_between_s_m) / 360.0
        self.assertAlmostEqual(model.moon.phase, expected_fraction, places=9)
        self.assertEqual(model.moon.phase_name, phase.moon_phase_name)
        self.assertEqual(model.moon.stage, phase.stage)
        self.assertEqual(model.moon.emoji, phase.moon_emoji)
        expected_illum = round(0.5 * (1.0 - math.cos(math.radians(float(phase.degrees_between_s_m)))) * 100)
        self.assertEqual(model.moon.illumination, f"{expected_illum}%")
        self.assertEqual(model.moon.age_days, round(model.moon.age_days_precise))
        self.assertGreaterEqual(model.moon.age_days_precise, 0.0)
        self.assertLessEqual(model.moon.age_days_precise, 30.0)
        self.assertIsNotNone(model.moon.detailed)
        self.assertIsNotNone(model.moon.detailed.illumination_details)
        self.assertAlmostEqual(
            model.moon.detailed.illumination_details.phase_angle,
            float(phase.degrees_between_s_m), places=9)

    def test_upcoming_phase_windows_bracket_now(self):
        model = MoonPhaseDetailsFactory.from_subject(rome_subject())
        upcoming = model.moon.detailed.upcoming_phases
        for window in (upcoming.new_moon, upcoming.first_quarter, upcoming.full_moon, upcoming.last_quarter):
            self.assertIsNotNone(window.last)
            self.assertIsNotNone(window.next)
            self.assertGreaterEqual(window.last.timestamp, 0)
            self.assertGreaterEqual(window.next.timestamp, 0)
            self.assertLessEqual(window.last.timestamp, model.timestamp)
            self.assertGreaterEqual(window.next.timestamp, model.timestamp)
            self.assertGreaterEqual(window.last.days_ago, 0)
            self.assertGreaterEqual(window.next.days_ahead, 0)
            self.assertLessEqual(window.last.days_ago, 31)
            self.assertLessEqual(window.next.days_ahead, 31)

    def test_next_eclipses_bounded_with_source_texts(self):
        model = MoonPhaseDetailsFactory.from_subject(rome_subject())
        solar = model.sun.next_solar_eclipse
        self.assertIsNotNone(solar)
        self.assertIn(solar.type, SOLAR_TYPE_TEXTS)
        solar_gap = (solar.timestamp - model.timestamp) / 86400.0
        self.assertGreater(solar_gap, 0.0)
        self.assertLessEqual(solar_gap, 500.0)
        lunar = model.moon.next_lunar_eclipse
        self.assertIsNotNone(lunar)
        self.assertIn(lunar.type, LUNAR_TYPE_TEXTS)
        lunar_gap = (lunar.timestamp - model.timestamp) / 86400.0
        self.assertGreater(lunar_gap, 0.0)
        self.assertLessEqual(lunar_gap, 400.0)

    def test_sun_times_ordered_with_positive_day(self):
        model = MoonPhaseDetailsFactory.from_subject(rome_subject())
        sun = model.sun
        self.assertIsNotNone(sun.sunrise)
        self.assertIsNotNone(sun.sunset)
        self.assertIsNotNone(sun.solar_noon)
        self.assertLess(sun.sunrise, sun.solar_noon)
        self.assertLess(sun.solar_noon, sun.sunset)
        self.assertIsNotNone(sun.day_length)
        self.assertGreater(sun.day_length.total_seconds(), 0.0)
        self.assertEqual(str(sun.sunrise.tzinfo), str(sun.sunset.tzinfo))

    def test_moon_times_inside_civil_day_when_present(self):
        subject = rome_subject()
        model = MoonPhaseDetailsFactory.from_subject(subject)
        local_day = datetime.fromisoformat(subject.iso_formatted_local_datetime).date()
        for stamp, moment in (
            (model.moon.moonrise, model.moon.moonrise_timestamp),
            (model.moon.moonset, model.moon.moonset_timestamp),
        ):
            if stamp is None:
                self.assertIsNone(moment)
                continue
            parsed = datetime.fromisoformat(stamp)
            self.assertIsNotNone(parsed.tzinfo)
            self.assertEqual(parsed.date(), local_day)
            self.assertEqual(int(parsed.timestamp()), moment)

    def test_sun_position_serves_complete_unrefracted_geometry(self):
        model = MoonPhaseDetailsFactory.from_subject(rome_subject())
        position = model.sun.position
        self.assertIsNotNone(position)
        self.assertTrue(math.isfinite(position.distance))
        self.assertGreater(position.distance, 147_000_000.0)
        self.assertLess(position.distance, 152_000_000.0)
        self.assertTrue(math.isfinite(position.altitude))
        self.assertTrue(math.isfinite(position.azimuth))
        self.assertGreater(position.altitude, 0.0)
        self.assertTrue(-90.0 <= position.altitude <= 90.0)
        self.assertTrue(0.0 <= position.azimuth < 360.0)

    def test_overview_keeps_session_and_utility_path_callbacks_in_order(self):
        from kerykeion.ephemeris_backend import backend
        from kerykeion.moon_phase_details import utils

        subject = rome_subject()
        expected = MoonPhaseDetailsFactory.from_subject(subject).model_dump_json()
        owner = backend.ephe
        calls = []
        session_path = ("path", "session-path")
        utility_path = ("path", "utility-path")
        cleanup = [("reset",)]
        if backend.BACKEND_NAME == "libephemeris":
            cleanup.append(("mode", owner.get_calc_mode()))

        with (
            patch.object(backend, "EPHE_DATA_PATH", session_path[1]),
            patch.object(utils, "EPHE_DATA_PATH", utility_path[1]),
            patch.object(owner, "set_ephe_path", lambda path: calls.append(("path", path))),
            patch.object(owner, "reset_session", lambda: calls.append(("reset",))),
            patch.object(owner, "set_calc_mode", lambda mode: calls.append(("mode", mode)), create=True),
            patch.object(owner, "julday", side_effect=AssertionError("unexpected ephemeris julday")),
            patch.object(owner, "revjul", side_effect=AssertionError("unexpected ephemeris revjul")),
        ):
            actual = MoonPhaseDetailsFactory.from_subject(subject).model_dump_json()

        self.assertEqual(actual, expected)
        self.assertEqual(
            calls,
            [
                call
                for utility_count in (1, 2, 2, 2, 2, 1, 1, 2, 1)
                for call in (session_path, *([utility_path] * utility_count), *cleanup)
            ],
        )


    def test_zodiac_and_location_blocks(self):
        subject = rome_subject()
        model = MoonPhaseDetailsFactory.from_subject(
            subject, using_default_location=True, location_precision=2)
        self.assertEqual(model.moon.zodiac.sun_sign, subject.sun.sign)
        self.assertEqual(model.moon.zodiac.moon_sign, subject.moon.sign)
        self.assertEqual(model.location.latitude, f"{subject.lat}")
        self.assertEqual(model.location.longitude, f"{subject.lng}")
        self.assertEqual(model.location.precision, 2)
        self.assertTrue(model.location.using_default_location)
        plain = MoonPhaseDetailsFactory.from_subject(subject)
        self.assertEqual(plain.location.precision, 0)
        self.assertFalse(plain.location.using_default_location)

    def test_models_are_mutable_canonical(self):
        model = MoonPhaseDetailsFactory.from_subject(rome_subject())
        dumped = model.model_dump()
        for key in ("timestamp", "datestamp", "sun", "moon", "location"):
            self.assertIn(key, dumped)
        model.location.precision = 5
        self.assertEqual(model.location.precision, 5)
        self.assertEqual(model.moon.detailed.upcoming_phases.new_moon.next.days_ahead,
                         model.moon.detailed.upcoming_phases.new_moon.next.days_ahead)


if __name__ == "__main__":
    unittest.main()
