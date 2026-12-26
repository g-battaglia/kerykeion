"""Replaced public services keep every call that a native search may leave out."""

from __future__ import annotations

import sys
import unittest
from datetime import datetime
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_differential_ephemeris_data import SeriesEphe, series_provider

from kerykeion import (
    AstrologicalSubjectFactory,
    ChartDataFactory,
    ChartDrawer,
    EphemerisDataFactory,
    PlanetaryHoursFactory,
    SignIngressFactory,
    SolarArcFactory,
)
from kerykeion.ephemeris_backend.backend import ephe
from kerykeion.moon_phase_details.utils import compute_lunar_phase_jd
from kerykeion.mundane_aspects.utils import scan_mundane_aspects
from kerykeion.schemas import KerykeionException, settings_models
from kerykeion.schemas.models import KerykeionPointModel
from kerykeion.void_of_course_moon.utils import compute_void_windows

APPARENT_WITH_SPEED = 258


def natal(**options):
    return AstrologicalSubjectFactory.from_birth_data(
        "Probe", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9, tz_str="Europe/Rome",
        online=False, active_points=["Sun", "Moon"], **options)


class ReplacedServiceTests(unittest.TestCase):
    def test_solar_arc_calls_a_replaced_star_service(self):
        subject = natal(active_fixed_stars=["Sirius"])
        for compute in (SolarArcFactory.compute, SolarArcFactory.compute_directed_subject):
            with patch.object(ephe, "fixstar_ut", side_effect=KeyboardInterrupt("cancel")) as star:
                with self.assertRaisesRegex(KeyboardInterrupt, "cancel"):
                    compute(subject, target_year=2026)
                self.assertEqual(star.call_count, 1)

    def test_solar_arc_refuses_an_undefined_nakshatra_ayanamsa(self):
        subject = natal(calculate_nakshatra=True)
        subject.nakshatra_ayanamsa = "USER"
        with self.assertRaisesRegex(KerykeionException, "nakshatra_ayanamsa='USER' requires"):
            SolarArcFactory.compute(subject, target_year=2030)

    def test_a_refused_calendar_ends_the_ingress_search(self):
        with patch.object(ephe, "revjul", side_effect=ValueError("calendar refused")) as calendar:
            with self.assertRaisesRegex(ValueError, "calendar refused"):
                SignIngressFactory.from_iso_range("2024-03-01", "2024-03-31", planets=["Sun"])
            self.assertEqual(calendar.call_count, 1)

    def test_ingress_calendar_is_read_once_for_each_event_in_order(self):
        with patch.object(ephe, "revjul", wraps=ephe.revjul) as calendar:
            found = SignIngressFactory.from_iso_range(
                "2024-03-01", "2024-07-31", planets=["Sun", "Mars"]).ingresses
        with patch.object(ephe, "calc_ut", side_effect=ephe.calc_ut), \
                patch.object(ephe, "revjul", wraps=ephe.revjul) as complete:
            expected = SignIngressFactory.from_iso_range(
                "2024-03-01", "2024-07-31", planets=["Sun", "Mars"]).ingresses
        self.assertEqual(found, expected)
        self.assertGreater(len(found), 6)
        self.assertEqual(calendar.call_args_list, complete.call_args_list)

    def test_phase_search_reads_the_bodies_in_the_public_constants(self):
        with patch.object(ephe, "MOON", ephe.SUN):
            self.assertIsNone(compute_lunar_phase_jd(2451545.0, 5.0))

    def test_labels_of_a_replaced_model_are_read_again(self):
        chart = ChartDataFactory.create_natal_chart_data(natal())

        class Renamed(settings_models.KerykeionLanguageModel):
            def __init__(self, **fields):
                super().__init__(**{**fields, "info": title})

        labels = []
        with patch.object(settings_models, "KerykeionLanguageModel", Renamed):
            for title in ("First", "Second"):
                labels.append(ChartDrawer(chart).language_settings["info"])
        self.assertEqual(labels, ["First", "Second"])

    def test_a_replaced_validator_runs_after_every_calculation(self):
        provider = SeriesEphe()
        validate = KerykeionPointModel.model_validate

        def refuse_later_positions(*args, **kwargs):
            provider.fail = True
            return validate(*args, **kwargs)

        with series_provider(provider):
            factory = EphemerisDataFactory(
                datetime(2000, 1, 1), datetime(2000, 1, 2), active_points=["Sun", "Moon"])
            with patch.object(KerykeionPointModel, "model_validate",
                              side_effect=refuse_later_positions):
                self.assertEqual(len(factory.get_ephemeris_data()), 2)


class SearchLimitTests(unittest.TestCase):
    def test_undefined_aspect_angles_match_nothing(self):
        bodies = [("Moon", 1), ("Sun", 0)]
        for angle in (float("nan"), float("inf")):
            for angles in ([("test", angle)], [("test", angle), ("sextile", 60.0)]):
                with self.subTest(angles=angles):
                    found = scan_mundane_aspects(
                        2451545.0, 2451555.0, bodies, angles, APPARENT_WITH_SPEED)
                    defined = scan_mundane_aspects(
                        2451545.0, 2451555.0, bodies, angles[1:], APPARENT_WITH_SPEED)
                    self.assertEqual(found, defined)

    def test_void_search_in_any_frame_matches_the_complete_search(self):
        _, last, _ = coverage(1)

        def outcome(flags):
            try:
                return compute_void_windows(last - 132.5, last - 100.5, flags)
            except Exception as error:
                return type(error), str(error)

        for flags in (APPARENT_WITH_SPEED, APPARENT_WITH_SPEED | ephe.FLG_HELCTR):
            with self.subTest(flags=flags):
                found = outcome(flags)
                with patch.object(ephe, "calc_ut", side_effect=ephe.calc_ut):
                    self.assertEqual(found, outcome(flags))

    def test_planetary_hours_keep_the_error_of_the_coverage_end(self):
        _, last, _ = coverage(0)
        if last != 2506332.5:
            self.skipTest("needs the Base coverage end")
        with self.assertRaisesRegex(KerykeionException, "returned no sunrise or sunset"):
            PlanetaryHoursFactory.from_datetime(
                2149, 12, 31, 12, latitude=0.0, longitude=-150.0, tz_str="Etc/GMT+10")


def coverage(body):
    stored = ephe.get_body_coverage(body, 2451545.0)
    if stored is None:
        raise unittest.SkipTest("needs stored positions")
    return stored["jd_start"], stored["jd_end"], stored


if __name__ == "__main__":
    unittest.main()
