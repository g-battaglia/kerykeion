"""Check the Python stream and file effects of public SVG saves."""

import io
import tempfile
import unittest
from contextlib import chdir, redirect_stdout
from pathlib import Path

from kerykeion import AstrologicalSubjectFactory, ChartDataFactory, ChartDrawer
from kerykeion.charts.drawer import InfoSectionBuilder, get_chart_renderer
from kerykeion.schemas.exceptions import KerykeionException


class SvgOutputTests(unittest.TestCase):
    def setUp(self):
        subject = AstrologicalSubjectFactory.from_birth_data(
            "Rome", 2023, 6, 15, 14, 30, lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False
        )
        self.subject = subject
        self.drawer = ChartDrawer(ChartDataFactory.create_natal_chart_data(subject))
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_hidden_comparison_uses_the_renderers_initial_width_hook(self):
        from kerykeion.charts.drawer import TransitChartRenderer

        calls = []

        class WideTransit(TransitChartRenderer):
            def get_initial_width(self):
                calls.append(self.drawer)
                return 1234.5

        data = ChartDataFactory.create_transit_chart_data(self.subject, self.subject)
        drawer = ChartDrawer(data)
        self.assertEqual(WideTransit(drawer).get_width_without_comparison(), 1234.5)
        self.assertEqual(calls, [drawer])

    def test_hidden_comparison_propagates_initial_width_errors(self):
        from kerykeion.charts.drawer import NatalChartRenderer

        failure = RuntimeError("custom renderer width")

        class BrokenNatal(NatalChartRenderer):
            def get_initial_width(self):
                raise failure

        with self.assertRaises(RuntimeError) as caught:
            BrokenNatal(self.drawer).get_width_without_comparison()
        self.assertIs(caught.exception, failure)

    def test_renderer_does_not_replace_layout_owned_translations(self):
        data = ChartDataFactory.create_transit_chart_data(self.subject, self.subject)
        renderer = get_chart_renderer(data.chart_type, ChartDrawer(data))
        self.assertEqual(renderer.get_width_without_comparison(), renderer.get_initial_width())
        fields = {"bottom_left_translate_y": 17}
        renderer.render(fields)
        self.assertEqual(fields["bottom_left_translate_y"], 17)

    def test_refitting_one_row_leaves_absent_fields_absent(self):
        builder = InfoSectionBuilder(self.drawer)
        fields = {"bottom_left_5": "phase"}
        builder.refit_perspective_to_landing(fields, self.subject, 3)
        self.assertEqual(set(fields), {"bottom_left_3", "bottom_left_5"})
        self.assertEqual(fields["bottom_left_5"], "phase")
        self.assertTrue(fields["bottom_left_3"])
        # The last row has nowhere to move; this must not populate any key.
        empty = {}
        builder.refit_perspective_to_landing(empty, self.subject, 5)
        self.assertEqual(empty, {})

    def test_saves_announce_the_written_path_on_python_stdout(self):
        for save, render in (
            (self.drawer.save_svg, self.drawer.generate_svg_string),
            (self.drawer.save_wheel_only_svg_file, self.drawer.generate_wheel_only_svg_string),
            (self.drawer.save_aspect_grid_only_svg_file, self.drawer.generate_aspect_grid_only_svg_string),
        ):
            with self.subTest(method=save.__name__), redirect_stdout(io.StringIO()) as output:
                self.assertIsNone(save(output_path=self.directory, filename=save.__name__))
                path = self.directory / f"{save.__name__}.svg"
                self.assertEqual(path.read_bytes(), render().encode("utf-8"))
                self.assertEqual(output.getvalue(), f"SVG Generated Correctly in: {path}\n")

    def test_save_uses_pathlib_spelling_for_relative_directories(self):
        with chdir(self.directory):
            Path("charts").mkdir()
            for directory in (".", "./charts", "charts//./", "charts/.."):
                with self.subTest(directory=directory), redirect_stdout(io.StringIO()) as output:
                    self.drawer.save_svg(output_path=directory, filename="result")
                    path = Path(directory) / "result.svg"
                    self.assertTrue(path.is_file())
                    self.assertEqual(output.getvalue(), f"SVG Generated Correctly in: {path}\n")
                    path.unlink()

    def test_only_full_save_publishes_template(self):
        # The full chart remains available after exporting a partial view.
        full = self.drawer.generate_svg_string()
        self.assertFalse(hasattr(self.drawer, "template"))
        with redirect_stdout(io.StringIO()):
            self.drawer.save_svg(output_path=self.directory)
            self.assertEqual(self.drawer.template, full)
            self.drawer.generate_wheel_only_svg_string()
            self.drawer.save_wheel_only_svg_file(output_path=self.directory)
            self.assertEqual(self.drawer.template, full)
            self.drawer.generate_aspect_grid_only_svg_string()
            self.drawer.save_aspect_grid_only_svg_file(output_path=self.directory)
            self.assertEqual(self.drawer.template, full)

    def test_stream_error_happens_after_the_file_is_written(self):
        class BrokenStream:
            def write(self, text):
                raise BrokenPipeError("closed output")

        with redirect_stdout(BrokenStream()), self.assertRaisesRegex(BrokenPipeError, "closed output"):
            self.drawer.save_svg(output_path=self.directory, filename="saved")
        self.assertEqual((self.directory / "saved.svg").read_bytes(), self.drawer.template.encode())

    def test_failed_write_does_not_announce_success(self):
        with redirect_stdout(io.StringIO()) as output:
            with self.assertRaises(KerykeionException):
                self.drawer.save_svg(output_path=self.directory / "absent")
            self.assertEqual(output.getvalue(), "")
            self.assertEqual(self.drawer.template, self.drawer.generate_svg_string())
