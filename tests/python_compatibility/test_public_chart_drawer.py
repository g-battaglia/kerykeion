"""Installed public chart-drawer checks, not full Python 1:1 acceptance.

Exercises the public ``ChartDrawer`` ingress through the installed
wheel: source-exact constructor/render signatures and defaults, drawer
options (theme, style, language, transparency, title) and per-render
overrides, wheel-only/aspect-grid-only variants, file output with
default filenames and traversal refusal, and source-exact validation
errors. No Python astronomy engine is imported; rendering reads
already-computed chart data through the native drawer.
"""

from copy import deepcopy
import importlib.abc
import inspect
import os
import sys
import tempfile
import unittest

from failures import expect_public_failure
from pathlib import Path


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, ChartDataFactory  # noqa: E402
from kerykeion.charts.drawer import ChartDrawer  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.settings.chart_defaults import (  # noqa: E402
    DEFAULT_CELESTIAL_POINTS_SETTINGS,
    DEFAULT_CHART_ASPECTS_SETTINGS,
    DEFAULT_CHART_COLORS,
)


def natal_chart():
    """Finite ordinary natal chart data; scalar outputs stay ephemeral."""
    subject = AstrologicalSubjectFactory.from_birth_data(
        "Rome", 2023, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )
    return ChartDataFactory.create_natal_chart_data(subject)


class PublicChartDrawerTests(unittest.TestCase):
    """Public drawer ingress preserves the pinned renderer contract."""

    def test_sparse_settings_defer_paint_keys_until_render(self):
        chart = natal_chart()
        points = [{"name": "Sun", "is_active": True}]
        aspects = [{"name": "conjunction", "is_active": True}]
        colors = {"background": "#ffffff"}
        drawer = ChartDrawer(
            chart, colors_settings=colors, celestial_points_settings=points, aspects_settings=aspects,
        )
        self.assertEqual(drawer.chart_colors_settings, colors)
        self.assertEqual(drawer.planets_settings, points)
        self.assertEqual(drawer.aspects_settings, aspects)
        with self.assertRaises(KeyError) as paint:
            drawer.generate_svg_string()
        self.assertEqual(paint.exception.args, ("paper_0",))
        drawer.chart_colors_settings.update(DEFAULT_CHART_COLORS)
        with self.assertRaises(KeyError) as slot:
            drawer.generate_svg_string()
        self.assertEqual(slot.exception.args, ("id",))
        drawer.planets_settings[0].update(DEFAULT_CELESTIAL_POINTS_SETTINGS[0])
        with self.assertRaises(KeyError) as ink:
            drawer.generate_svg_string()
        self.assertEqual(ink.exception.args, ("color",))
        drawer.aspects_settings[0].update(DEFAULT_CHART_ASPECTS_SETTINGS[0])
        self.assertIn("<svg", drawer.generate_svg_string())
        self.assertNotIn("id", points[0])
        self.assertNotIn("color", aspects[0])

    def test_activation_shares_rows_by_occurrence_and_requires_a_name(self):
        chart = natal_chart()
        with self.assertRaises(KeyError) as error:
            ChartDrawer(chart, celestial_points_settings=[{}])
        self.assertEqual(error.exception.args, ("name",))
        rows = [{"name": name, "note": i} for i, name in enumerate(("Moon", "Sun", "Moon"))]
        drawer = ChartDrawer(chart, celestial_points_settings=rows)
        for view in (drawer.available_planets_setting, drawer.all_available_planets_setting):
            self.assertEqual([row["note"] for row in view], [0, 1, 2])
            for index, row in enumerate(view):
                self.assertIs(row, drawer.planets_settings[index])
                self.assertIsNot(row, rows[index])
                self.assertTrue(row["is_active"])
                self.assertNotIn("is_active", rows[index])

    def test_drawer_copies_settings_shallowly_and_keeps_subject_identity(self):
        chart = natal_chart()
        settings = deepcopy(DEFAULT_CELESTIAL_POINTS_SETTINGS)
        settings[0]["extra_nested"] = nested = {"value": 1}
        drawer = ChartDrawer(chart, celestial_points_settings=settings)
        self.assertIs(drawer.chart_data, chart)
        self.assertIs(drawer.first_obj, chart.subject)
        self.assertIsNot(drawer.planets_settings, settings)
        self.assertIsNot(drawer.planets_settings[0], settings[0])
        self.assertIs(drawer.planets_settings[0]["extra_nested"], nested)
        self.assertNotIn("is_active", settings[0])
        self.assertIs(drawer.planets_settings[0]["is_active"], True)

    def test_aspect_settings_preserve_user_metadata_in_shallow_copies(self):
        chart = natal_chart()
        aspects = deepcopy(DEFAULT_CHART_ASPECTS_SETTINGS)
        nested = {"source": "client"}
        aspects[0]["extra_nested"] = nested
        drawer = ChartDrawer(chart, aspects_settings=tuple(aspects))
        self.assertEqual(drawer.aspects_settings, aspects)
        self.assertIsNot(drawer.aspects_settings[0], aspects[0])
        self.assertIs(drawer.aspects_settings[0]["extra_nested"], nested)
        aspects[0].clear()
        self.assertEqual(drawer.generate_svg_string(), ChartDrawer(chart).generate_svg_string())

    def test_subject_changes_are_visible_when_rendering_again(self):
        """Each public render reads the current model rather than an old result."""
        chart = natal_chart()
        drawer = ChartDrawer(chart)
        before = drawer.generate_svg_string()
        chart.subject.name = "FreshSubject"
        after = drawer.generate_svg_string()
        self.assertIn("FreshSubject", after)
        self.assertNotEqual(before, after)

    def test_constructor_signature_defaults_and_keyword_only_options(self):
        parameters = inspect.signature(ChartDrawer.__init__).parameters
        self.assertEqual(parameters["theme"].default, "classic")
        self.assertEqual(parameters["double_chart_aspect_grid_type"].default, "list")
        self.assertEqual(parameters["chart_language"].default, "EN")
        self.assertIsNone(parameters["language_pack"].default)
        self.assertIs(parameters["external_view"].default, False)
        self.assertIs(parameters["transparent_background"].default, False)
        self.assertEqual(parameters["colors_settings"].default, DEFAULT_CHART_COLORS)
        self.assertEqual(
            parameters["celestial_points_settings"].default,
            DEFAULT_CELESTIAL_POINTS_SETTINGS,
        )
        self.assertEqual(
            parameters["aspects_settings"].default, DEFAULT_CHART_ASPECTS_SETTINGS,
        )
        self.assertIsNone(parameters["custom_title"].default)
        self.assertIs(parameters["show_house_position_comparison"].default, True)
        self.assertIs(parameters["show_cusp_position_comparison"].default, False)
        self.assertIs(parameters["auto_size"].default, True)
        self.assertEqual(parameters["padding"].default, 20)
        self.assertIs(parameters["show_degree_indicators"].default, True)
        self.assertIs(parameters["show_aspect_icons"].default, True)
        self.assertEqual(parameters["style"].default, "modern")
        self.assertIs(parameters["show_zodiac_background_ring"].default, True)
        self.assertEqual(parameters["glyph_size"].default, "medium")
        self.assertIs(parameters["show_diurnality"].default, True)
        self.assertIs(parameters["show_motion_state"].default, False)
        self.assertIs(parameters["show_out_of_bounds"].default, False)
        self.assertIs(parameters["show_aspect_movement"].default, False)
        self.assertIs(parameters["show_relationship_score"].default, False)
        self.assertIs(parameters["show_ayanamsa_value"].default, False)
        self.assertIs(parameters["show_polar_fallback_note"].default, False)
        for name in list(parameters)[2:]:
            self.assertIs(
                parameters[name].kind, inspect.Parameter.KEYWORD_ONLY, name,
            )

    def test_full_svg_renders_modern_and_classic(self):
        chart = natal_chart()
        modern = ChartDrawer(chart).generate_svg_string()
        classic = ChartDrawer(chart, style="classic").generate_svg_string()
        self.assertIn("<svg", modern)
        self.assertIn("<svg", classic)
        self.assertGreater(len(modern), 1000)
        self.assertNotEqual(modern, classic)

    def test_per_render_style_override_beats_constructor(self):
        chart = natal_chart()
        from_constructor = ChartDrawer(chart, style="modern").generate_svg_string()
        overridden = ChartDrawer(chart, style="classic").generate_svg_string(
            style="modern")
        kept = ChartDrawer(chart, style="classic").generate_svg_string()
        self.assertEqual(overridden, from_constructor)
        self.assertNotEqual(kept, from_constructor)

    def test_custom_title_constructor_and_per_render(self):
        chart = natal_chart()
        titled = ChartDrawer(chart, custom_title="My Title").generate_svg_string()
        self.assertIn("My Title", titled)
        relayed = ChartDrawer(chart, custom_title="Drawer").generate_svg_string(
            custom_title="Render")
        self.assertIn("Render", relayed)
        self.assertNotIn("Drawer", relayed)

    def test_transparent_background_and_unstyled_theme(self):
        chart = natal_chart()
        transparent = ChartDrawer(chart, transparent_background=True)
        transparent = transparent.generate_svg_string()
        self.assertIn("transparent", transparent)
        unstyled = ChartDrawer(chart, theme=None).generate_svg_string()
        styled = ChartDrawer(chart, theme="classic").generate_svg_string()
        self.assertIn("<svg", unstyled)
        self.assertNotEqual(unstyled, styled)

    def test_language_selection_and_custom_pack(self):
        chart = natal_chart()
        english = ChartDrawer(chart).generate_svg_string()
        italian = ChartDrawer(chart, chart_language="IT").generate_svg_string()
        self.assertNotEqual(italian, english)
        pack = ChartDrawer(
            chart, chart_language="IT",
            language_pack={"planets_and_house": "Punti per"},
        ).generate_svg_string()
        self.assertIn("<svg", pack)
        with expect_public_failure(self, KerykeionException):
            ChartDrawer(chart, chart_language="XX")

    def test_invalid_render_options(self):
        chart = natal_chart()
        for options in (
            {"double_chart_aspect_grid_type": "grid"},
            {"style": "retro"},
            {"glyph_size": "huge"},
            {"theme": "neon"},
        ):
            with self.subTest(options=options), expect_public_failure(self, KerykeionException):
                ChartDrawer(chart, **options)

    def test_wheel_and_grid_variants(self):
        chart = natal_chart()
        drawer = ChartDrawer(chart)
        full = drawer.generate_svg_string()
        wheel = drawer.generate_wheel_only_svg_string()
        grid = drawer.generate_aspect_grid_only_svg_string()
        self.assertIn("<svg", wheel)
        self.assertIn("<svg", grid)
        self.assertLess(len(wheel), len(full))
        self.assertLess(len(grid), len(full))
        self.assertNotEqual(wheel, full)
        minified = drawer.generate_svg_string(minify=True)
        self.assertLess(len(minified), len(full))

    def test_save_svg_default_filename_and_traversal_refusal(self):
        chart = natal_chart()
        drawer = ChartDrawer(chart)
        with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryFile(mode="w+") as messages:
            sys.stdout.flush()
            stdout = os.dup(1)
            try:
                os.dup2(messages.fileno(), 1)
                self.assertIsNone(drawer.save_svg(output_path=tmp))
                self.assertIsNone(drawer.save_svg(output_path=tmp, style="classic"))
                self.assertIsNone(drawer.save_svg(output_path=tmp, filename="../escape"))
                self.assertIsNone(drawer.save_aspect_grid_only_svg_file(output_path=tmp))
                # Python's stream can be block buffered when the runner is not a TTY.
                sys.stdout.flush()
            finally:
                os.dup2(stdout, 1)
                os.close(stdout)
            filenames = (
                "Rome - Natal Chart - Modern.svg",
                "Rome - Natal Chart - Classic.svg",
                "__escape.svg",
                "Rome - Natal Chart - Aspect Grid Only.svg",
            )
            paths = [Path(tmp) / filename for filename in filenames]
            for path in paths:
                self.assertTrue(path.is_file())
            messages.seek(0)
            self.assertEqual(messages.read().splitlines(), [f"SVG Generated Correctly in: {path}" for path in paths])

    def test_classic_only_warning_once_on_modern(self):
        chart = natal_chart()
        drawer = ChartDrawer(chart, external_view=True)
        with self.assertLogs("kerykeion.charts.drawer", level="WARNING") as first:
            drawer.generate_svg_string()
        self.assertEqual(len(first.output), 1)
        self.assertIn("external_view is a classic-style option", first.output[0])
        with self.assertNoLogs("kerykeion.charts.drawer", level="WARNING"):
            drawer.generate_svg_string()
        quiet = ChartDrawer(chart, style="classic", external_view=True)
        with self.assertNoLogs("kerykeion.charts.drawer", level="WARNING"):
            quiet.generate_svg_string()


if __name__ == "__main__":
    unittest.main()
