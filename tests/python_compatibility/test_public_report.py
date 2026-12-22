"""Installed public report checks.

Exercises the public ``ReportGenerator`` ingress (constructor dispatch,
``generate_report`` / ``print_report``) through the installed wheel: raw
natal/composite/return subjects and single/dual chart data render to ASCII
reports through the native renderer, per-call aspect options override the
construction defaults, unsupported models raise the source's ``TypeError``
and technique results render through shared native policies. No Python astronomy
engine is imported; rendering reads
already-computed models, which is not default LibEphemeris parity.
"""

import contextlib
import importlib.abc
import inspect
import io
import json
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
from kerykeion import (  # noqa: E402
    AstrologicalSubjectFactory,
    ChartDataFactory,
    CompositeSubjectFactory,
    PlanetaryReturnFactory,
    ReportGenerator,
)
from kerykeion.report import (  # noqa: E402
    ASPECT_SYMBOLS,
    HORARY_CONSIDERATION_LABELS,
    MOVEMENT_SYMBOLS,
)
from kerykeion.schemas.models import (  # noqa: E402
    DominantsModel,
    MutualReceptionsModel,
)


def natal_subject(name="Rome", **overrides):
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    options = dict(name=name, year=2023, month=6, day=15, hour=14, minute=30,
                   lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    options.update(overrides)
    return AstrologicalSubjectFactory.from_birth_data(**options)


def second_subject():
    """Second finite ordinary offline subject for pairs."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Paris", 1990, 1, 1, 12, 0, lng=2.35, lat=48.85,
        tz_str="Europe/Paris", online=False,
    )


def solar_return():
    """Finite forward solar return recast at the natal city, offline."""
    natal = AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )
    factory = PlanetaryReturnFactory(
        natal, lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    return factory.next_return_from_date(2024, 6, 15, return_type="Solar")


class PublicReportTests(unittest.TestCase):
    """Public report ingress preserves the pinned generator contract."""


    def test_constructor_signature_defaults(self):
        parameters = inspect.signature(ReportGenerator.__init__).parameters
        self.assertTrue(parameters["include_aspects"].default)
        self.assertIsNone(parameters["max_aspects"].default)
        self.assertIs(parameters["include_aspects"].kind,
                      inspect.Parameter.KEYWORD_ONLY)
        self.assertIs(parameters["max_aspects"].kind, inspect.Parameter.KEYWORD_ONLY)
        generate = inspect.signature(ReportGenerator.generate_report).parameters
        self.assertIsNone(generate["include_aspects"].default)
        self.assertIsNone(generate["max_aspects"].default)

    def test_subject_report_sections(self):
        report = ReportGenerator(natal_subject()).generate_report()
        self.assertIn("Rome — Subject Report", report)
        self.assertIn("Celestial Points", report)
        self.assertIn("Houses", report)
        self.assertIn("Sun", report)
        generator = ReportGenerator(natal_subject())
        self.assertEqual(generator.chart_type, "Subject")

    def test_single_chart_report_sections(self):
        chart = ChartDataFactory.create_chart_data("Natal", natal_subject())
        report = ReportGenerator(chart).generate_report()
        self.assertIn("Rome — Natal Chart Report", report)
        self.assertIn("Aspects", report)
        generator = ReportGenerator(chart)
        self.assertEqual(generator.chart_type, "Natal")

    def test_dual_chart_report_sections(self):
        chart = ChartDataFactory.create_chart_data(
            "Synastry", natal_subject(), second_subject())
        report = ReportGenerator(chart).generate_report()
        self.assertIn("Rome & Paris — Synastry Report", report)
        self.assertIn("Rome", report)
        self.assertIn("Paris", report)

    def test_composite_subject_report(self):
        composite = CompositeSubjectFactory(
            natal_subject(), second_subject()).get_midpoint_composite_subject_model()
        report = ReportGenerator(composite).generate_report()
        self.assertIn("Rome and Paris Composite Chart — Subject Report", report)

    def test_return_subject_report(self):
        returning = solar_return()
        self.assertEqual(returning.name, "Rome Solar Return")
        report = ReportGenerator(returning).generate_report()
        self.assertIn("Rome Solar Return — Subject Report", report)

    def test_aspect_options_default_and_per_call_override(self):
        chart = ChartDataFactory.create_chart_data("Natal", natal_subject())
        full = ReportGenerator(chart).generate_report()
        capped = ReportGenerator(chart, max_aspects=1).generate_report()
        self.assertLess(len(capped), len(full))
        quiet = ReportGenerator(chart, include_aspects=False).generate_report()
        self.assertNotIn("Aspects", quiet)
        override = ReportGenerator(chart, include_aspects=False).generate_report(
            include_aspects=True)
        self.assertIn("Aspects", override)

    def test_unsupported_model_type_error(self):
        with self.assertRaises(TypeError) as caught:
            ReportGenerator(42)
        self.assertEqual(
            str(caught.exception),
            "Unsupported model type <class 'int'>. Supported models: "
            "AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel, "
            "SingleChartDataModel, DualChartDataModel, MoonPhaseOverviewModel, "
            "ProfectionsModel, FirdariaModel, HoraryIndicatorsModel, "
            "MutualReceptionsModel, "
            "DominantsModel, ZodiacalReleasingModel.",
        )

    def test_technique_results_render_native(self):
        generator = ReportGenerator(DominantsModel(strategy_name="synthetic"))
        report = generator.generate_report()
        self.assertIn("Chart Dominants — Synthetic".lower(), report.lower())
        self.assertIn("Dominants Summary", report)
        report = ReportGenerator(MutualReceptionsModel(receptions=[])).generate_report()
        self.assertIn("No mutual receptions between the classical planets.", report)

    def test_symbol_tables(self):
        self.assertEqual(ASPECT_SYMBOLS["conjunction"], "☌")
        self.assertEqual(ASPECT_SYMBOLS["contra-parallel"], "⋕")
        self.assertEqual(MOVEMENT_SYMBOLS["Applying"], "→")
        self.assertEqual(MOVEMENT_SYMBOLS["Static"], "=")
        self.assertEqual(
            HORARY_CONSIDERATION_LABELS["moon_void"], "Moon void of course")

    def test_print_report_writes_generated_text(self):
        generator = ReportGenerator(natal_subject())
        buffer = io.StringIO()
        with contextlib.redirect_stdout(buffer):
            result = generator.print_report()
        self.assertIsNone(result)
        self.assertEqual(buffer.getvalue(), generator.generate_report() + "\n")


    def test_print_report_preserves_installed_stream_and_write_error(self):
        generator = ReportGenerator(DominantsModel(strategy_name="synthetic"))
        expected = generator.generate_report() + "\n"
        chunks = []

        class Output:
            def write(self, text):
                chunks.append(text)
                return len(text)

        with contextlib.redirect_stdout(Output()):
            self.assertIsNone(generator.print_report())
        self.assertEqual("".join(chunks), expected)
        error = OSError("caller output failed")

        class FailingOutput:
            def write(self, text):
                raise error

        with contextlib.redirect_stdout(FailingOutput()):
            with self.assertRaises(OSError) as caught:
                generator.print_report()
        self.assertIs(caught.exception, error)


if __name__ == "__main__":
    unittest.main()
