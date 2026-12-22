"""Finite regressions from the deep consumer review, not release acceptance.

Synthetic dispatch and scalar contract evidence only; no backend vectors or
reconstructible residuals are retained. --leb-file exercises explicit lifecycle.
"""
import argparse
import importlib.abc
import sys
import shutil
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from pydantic import ValidationError

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """Never permit an alternate Python astronomy engine during these tests."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, ChartDataFactory, ReportGenerator, _native  # noqa: E402
from kerykeion.charts.drawer import ChartDrawer  # noqa: E402
from kerykeion.schemas.models import CompositeSubjectModel, PlanetReturnModel, SingleChartDataModel, DualChartDataModel  # noqa: E402
from kerykeion.astrological_subject import factory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE")
if LEB_FILE:
    LEB_FILE = str(Path(LEB_FILE).resolve(strict=True))


def birth_input(**changes):
    values = dict(name="Review", year=2024, month=1, day=1, hour=12, minute=0,
                  lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    values.update(changes)
    return values


class DeepReviewRegressions(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        if real_backend() == "libephemeris" and LEB_FILE:
            backend.ephe.select_leb(LEB_FILE)
        else:
            select_real_backend(backend.ephe, analytical=True)

    def assert_default_svg_filename(self, drawer, filename):
        from test_installed_charts import suppress_save_notice
        with tempfile.TemporaryDirectory() as folder, suppress_save_notice():
            self.assertIsNone(drawer.save_svg(output_path=folder))
            self.assertEqual([path.name for path in Path(folder).iterdir()], [filename])

    def test_lot_only_required_prerequisite_failure_is_fatal(self):
        with expect_public_failure(self, KerykeionException):
            AstrologicalSubjectFactory.from_birth_data(**birth_input(
                year=-10000, houses_system_identifier="W", active_points=["Pars_Fortunae"],
            ))


    def test_perspective_warnings_survive_invalid_configuration(self):
        for points, perspective, warning in (
            (["Earth"], "Apparent Geocentric", "center body"),
            (["Mean_North_Lunar_Node"], "unsupported", "geocentric-only"),
            (["Regulus", "Unknown"], "Apparent Geocentric", "redirecting them"),
        ):
            with self.subTest(points=points, perspective=perspective):
                with self.assertLogs(factory.logger, level="WARNING") as records:
                    with expect_public_failure(self, KerykeionException):
                        AstrologicalSubjectFactory.from_birth_data(**birth_input(
                            active_points=points, perspective_type=perspective, zodiac_type="invalid",
                        ))
                self.assertEqual(len(records.records), 1)
                self.assertIn(warning, records.records[0].getMessage())
        with expect_public_failure(self, KerykeionException):
            AstrologicalSubjectFactory.from_birth_data(**birth_input(active_points=[], zodiac_type="invalid"))

    def test_invalid_bce_month_lengths_raise_public_error(self):
        for year, month, day in ((-1, 2, 29), (0, 4, 31)):
            with self.subTest(year=year, month=month, day=day):
                with expect_public_failure(self, KerykeionException):
                    AstrologicalSubjectFactory.from_birth_data(**birth_input(year=year, month=month, day=day))
        backend.ephe.close()
        with expect_public_failure(self, KerykeionException):
            AstrologicalSubjectFactory.from_birth_data(**birth_input(year=0, month=2, day=29))
        self.assertTrue(backend.ephe.is_closed)

    def test_effect_warning_is_observable_alongside_position_failure(self):
        original = backend.ephe.calc_ut
        for error in (_native.NativeCalculationError("backend_failure", "later failure", []),
                      RuntimeError("later unexpected failure")):
            events = []
            def fail_altitude(*args, **kwargs):
                events.append("sect")
                raise RuntimeError("injected horizon refusal")
            def position(day, body, flags):
                if events and body == 0:
                    events.append("later-required")
                    raise error
                return original(day, body, flags)
            def observe(message):
                self.assertIn("injected horizon refusal", message)
                events.append("warning")
            with self.subTest(error=type(error).__name__), \
                 patch.object(backend.ephe, "azalt", side_effect=fail_altitude), \
                 patch.object(backend.ephe, "calc_ut", side_effect=position), \
                 patch.object(factory.logger, "warning", side_effect=observe):
                with self.assertRaises((KerykeionException, RuntimeError)) as caught:
                    AstrologicalSubjectFactory.from_birth_data(**birth_input(
                        houses_system_identifier="W", active_points=["Sun"],
                    ))
            self.assertCountEqual(events, ["sect", "warning", "later-required"])
            self.assertIs(type(caught.exception), KerykeionException)

    def test_return_chart_preserves_canonical_metadata_through_json(self):
        from test_public_return_charts import solar_return
        natal, returned = solar_return()
        returned.name = "Vacation"
        single = ChartDataFactory.create_single_wheel_return_chart_data(returned)
        dual = ChartDataFactory.create_return_chart_data(natal, returned)
        self.assertIs(single.subject, returned)
        self.assertIs(dual.first_subject, natal)
        self.assertIs(dual.second_subject, returned)
        restored_single = SingleChartDataModel.model_validate_json(single.model_dump_json())
        restored_dual = DualChartDataModel.model_validate_json(dual.model_dump_json())
        self.assertIsInstance(restored_single.subject, PlanetReturnModel)
        self.assertIsInstance(restored_dual.second_subject, PlanetReturnModel)
        self.assertEqual(restored_dual.second_subject.return_type, "Solar")
        self.assertIn("Rome - Solar Return 2024", ChartDrawer(restored_dual).generate_svg_string())
        self.assertIn("Solar Return", ChartDrawer(restored_single).generate_svg_string())
        text = ReportGenerator(restored_dual).generate_report()
        self.assertIn("Solar Return Comparison 2024", text)
        self.assertIn("| Return Type", text)

    def test_nullable_return_sect_survives_views_and_json(self):
        from test_public_return_charts import solar_return
        natal, returned = solar_return()
        returned.is_diurnal = None
        returned.name = "Vacation"
        raw = PlanetReturnModel.model_validate_json(returned.model_dump_json())
        self.assertIsNone(raw.is_diurnal)
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("view recalculated astronomy")):
            report = ReportGenerator(raw).generate_report()
            self.assertNotIn("Diurnality", report, "unknown sect must not be displayed as known")
            constructors = (
                lambda: ChartDataFactory.create_single_wheel_return_chart_data(returned),
                lambda: ChartDataFactory.create_return_chart_data(natal, returned),
                lambda: ChartDataFactory.create_natal_chart_data(returned),
                lambda: ChartDataFactory.create_chart_data("Transit", natal, returned),
            )
            for index, construct in enumerate(constructors):
                with self.subTest(view=index):
                    chart = construct()
                    is_dual = isinstance(chart, DualChartDataModel)
                    subject = chart.second_subject if is_dual else chart.subject
                    self.assertIs(subject, returned)
                    model = DualChartDataModel if is_dual else SingleChartDataModel
                    restored = model.model_validate_json(chart.model_dump_json())
                    restored_subject = restored.second_subject if is_dual else restored.subject
                    self.assertIsNone(restored_subject.is_diurnal)
                    self.assertTrue("<svg" in ChartDrawer(restored).generate_svg_string(), "SVG missing")
                    text = ReportGenerator(restored).generate_report()
                    self.assertTrue("| Return Type" in text, "explicit return metadata missing")
                    self.assertEqual(text.count("Diurnality"), int(is_dual),
                                     "only the known natal sect may be displayed")
                    self.assertIsNone(returned.is_diurnal)

    def test_primary_return_in_generic_dual_views_keeps_explicit_kind(self):
        from test_public_return_charts import solar_return
        natal, returned = solar_return()
        returned.name = "Vacation"
        returned.is_diurnal = None
        other_return = returned.model_copy(deep=True)
        other_return.return_type = "Lunar"
        other_return.name = "Second trip"
        for kind, second in (("Synastry", natal), ("Transit", natal),
                             ("Transit", other_return)):
            with self.subTest(kind=kind, second_return=isinstance(second, PlanetReturnModel)), \
                 patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("view recalculated astronomy")):
                chart = ChartDataFactory.create_chart_data(kind, returned, second)
                self.assertIs(chart.first_subject, returned)
                self.assertIs(chart.second_subject, second)
                restored = DualChartDataModel.model_validate_json(chart.model_dump_json())
                self.assertIsInstance(restored.first_subject, PlanetReturnModel)
                self.assertIsNone(restored.first_subject.is_diurnal)
                text = ReportGenerator(restored).generate_report()
                self.assertEqual(text.count("| Return Type"), 2 if isinstance(second, PlanetReturnModel) else 1)
                self.assertEqual(sum(line.lstrip().startswith("| Date ") for line in text.splitlines()),
                                 0 if isinstance(second, PlanetReturnModel) else 1)
                self.assertIn("Solar", text)
                if isinstance(second, PlanetReturnModel):
                    self.assertIn("Lunar", text)
                self.assertTrue("<svg" in ChartDrawer(restored).generate_svg_string(), "SVG missing")

    def test_horizon_pair_and_transit_failures_degrade_independently(self):
        from zoneinfo import ZoneInfo
        from kerykeion import MoonPhaseDetailsFactory
        from kerykeion.sun_times.utils import compute_sun_events

        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        for pair_fails, transit_fails in ((False, True), (True, False)):
            calls = []
            def raw(jd, body, mask, geopos, **kwargs):
                calls.append((body, mask))
                if mask == 4 and transit_fails:
                    raise RuntimeError("injected transit failure")
                if mask == 1 and pair_fails:
                    raise RuntimeError("injected pair failure")
                return 0, (jd + {1: 0.25, 4: 0.5, 2: 0.75}[mask],) + (0.0,) * 9

            with self.subTest(pair_fails=pair_fails), patch.object(backend.ephe, "rise_trans", side_effect=raw):
                expected = (not pair_fails, not pair_fails, not transit_fails)
                sun_calls = [(0, 1)] + ([] if pair_fails else [(0, 2)]) + [(0, 4)]
                moon_calls = [(1, 1)] + ([] if pair_fails else [(1, 2)])
                overview = MoonPhaseDetailsFactory.from_subject(subject)
                self.assertEqual(tuple(value is not None for value in (
                    overview.sun.sunrise, overview.sun.sunset, overview.sun.solar_noon,
                )), expected)
                self.assertEqual(tuple(value is not None for value in (
                    overview.moon.moonrise, overview.moon.moonset,
                )), (not pair_fails, not pair_fails))
                self.assertEqual([call for call in calls if call[0] == 0], sun_calls)
                self.assertEqual([call for call in calls if call[0] == 1], moon_calls)
                calls.clear()
                latitude = 80.0 if pair_fails else 41.9
                events = compute_sun_events(2024, 1, 1, latitude, 12.5, ZoneInfo("Europe/Rome"))
                self.assertEqual(tuple(value is not None for value in (
                    events.sunrise, events.sunset, events.solar_noon,
                )), expected)
                self.assertEqual(calls, sun_calls)

    def test_native_horizon_primitives_keep_combined_results_and_validation(self):
        sources = [real_backend()]
        if real_backend() == "swisseph" and LEB_FILE:
            sources.append("libephemeris")
        for source in sources:
            with self.subTest(source=source):
                if source == "libephemeris" and LEB_FILE:
                    backend.ephe.select_leb(LEB_FILE)
                else:
                    select_real_backend(backend.ephe, analytical=True)
                args = (2460310.5, 0, 41.9, 12.5)
                combined = backend.ephe.rise_set(*args)
                pair = backend.ephe.rise_set(*args, include_transit=False)
                transit = backend.ephe.meridian_transit(*args)
                self.assertEqual((pair["rise_jd"], pair["set_jd"]),
                                 (combined["rise_jd"], combined["set_jd"]))
                self.assertIsNone(pair["transit_jd"])
                self.assertEqual(transit, combined["transit_jd"])
                for request in ((float("nan"), 0, 0.0, 0.0),
                                (2460310.5, 0, 91.0, 0.0),
                                (2460310.5, 99999, 0.0, 0.0)):
                    for operation in (backend.ephe.rise_set, backend.ephe.meridian_transit):
                        with expect_public_failure(self, _native.NativeCalculationError):
                            operation(*request)

    def test_drawer_reads_live_names_without_recomputing_analysis(self):
        first = AstrologicalSubjectFactory.from_birth_data(**birth_input(name="Original"))
        second = AstrologicalSubjectFactory.from_birth_data(**birth_input(name="Partner", day=2))
        chart = ChartDataFactory.create_chart_data("Transit", first, second)
        drawer = ChartDrawer(chart, style="classic")
        cached_aspects = drawer.aspects_list
        first.name = "LIVE_PRIMARY_NAME"
        second.name = "LIVE_SECONDARY_NAME"
        # Source keeps its captured subject references even if chart data replaces them.
        chart.first_subject = first.model_copy(update={"name": "REPLACEMENT_NOT_CAPTURED"})
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("astronomy recalculated")):
            svg = drawer.generate_svg_string()
        self.assertTrue("LIVE_PRIMARY_NAME" in svg, "live primary name absent")
        self.assertIs(drawer.first_obj, first)
        self.assertIs(drawer.second_obj, second)
        self.assertEqual(drawer.second_obj.name, "LIVE_SECONDARY_NAME")
        # Transit uses a role label for the outer wheel, not its subject name.
        synastry = ChartDrawer(ChartDataFactory.create_synastry_chart_data(first, second), style="classic")
        second.name = "UPDATED_LIVE_PARTNER"
        self.assertTrue("UPDATED_LIVE_PARTNER" in synastry.generate_svg_string(), "live partner name absent")
        self.assertFalse("REPLACEMENT_NOT_CAPTURED" in svg, "captured reference replaced")
        self.assert_default_svg_filename(drawer, "LIVE_PRIMARY_NAME - Transit Chart - Classic.svg")
        self.assertIs(drawer.aspects_list, cached_aspects)

    def test_drawer_reads_live_display_metadata_without_recomputing_analysis(self):
        first = AstrologicalSubjectFactory.from_birth_data(**birth_input(name="Original"))
        second = AstrologicalSubjectFactory.from_birth_data(**birth_input(name="Partner", day=2))
        natal_drawer = ChartDrawer(ChartDataFactory.create_natal_chart_data(first), style="classic")
        transit_drawer = ChartDrawer(ChartDataFactory.create_chart_data("Transit", first, second), style="classic")
        cached_aspects = natal_drawer.aspects_list
        first.city = "LIVE_CITY_XQZ"
        first.nation = "LIVE_NATION_XQZ"
        first.iso_formatted_local_datetime = "2000-12-31T23:59:00+01:00"
        first.day_of_week = "Sunday"
        second.city = "LIVE_PARTNER_CITY"
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("astronomy recalculated")):
            svg = natal_drawer.generate_svg_string()
            transit_drawer.generate_svg_string()
        for token in ("LIVE_CITY_XQZ", "LIVE_NATION_XQZ", "Sunday", "2000"):
            self.assertIn(token, svg, f"live display metadata {token!r} absent")
        self.assertEqual(natal_drawer.first_obj.city, "LIVE_CITY_XQZ")
        self.assertEqual(natal_drawer.first_obj.nation, "LIVE_NATION_XQZ")
        self.assertEqual(natal_drawer.first_obj.day_of_week, "Sunday")
        self.assertIs(natal_drawer.aspects_list, cached_aspects)
        # Rendering retains the canonical subjects and precomputed analysis.
        self.assertIs(natal_drawer.first_obj, first)
        self.assert_default_svg_filename(natal_drawer, "Original - Natal Chart - Classic.svg")
        self.assertIs(transit_drawer.first_obj, first)
        self.assertIs(transit_drawer.second_obj, second)
        self.assertEqual(transit_drawer.second_obj.city, "LIVE_PARTNER_CITY")
        self.assertEqual(transit_drawer.first_obj.city, "LIVE_CITY_XQZ")

    def test_drawer_reads_live_composite_parent_metadata(self):
        from test_public_composite import composite_model
        composite = composite_model()
        drawer = ChartDrawer(ChartDataFactory.create_composite_chart_data(composite), style="classic")
        new_iso = "2000-12-31T23:59:00+01:00"
        composite.first_subject.city = "LIVE_PARENT_CITY"
        composite.first_subject.iso_formatted_local_datetime = new_iso
        svg = drawer.generate_svg_string()
        self.assertIs(drawer.first_obj, composite)
        nested = drawer.first_obj.first_subject
        self.assertIs(nested, composite.first_subject)
        self.assertEqual(nested.city, "LIVE_PARENT_CITY")
        self.assertEqual(nested.iso_formatted_local_datetime, new_iso)
        self.assertIn("2000", svg, "live composite parent datetime absent")

    def test_drawer_reads_live_lunar_and_houses_without_recomputing_analysis(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input(name="Original"))
        drawer = ChartDrawer(ChartDataFactory.create_natal_chart_data(subject), style="classic")
        cached_aspects = drawer.aspects_list
        cached_sun = subject.sun
        subject.first_house.abs_pos = (subject.first_house.abs_pos + 13.25) % 360.0
        subject.first_house.position = subject.first_house.abs_pos % 30.0
        if subject.lunar_phase is not None:
            subject.lunar_phase.moon_phase_name = "Full Moon"
            subject.lunar_phase.degrees_between_s_m = 180.0
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("astronomy recalculated")):
            svg = drawer.generate_svg_string()
        self.assertIs(drawer.first_obj, subject)
        self.assertAlmostEqual(drawer.first_obj.first_house.abs_pos, subject.first_house.abs_pos)
        if subject.lunar_phase is not None:
            self.assertEqual(drawer.first_obj.lunar_phase.moon_phase_name, "Full Moon")
            self.assertIn("Full Moon", svg, "live lunar phase absent")
        self.assertIs(drawer.aspects_list, cached_aspects)
        self.assertIs(drawer.first_obj.sun, cached_sun, "wheel point references must stay pinned")
        self.assertIs(drawer.first_obj.first_house, subject.first_house)

    def test_drawer_reads_live_zodiac_sidereal_perspective_without_recomputing_analysis(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input(name="Original"))
        drawer = ChartDrawer(
            ChartDataFactory.create_natal_chart_data(subject),
            style="classic", show_ayanamsa_value=True,
        )
        cached_aspects = drawer.aspects_list
        cached_sun = subject.sun
        subject.zodiac_type = "Sidereal"
        subject.sidereal_mode = "LAHIRI"
        subject.perspective_type = "True Geocentric"
        subject.ayanamsa_value = 24.123
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("astronomy recalculated")):
            svg = drawer.generate_svg_string()
        self.assertEqual(drawer.first_obj.zodiac_type, "Sidereal")
        self.assertEqual(drawer.first_obj.sidereal_mode, "LAHIRI")
        self.assertEqual(drawer.first_obj.perspective_type, "True Geocentric")
        self.assertAlmostEqual(drawer.first_obj.ayanamsa_value, 24.123)
        self.assertIn("Ayanamsa: Lahiri", svg, "live sidereal zodiac line absent")
        self.assertIn("Perspective: True Geocentric", svg, "live perspective line absent")
        self.assertIs(drawer.aspects_list, cached_aspects)
        self.assertIs(drawer.first_obj.sun, cached_sun, "wheel point references must stay pinned")
        self.assertIs(drawer.chart_data.subject, subject)

    def test_drawer_reads_live_gauquelin_cusps_without_recomputing_points(self):
        subject = AstrologicalSubjectFactory.from_birth_data(
            **birth_input(name="Gauquelin", calculate_gauquelin=True))
        self.assertIsNotNone(subject.gauquelin_sector_cusps)
        drawer = ChartDrawer(ChartDataFactory.create_natal_chart_data(subject), style="classic")
        cached_aspects = drawer.aspects_list
        cached_sun = subject.sun
        shifted = [(cusp + 7.5) % 360.0 for cusp in subject.gauquelin_sector_cusps]
        subject.gauquelin_sector_cusps = shifted
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("astronomy recalculated")):
            svg = drawer.generate_svg_string()
        self.assertEqual(drawer.first_obj.gauquelin_sector_cusps, shifted)
        self.assertTrue("<svg" in svg, "SVG missing")
        self.assertIs(drawer.aspects_list, cached_aspects)
        self.assertIs(drawer.first_obj.sun, cached_sun, "wheel point references must stay pinned")
        self.assertIs(drawer.first_obj, subject)

    def test_complete_custom_language_pack_renders_own_labels(self):
        from copy import deepcopy
        from kerykeion.settings.translation_strings import LANGUAGE_SETTINGS
        pack = deepcopy(LANGUAGE_SETTINGS["EN"])
        pack["birth_chart"] = "CUSTOM_NATAL_LABEL"
        chart = ChartDataFactory.create_natal_chart_data(
            AstrologicalSubjectFactory.from_birth_data(**birth_input()))
        drawer = ChartDrawer(chart, chart_language="XX", language_pack=pack)
        self.assertEqual(drawer.chart_language, "XX")
        self.assertTrue("CUSTOM_NATAL_LABEL" in drawer.generate_svg_string(), "custom label absent")
        # Pinned _load_language_settings calls KerykeionLanguageModel(**base_data)
        # directly: its canonical framework ValidationError is not converted.
        with expect_public_failure(self, ValidationError):
            ChartDrawer(chart, chart_language="XX", language_pack={"birth_chart": "INCOMPLETE"}).generate_svg_string()

    def test_generic_natal_and_transit_accept_return_subjects(self):
        from test_public_return_charts import solar_return
        natal, returned = solar_return()
        returned.name = "Vacation"
        single = ChartDataFactory.create_natal_chart_data(returned)
        dual = ChartDataFactory.create_chart_data("Transit", natal, returned)
        self.assertIs(single.subject, returned)
        self.assertIs(dual.second_subject, returned)
        restored = SingleChartDataModel.model_validate_json(single.model_dump_json())
        self.assertEqual(restored.subject.return_type, "Solar")
        self.assertTrue("<svg" in ChartDrawer(restored).generate_svg_string(), "SVG missing")
        text = ReportGenerator(restored).generate_report()
        self.assertIn("| Return Type", text)
        self.assertFalse(any(line.lstrip().startswith("| Date ") for line in text.splitlines()))
        self.assertTrue("<svg" in ChartDrawer(dual).generate_svg_string(), "SVG missing")

    def test_composite_chart_preserves_parents_through_json(self):
        from test_public_composite import composite_model
        composite = composite_model()
        chart = ChartDataFactory.create_composite_chart_data(composite)
        self.assertIs(chart.subject, composite)
        self.assertIsNone(chart.subject.is_diurnal)
        restored = SingleChartDataModel.model_validate_json(chart.model_dump_json())
        self.assertIsInstance(restored.subject, CompositeSubjectModel)
        self.assertEqual(restored.subject.first_subject.name, "Rome")
        self.assertEqual(restored.subject.second_subject.name, "Paris")
        svg = ChartDrawer(restored).generate_svg_string()
        self.assertIn("<svg", svg)
        self.assertIn("Rome", svg)
        self.assertIn("Paris", svg)

    def test_generic_natal_accepts_composite_without_parent_fillers(self):
        from test_public_composite import composite_model
        composite = composite_model()
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("view recalculated astronomy")):
            chart = ChartDataFactory.create_chart_data("Natal", composite)
            natal = ChartDataFactory.create_natal_chart_data(composite)
            reference = ChartDataFactory.create_composite_chart_data(composite)
        for candidate in (chart, natal):
            self.assertIs(candidate.subject, composite)
            self.assertEqual(candidate.chart_type, "Natal")
        self.assertEqual(chart.model_dump(), natal.model_dump())
        # Same midpoint wheel analysis as the composite convenience; only the
        # chart-type label differs. No parent dates or sect are invented: the
        # midpoint composite carries no single sky (is_diurnal None).
        for field in ("aspects", "element_distribution", "quality_distribution",
                      "angularities", "stelliums", "active_points", "active_aspects"):
            self.assertEqual(getattr(chart, field), getattr(reference, field))
        self.assertIsNone(composite.is_diurnal)
        restored = SingleChartDataModel.model_validate_json(chart.model_dump_json())
        self.assertIsInstance(restored.subject, CompositeSubjectModel)
        self.assertEqual(restored.subject.first_subject.name, "Rome")
        self.assertEqual(restored.subject.second_subject.name, "Paris")
        # The pinned Natal INFO branch formats its subject's optional date;
        # it does not substitute the Composite parents' civil metadata.
        with expect_public_failure(self, AttributeError):
            ChartDrawer(restored).generate_svg_string()
        text = ReportGenerator(restored).generate_report()
        self.assertIn("Rome and Paris Composite Chart", text)

    def test_natal_report_does_not_infer_return_from_name(self):
        for name in ("Alice Solar Return", "Alice Lunar Return"):
            with self.subTest(name=name):
                text = ReportGenerator(AstrologicalSubjectFactory.from_birth_data(**birth_input(name=name))).generate_report()
                self.assertNotIn("| Return Type", text)
                self.assertTrue(any(line.lstrip().startswith("| Date ") for line in text.splitlines()))
                self.assertTrue(any(line.lstrip().startswith("| Time ") for line in text.splitlines()))
        from test_public_report import solar_return
        returned = solar_return()
        returned.name = "Vacation"
        text = ReportGenerator(returned).generate_report()
        self.assertIn("| Return Type", text)
        self.assertFalse(any(line.lstrip().startswith("| Date ") for line in text.splitlines()))

    def test_computed_horizontal_overflow_is_refused(self):
        from kerykeion.moon_phase_details.utils import equatorial_to_horizontal

        with expect_public_failure(self, OverflowError):
            equatorial_to_horizontal(0.0, 0.0, 1e308, 0.0, 0.0)

    def test_direct_dispatch_forwards_resolved_sidereal_mode(self):
        from compatibility_paths import SWISS_DIR

        backend.ephe.set_ephe_path(SWISS_DIR)
        calls = (
            ("calc_ut", (2451545.0, 0)),
            ("houses_ring", (2451545.0, 41.9, 12.5)),
            ("star", (2451545.0, "Regulus")),
            ("solar_crossing", (2451545.0, 120.0)),
            ("lunar_crossing", (2451545.0, 120.0)),
            ("heliocentric_crossing", (2451545.0, 2, 120.0)),
        )
        for method, args in calls:
            with self.subTest(method=method):
                call = getattr(backend.ephe, method)
                if real_backend() == "libephemeris" and method.endswith("_crossing"):
                    for sidereal_mode in ("FAGAN_BRADLEY", ""):
                        with expect_public_failure(self, _native.NativeCalculationError):
                            call(*args, zodiac_type="Sidereal", sidereal_mode=sidereal_mode)
                    self.assertIs(type(call(*args, zodiac_type="Tropical")), float)
                    continue
                named = call(*args, zodiac_type="Sidereal", sidereal_mode="FAGAN_BRADLEY")
                empty = call(*args, zodiac_type="Sidereal", sidereal_mode="")
                self.assertEqual(empty, named)
                self.assertNotEqual(empty, call(*args, zodiac_type="Tropical"))


    def test_implicit_defaults_warn_like_explicit_defaults(self):
        from kerykeion.settings.config_constants import DEFAULT_ACTIVE_POINTS
        records = []
        for points in (None, list(DEFAULT_ACTIVE_POINTS)):
            with self.assertLogs(factory.logger, level="WARNING") as logs:
                with expect_public_failure(self, KerykeionException):
                    AstrologicalSubjectFactory.from_birth_data(**birth_input(
                        active_points=points, perspective_type="Heliocentric", zodiac_type="invalid",
                    ))
            records.append([entry.getMessage() for entry in logs.records])
        self.assertEqual(records[0], records[1])
        self.assertEqual(len(records[0]), 2)
        self.assertIn("center body", records[0][0])
        self.assertIn("geocentric-only", records[0][1])


    def test_warning_handler_native_and_closed_errors_keep_identity(self):
        for error in (backend.EpheSessionClosedError("handler closed refusal"),
                      _native.NativeCalculationError("backend_failure", "handler failure", [])):
            events = []
            original = backend.ephe.calc_ut
            def position(day, body, flags):
                self.assertNotIn("warning", events, "required position ran after the handler refused")
                return original(day, body, flags)
            def fail_altitude(*args, **kwargs):
                events.append("effect")
                raise RuntimeError("injected horizon refusal")
            def refuse(message):
                self.assertIn("injected horizon refusal", message)
                events.append("warning")
                raise error
            with self.subTest(error=type(error).__name__), \
                 patch.object(backend.ephe, "azalt", side_effect=fail_altitude), \
                 patch.object(backend.ephe, "calc_ut", side_effect=position), \
                 patch.object(factory.logger, "warning", side_effect=refuse):
                with self.assertRaises(BaseException) as caught:
                    AstrologicalSubjectFactory.from_birth_data(**birth_input())
            self.assertIs(caught.exception, error)
            self.assertEqual(events, ["effect", "warning"])

    def test_native_warning_handler_specific_errors_keep_identity(self):
        for error in (backend.EpheSessionClosedError("native handler closed refusal"),
                      _native.NativeCalculationError("backend_failure", "native handler failure", [])):
            with self.subTest(error=type(error).__name__), \
                 patch.object(factory.logger, "warning", side_effect=error):
                with self.assertRaises(BaseException) as caught:
                    AstrologicalSubjectFactory.from_birth_data(**birth_input(
                        year=-10000, houses_system_identifier="W", active_points=["Sun"]))
                self.assertIs(caught.exception, error)

    def test_invalid_sidereal_mode_leaves_no_active_session(self):
        with expect_public_failure(self, ValueError):
            with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="Definitely_Not_A_Mode"):
                pass
        self.assertIsNone(backend.ephe.current_config)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode=""):
            empty = backend.ephe.calc_ut(2451545.0, 0)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="FAGAN_BRADLEY"):
            explicit = backend.ephe.calc_ut(2451545.0, 0)
        self.assertEqual(empty, explicit)

    def test_reopen_is_noop_for_open_owner(self):
        position = backend.ephe.calc_ut(2451545.0, 0)
        identity = backend.ephe.data_identity()
        backend.ephe.reopen()
        self.assertFalse(backend.ephe.is_closed)
        self.assertEqual(backend.ephe.data_identity(), identity)
        self.assertEqual(backend.ephe.calc_ut(2451545.0, 0), position)


    def test_failed_owner_teardown_is_atomic(self):
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            before = backend.ephe.calc_ut(2451545.0, 0)
            identity = backend.ephe.data_identity()
            with expect_public_failure(self, RuntimeError):
                backend.ephe.close()
            self.assertFalse(backend.ephe.is_closed)
            self.assertEqual(backend.ephe.data_identity(), identity)
            self.assertEqual(backend.ephe.calc_ut(2451545.0, 0), before)
        self.assertIsNone(backend.ephe.current_config)


    def test_pathlike_uses_filesystem_path_and_failed_reopen_stays_closed(self):
        if LEB_FILE is None:
            self.skipTest("supply --leb-file")
        with tempfile.TemporaryDirectory() as folder:
            image = Path(folder) / Path(LEB_FILE).name
            shutil.copyfile(LEB_FILE, image)
            class Asset:
                def __fspath__(self):
                    return str(image)
                def __str__(self):
                    raise AssertionError("display spelling must not be consulted")
            backend.ephe.select_leb(Asset())
            position = backend.ephe.calc_ut(2451545.0, 0)
            identity = backend.ephe.data_identity()
            backend.ephe.close()
            image.unlink()
            with expect_public_failure(self, _native.NativeCalculationError):
                backend.ephe.reopen()
            self.assertTrue(backend.ephe.is_closed)
            with expect_public_failure(self, backend.EpheSessionClosedError):
                backend.ephe.data_identity()
            shutil.copyfile(LEB_FILE, image)
            backend.ephe.reopen()
            self.assertEqual(backend.ephe.calc_ut(2451545.0, 0), position)
            self.assertEqual(backend.ephe.data_identity(), identity)


    def test_reentrant_lifecycle_mutation_refused_before_detachment(self):
        original = backend.ephe.calc_ut
        attempted = []
        def position(day, body, flags):
            if not attempted:
                select = (backend.ephe.select_analytical if real_backend() == "swisseph" else
                          lambda: backend.ephe.select_leb(LEB_FILE))
                for change in (backend.ephe.close, backend.ephe.reopen, select):
                    with expect_public_failure(self, RuntimeError):
                        change()
                    attempted.append(change)
            return original(day, body, flags)
        with backend.ephemeris_session(zodiac_type="Tropical"):
            with expect_public_failure(self, RuntimeError):
                AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with patch.object(backend.ephe, "calc_ut", side_effect=position):
            result = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertIsNotNone(result.sun)
        self.assertEqual(len(attempted), 3)
        self.assertFalse(backend.ephe.is_closed)
        self.assertIsNone(backend.ephe.current_config)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--leb-file")
    args, rest = parser.parse_known_args()
    if args.leb_file:
        LEB_FILE = str(Path(args.leb_file).resolve(strict=True))
    unittest.main(argv=[sys.argv[0], *rest])
