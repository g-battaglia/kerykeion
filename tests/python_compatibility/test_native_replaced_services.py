"""Replaced public services keep every call that a native search may leave out."""

from __future__ import annotations

import logging
import os
import subprocess
import sys
import tempfile
import unittest
from datetime import datetime, timedelta
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_differential_ephemeris_data import SeriesEphe, series_provider

from pydantic import create_model, field_validator

from kerykeion import (
    AspectsFactory,
    AstrologicalSubjectFactory,
    ChartDataFactory,
    ChartDrawer,
    EphemerisDataFactory,
    PlanetaryHoursFactory,
    SignIngressFactory,
    SolarArcFactory,
    TransitsTimeRangeFactory,
)
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_trace
from kerykeion.moon_phase_details.utils import compute_lunar_phase_jd
from kerykeion.mundane_aspects.utils import scan_mundane_aspects
from kerykeion.schemas import KerykeionException, settings_models
from kerykeion.schemas.models import AspectModel, KerykeionPointModel
from kerykeion.void_of_course_moon.utils import compute_void_windows

APPARENT_WITH_SPEED = 258


def run_with_bundled_base(case):
    """Run one coverage-sensitive assertion before any user configuration is loaded.

    The native runtime captures its configuration on import. The default allows
    analytical planetary fallback but keeps nonplanetary operations on Base LEB.
    Neither a forced mode nor additional installed tiers exercise that contract.
    """
    env = {key: value for key, value in os.environ.items()
           if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_", "XDG_"))}
    with tempfile.TemporaryDirectory() as home:
        env.update(HOME=home, USERPROFILE=home, APPDATA=home, LOCALAPPDATA=home,
                   LIBEPHEMERIS_DATA_DIR=home, LIBEPHEMERIS_NETWORK_POLICY="sealed")
        # Invoke only the helper, not its parent test, to avoid recursive discovery.
        subprocess.run([sys.executable, "-B", str(Path(__file__).resolve()),
                        f"{type(case).__name__}.check_base_case"],
                       cwd=home, env=env, check=True, timeout=60)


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

    def test_a_replaced_label_constructor_runs_after_the_labels_were_used(self):
        chart = ChartDataFactory.create_natal_chart_data(natal())
        installed = settings_models.KerykeionLanguageModel
        self.assertEqual(ChartDrawer(chart).language_settings["info"], "Info")

        # A class does not recover from a replaced `__new__`: use another process.
        script = """
from kerykeion import AstrologicalSubjectFactory, ChartDataFactory, ChartDrawer
from kerykeion.schemas.settings_models import KerykeionLanguageModel
subject = AstrologicalSubjectFactory.from_birth_data(
    "Probe", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9, tz_str="Europe/Rome",
    online=False, active_points=["Sun"])
chart = ChartDataFactory.create_natal_chart_data(subject)
ChartDrawer(chart)
def refuse(*_args, **_fields):
    raise RuntimeError("constructor called")
KerykeionLanguageModel.__new__ = staticmethod(refuse)
try:
    ChartDrawer(chart)
except RuntimeError as error:
    print(error)
"""
        done = subprocess.run([sys.executable, "-c", script], capture_output=True, text=True, check=True)
        self.assertEqual(done.stdout.strip(), "constructor called")

        def translated(**fields):
            return installed(**{**fields, "info": "Translated"})

        with patch.object(settings_models, "KerykeionLanguageModel", translated):
            self.assertEqual(ChartDrawer(chart).language_settings["info"], "Translated")

    def test_labels_follow_every_change_of_the_model(self):
        chart = ChartDataFactory.create_natal_chart_data(natal())
        installed = settings_models.KerykeionLanguageModel

        def label():
            return ChartDrawer(chart).language_settings["info"]

        self.assertEqual(label(), "Info")
        with patch.object(installed, "info", property(lambda _self: "Override"), create=True):
            self.assertEqual(label(), "Override")

        @field_validator("info", mode="before")
        def translate(_value):
            return title

        # Same name and module as the installed model.
        translated = create_model(
            "KerykeionLanguageModel", __base__=installed, __module__=installed.__module__,
            __validators__={"translate": translate})
        labels = []
        with patch.object(settings_models, "KerykeionLanguageModel", translated):
            for title in ("First", "Second"):
                labels.append(label())
        self.assertEqual(labels, ["First", "Second"])

    def test_a_validator_installed_during_validation_applies_to_the_next_record(self):
        core_validator = AspectModel.__pydantic_validator__
        calls = []

        class Installing:
            def validate_python(self, *args, **options):
                calls.append(1)

                def refuse(_cls, *_args, **_options):
                    raise RuntimeError("second validator called")

                AspectModel.model_validate = classmethod(refuse)
                return core_validator.validate_python(*args, **options)

        subject = AstrologicalSubjectFactory.from_birth_data(
            "Probe", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
        self.assertNotIn("model_validate", vars(AspectModel))
        try:
            with patch.object(AspectModel, "__pydantic_validator__", Installing()):
                with self.assertRaisesRegex(RuntimeError, "second validator called"):
                    AspectsFactory.single_chart_aspects(subject)
        finally:
            del AspectModel.model_validate
        self.assertEqual(calls, [1])

    def test_a_replaced_core_validator_runs_after_every_calculation(self):
        provider = SeriesEphe()
        core_validator = KerykeionPointModel.__pydantic_validator__

        class Refusing:
            def validate_python(self, *args, **options):
                provider.fail = True
                return core_validator.validate_python(*args, **options)

        with series_provider(provider):
            factory = EphemerisDataFactory(
                datetime(2000, 1, 1), datetime(2000, 1, 2), active_points=["Sun", "Moon"])
            with patch.object(KerykeionPointModel, "__pydantic_validator__", Refusing()):
                self.assertEqual(len(factory.get_ephemeris_data()), 2)

    def test_refinement_in_another_frame_reads_every_probe(self):
        points = ["Sun", "Moon", "Mercury", "Mars"]
        place = {"lng": 12.5, "lat": 41.9, "tz_str": "Europe/Rome", "active_points": points}

        def events(perspective):
            subject = AstrologicalSubjectFactory.from_birth_data(
                "Probe", 1990, 6, 15, 14, 30, online=False, perspective_type=perspective, **place)
            series = EphemerisDataFactory(
                datetime(2026, 1, 1), datetime(2026, 1, 31), perspective_type=perspective, **place)
            factory = TransitsTimeRangeFactory(
                subject, series.get_ephemeris_data_as_astrological_subjects(), active_points=points)
            return factory.get_transit_events(refine_exact_moments=True).events

        for perspective, mask in [
            ("True Geocentric", ephe.FLG_SWIEPH),
            ("Apparent Geocentric", ephe.FLG_SWIEPH | ephe.FLG_HELCTR),
            ("Apparent Geocentric", ephe.FLG_SWIEPH | ephe.FLG_EQUATORIAL),
        ]:
            with self.subTest(perspective=perspective, mask=mask):
                with patch.object(ephe, "FLG_SWIEPH", mask):
                    found = events(perspective)
                    with patch.object(ephe, "calc_ut", side_effect=ephe.calc_ut):
                        self.assertEqual(found, events(perspective))
                self.assertGreater(len(found), 5)

    def test_a_validator_is_looked_up_only_for_records_and_for_each_of_them(self):
        class Refusal:
            def __get__(self, _instance, _owner):
                raise RuntimeError("validator requested")

        subject = natal()
        with patch.object(AspectModel, "model_validate", Refusal()):
            none = AspectsFactory.single_chart_aspects(subject, active_aspects=[])
            self.assertEqual(none.aspects, [])

        many = AstrologicalSubjectFactory.from_birth_data(
            "Probe", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
        installed, calls = AspectModel.model_validate, []

        def first(cls, *args, **options):
            calls.append(1)
            cls.model_validate = classmethod(second)
            return installed(*args, **options)

        def second(_cls, *_args, **_options):
            raise RuntimeError("second validator called")

        with patch.object(AspectModel, "model_validate", classmethod(first)):
            with self.assertRaisesRegex(RuntimeError, "second validator called"):
                AspectsFactory.single_chart_aspects(many)
        self.assertEqual(calls, [1])

    def test_solar_arc_warns_about_a_star_outside_the_catalog(self):
        subject = natal()
        for name, known in [("CustomStar", False), ("Sirius", True)]:
            star = subject.sun.model_copy(update={"name": name})
            imported = subject.model_copy(update={"fixed_stars": [star]})
            with self.assertLogs(level="INFO") as logs:
                logging.getLogger().info("start")
                SolarArcFactory.compute(imported, target_year=2026, compute_aspects=False)
            self.assertEqual("StarNotFound" in " ".join(logs.output), not known)

    def test_a_traced_search_records_the_complete_sequence(self):
        bodies, aspects = [("Venus", 3), ("Mars", 4)], [("conjunction", 0.0)]
        start = 2451545.0
        plain = scan_mundane_aspects(start, start + 400, bodies, aspects, APPARENT_WITH_SPEED)
        with ephemeris_trace():
            traced = scan_mundane_aspects(start, start + 400, bodies, aspects, APPARENT_WITH_SPEED)
            sources = ephe.get_trace_results()
        self.assertEqual(plain, traced)
        self.assertEqual(sorted(sources), [3, 4])

    def series_with_a_replacing_handler(self, logger_name, message, level=None, **options):
        """Replace the point model when the second sample logs `message`."""
        seen = []
        original = KerykeionPointModel.model_validate

        def replacement(*args, **kwargs):
            seen.append(args)
            return original(*args, **kwargs).model_copy(update={"abs_pos": 99.0})

        class ReplaceAtSecondMessage(logging.Handler):
            messages = 0

            def emit(self, record):
                if message in record.getMessage():
                    self.messages += 1
                    if self.messages == 2:
                        KerykeionPointModel.model_validate = replacement

        handler = ReplaceAtSecondMessage()
        logger = logging.getLogger(logger_name)
        previous_level = logger.level
        logger.addHandler(handler)
        if level is not None:
            logger.setLevel(level)
        request = {"lat": 45.0, "lng": 15.6267, "tz_str": "UTC", "start": datetime(2020, 1, 1),
                   "active_points": ["Sun", "Moon"], **options}
        start = request.pop("start")
        try:
            samples = EphemerisDataFactory(
                start, start + timedelta(days=1), **request).get_ephemeris_data()
        finally:
            logger.removeHandler(handler)
            logger.setLevel(previous_level)
            KerykeionPointModel.model_validate = original
        self.assertEqual(handler.messages, 2)
        self.assertEqual(len(samples), 2)
        projected = [point.abs_pos for sample in samples
                     for point in sample["planets"] + sample["houses"]]
        self.assertEqual(len(seen), len(projected))
        self.assertEqual(set(projected), {99.0})

    def test_a_model_replaced_by_a_repeated_message_applies_to_every_sample(self):
        """Every sample is calculated, and logs, before the first is projected."""
        factory = "kerykeion.astrological_subject.factory"
        backend = "kerykeion.ephemeris_backend.backend"
        for name, message, options in (
            (backend, "polar circle", {"lat": 78.2232}),
            (factory, "Ephemeris trace", {"level": logging.DEBUG}),
            (factory, "Unknown Star", {"active_fixed_stars": ["Unknown Star"]}),
        ):
            with self.subTest(message=message):
                self.series_with_a_replacing_handler(name, message, **options)

    def test_model_replacement_outside_base_coverage(self):
        run_with_bundled_base(self)

    def check_base_case(self):
        """Only planetary positions fall back to the analytical model in 1500."""
        self.series_with_a_replacing_handler(
            "kerykeion.astrological_subject.factory", "sect classification",
            start=datetime(1500, 1, 1))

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
        run_with_bundled_base(self)

    def check_base_case(self):
        """No later tier can supply the next sunrise after the Base boundary."""
        stored = ephe.get_body_coverage(0, 2451545.0)
        self.assertIsNotNone(stored)
        self.assertEqual(stored["jd_end"], 2506332.5)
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
