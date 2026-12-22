"""Public ephemeris series, transit events and refinement on the selected engine."""

import argparse
import importlib.abc
import inspect
import sys
import unittest
from datetime import datetime, timedelta
from pathlib import Path

from pydantic import ValidationError
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend
from failures import expect_public_failure


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
from kerykeion import (  # noqa: E402
    AstrologicalSubjectFactory,
    EphemerisDataFactory,
    TransitsTimeRangeFactory,
)
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.transits.factory import (  # noqa: E402
    TransitEventModel,
    TransitEventsTimeRangeModel,
    TransitMomentModel,
    TransitsTimeRangeModel,
)

LEB_FILE = str(DEFAULT_LEB_FILE)


def leb_available():
    return Path(LEB_FILE).is_file()


def rome_natal(active_points=None):
    """Finite ordinary offline natal; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
        active_points=list(active_points) if active_points is not None else None,
    )


class PublicTransitTests(unittest.TestCase):
    """Public ephemeris-data/transit ingress preserves the pinned contract."""

    def setUp(self):
        select_real_backend(backend.ephe)
        self.addCleanup(select_real_backend, backend.ephe)

    def test_export_surface_and_signatures(self):
        import kerykeion.ephemeris_data
        import kerykeion.transits
        self.assertIs(kerykeion.EphemerisDataFactory, EphemerisDataFactory)
        self.assertIs(kerykeion.TransitsTimeRangeFactory, TransitsTimeRangeFactory)
        self.assertEqual(
            list(kerykeion.ephemeris_data.__all__), ["EphemerisDataFactory"],
        )
        self.assertEqual(
            list(kerykeion.transits.__all__), ["TransitsTimeRangeFactory"],
        )
        self.assertIn("EphemerisDataFactory", kerykeion.__all__)
        self.assertIn("TransitsTimeRangeFactory", kerykeion.__all__)
        params = inspect.signature(EphemerisDataFactory.__init__).parameters
        self.assertEqual(params["step_type"].default, "days")
        self.assertEqual(params["step"].default, 1)
        self.assertEqual(params["tz_str"].default, "Etc/UTC")
        params = inspect.signature(TransitsTimeRangeFactory.__init__).parameters
        self.assertIsNone(params["active_points"].default)
        self.assertIsNone(params["active_aspects"].default)
        self.assertIsNone(params["settings_file"].default)
        self.assertIsNone(params["axis_orb_limit"].default)

    def test_ephemeris_daily_series_shapes(self):
        start = datetime(2026, 1, 1)
        end = datetime(2026, 1, 3)
        factory = EphemerisDataFactory(start, end)
        subjects = factory.get_ephemeris_data_as_astrological_subjects()
        self.assertEqual(len(subjects), 3)
        self.assertEqual(len(factory.dates_list), 3)
        stamps = [s.iso_formatted_utc_datetime for s in subjects]
        self.assertEqual(stamps, sorted(stamps))
        rows = factory.get_ephemeris_data()
        self.assertEqual(len(rows), 3)
        for row in rows:
            self.assertIn("date", row)
            self.assertTrue(row["planets"])
            self.assertTrue(row["houses"])
            # Always-present warning/fallback keys since 6.0.0a75.
            self.assertIn("ephemeris_warnings", row)
            self.assertIn("polar_house_fallbacks", row)
            # Optional stars key stays absent unless requested.
            self.assertNotIn("fixed_stars", row)
        models = factory.get_ephemeris_data(as_model=True)
        self.assertEqual(len(models), 3)
        self.assertTrue(all(hasattr(m, "date") for m in models))

    def test_ephemeris_validation_errors(self):
        start = datetime(2026, 1, 1)
        end = datetime(2026, 1, 3)
        with expect_public_failure(self, ValueError):
            EphemerisDataFactory(start, end, step=0)
        with expect_public_failure(self, ValueError):
            EphemerisDataFactory(start, end, step_type="weeks")
        with expect_public_failure(self, ValueError):
            EphemerisDataFactory(end, start)
        with expect_public_failure(self, ValueError):
            EphemerisDataFactory(start, end + timedelta(days=30), max_days=2)

    def test_transit_moments_wire_dual_chart_path(self):
        natal = rome_natal(active_points=["Sun", "Moon"])
        series = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 1, 12),
            step_type="hours", step=12,
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        factory = TransitsTimeRangeFactory(
            natal, series, active_points=["Sun", "Moon"],
        )
        result = factory.get_transit_moments()
        self.assertIsInstance(result, TransitsTimeRangeModel)
        self.assertIs(result.subject, natal)
        self.assertEqual(len(result.transits), len(series))
        self.assertEqual(
            result.dates, [s.iso_formatted_utc_datetime for s in series],
        )
        for moment in result.transits:
            self.assertIsInstance(moment, TransitMomentModel)
            self.assertIsNone(moment.subject)
        # Same dual-chart aspects the aspects factory reports directly.
        from kerykeion.aspects import AspectsFactory
        expected = AspectsFactory.dual_chart_aspects(
            series[0], natal, active_points=["Sun", "Moon"],
        ).aspects
        self.assertEqual(
            [(a.p1_name, a.p2_name, a.aspect) for a in result.transits[0].aspects],
            [(a.p1_name, a.p2_name, a.aspect) for a in expected],
        )
        carried = factory.get_transit_moments(include_subjects=True)
        self.assertIs(carried.transits[0].subject, series[0])

    def test_moon_sun_conjunction_found_in_month(self):
        # The Moon laps the Sun every ~27.3 days, so a 30-day series sampled
        # at 6 hours (below the ~10.9-hour in-orb window of the tight 3°
        # predictive orb) always catches the conjunction.
        natal = rome_natal(active_points=["Sun", "Moon"])
        series = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 31),
            step_type="hours", step=6,
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        result = TransitsTimeRangeFactory(
            natal, series, active_points=["Sun", "Moon"],
        ).get_transit_moments()
        hits = [
            moment for moment in result.transits
            for aspect in moment.aspects
            if {aspect.p1_name, aspect.p2_name} == {"Sun", "Moon"}
            and aspect.aspect == "conjunction"
        ]
        self.assertTrue(hits, "expected a Moon-Sun conjunction within 30 days")

    def test_transit_events_shape_and_ordering(self):
        natal = rome_natal(active_points=["Sun", "Moon"])
        series = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 31),
            step_type="hours", step=6,
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        events = TransitsTimeRangeFactory(
            natal, series, active_points=["Sun", "Moon"],
        ).get_transit_events()
        self.assertIsInstance(events, TransitEventsTimeRangeModel)
        self.assertIs(events.subject, natal)
        self.assertTrue(events.events)
        keys = [e.exact_moment for e in events.events]
        self.assertEqual(keys, sorted(keys))
        for event in events.events:
            self.assertIsInstance(event, TransitEventModel)
            self.assertTrue(event.p1_name)
            self.assertTrue(event.p2_name)
            self.assertTrue(event.aspect)
        # Truncated edges report None rather than a fabricated boundary:
        # every populated edge is a sampled instant inside the range.
        bounds = [s.iso_formatted_utc_datetime for s in series]
        for event in events.events:
            for edge in (event.applying_start, event.separating_end):
                if edge is not None:
                    self.assertTrue(bounds[0] <= edge <= bounds[-1])

    def test_refinement_keeps_coarse_values_honest(self):
        natal = rome_natal(active_points=["Sun", "Moon"])
        series = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 31),
            step_type="hours", step=6,
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        factory = TransitsTimeRangeFactory(
            natal, series, active_points=["Sun", "Moon"],
        )
        coarse = factory.get_transit_events()
        refined = factory.get_transit_events(refine_exact_moments=True)
        self.assertEqual(len(refined.events), len(coarse.events))
        coarse_by_key = {
            (e.p1_name, e.p2_name, e.aspect, e.exact_moment): e for e in coarse.events
        }
        bounds = [s.iso_formatted_utc_datetime for s in series]
        for event in refined.events:
            self.assertTrue(bounds[0] <= event.exact_moment <= bounds[-1])
            partner = coarse_by_key.get(
                (event.p1_name, event.p2_name, event.aspect, event.exact_moment),
            )
            if partner is not None:
                self.assertLessEqual(event.min_orb, partner.min_orb + 1e-9)

    def test_frame_mismatch_warns(self):
        natal = rome_natal(active_points=["Sun", "Moon"])
        tropical = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 2),
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        sidereal = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 2),
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            zodiac_type="Sidereal", sidereal_mode="LAHIRI",
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        with self.assertNoLogs(level="WARNING"):
            TransitsTimeRangeFactory(natal, tropical, active_points=["Sun", "Moon"])
        with self.assertLogs(level="WARNING") as caught:
            TransitsTimeRangeFactory(natal, sidereal, active_points=["Sun", "Moon"])
        self.assertTrue(
            any("different calculation" in message for message in caught.output),
        )

    def test_axis_orb_limit_and_constructor_contracts(self):
        natal = rome_natal(active_points=["Sun", "Moon"])
        series = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 2),
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        with expect_public_failure(self, KerykeionException):
            TransitsTimeRangeFactory(natal, series, axis_orb_limit=0.0)
        with expect_public_failure(self, KerykeionException):
            TransitsTimeRangeFactory(natal, series, axis_orb_limit=float("nan"))
        factory = TransitsTimeRangeFactory(natal, series, axis_orb_limit=1.5)
        self.assertEqual(factory.axis_orb_limit, 1.5)
        self.assertIsNone(factory.settings_file)

    def test_leb_selection_serves(self):
        if not leb_available():
            self.skipTest("no approved LEB data installed")
        backend.ephe.select_leb(LEB_FILE)
        natal = rome_natal(active_points=["Sun", "Moon"])
        series = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 3),
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        result = TransitsTimeRangeFactory(
            natal, series, active_points=["Sun", "Moon"],
        ).get_transit_moments()
        self.assertEqual(backend.ephe.selected_backend, "leb")
        self.assertEqual(len(result.transits), len(series))

    def test_models_are_mutable_canonical(self):
        natal = rome_natal(active_points=["Sun", "Moon"])
        series = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 2),
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        result = TransitsTimeRangeFactory(
            natal, series, active_points=["Sun", "Moon"],
        ).get_transit_moments()
        self.assertTrue(result.transits)
        moment = result.transits[0]
        moment.date = moment.date
        with expect_public_failure(self, ValidationError):
            TransitMomentModel(date=moment.date)
        self.assertEqual(natal.name, "Rome")
        month = EphemerisDataFactory(
            datetime(2026, 1, 1), datetime(2026, 1, 31),
            step_type="hours", step=6,
            lat=natal.lat, lng=natal.lng, tz_str=natal.tz_str,
            active_points=["Sun", "Moon"],
        ).get_ephemeris_data_as_astrological_subjects()
        events = TransitsTimeRangeFactory(
            natal, month, active_points=["Sun", "Moon"],
        ).get_transit_events()
        self.assertTrue(events.events)
        event = events.events[0]
        event.min_orb = event.min_orb
        with expect_public_failure(self, ValidationError):
            TransitEventModel(p1_name=event.p1_name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--leb-file", default=LEB_FILE)
    args, remaining = parser.parse_known_args()
    LEB_FILE = args.leb_file
    unittest.main(argv=[sys.argv[0], *remaining], verbosity=2)
